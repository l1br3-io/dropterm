// SPDX-License-Identifier: GPL-3.0-only

//! the tab fleet: select, spawn, rename, drag, the row menu, the
//! remote tabs, the fleet's boot

use std::collections::HashMap;
use std::sync::mpsc::Receiver;

use super::{
    Action, App, Context, DropTermConfig, Entity, PluginScope, Shell, SpecsTable, TabId, Window,
};

use dropterm::core::config::Edge;
use dropterm::core::spawn;

use crate::cli;
use crate::tab_bar;
use crate::terminal::view::{self, TerminalPane};

use gpui::Focusable as _;
use gpui::prelude::*;

use gpui_component::input::{InputEvent, InputState};

/// An open inline tab rename: the tab being renamed and the Kit
/// input state editing its draft (the input hosts in the row's label
/// slot). The subscription that routes its events lives as long as
/// the edit.
pub(super) struct RenameEdit {
    pub(super) tab: TabId,
    pub(super) state: Entity<InputState>,
    _events: gpui::Subscription,
}

/// `DROPTERM_TABS`' parse (gpui-tabs Task 1's walk arm): how many
/// tabs the drawer boots with. Unset, empty, non-numeric, or
/// non-positive means the real app's single tab; a runaway count
/// clamps at sixteen (enough rows for a render walk, never a
/// PTY-storm).
pub(crate) fn tab_walk_count(raw: Option<&str>) -> usize {
    raw.and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 16)
}

/// The booted tab fleet ([`boot_tab_fleet`]'s product): the list, the
/// panes by id, and the shared hide channel's halves.
pub(super) struct TabFleet {
    pub(super) tabs: tab_bar::TabList,
    pub(super) panes: HashMap<TabId, Entity<TerminalPane>>,
    pub(super) signals_tx: std::sync::mpsc::Sender<view::PaneSignal>,
    pub(super) pane_signals: Receiver<view::PaneSignal>,
}

/// The restore arm of [`boot_tab_fleet`] (gpui-parity Task 3; py-5
/// added the profile re-resolution): one pane per saved tab in plan
/// order, each in its re-validated cwd with its chrome replayed (the
/// resolved title, the rename pin, the pin) — a saved profile id
/// that still resolves spawns the current definition's preset (the
/// command-then-shell wrap, env, and per-tab appearance through the
/// one request resolution), a plain spec its recorded shell — the
/// saved active seat activated when any tab survived. A failed PTY
/// closes its record (the rollback); the count returns for the
/// fallback decision.
#[expect(
    clippy::too_many_arguments,
    reason = "one param over; the fleet replay's inputs (config, schemes, table, plan, channels, targets) have no natural bucket"
)]
pub(super) fn restore_fleet(
    cx: &mut App,
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
    specs_table: Option<&SpecsTable>,
    plan: Option<&dropterm::core::session::RestorePlan>,
    signals_tx: &std::sync::mpsc::Sender<view::PaneSignal>,
    tabs: &mut tab_bar::TabList,
    panes: &mut HashMap<TabId, Entity<TerminalPane>>,
) -> usize {
    let Some(plan) = plan else {
        return 0;
    };
    let mut restored = 0usize;
    for spec in &plan.tabs {
        let id = tabs.spawn_restored(
            spec.title.clone(),
            spec.title_override.clone(),
            spec.pinned,
            spec.cwd.clone(),
            spec.profile.as_ref().map(|profile| profile.name.clone()),
            spec.label.clone(),
        );
        // The libcosmic `spawn_tab(Some(spec))` shape: the plan's
        // re-resolved profile runs the current definition with
        // `spec.cwd` (already the ruled chain result), a plain spec
        // its recorded shell — the degradations core's own.
        let command = if let Some(profile) = &spec.profile {
            dropterm::core::spawn::SpawnCommand::Profile {
                name: profile.name.clone(),
                command: profile.command.clone(),
                cwd: spec.cwd.clone(),
                env: profile.env.clone(),
            }
        } else {
            dropterm::core::spawn::SpawnCommand::Shell(spec.shell.clone())
        };
        let request =
            view::PaneRequest::for_command(&command, spec.cwd.clone(), config, user_schemes);
        let Some((_terminal, pane)) = view::boot_pane(
            cx,
            config,
            request,
            specs_table,
            id,
            Some(signals_tx.clone()),
        ) else {
            eprintln!("dropterm: restored tab's terminal failed to spawn; closing its record");
            tabs.close(id);
            continue;
        };
        panes.insert(id, pane);
        restored += 1;
    }
    if let dropterm::core::session::RestoreOutcome::Restored { active } =
        dropterm::core::session::restore_outcome(plan.active, restored)
    {
        tabs.activate_index(active);
        println!(
            "dropterm: session restored — {restored} tab(s) live, active {active} ({} saved)",
            plan.tabs.len()
        );
    }
    restored
}

pub(super) fn boot_tab_fleet(
    cx: &mut App,
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
    specs_table: Option<&SpecsTable>,
    restore: &mut dropterm::core::session::RestoreStash,
    edge: Edge,
) -> Option<TabFleet> {
    // The session restore: the plan wins unless
    // a walk owns the fleet through `DROPTERM_TABS` — one pane per
    // saved tab, in order, each in its re-validated cwd, the saved
    // chrome replayed onto the record (the resolved title, the rename
    // pin, the pin) and the saved active seat activated. A saved
    // shell the system no longer carries degrades onto the configured
    // resolution (the libcosmic row); a saved profile spawns the
    // plain shell — the GPUI build has no profile spawn path (the
    // gpui-tabs scope note), the cwd still honored.
    let plan = if std::env::var_os("DROPTERM_TABS").is_none() {
        restore.take_for_run(true)
    } else {
        None
    };
    let tab_count = tab_walk_count(std::env::var("DROPTERM_TABS").ok().as_deref());
    // The walk's seeding arm keeps its exact pty shape (`sh -c
    // <line>`); the real app's fresh tabs ride the configured default
    // through the one request resolution (a `default_profile` preset
    // included, py-5).
    let walk_request = std::env::var("DROPTERM_TERM_CMD").ok().map(|raw| {
        let raw = raw.trim().to_string();
        let mut request = view::PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            config,
            user_schemes,
        );
        if !raw.is_empty() {
            request.args = vec!["-c".to_string(), raw];
        }
        request
    });
    let (signals_tx, pane_signals) = std::sync::mpsc::channel::<view::PaneSignal>();
    let mut tabs = tab_bar::TabList::default();
    let mut panes = HashMap::new();
    let restored = restore_fleet(
        cx,
        config,
        user_schemes,
        specs_table,
        plan.as_ref(),
        &signals_tx,
        &mut tabs,
        &mut panes,
    );
    if restored == 0 {
        for _ in 0..tab_count {
            let id = tabs.spawn(false);
            let command = spawn::default_spawn_command(config);
            let request = walk_request.clone().unwrap_or_else(|| {
                view::PaneRequest::for_command(&command, None, config, user_schemes)
            });
            let profile_id = request.profile_id.clone();
            let ephemeral = matches!(command, spawn::SpawnCommand::CommandLine(_));
            let Some((_terminal, pane)) = view::boot_pane(
                cx,
                config,
                request,
                specs_table,
                id,
                Some(signals_tx.clone()),
            ) else {
                eprintln!("dropterm: the drawer's terminal failed to spawn; exiting");
                return None;
            };
            tabs.note_spawn_facts(id, profile_id, ephemeral);
            panes.insert(id, pane);
        }
    }
    // The strip band's edge is the band set's own state, read at the
    // lay, so the boot line says none: it names the tabs, and the
    // hide button's switch.
    println!(
        "dropterm: tab bar: {} tab(s) ([{}]), edge {:?}, hide button {}",
        tabs.records().len(),
        tabs.records()
            .iter()
            .map(|tab| tab.title.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        edge,
        if config.hide_button_enabled {
            "on"
        } else {
            "off"
        },
    );
    Some(TabFleet {
        tabs,
        panes,
        signals_tx,
        pane_signals,
    })
}

impl Shell {
    /// The active tab's pane, if the list holds one.
    pub(super) fn active_pane(&self) -> Option<Entity<TerminalPane>> {
        self.tabs
            .active_id()
            .and_then(|id| self.panes.get(&id).cloned())
    }

    /// A tab row's press: activate through the list (which clears the
    /// tab's attention marker through core's transition) — the
    /// newly active pane mounts on the next frame and takes the
    /// keyboard by construction, and the chrome takes that tab's
    /// theme in the same update.
    pub(super) fn select_tab(&mut self, id: TabId, cx: &mut Context<Self>) {
        // A press away from an open rename commits it (the reference
        // bar's rule), then lands on the pressed row.
        self.commit_open_rename(cx);
        let previous = self.tabs.active_id();
        if self.tabs.select(id) {
            let title = self
                .tabs
                .records()
                .iter()
                .find(|tab| tab.id == id)
                .map(|tab| tab.title.clone());
            println!(
                "dropterm: tab select -> {id:?} ({}) at +{}ms",
                title.as_deref().unwrap_or("?"),
                self.boot.elapsed().as_millis()
            );
            self.follow_active_theme(cx);
            cx.notify();
        }
        // Both missed-activity latches clear at the switch
        //: the outgoing tab's because it
        // ceased to be active, the incoming's because activation is
        // a touch verb — the user is now looking at it.
        for tab_id in [Some(id), previous].into_iter().flatten() {
            if let Some(pane) = self.panes.get(&tab_id) {
                let engine = pane.read(cx).terminal.clone();
                engine.lock().expect("engine lock").clear_missed_activity();
            }
        }
    }

    /// The `+` affordance's press: spawn the pane, record it through
    /// core's insert, and activate — the drawer's never-empty rule
    /// keeps at least this tab alive whatever closes later.
    pub(super) fn new_tab(&mut self, cx: &mut Context<Self>) {
        self.new_tab_in(None, cx);
    }

    /// The same press toward a directory the caller named
    /// (`dropterm.tabs.new`'s second argument): the `+`'s spawn, in
    /// that directory, and the `+`'s own line.
    pub(super) fn new_tab_in(&mut self, cwd: Option<std::path::PathBuf>, cx: &mut Context<Self>) {
        self.commit_open_rename(cx);
        if let Some(id) = self.open_new_tab_in(cwd, cx) {
            println!(
                "dropterm: tab + -> {id:?} ({} tabs) at +{}ms",
                self.tabs.records().len(),
                self.boot.elapsed().as_millis()
            );
        }
    }

    /// The shared tail of every plain new-tab press — the `+`, the
    /// menu's New Tab row, the keybind: the configured default
    /// owns the spawn (a set, existing `default_profile` runs its
    /// preset), and the cwd composes the libcosmic `open_new_tab`
    /// way — the preset's live cwd over the active tab's cwd for a
    /// profile, the mode-threaded plain composition otherwise. A
    /// directory the caller named takes the place of that
    /// composition's, over the preset's own and the active tab's, as
    /// the remote `new-tab`'s explicit `--cwd` does; the spawn stays
    /// the one the configured default resolves to.
    pub(super) fn open_new_tab_in(
        &mut self,
        cwd: Option<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) -> Option<TabId> {
        let command = spawn::default_spawn_command(&self.config);
        let cwd = cwd.or_else(|| {
            let inherited = self.active_cwd(cx);
            self.default_cwd_for(&command, inherited)
        });
        self.spawn_command_tab(cx, &command, cwd)
    }

    /// The active tab's working directory (the pane's own read), the
    /// inheritance leg of every new-tab composition.
    pub(super) fn active_cwd(&self, cx: &Context<Self>) -> Option<std::path::PathBuf> {
        self.tabs
            .active_id()
            .and_then(|id| self.panes.get(&id))
            .and_then(|pane| pane.read(cx).working_directory())
    }

    /// The cwd a plain default spawn opens in — the libcosmic
    /// `ensure_tabs`/`open_new_tab_in` chain: the preset's live
    /// cwd when the default resolved to a profile, else the
    /// mode-threaded plain composition over `inherited`.
    pub(super) fn default_cwd_for(
        &self,
        command: &spawn::SpawnCommand,
        inherited: Option<std::path::PathBuf>,
    ) -> Option<std::path::PathBuf> {
        match command {
            spawn::SpawnCommand::Profile {
                name, cwd: preset, ..
            } => spawn::live_preset_cwd(name, preset.as_ref()).or(inherited),
            _ => spawn::plain_spawn_cwd(&self.config, None, inherited),
        }
    }

    /// The one pane-spawning body every command spawn rides —
    /// the `+`/menu/keybind's default composition, the remote
    /// `new-tab`'s explicit one, the never-empty respawn: the record
    /// through core's insert (the config's placement), the pane
    /// booted from core's spawn resolution (the wrap, the env merge,
    /// the per-profile appearance), the spawn facts recorded on the
    /// tab — the profile id, the `--cmd` ephemeral flag — and a
    /// failed PTY closing the record back (the rollback).
    pub(super) fn spawn_command_tab(
        &mut self,
        cx: &mut Context<Self>,
        command: &spawn::SpawnCommand,
        cwd: Option<std::path::PathBuf>,
    ) -> Option<TabId> {
        let id = self.tabs.spawn(self.config.new_tab_after_current);
        let request =
            view::PaneRequest::for_command(command, cwd, &self.config, &self.user_schemes);
        let profile_id = request.profile_id.clone();
        let ephemeral = matches!(command, spawn::SpawnCommand::CommandLine(_));
        let Some((_terminal, pane)) = view::boot_pane(
            cx,
            &self.config,
            request,
            self.specs.table.as_ref(),
            id,
            Some(self.signals_tx.clone()),
        ) else {
            eprintln!("dropterm: new tab's terminal failed to spawn; closing its record");
            self.tabs.close(id);
            return None;
        };
        // The keyboard's shell verbs ride the weak handle (the
        // shell-chords slice): every pane the shell spawns carries
        // its owner from the first keystroke.
        let shell = cx.entity().downgrade();
        pane.update(cx, |pane, _| pane.adopt_shell(shell));
        self.arm_pane_lua_bus(&pane, cx);
        self.panes.insert(id, pane);
        self.tabs.note_spawn_facts(id, profile_id, ephemeral);
        self.follow_active_theme(cx);
        cx.notify();
        Some(id)
    }

    /// One keyboard shell verb (the shell-chords slice): the pane
    /// matched the chord against the reference table's defaults and
    /// handed the verb up with the key handler's own window — every
    /// arm routes to the funnel the corresponding menu pick already
    /// calls, so the keyboard and the menu can never disagree. The
    /// `pane` id addresses the tab the keys landed in (the active
    /// tab by construction — the pane holding focus is the one
    /// dispatching).
    pub(crate) fn shell_verb(
        &mut self,
        action: &crate::terminal::input::TermAction,
        pane: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use dropterm::core::tabs::{
            MoveDirection, activate_last_target, cycle_next, cycle_prev, select_tab_target,
        };
        println!(
            "dropterm: shell verb {action:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        match action {
            crate::terminal::input::TermAction::NewTab => self.new_tab(cx),
            crate::terminal::input::TermAction::NewTabHome => self.new_tab_home(cx),
            crate::terminal::input::TermAction::DuplicateTab => self.duplicate_tab(pane, cx),
            crate::terminal::input::TermAction::CloseTab => self.request_close(pane, window, cx),
            crate::terminal::input::TermAction::RenameTab => self.start_rename(pane, window, cx),
            crate::terminal::input::TermAction::NextTab
            | crate::terminal::input::TermAction::PrevTab => {
                let active = self.tabs.active_index();
                let target = if matches!(action, crate::terminal::input::TermAction::NextTab) {
                    cycle_next(self.tabs.records(), active)
                } else {
                    cycle_prev(self.tabs.records(), active)
                };
                if let Some(tab) = self.tabs.records().get(target) {
                    self.select_tab(tab.id, cx);
                }
            }
            crate::terminal::input::TermAction::MoveTabLeft
            | crate::terminal::input::TermAction::MoveTabRight => {
                let direction = if matches!(action, crate::terminal::input::TermAction::MoveTabLeft)
                {
                    MoveDirection::Left
                } else {
                    MoveDirection::Right
                };
                if self.tabs.move_by(pane, direction) {
                    println!(
                        "dropterm: tab {pane:?} moved {direction:?} at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            crate::terminal::input::TermAction::ActivateTab(slot) => {
                let len = self.tabs.records().len();
                if let Some(index) = select_tab_target(len, usize::from(*slot))
                    && let Some(tab) = self.tabs.records().get(index)
                {
                    self.select_tab(tab.id, cx);
                }
            }
            crate::terminal::input::TermAction::ActivateLastTab => {
                let len = self.tabs.records().len();
                if let Some(index) = activate_last_target(len)
                    && let Some(tab) = self.tabs.records().get(index)
                {
                    self.select_tab(tab.id, cx);
                }
            }
            crate::terminal::input::TermAction::Settings => {
                // The toggle needs App level — the drawer's build
                // reads the shell (gc-2's finding), and this verb
                // itself lives inside a shell.update (dispatch_
                // shell_verb wraps it; `cx.entity()` only grabs the
                // handle, the borrow stays). `Window::defer` parks
                // the call to the end of the effect cycle, where the
                // menu's and gear's own callers already stand — the
                // same class of split pump's window actions take.
                let shell = cx.entity();
                window.defer(cx, move |_window, cx| {
                    Shell::open_settings(
                        &shell,
                        dropterm::core::settings::SettingsPage::Appearance,
                        cx,
                    );
                });
            }
            crate::terminal::input::TermAction::ImagesPanel => self.open_images_panel(cx),
            // The chips band's toggle (panel-bands ruling 32): the
            // chord kept the status bar's registry row, and the band's
            // own verb meets it here.
            crate::terminal::input::TermAction::ToggleStatusBar => {
                self.toggle_band(dropterm::core::plugins_manifest::CHIPS_BAND_ID, cx);
            }
            crate::terminal::input::TermAction::ToggleBand(id) => self.toggle_band(id, cx),
            crate::terminal::input::TermAction::TogglePanelRail => self.toggle_panel_rail(cx),
            crate::terminal::input::TermAction::ToggleLeftRail => self.toggle_left_rail_setting(cx),
            crate::terminal::input::TermAction::PanelSummon(id) => {
                if let Some(line) = self.summon_panel(id, cx) {
                    println!("{line}");
                }
            }
            // A script-registered command (script-commands spec):
            // fire-and-forget into the host — the handler runs there
            // under the soft/hard bounds with `{ tab }`, and the
            // shell never waits on an answer (no reply arm exists).
            crate::terminal::input::TermAction::ScriptCommand(name) => {
                self.lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand {
                        name: name.clone(),
                        tab: pane.0,
                    });
            }
            crate::terminal::input::TermAction::CommandPalette => self.toggle_palette(window, cx),
            // The link picker's chord: the picker's own toggle, over
            // the active pane's screen.
            crate::terminal::input::TermAction::LinkPicker => self.toggle_link_picker(window, cx),
            // Quit (the palette's row): the tray Quit's own action,
            // queued for the tick's dispatch — the session persists,
            // then the loop ends.
            crate::terminal::input::TermAction::Quit => self.queue_verb(cli::Action::Quit),
            // The pane-owned verbs never reach this handoff; the
            // catch-all is unreachable by dispatch_shell_verb's gate.
            _ => {}
        }
    }

    /// The home-directory new tab (`Ctrl+Shift+H`, the reference's
    /// "New tab (home directory)"): the explicit home wins over both
    /// cwd modes exactly as a `--cwd` does — the checklist's
    /// "keep their own directories in both modes" row.
    pub(super) fn new_tab_home(&mut self, cx: &mut Context<Self>) {
        self.commit_open_rename(cx);
        let command = spawn::default_spawn_command(&self.config);
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        if let Some(id) = self.spawn_command_tab(cx, &command, home) {
            println!(
                "dropterm: tab + home -> {id:?} ({} tabs) at +{}ms",
                self.tabs.records().len(),
                self.boot.elapsed().as_millis()
            );
        }
    }

    /// Starts an inline rename of the tab with `id` — the row's
    /// double-click and the menu's Rename row meet here: the Kit
    /// input seeds from the tab's current title, selects its value,
    /// and takes the keyboard (the pane's cooperative claim defers);
    /// Enter commits, Escape cancels, a blur cancels (the reference
    /// bar's own routing). With no tab there is no row to host
    /// the input: a swallowed no-op.
    pub(super) fn start_rename(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if !crate::panels::strip_shows_chrome(self.tabs.records().len()) {
            return;
        }
        let Some(tab) = self.tabs.records().iter().find(|tab| tab.id == id) else {
            return;
        };
        let title = tab.title.clone();
        let state = cx.new(|cx| InputState::new(window, cx).default_value(title));
        state.update(cx, |state, cx| state.select_all(window, cx));
        state.read(cx).focus_handle(cx).focus(window, cx);
        let events = cx.subscribe(
            &state,
            |shell, _state, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } => shell.commit_open_rename(cx),
                InputEvent::Blur => shell.cancel_open_rename(cx),
                _ => {}
            },
        );
        self.rename = Some(RenameEdit {
            tab: id,
            state,
            _events: events,
        });
        println!(
            "dropterm: tab {id:?} rename started at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// Commits the open rename, if any — the input's Enter and every
    /// click-away path (a press on another row, a corner affordance,
    /// a menu pick, a drop): the draft becomes the tab's user rename
    /// through core, shown at once.
    pub(super) fn commit_open_rename(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.rename.take() else {
            return;
        };
        self.rename_focus_repair = Some(edit.state.read(cx).focus_handle(cx));
        let draft = edit.state.read(cx).value().to_string();
        if self.tabs.commit_rename(edit.tab, &draft) {
            println!(
                "dropterm: tab {:?} renamed -> {draft:?} at +{}ms",
                edit.tab,
                self.boot.elapsed().as_millis()
            );
        }
        cx.notify();
    }

    /// Cancels the open rename, if any — the input's Escape (through
    /// the strip's key context) and its blur: the draft is discarded,
    /// it must not commit over a title arriving from outside.
    pub(super) fn cancel_open_rename(&mut self, cx: &mut Context<Self>) {
        if let Some(edit) = self.rename.take() {
            self.rename_focus_repair = Some(edit.state.read(cx).focus_handle(cx));
            println!(
                "dropterm: tab {:?} rename canceled at +{}ms",
                edit.tab,
                self.boot.elapsed().as_millis()
            );
            cx.notify();
        }
    }

    /// Ends the open rename when its input can no longer be shown
    /// (the reference bar's prune rule): the renamed tab is gone, or
    /// the strip lays no rows at all. Runs on the tick's
    /// tab-state pass.
    pub(super) fn prune_rename(&mut self, cx: &mut Context<Self>) {
        let hosted = self.rename.as_ref().is_some_and(|edit| {
            crate::panels::strip_shows_chrome(self.tabs.records().len())
                && self.tabs.records().iter().any(|tab| tab.id == edit.tab)
        });
        if !hosted {
            self.cancel_open_rename(cx);
        }
    }

    /// A completed tab drag's drop (reorder): the dragged tab moves
    /// to the dropped row's index through core's reorder (the click
    /// away from an open rename commits first — the reference bar's
    /// rule).
    pub(super) fn tab_moved(&mut self, dragged: TabId, to: usize, cx: &mut Context<Self>) {
        self.commit_open_rename(cx);
        if self.tabs.move_to(dragged, to) {
            println!(
                "dropterm: tab {dragged:?} dragged to index {to} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            cx.notify();
        }
    }

    /// A row was pressed: the pointer's x is the
    /// grip a lift of this tab takes, when the press becomes a drag.
    pub(super) fn note_tab_press(&mut self, id: TabId, pointer_x: f32) {
        self.tab_press = Some((id, pointer_x));
    }

    /// A row lifted: the shell holds the drag from
    /// the lift — the tab, its own index, the pointer, and the grip
    /// inside the row. The grip is the press's place in the row: the
    /// lift's own offset less the pointer's travel since the press, so
    /// the floating row keeps the hold the press gave it (GPUI's
    /// constructor reports the pointer's place at the lift, not the
    /// press). A tab the list no longer holds lifts nothing.
    pub(super) fn tab_drag_started(
        &mut self,
        dragged: TabId,
        offset_x: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(from) = self.tabs.records().iter().position(|tab| tab.id == dragged) else {
            return;
        };
        let pointer_x = f32::from(window.mouse_position().x);
        let grip_x = self
            .tab_press
            .take()
            .filter(|(pressed, _)| *pressed == dragged)
            .map_or(offset_x, |(_, pressed_x)| {
                offset_x - (pointer_x - pressed_x)
            });
        self.tab_drag = Some(tab_bar::DragPreview::lift(dragged, from, pointer_x, grip_x));
        cx.notify();
    }

    /// A lifted row's pointer moved over the strip:
    /// the landing slot and the pointer follow it, and the strip paints
    /// the rows it displaces from the next frame on.
    pub(super) fn tab_drag_hover(
        &mut self,
        dragged: TabId,
        to: usize,
        pointer_x: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(preview) = self
            .tab_drag
            .as_mut()
            .filter(|preview| preview.dragged == dragged)
        else {
            return;
        };
        preview.to = to;
        preview.pointer_x = pointer_x;
        cx.notify();
    }

    /// A release over the strip: the dragged tab
    /// lands at the slot its preview showed, through the same move a
    /// drop always made, and the preview retires with it.
    pub(super) fn tab_drag_dropped(&mut self, dragged: TabId, cx: &mut Context<Self>) {
        let Some(preview) = self
            .tab_drag
            .take()
            .filter(|preview| preview.dragged == dragged)
        else {
            return;
        };
        self.tab_moved(dragged, preview.to, cx);
    }

    /// A preview whose drag GPUI no longer holds is a release off the
    /// strip: dropped here, at the render that paints the rows back —
    /// the surface may have lost the gesture without its window (a hide
    /// mid-drag), so the render is the one place every ending passes.
    /// Returns whether one dropped.
    pub(super) fn settle_tab_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tab_drag.is_some() && !cx.has_active_drag() {
            self.tab_drag = None;
            return true;
        }
        false
    }

    /// One per-tab menu pick — every row's verb routed to its shell
    /// call, scoped to the clicked tab (the click away from an open
    /// rename commits first).
    pub(super) fn tab_menu_pick(
        &mut self,
        id: TabId,
        pick: tab_bar::TabMenuPick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use dropterm::core::tabs::CloseSweep;
        use tab_bar::TabMenuPick;
        self.commit_open_rename(cx);
        match pick {
            TabMenuPick::NewTab => self.new_tab(cx),
            TabMenuPick::Rename => self.start_rename(id, window, cx),
            TabMenuPick::Duplicate => self.duplicate_tab(id, cx),
            TabMenuPick::Pin => {
                if self.tabs.toggle_pin(id) {
                    println!(
                        "dropterm: tab {id:?} pin toggled at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            TabMenuPick::Move(direction) => {
                if self.tabs.move_by(id, direction) {
                    println!(
                        "dropterm: tab {id:?} moved {direction:?} at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            TabMenuPick::Close => self.request_close(id, window, cx),
            TabMenuPick::CloseOthers | TabMenuPick::CloseRight => {
                // Every sweep target rides the gated front door, one
                // at a time (the running ones prompt — the single-slot
                // confirmation ends armed on the leftmost of them).
                let sweep = if pick == TabMenuPick::CloseOthers {
                    CloseSweep::Others
                } else {
                    CloseSweep::Right
                };
                for target in self.tabs.close_sweep(id, sweep) {
                    self.request_close(target, window, cx);
                }
            }
            // The section header's muted press only dismisses (the
            // GNOME rule) — nothing routes.
            TabMenuPick::SwitchProfileHeader => {}
            TabMenuPick::SwitchProfile(profile_index) => {
                self.switch_tab_profile(id, profile_index, cx);
            }
            // A plugin's `tab-menu` row: the
            // command runs on the clicked tab through the palette's
            // door, the handler's ctx `{ tab, settings }`, and nothing
            // activates the tab. The host holds the scope gate and the
            // lazy load behind the row's dispatch.
            TabMenuPick::Command(name) => {
                self.lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand { name, tab: id.0 });
            }
        }
    }

    /// A menu profile launch (py-5, the reference `NewProfileTab`):
    /// the submenu pick resolves through core's `profile_pick` — a
    /// stale index (a config edited while the menu was open) warns and
    /// no-ops — and the spawn composes the preset's live cwd over the
    /// active tab's, the `open_new_tab_in` chain's profile arm.
    pub(super) fn open_profile_tab(&mut self, profile_index: usize, cx: &mut Context<Self>) {
        self.open_profile_tab_in(profile_index, None, cx);
    }

    /// The same launch with a directory the caller named
    /// (`dropterm.tabs.new`'s second argument): the profile still
    /// owns the spawn, and the directory takes the place of the
    /// composition's, over the preset's own and the active tab's.
    pub(super) fn open_profile_tab_in(
        &mut self,
        profile_index: usize,
        cwd: Option<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.commit_open_rename(cx);
        let Some(command) = spawn::profile_pick(&self.config, profile_index) else {
            println!(
                "dropterm: profile launch: no profile at index {profile_index} \
                 ({} configured)",
                self.config.profiles.len()
            );
            return;
        };
        let cwd = cwd.or_else(|| {
            let inherited = self.active_cwd(cx);
            match &command {
                spawn::SpawnCommand::Profile {
                    name, cwd: preset, ..
                } => spawn::live_preset_cwd(name, preset.as_ref()).or(inherited),
                // profile_pick only ever builds the Profile arm.
                _ => inherited,
            }
        });
        if let Some(id) = self.spawn_command_tab(cx, &command, cwd) {
            println!(
                "dropterm: profile tab -> {id:?} ({} tabs) at +{}ms",
                self.tabs.records().len(),
                self.boot.elapsed().as_millis()
            );
        }
    }

    /// The menu one open shows (context-menu-rows): the live scan and
    /// the live list composed fresh at the open, over the site the pane
    /// read off the click and the scope of the tab it opened on, and,
    /// second, the listed addresses nothing declares.
    pub(super) fn menu_entries(
        &self,
        site: &dropterm::core::context_menu::MenuSite,
        scope: Option<&PluginScope>,
    ) -> (Vec<dropterm::core::context_menu::MenuEntry>, Vec<String>) {
        dropterm::core::context_menu::compose_menu(
            &self.config.profiles,
            &self.plugin_manifests,
            self.config.context_menu_rows.as_deref(),
            site,
            scope,
        )
    }

    /// The More folder's live checkmark state: the two bands read
    /// `panels.ron`'s memory, the two rails the running config.
    /// Read at each open, so a stale menu never shows a stale mark.
    pub(super) fn more_state(&self) -> dropterm::core::context_menu::MoreState {
        let band_visible = |id: &str| self.bands.get(id).is_some_and(|band| !band.hidden);
        dropterm::core::context_menu::MoreState {
            tab_bar_visible: band_visible(dropterm::core::plugins_manifest::SHELL_BAND_ID),
            status_bar_visible: band_visible(dropterm::core::plugins_manifest::CHIPS_BAND_ID),
            right_panel_visible: self.config.panel_rail_enabled,
            left_panel_visible: self.config.left_rail_enabled,
        }
    }

    /// The menu rows the user's list names that no plugin declares
    /// (context-menu-rows): one quiet line at each of the two moments
    /// that reveal one, the rescan and the config echo. Nothing missing
    /// is silent.
    pub(super) fn note_menu_rows(&self) {
        let undeclared = self.undeclared_menu_rows();
        if !undeclared.is_empty() {
            println!("dropterm: plugins: menu rows configured but not declared: {undeclared:?}");
        }
    }

    /// The addresses `context_menu_rows` lists that no plugin declares,
    /// the list [`Self::note_menu_rows`] logs. Composed with no scope:
    /// the log reports the list as written, whatever the active tab's
    /// profile admits.
    pub(super) fn undeclared_menu_rows(&self) -> Vec<String> {
        self.menu_entries(&dropterm::core::context_menu::MenuSite::default(), None)
            .1
    }

    /// One terminal context-menu pick (gpui-chrome, py-5 the profile
    /// folders) — every row's verb routed to the path its keybind
    /// uses: the clipboard and scrollback cluster through the active
    /// pane's own action funnel, the tab and settings verbs through
    /// the shell calls the tab menu's rows already use, and the two
    /// folder picks through the profile paths py-5 opened (a launch
    /// and the active tab's in-place respawn). The two link rows
    /// (link-open) take the shell's own roads: the one door every open
    /// walks, and the clipboard. The click away from an
    /// open rename commits first, exactly like a tab-menu pick.
    pub(super) fn context_menu_pick(
        &mut self,
        pick: crate::context_menu::Pick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::context_menu::{MoreItem, PickRoute, ShellPick};
        println!(
            "dropterm: context menu pick {pick:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.commit_open_rename(cx);
        match pick {
            crate::context_menu::Pick::Item(item) => match crate::context_menu::route(item) {
                PickRoute::Pane(action) => {
                    let Some(pane) = self.active_pane() else {
                        return;
                    };
                    pane.update(cx, |pane, cx| pane.perform_term_action(action, cx));
                }
                PickRoute::Shell(ShellPick::NewTab) => self.new_tab(cx),
                PickRoute::Shell(ShellPick::RenameTab) => {
                    if let Some(id) = self.tabs.active_id() {
                        self.start_rename(id, window, cx);
                    }
                }
                PickRoute::Shell(ShellPick::DuplicateTab) => {
                    if let Some(id) = self.tabs.active_id() {
                        self.duplicate_tab(id, cx);
                    }
                }
                PickRoute::Shell(ShellPick::Quit) => self.queue_verb(cli::Action::Quit),
                // The Settings row never reaches the in-update arm: the
                // drawer's build reads the shell (the gc2 finding), so
                // the pick closure below routes it outside the update
                // borrow — this arm is unreachable for it.
                PickRoute::Shell(ShellPick::Settings) => {
                    println!("dropterm: context menu pick Settings (routed outside the update)");
                }
                // The link rows (link-open): the open walks the one
                // door every open walks, the menu's way in riding the
                // ask. The address takes the pane's own Copy arguments:
                // a regular write, from the pane the click left focused.
                PickRoute::Shell(ShellPick::OpenLink(hit)) => {
                    self.open_link(dropterm::core::links::LinkVia::Menu, hit, cx);
                }
                PickRoute::Shell(ShellPick::CopyLink(url)) => {
                    crate::terminal::clipboard::write(url, false, true, cx);
                }
            },
            crate::context_menu::Pick::NewProfileTab(profile_index) => {
                self.open_profile_tab(profile_index, cx);
            }
            crate::context_menu::Pick::SwitchProfile(profile_index) => {
                if let Some(id) = self.tabs.active_id() {
                    self.switch_tab_profile(id, profile_index, cx);
                }
            }
            crate::context_menu::Pick::More(item) => match item {
                // Hide rides the hide button's own funnel — never
                // `queue_verb` (the toggle debounce can drop a hide
                // queued right after a show); the toggles land in the
                // same funnels their chords and palette rows use.
                MoreItem::HideDropTerm => self.request_hide(),
                MoreItem::ShowTabBar => {
                    self.toggle_band(dropterm::core::plugins_manifest::SHELL_BAND_ID, cx);
                }
                MoreItem::ShowStatusBar => {
                    self.toggle_band(dropterm::core::plugins_manifest::CHIPS_BAND_ID, cx);
                }
                MoreItem::ShowCommandPalette => self.toggle_palette(window, cx),
                MoreItem::ShowRightSidePanel => self.toggle_panel_rail(cx),
                MoreItem::ShowLeftSidePanel => self.toggle_left_rail_setting(cx),
            },
            crate::context_menu::Pick::Command(pick) => {
                // The palette pick's own rule (script-commands): a
                // paneless session has no tab to hand the handler —
                // one line, the pick dropped. The host dispatches by
                // name, as the palette does; the plugin id stops here.
                let Some(id) = self.tabs.active_id() else {
                    println!(
                        "dropterm: context menu pick {}/{} dropped: no pane at +{}ms",
                        pick.plugin,
                        pick.command,
                        self.boot.elapsed().as_millis()
                    );
                    return;
                };
                self.lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunMenuCommand {
                        name: pick.command,
                        tab: id.0,
                        site: pick.site,
                    });
            }
        }
    }

    /// Duplicates the tab with `source` (the menu's row): a fresh
    /// plain-shell pane in its cwd carrying its rename pin, landing
    /// after the active tab and activated (the record through core;
    /// the pane through the one spawning body — always a plain shell,
    /// never the default profile, ruling 1's duplicate leg).
    pub(super) fn duplicate_tab(&mut self, source: TabId, cx: &mut Context<Self>) {
        let cwd = self
            .panes
            .get(&source)
            .and_then(|pane| pane.read(cx).working_directory());
        let id = self.tabs.spawn_duplicate(source);
        let command = spawn::SpawnCommand::Shell(self.config.resolved_shell());
        let Some((_terminal, pane)) = view::boot_pane(
            cx,
            &self.config,
            view::PaneRequest::for_command(&command, cwd, &self.config, &self.user_schemes),
            self.specs.table.as_ref(),
            id,
            Some(self.signals_tx.clone()),
        ) else {
            eprintln!("dropterm: duplicate tab's terminal failed to spawn; closing its record");
            self.tabs.close(id);
            return;
        };
        let shell = cx.entity().downgrade();
        pane.update(cx, |pane, _| pane.adopt_shell(shell));
        self.arm_pane_lua_bus(&pane, cx);
        self.panes.insert(id, pane);
        self.tabs.note_spawn_facts(id, None, false);
        println!(
            "dropterm: tab {source:?} duplicated -> {id:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.follow_active_theme(cx);
        cx.notify();
    }

    /// One forwarded tab verb's application, at the tick's
    /// apply point where pane spawning's App context lives — the
    /// libcosmic dispatch's semantics verbatim: close and rename are
    /// quiet state edits (nothing re-shows), while new-tab, select,
    /// duplicate, and switch-profile show the surface through the
    /// same show path a `new-tab` takes (mid-slide-out included).
    /// The chrome follows whichever tab the verb left active, so the
    /// showing surface and its chrome are one scheme when it shows.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn apply_tab_verb(
        &mut self,
        action: cli::Action,
        actions: &mut Vec<Action>,
        cx: &mut Context<Self>,
    ) {
        match action {
            cli::Action::NewTab { cwd, cmd, profile } => {
                self.open_remote_tab(cwd.as_ref(), cmd, profile, actions, cx);
            }
            cli::Action::CloseTab { tab_index } => self.close_remote_tab(tab_index, cx),
            cli::Action::SelectTab { index } => self.select_remote_tab(index, cx, actions),
            cli::Action::RenameTab { title, tab_index } => {
                self.rename_remote_tab(&title, tab_index, cx);
            }
            cli::Action::DuplicateTab { tab_index } => {
                self.duplicate_remote_tab(tab_index, actions, cx);
            }
            cli::Action::SwitchProfileTab { profile, tab_index } => {
                self.switch_remote_profile_tab(&profile, tab_index, actions, cx);
            }
            // The surface verbs never queue here.
            _ => {}
        }
        self.follow_active_theme(cx);
    }

    /// The remote `new-tab`'s spawn (the libcosmic `spawn_remote_tab`
    /// port): `--cmd` wins its arm outright, `--profile` resolves
    /// against the live config (a gone name warns and spawns the
    /// plain shell), an explicit `--cwd` keeps the spawn a plain
    /// shell even under a default profile (the user overrode the
    /// preset wholesale), and the bare remainder is the one branch
    /// the configured default owns. The cwd composes per arm — the
    /// explicit live directory over the preset's over the active
    /// tab's — and the spawn rides the one spawning body.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn open_remote_tab(
        &mut self,
        cwd: Option<&std::path::PathBuf>,
        cmd: Option<String>,
        profile: Option<String>,
        actions: &mut Vec<Action>,
        cx: &mut Context<Self>,
    ) {
        // Flag presence, not live-ness: an explicit --cwd guards the
        // plain-shell branch even when the directory turns out dead
        // (the user asked for an override; a dead one warns and
        // degrades within that override, never back to the default
        // profile).
        let explicit_cwd = cwd.is_some();
        let explicit = spawn::live_dir("--cwd", cwd);
        let inherited = self.active_cwd(cx);
        let command = match (cmd, profile) {
            (Some(line), _) => spawn::SpawnCommand::CommandLine(line),
            (None, Some(name)) => dropterm::core::profile::find(&self.config.profiles, &name)
                .map_or_else(
                    || {
                        println!("dropterm: no profile named {name}; spawning the shell instead");
                        spawn::SpawnCommand::Shell(self.config.resolved_shell())
                    },
                    |profile| spawn::SpawnCommand::Profile {
                        name: profile.name.clone(),
                        command: profile.command.clone(),
                        cwd: profile.cwd.clone(),
                        env: profile.env.clone(),
                    },
                ),
            (None, None) if explicit_cwd => {
                spawn::SpawnCommand::Shell(self.config.resolved_shell())
            }
            (None, None) => spawn::default_spawn_command(&self.config),
        };
        let spawn_cwd = match &command {
            spawn::SpawnCommand::Profile {
                name, cwd: preset, ..
            } => explicit
                .clone()
                .or_else(|| spawn::live_preset_cwd(name, preset.as_ref()))
                .or(inherited.clone()),
            spawn::SpawnCommand::CommandLine(_) => {
                dropterm::core::tabs::resolve_new_tab_cwd(explicit, inherited)
            }
            spawn::SpawnCommand::Shell(_) => {
                spawn::plain_spawn_cwd(&self.config, explicit, inherited)
            }
        };
        if let Some(id) = self.spawn_command_tab(cx, &command, spawn_cwd) {
            println!(
                "dropterm: remote new-tab -> {id:?} ({} tabs) at +{}ms",
                self.tabs.records().len(),
                self.boot.elapsed().as_millis()
            );
        }
        self.show_intent(cx, actions);
    }

    /// The remote `close-tab` (the libcosmic `close_remote_tab`
    /// port): the 1-based `--tab-index` resolves through core —
    /// absent means the active tab — and the close rides the same
    /// gated decision the front door runs, windowless (the modal's
    /// render arm-completion takes the keyboard when it paints). An
    /// unresolvable target warns and no-ops: the fire-and-forget call
    /// has no reply to carry the failure.
    pub(super) fn close_remote_tab(&mut self, tab_index: Option<usize>, cx: &mut Context<Self>) {
        let len = self.tabs.records().len();
        match dropterm::core::tabs::remote_target_index(len, tab_index, self.tabs.active_index()) {
            Some(index) => {
                let id = self.tabs.records()[index].id;
                self.request_close_windowless(id, cx);
            }
            None => {
                println!("dropterm: close-tab: no tab at --tab-index {tab_index:?} ({len} open)");
            }
        }
    }

    /// The gated close's windowless arm: the same decision the
    /// front door runs — a pinned tab refuses (warn, no-op), a
    /// running foreground child under the confirm toggle arms the
    /// modal, everything else closes now — but with no window on the
    /// stack the modal's focus claim cannot run here; the render's
    /// arm-completion takes the keyboard when the modal first paints.
    pub(super) fn request_close_windowless(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.records().iter().find(|tab| tab.id == id) else {
            return;
        };
        if tab.pinned {
            println!(
                "dropterm: refusing to close pinned tab {id:?}; unpin it first at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return;
        }
        let running = self
            .panes
            .get(&id)
            .is_some_and(|pane| pane.read(cx).foreground_child_running());
        if tab_bar::confirm_needed(self.close_confirmation_of_tab(id), running) {
            self.pending_close = Some(id);
            self.close_confirm_focused = None;
            println!(
                "dropterm: close {id:?} gated -> the confirm modal armed (windowless) \
                 at +{}ms",
                self.boot.elapsed().as_millis()
            );
            cx.notify();
        } else {
            self.close_now(id, cx);
        }
    }

    /// The remote `select-tab`: the strict 1-based `N` resolves
    /// through core, the activation rides the list's own select
    /// (attention retirement included), and the surface shows — an
    /// unresolvable target is a quiet no-op (nothing re-shows; a
    /// script's failed select must not disturb what the user is
    /// looking at).
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn select_remote_tab(
        &mut self,
        one_based: usize,
        cx: &Context<Self>,
        actions: &mut Vec<Action>,
    ) {
        match dropterm::core::tabs::select_tab_target(self.tabs.records().len(), one_based) {
            Some(index) => {
                let id = self.tabs.records()[index].id;
                if self.tabs.select(id) {
                    println!(
                        "dropterm: select-tab {one_based} -> {id:?} at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                }
                self.show_intent(cx, actions);
            }
            None => println!(
                "dropterm: select-tab: no tab at index {one_based} ({} open)",
                self.tabs.records().len()
            ),
        }
    }

    /// The remote `rename-tab`: the target resolves like close-tab's,
    /// any inline rename open on that tab is discarded first (a
    /// pending draft must not commit over the remote title), then
    /// core's `commit_rename` applies the payload — a non-empty TITLE
    /// pins the override, the empty TITLE clears it. Quiet.
    pub(super) fn rename_remote_tab(
        &mut self,
        title: &str,
        tab_index: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let len = self.tabs.records().len();
        match dropterm::core::tabs::remote_target_index(len, tab_index, self.tabs.active_index()) {
            Some(index) => {
                let id = self.tabs.records()[index].id;
                if self.rename.as_ref().is_some_and(|edit| edit.tab == id) {
                    self.rename = None;
                }
                self.tabs.commit_rename(id, title);
                println!(
                    "dropterm: rename-tab -> {id:?} {:?} at +{}ms",
                    title,
                    self.boot.elapsed().as_millis()
                );
                cx.notify();
            }
            None => {
                println!("dropterm: rename-tab: no tab at --tab-index {tab_index:?} ({len} open)");
            }
        }
    }

    /// The remote `duplicate-tab`: the target — absent means the
    /// active tab — resolves through core; an explicit but
    /// unresolvable index warns and degrades to the active tab (the
    /// same source the warning names). The spawn rides the menu's own
    /// `duplicate_tab` body (after-active landing, activation, the
    /// fresh-shell-in-cwd rule), and the surface shows.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn duplicate_remote_tab(
        &mut self,
        tab_index: Option<usize>,
        actions: &mut Vec<Action>,
        cx: &mut Context<Self>,
    ) {
        let len = self.tabs.records().len();
        let target =
            dropterm::core::tabs::remote_target_index(len, tab_index, self.tabs.active_index());
        if target.is_none() && tab_index.is_some() {
            println!(
                "dropterm: duplicate-tab: no tab at --tab-index {tab_index:?} ({len} open); \
                 duplicating the active tab instead"
            );
        }
        let source = target
            .or(Some(self.tabs.active_index()))
            .and_then(|index| self.tabs.records().get(index))
            .map(|tab| tab.id);
        if let Some(source) = source {
            self.duplicate_tab(source, cx);
        }
        self.show_intent(cx, actions);
    }

    /// The remote `switch-profile-tab`: the name resolves exactly and
    /// case-sensitively against the live config, the target like
    /// every remote tab verb's; the respawn rides the shared in-place
    /// body. Unresolvable inputs warn and edit nothing — unlike
    /// duplicate-tab there is no sensible bare fallback — while the
    /// surface half still shows.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn switch_remote_profile_tab(
        &mut self,
        profile: &str,
        tab_index: Option<usize>,
        actions: &mut Vec<Action>,
        cx: &mut Context<Self>,
    ) {
        let Some(profile_index) = self
            .config
            .profiles
            .iter()
            .position(|candidate| candidate.name == profile)
        else {
            println!("dropterm: switch-profile-tab: no profile named {profile}");
            self.show_intent(cx, actions);
            return;
        };
        let len = self.tabs.records().len();
        let Some(target) =
            dropterm::core::tabs::remote_target_index(len, tab_index, self.tabs.active_index())
        else {
            println!(
                "dropterm: switch-profile-tab: no tab at --tab-index {tab_index:?} \
                 ({len} open)"
            );
            self.show_intent(cx, actions);
            return;
        };
        let id = self.tabs.records()[target].id;
        self.switch_tab_profile(id, profile_index, cx);
        self.show_intent(cx, actions);
    }

    /// The in-place profile respawn (py-5, the libcosmic
    /// `switch_tab_profile` port): the tab keeps its slot, activation
    /// state, and sticky user rename while its pane is replaced by a
    /// fresh PTY running the preset — the respawn cwd is the preset's
    /// live directory when it has one, else the tab's own — and the
    /// field half lands through core's `plan_respawn`. A failed PTY
    /// keeps the live tab untouched.
    pub(super) fn switch_tab_profile(
        &mut self,
        id: TabId,
        profile_index: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(command) = spawn::profile_pick(&self.config, profile_index) else {
            return;
        };
        let spawn::SpawnCommand::Profile {
            name, cwd: preset, ..
        } = &command
        else {
            return;
        };
        let respawn_cwd = spawn::live_preset_cwd(name, preset.as_ref()).or_else(|| {
            self.panes
                .get(&id)
                .and_then(|pane| pane.read(cx).working_directory())
        });
        let old_override = self
            .tabs
            .records()
            .iter()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.title_override.clone());
        let request = view::PaneRequest::for_command(
            &command,
            respawn_cwd.clone(),
            &self.config,
            &self.user_schemes,
        );
        // The repair seed, captured before the swap: the outgoing
        // pane's keyboard dangles with its handle (the window's focus
        // id stays on the unmounted element — nothing blurs it), and
        // the incoming pane's claim defers to the holder. The render's
        // repair consumes the slot (the rename input's own shape).
        let departed_focus = self.panes.get(&id).map(|pane| pane.read(cx).focus_handle());
        let Some((_terminal, pane)) = view::boot_pane(
            cx,
            &self.config,
            request,
            self.specs.table.as_ref(),
            id,
            Some(self.signals_tx.clone()),
        ) else {
            eprintln!("dropterm: profile respawn's terminal failed to spawn; keeping the live tab");
            return;
        };
        // The swap: the old pane drops with its entry (the child dies
        // the close path's own way), and the respawn's field half —
        // the resolved title, the kept pin, the persistent profile
        // seat — lands through core's plan.
        let shell = cx.entity().downgrade();
        pane.update(cx, |pane, _| pane.adopt_shell(shell));
        self.arm_pane_lua_bus(&pane, cx);
        drop(self.panes.insert(id, pane));
        self.respawn_focus_repair = departed_focus;
        let fields = dropterm::core::tabs::plan_respawn(id, old_override.as_deref(), name);
        self.tabs.apply_respawn(id, fields);
        println!(
            "dropterm: tab {id:?} respawned under profile {name:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.follow_active_theme(cx);
        cx.notify();
    }

    /// One tab's latch step of the title sync: the polled report and
    /// cwd land through `TabList::sync_title`, and the directory comes
    /// back as a move when it differs from the last value latched for
    /// the tab. A tab the list does not hold latches nothing.
    pub(super) fn latch_tab_facts(
        &mut self,
        id: TabId,
        report: Option<String>,
        cwd: Option<std::path::PathBuf>,
    ) -> Option<(TabId, std::path::PathBuf)> {
        let record = self.tabs.records().iter().find(|tab| tab.id == id)?;
        let previous = record.cwd.as_deref();
        let moved = cwd
            .as_deref()
            .is_some_and(|next| tab_bar::cwd_moved(previous, Some(next)));
        if !moved {
            self.tabs.sync_title(id, report, cwd);
            return None;
        }
        self.tabs.sync_title(id, report, cwd.clone());
        cwd.map(|cwd| (id, cwd))
    }

    /// The `cwd-changed` forwards of one title sync: one bus event per
    /// moved directory, fire-and-forget, with the directory spelled the
    /// way the tab-chips rows spell it.
    pub(super) fn forward_cwd_moves(&self, moved: &[(TabId, std::path::PathBuf)]) {
        let Some(bus) = self.lua_bus.as_ref() else {
            return;
        };
        for (tab, cwd) in moved {
            bus.emit(
                "cwd-changed",
                serde_json::json!({ "tab": tab.0, "cwd": cwd.to_string_lossy() }),
            );
        }
    }

    /// One title sync (the tick's apply point): each pane's polled
    /// OSC 0/2 report and cwd read are latched on its record. The
    /// report is the ask's material and never a title's (panel-bands
    /// ruling 33: a tab is `Terminal N` unless a plugin names it), so
    /// the pass retitles nothing itself. The same pass gathers the
    /// ask material, every tab's row (its latched report, folder, and
    /// profile name), and asks through the Lua host for each provider
    /// with tabs due: the title provider's for the due rows, the
    /// strip's decoration source's and the tab rows source's for the
    /// whole list (panel-bands decision 13; tab-rows spec). The tab
    /// rows row carries the tab's name too, so a rename is a change
    /// for that seat alone. Change-gated, never a per-tick ask, and
    /// nobody is asked with no provider known (tab-titles spec). A
    /// directory that moved on the latch crosses to the Lua bus at the
    /// end of the pass as `cwd-changed`.
    pub(super) fn sync_tab_titles(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<TabId> = self.tabs.records().iter().map(|tab| tab.id).collect();
        let mut moved = Vec::new();
        for id in ids {
            let Some(pane) = self.panes.get(&id) else {
                continue;
            };
            let (report, cwd) = {
                let pane = pane.read(cx);
                (pane.shell_title(), pane.working_directory())
            };
            moved.extend(self.latch_tab_facts(id, report, cwd));
        }
        self.forward_cwd_moves(&moved);
        let rows = self.tabs.ask_rows();
        let titles = self.tab_titles.ask_due(&rows);
        let chips = self.tabs.chips_ask_rows();
        let tab_rows = self.tabs.rows_asks();
        // The decoration source and the tab rows source receive the
        // whole list whenever their gate fires, so the due rows are the
        // gate's word alone.
        if let Some((token, _)) = self.tab_chips.ask_due(&chips) {
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::QueryTabChips { token, tabs: chips });
        }
        if let Some((token, _)) = self.tab_rows.ask_due(&tab_rows) {
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::QueryTabRows {
                    token,
                    tabs: tab_rows,
                });
        }
        if let Some((token, tabs)) = titles {
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::QueryTabTitles { token, tabs });
        }
    }

    /// The scrolled chip's jump verb (gn-2): the active pane's
    /// engine scrolls to the bottom, the one deliberate action a
    /// chip makes, the same engine call the libcosmic click rides.
    pub(super) fn scroll_active_to_bottom(&mut self, cx: &mut Context<Self>) {
        let Some(pane) = self.active_pane() else {
            return;
        };
        let engine = pane.read(cx).terminal.clone();
        engine
            .lock()
            .expect("engine lock")
            .scroll(dropterm::core::terminal::TerminalScroll::Bottom);
        println!(
            "dropterm: status scrolled-chip jump -> bottom at +{}ms",
            self.boot.elapsed().as_millis()
        );
    }

    /// A tab chip's `scroll_to_bottom` (tab-rows spec, R6; TR15): the
    /// chip's own pane jumps, active or not, through the pane's own
    /// funnel. The engine's scroll is a touch and clears the
    /// missed-activity mark; the jump is not a look at the tab, so a
    /// mark that stood is set again.
    pub(super) fn scroll_tab_to_bottom(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some(pane) = self.panes.get(&id) else {
            return;
        };
        let terminal = pane.read(cx).terminal.clone();
        let marked = terminal.lock().expect("engine lock").missed_activity();
        pane.update(cx, |pane, cx| {
            pane.perform_term_action(crate::terminal::input::TermAction::ScrollToBottom, cx);
        });
        if marked {
            terminal.lock().expect("engine lock").note_missed_activity();
        }
    }
}
