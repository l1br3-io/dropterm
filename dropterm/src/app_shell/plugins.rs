// SPDX-License-Identifier: GPL-3.0-only

//! the plugins: the completions table, commands, manifests, settings,
//! mirrors, output channels

use std::collections::HashMap;
use std::sync::Arc;

use super::{Context, DropTermConfig, PluginScope, Shell, TabId, plugin_scope};

use dropterm::core::lua_host::TabScopes;
use dropterm::core::tabs::TabVerb;

use crate::panels::{OverlayPanel, PanelContainer, PanelRail};

/// The specs provider's table (the app-owned completions load):
/// built-in floor overlaid by `completions.toml` and the extended
/// tier, as one shared slice every pane renders from.
pub(super) type SpecsTable = Arc<[dropterm::core::terminal::suggest::SpecCommand]>;

/// The completions table's shared load (gpui-parity Task 1; the
/// libcosmic `completions_reload_task` port): the CPU-bound read +
/// parse runs on a plain thread (the config watcher's own shape) and
/// lands on the channel the shell's tick drains — the tick stores it
/// and pushes it to every pane through the live options pass, never
/// blocking startup or a config echo on the parse. Armed at boot and
/// re-armed on every absorbed config echo (an edited
/// `completions.toml` and the extended toggle's flip both apply
/// live).
pub(super) struct SpecsWatch {
    pub(super) table: Option<SpecsTable>,
    pub(super) tx: std::sync::mpsc::Sender<SpecsTable>,
    pub(super) rx: std::sync::mpsc::Receiver<SpecsTable>,
}

impl SpecsWatch {
    /// The boot watch: the channel plus the initial load thread.
    pub(super) fn spawn_initial(config: &DropTermConfig) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<SpecsTable>();
        Self::arm_load(&tx, config.autosuggestions_completions_extended);
        Self {
            table: None,
            tx,
            rx,
        }
    }

    /// One background load into the channel (the watcher-thread
    /// precedent: a plain thread, parked away when done).
    pub(super) fn arm_load(tx: &std::sync::mpsc::Sender<SpecsTable>, extended: bool) {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let dir = dropterm::core::config::store::store_dir();
            let table = dropterm::core::terminal::suggest::load_completions(Some(&dir), extended);
            let _ = tx.send(table);
        });
    }

    /// Arms a reload after a config echo (the store dir holds
    /// `completions.toml`, and the watcher fires on the whole dir).
    pub(super) fn arm_reload(&self, config: &DropTermConfig) {
        Self::arm_load(&self.tx, config.autosuggestions_completions_extended);
    }

    /// Takes a landed table, if any load finished since the last
    /// drain.
    pub(super) fn drain(&mut self) -> Option<SpecsTable> {
        let mut landed = None;
        while let Ok(table) = self.rx.try_recv() {
            landed = Some(table);
        }
        if landed.is_some() {
            self.table.clone_from(&landed);
        }
        landed
    }
}

/// The plugin rail's surface pair (panel-containers PC3 + panel-slot):
/// the declared right rail at the shared memory's default, and the
/// state fresh.
/// The plugin surfaces' construction (panel-containers PC2/PC3 +
/// panel-slot): the images panel behind its container, the declared
/// right rail at the config's width (rail-resize spec - a restart
/// builds the rail from its key), and the rail state fresh.
pub(super) fn plugin_surfaces(width: u32) -> (PanelContainer, PanelContainer, PanelRail) {
    (
        PanelContainer::Overlay(OverlayPanel::default()),
        PanelContainer::right_rail(width),
        PanelRail::default(),
    )
}

/// The manifest-declared commands as advertising rows, in dir order —
/// the scan's registry speaking, no interpreter (plugin-manifest).
/// Each row names the plugin whose manifest declares it.
pub(super) fn declared_command_rows_of(
    manifests: &[dropterm::core::plugins_manifest::ScannedPlugin],
) -> Vec<dropterm::core::keybinds::CommandRow> {
    manifests
        .iter()
        .flat_map(|plugin| {
            plugin
                .commands
                .iter()
                .map(move |command| dropterm::core::keybinds::CommandRow {
                    name: command.id.clone(),
                    description: command.description.clone(),
                    plugin: Some(plugin.id.clone()),
                })
        })
        .collect()
}

/// The advertising merge (plugin-manifest spec): the manifest-declared
/// rows and the host's runtime registrations unify one seat per slug —
/// the manifest wins the row when a slug stands in both (advertising
/// is the manifest's job; dispatch is the runtime's, PM2's gate).
/// Declared rows lead in dir order, the runtime-only seats follow in
/// registration order — deterministic both ways.
pub(super) fn merge_script_command_rows(
    declared: &[dropterm::core::keybinds::CommandRow],
    runtime: Vec<dropterm::core::keybinds::CommandRow>,
) -> Vec<dropterm::core::keybinds::CommandRow> {
    let mut merged: Vec<dropterm::core::keybinds::CommandRow> = declared.to_vec();
    for row in runtime {
        if !merged.iter().any(|seat| seat.name == row.name) {
            merged.push(row);
        }
    }
    merged
}

impl Shell {
    /// The plugins-dir boot facts, read once at construction: the bus
    /// inlet (`None` when no plugins dir stood at boot — a dir that
    /// appears mid-run is the next launch's, the watcher's own rule),
    /// the tab-title boot ask (TT2), and
    /// the manifest scan with its advertising rows (plugin-manifest) —
    /// pure data over PM1's module, no interpreter and no host wake,
    /// so a no-plugins boot stays byte-identical (a missing dir scans
    /// silent-empty).
    pub(super) fn plugins_boot_state(
        lua_host: &dropterm::core::lua_host::LuaHost,
    ) -> (
        Option<dropterm::core::lua_host::LuaHostHandle>,
        dropterm::core::tabs::TabTitleAsks,
        Vec<dropterm::core::keybinds::CommandRow>,
        Vec<dropterm::core::plugins_manifest::ScannedPlugin>,
        dropterm::core::plugins_manifest::StoreValues,
    ) {
        // Every session stands the bus and scans (panel-bands
        // decision 11): the binary's embedded plugins are plugins
        // too, so the gate on the plugins dir standing is gone. The
        // host stays lazy at its own level: the first pump's startup
        // mark is its first work item. The tab-title asks take no
        // boot arm of their own: the mark's load delivers the
        // provider sync, whose arrival asks (ruling 14).
        let lua_bus = Some(lua_host.handle());
        let asks = dropterm::core::tabs::TabTitleAsks::default();
        let mut scan = dropterm::core::plugins_manifest::scan(lua_host.plugins_dir());
        dropterm::core::plugins_manifest::merge_embedded(&mut scan, lua_host.embedded());
        let plugin_manifests = scan.plugins;
        for line in &scan.logs {
            println!("dropterm: plugins: {line}");
        }
        // The advertising rows stand from boot: the declared set merged
        // over the empty runtime set — the initial state, not a change
        // event, so no registry log line rides it.
        let script_commands =
            merge_script_command_rows(&declared_command_rows_of(&plugin_manifests), Vec::new());
        // The settings store's launch read (plugin-manifest PM4):
        // tolerant, next-launch semantics — the file is read here and
        // pushed once at the first pump's mark, never watched. One
        // line when it carries values, the launch's observable step.
        let store_path = dropterm::core::config::store::store_dir()
            .join(dropterm::core::plugins_manifest::STORE_FILE_NAME);
        let (plugin_settings_values, store_logs) =
            dropterm::core::plugins_manifest::read_store(&store_path);
        for line in store_logs {
            println!("dropterm: plugins: {line}");
        }
        if !plugin_settings_values.is_empty() {
            let ids: Vec<&String> = plugin_settings_values.keys().collect();
            println!("dropterm: plugins: settings store loaded for {ids:?}");
        }
        (
            lua_bus,
            asks,
            script_commands,
            plugin_manifests,
            plugin_settings_values,
        )
    }

    /// The running build's plugins folder (onboarding-plugins R7,
    /// 2026-12-01; POPL3): the wizard's plugins page prints it, read
    /// from the live host so an installed build, a dev build, and a
    /// test rig each print their own. The shell reads the folder; the
    /// page only shortens and shows it.
    pub(crate) fn plugins_dir(&self) -> &std::path::Path {
        self.lua_host.plugins_dir()
    }

    /// The startup mark (plugin-manifest spec): the first painted
    /// frame's pump is the anchor — boot-to-frame milliseconds, the
    /// 50 ms window's measure, sent once and in every session
    /// (panel-bands decision 11 ended the plugins-dir gate on the
    /// bus; the bus always stands). The mark is the host's first
    /// work item, so `on_startup_finished` plugins load past this
    /// point in either direction of the ruled branch. Whatever the
    /// mark's loads must already find in the host crosses before this
    /// call: the scope map's push in [`Self::pump`], the settings push
    /// inside.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn send_startup_mark(&mut self) {
        if self.lua_bus.is_some() && !self.startup_marked {
            self.startup_marked = true;
            // The settings push rides the mark's guard (plugin-manifest
            // PM4): the values cross first, so the mark's own loads —
            // an `on_startup` handler's first dispatch included —
            // resolve against them.
            self.push_plugin_settings();
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark {
                    elapsed_ms: u64::try_from(self.boot.elapsed().as_millis()).unwrap_or(u64::MAX),
                });
        }
    }

    /// The tick's completions apply point (gpui-parity Task 1): a
    /// landed background load stores the shared table and pushes it
    /// to every pane through the live options pass, each pane through
    /// its own tab's profile — the loading row the menu carried
    /// clears, and the specs tier answers from the next typed prefix.
    pub(super) fn drain_completions(&mut self, cx: &mut Context<Self>) {
        if let Some(table) = self.specs.drain() {
            println!(
                "dropterm: completions table loaded ({} command(s)) -> every pane",
                table.len()
            );
            for (id, pane) in &self.panes {
                let options = self.pane_options_for(*id, &table);
                pane.update(cx, |pane, cx| pane.apply_options(options, cx));
            }
        }
    }

    /// One channel's open (output-channels spec): the seat is taken
    /// — idempotent, the store's own rule — and the log lines the
    /// open costs come back for the drain to print: the creation
    /// line, on the seat's first open only, and — once per session —
    /// the notice that the rail's gate is off, since a section may
    /// stand where nothing shows it.
    pub(super) fn open_output_channel(
        &mut self,
        plugin: &str,
        name: &str,
        panel: Option<String>,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        if self.output_channels.open(plugin, name, panel) {
            lines.push(format!(
                "dropterm: plugins: output channel '{name}' opened by '{plugin}'"
            ));
            if !self.config.panel_rail_enabled && self.output_channels.note_opened_unseen() {
                lines.push(
                    "dropterm: plugins: output channels are not visible: the rail is off (panel_rail_enabled)"
                        .to_owned(),
                );
            }
        }
        self.derive_panels();
        lines
    }

    /// The channels whose plugin left the last scan (output-channels
    /// spec): swept, and the one line their leaving costs when any
    /// dropped — a sweep with nothing to drop is quiet.
    pub(super) fn sweep_output_channels(&mut self) -> Option<String> {
        let swept = self.output_channels.sweep(
            self.plugin_manifests
                .iter()
                .map(|plugin| plugin.id.as_str()),
        );
        self.derive_panels();
        (swept > 0).then(|| {
            format!(
                "dropterm: plugins: {swept} output channel{} swept: their plugins left the scan",
                if swept == 1 { "" } else { "s" }
            )
        })
    }

    /// The commands registry's sync (script-commands spec): the
    /// keybind editor's runtime rows, merged with the manifest-declared
    /// set one seat per slug (plugin-manifest advertising — the
    /// manifest wins the row when a slug stands in both), the
    /// reload-close riding the dialog's rule.
    pub(super) fn note_script_commands(
        &mut self,
        commands: Vec<dropterm::core::keybinds::CommandRow>,
        cx: &mut Context<Self>,
    ) {
        self.runtime_script_commands = commands;
        self.remerge_script_commands(cx);
    }

    /// Re-merge the declared and runtime command sets into the
    /// advertising rows — the rescan's own re-entry point, so a
    /// manifest change drops or adds its rows without touching the
    /// runtime seats.
    pub(super) fn remerge_script_commands(&mut self, cx: &mut Context<Self>) {
        let merged = merge_script_command_rows(
            &self.declared_command_rows(),
            self.runtime_script_commands.clone(),
        );
        if merged == self.script_commands {
            return;
        }
        let names: Vec<&str> = merged.iter().map(|command| command.name.as_str()).collect();
        println!(
            "dropterm: plugins: commands registry {names:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.script_commands = merged;
        self.close_dialog(cx);
        cx.notify();
    }

    /// The manifest-declared commands as advertising rows, in dir
    /// order — the scan's registry speaking, no interpreter.
    pub(super) fn declared_command_rows(&self) -> Vec<dropterm::core::keybinds::CommandRow> {
        declared_command_rows_of(&self.plugin_manifests)
    }

    /// The settings store's path (plugin-manifest PM5): the config
    /// dir's own file — derived from the plugins dir's parent so the
    /// derivation cannot drift from the dir the host scans (and so a
    /// test's scratch plugins dir carries its own isolated store).
    pub(super) fn plugins_store_path(&self) -> std::path::PathBuf {
        self.lua_host.plugins_dir().parent().map_or_else(
            || {
                dropterm::core::config::store::store_dir()
                    .join(dropterm::core::plugins_manifest::STORE_FILE_NAME)
            },
            |dir| dir.join(dropterm::core::plugins_manifest::STORE_FILE_NAME),
        )
    }

    /// One Plugins page editor's write (plugin-manifest PM5): the
    /// declared row gates the value — an unknown row or a wrong-typed
    /// value sets the row's inline error and keeps the prior store
    /// value standing; a valid one clears the error, updates the
    /// shell's values, writes the store atomically, and pushes the
    /// host's carry. The window is the store's only writer.
    pub(crate) fn plugin_setting_write(
        &mut self,
        plugin_id: &str,
        key: &str,
        value: serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        let row = self
            .plugin_manifests
            .iter()
            .find(|plugin| plugin.id == plugin_id)
            .and_then(|plugin| plugin.settings.iter().find(|row| row.key == key));
        let Some(row) = row else {
            self.plugin_setting_errors.insert(
                (plugin_id.to_owned(), key.to_owned()),
                "no declared row for this key".to_owned(),
            );
            cx.notify();
            return;
        };
        if !dropterm::core::plugins_manifest::value_matches_kind(&row.kind, &value) {
            self.plugin_setting_errors.insert(
                (plugin_id.to_owned(), key.to_owned()),
                format!("the value does not match the row's '{}' type", {
                    // The kind word the manifest speaks, for the message.
                    match &row.kind {
                        dropterm::core::plugins_manifest::SettingKind::Boolean { .. } => "boolean",
                        dropterm::core::plugins_manifest::SettingKind::String { .. } => "string",
                        dropterm::core::plugins_manifest::SettingKind::Number { .. } => "number",
                        dropterm::core::plugins_manifest::SettingKind::Enum { .. } => "enum",
                        dropterm::core::plugins_manifest::SettingKind::Array { .. } => "array",
                        dropterm::core::plugins_manifest::SettingKind::Object { .. } => "object",
                    }
                }),
            );
            cx.notify();
            return;
        }
        self.plugin_setting_errors
            .remove(&(plugin_id.to_owned(), key.to_owned()));
        self.plugin_settings_values
            .entry(plugin_id.to_owned())
            .or_default()
            .insert(key.to_owned(), value);
        let path = self.plugins_store_path();
        if let Err(err) =
            dropterm::core::plugins_manifest::write_store(&path, &self.plugin_settings_values)
        {
            println!("dropterm: plugins: the settings store would not write: {err}");
        }
        self.push_plugin_settings();
        cx.notify();
    }

    /// One editor row's inline error (plugin-manifest PM5).
    pub(crate) fn plugin_setting_error(&self, plugin_id: &str, key: &str) -> Option<&String> {
        self.plugin_setting_errors
            .get(&(plugin_id.to_owned(), key.to_owned()))
    }

    /// The settings store's push (plugin-manifest PM4): the shell's
    /// current per-plugin values cross to the host as one passive
    /// command — the boot arm and the settings save's own step (the
    /// Plugins page calls it after its writes, PM5).
    pub(super) fn push_plugin_settings(&self) {
        self.lua_host
            .send(dropterm::core::lua_host::HostCommand::SettingsSync {
                values: self.plugin_settings_values.clone(),
            });
    }

    /// The tab mirror's push (panel-bands decision 16): the fleet's
    /// ids in strip order cross to the host whenever they change, one
    /// passive command on the tick's apply point. The `dropterm.tabs`
    /// verbs are judged against what stood at the last push, so one
    /// for a tab this tick opened or closed is judged a tick late.
    pub(super) fn push_tabs_mirror(&mut self) {
        let ids: Vec<u32> = self.tabs.records().iter().map(|tab| tab.id.0).collect();
        if ids != self.tabs_mirror {
            self.tabs_mirror = ids;
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::TabsSync {
                    tabs: self.tabs_mirror.clone(),
                });
        }
    }

    /// The labels mirror's push (tab-labels), `push_tabs_mirror`'s
    /// shape: each labelled tab's id and label cross to the host
    /// whenever the set changes, so a command run's ctx reads the
    /// ctx tab's standing label. One passive command; no load rides
    /// it.
    pub(super) fn push_tab_labels(&mut self) {
        let labels: Vec<(u32, dropterm::core::tabs::TabLabel)> = self
            .tabs
            .records()
            .iter()
            .filter_map(|tab| tab.label.clone().map(|label| (tab.id.0, label)))
            .collect();
        if labels != self.tab_labels {
            self.tab_labels = labels;
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::TabLabelsSync {
                    labels: self.tab_labels.clone(),
                });
        }
    }

    /// The plugin scope of the tab `id`, resolved from the live config
    /// at the call: the per-tab lookup every shell-side filter reads.
    /// `None` (no active tab) is every plugin. Nothing is baked at
    /// spawn, so a profile edit holds from the next dispatch.
    pub(super) fn tab_scope(&self, id: Option<TabId>) -> PluginScope {
        let profile = id.and_then(|id| self.tabs.profile_id_of(id));
        plugin_scope(&self.config.profiles, profile)
    }

    /// Each tab's plugin rows for its own right-click menu
    /// (plugin-tab-menu spec), composed under that tab's own scope:
    /// a tab whose profile leaves every declaring plugin out stands
    /// in no entry, and its menu shows no `Plugins` entry.
    pub(super) fn tab_plugin_rows(
        &self,
    ) -> HashMap<TabId, Vec<dropterm::core::context_menu::PluginTabMenuRow>> {
        self.tabs
            .records()
            .iter()
            .filter_map(|tab| {
                let scope = self.tab_scope(Some(tab.id));
                let rows = dropterm::core::context_menu::compose_tab_menu(
                    &self.plugin_manifests,
                    Some(&scope),
                );
                (!rows.is_empty()).then_some((tab.id, rows))
            })
            .collect()
    }

    /// The scope map over the live tabs, the shape
    /// [`dropterm::core::lua_host::HostCommand::SetTabScopes`]
    /// carries: a tab stands in it only under [`PluginScope::Only`],
    /// since an absent tab runs every plugin.
    pub(super) fn tab_scopes(&self) -> TabScopes {
        self.tabs
            .records()
            .iter()
            .filter_map(|tab| match self.tab_scope(Some(tab.id)) {
                PluginScope::Only(plugins) => Some((tab.id.0, plugins)),
                PluginScope::Every => None,
            })
            .collect()
    }

    /// The scope map's push, [`Self::push_tabs_mirror`]'s shape: the
    /// whole map crosses to the host whenever it differs from the
    /// last one sent. The gate opens on the host's own initial state
    /// (an empty map), so an unscoped fleet never pushes and never
    /// spawns the host over it.
    ///
    /// A tab whose scope moved loses what the now-refused plugins
    /// left on it: its decoration clears and a provider-set title
    /// withdraws, under its rename. The shell cannot tell which
    /// plugin holds a seat, so every changed tab clears and both ask
    /// gates re-ask the whole list once, refilling the tabs an
    /// allowed plugin still names. Tabs whose scope stood are not
    /// touched, and a map change no live tab felt (a scoped tab
    /// closed) re-asks nobody.
    pub(super) fn sync_tab_scopes(&mut self) {
        let scopes = self.tab_scopes();
        if scopes == self.tab_scopes_pushed {
            return;
        }
        let ids: Vec<TabId> = self.tabs.records().iter().map(|tab| tab.id).collect();
        let mut changed = false;
        for id in ids {
            let before = self
                .tab_scopes_pushed
                .get(&id.0)
                .map_or(PluginScope::Every, |plugins| {
                    PluginScope::Only(plugins.clone())
                });
            if before == self.tab_scope(Some(id)) {
                continue;
            }
            changed = true;
            self.tabs.note_decoration(id, None);
            self.tabs.note_script_title(id, None);
        }
        if changed {
            self.tab_titles.invalidate();
            self.tab_chips.invalidate();
        }
        self.tab_scopes_pushed = scopes.clone();
        self.lua_host
            .send(dropterm::core::lua_host::HostCommand::SetTabScopes { scopes });
    }

    /// The Panel mirror's push (panel-verbs spec): the standing
    /// Panels' ids in row order cross to the host whenever they
    /// change, one passive command on the tick's apply point,
    /// [`Self::push_tabs_mirror`]'s shape. Never at construction: the
    /// host thread spawns on its first work item, and a push is not
    /// what should spawn it in every session.
    pub(super) fn push_panels_mirror(&mut self) {
        let ids: Vec<String> = self
            .panels
            .rows()
            .iter()
            .map(|row| row.id.clone())
            .collect();
        if ids != self.panels_mirror {
            self.panels_mirror = ids;
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::PanelsSync {
                    panels: self.panels_mirror.clone(),
                });
        }
    }

    /// The watcher's shell-side half (plugin-manifest): the scan
    /// re-runs and the advertising rows re-merge, so a manifest edit
    /// or removal lands on the rows at the same reload the host's
    /// interpreter feels.
    pub(super) fn rescan_manifests(&mut self, cx: &mut Context<Self>) {
        let mut scan = dropterm::core::plugins_manifest::scan(self.lua_host.plugins_dir());
        dropterm::core::plugins_manifest::merge_embedded(&mut scan, self.lua_host.embedded());
        for line in &scan.logs {
            println!("dropterm: plugins: {line}");
        }
        self.plugin_manifests = scan.plugins;
        // The clipboard watch follows the fresh scan (clipboard-signal
        // spec): a plugin that stopped declaring `clipboard-watch`
        // lets the watch go, and one that started stands it up.
        self.lua_host.clipboard_watch_permitted(
            &dropterm::core::plugins_manifest::clipboard_watchers(&self.plugin_manifests),
        );
        // The bands follow the fresh scan (panel-bands): a band keeps
        // its state across a plugin's reload.
        self.bands.redeclare(&self.plugin_manifests);
        // The channels outlive the interpreter, never the plugin: a
        // plugin the scan no longer sees takes its channels with it
        // (output-channels spec).
        if let Some(line) = self.sweep_output_channels() {
            println!("{line}");
            cx.notify();
        }
        // The Panels follow the fresh scan (panel-float): a declared
        // Panel stands from its manifest alone.
        if self.derive_panels() {
            cx.notify();
        }
        // The manifest sheets feed the engine (style-engine SE3):
        // the whole scan's rules, dir order — chrome restyles from
        // launch and on every watcher reload, no interpreter.
        let rules = self
            .plugin_manifests
            .iter()
            .flat_map(|plugin| plugin.styles.iter().cloned())
            .collect();
        self.style_engine.borrow_mut().replace_manifest(rules);
        self.remerge_script_commands(cx);
        self.note_menu_rows();
    }

    /// The tab a `dropterm.tabs` verb names, when it still stands
    /// (panel-bands decision 16): the mirror the verb was judged
    /// against may be a fleet change behind, and a verb for a tab
    /// that closed costs one line and nothing else.
    pub(super) fn standing_tab(&self, verb: &str, tab: u32) -> Option<TabId> {
        let id = TabId(tab);
        if self.tabs.records().iter().any(|record| record.id == id) {
            Some(id)
        } else {
            println!("dropterm: plugins: tabs {verb} dropped: tab {tab} is gone");
            None
        }
    }

    /// One `dropterm.tabs` verb, applied through the path the strip's
    /// own callback takes, by the tab's id (panel-bands decision 16).
    /// A refusal only the shell can know costs one line and nothing
    /// else: a tab gone since the mirror's last push, a pinned tab's
    /// move, or a profile name the config does not carry.
    pub(super) fn apply_plugin_tab_verb(&mut self, verb: TabVerb, cx: &mut Context<Self>) {
        // The reference bar's rule, as on every strip callback: a
        // press away from an open rename commits it first.
        self.commit_open_rename(cx);
        match verb {
            TabVerb::New { profile } => match profile {
                None => self.new_tab(cx),
                Some(name) => {
                    // The `+`'s dropdown names a profile by its index
                    // into the config's list (py-5).
                    match self
                        .config
                        .profiles
                        .iter()
                        .position(|profile| profile.name == name)
                    {
                        Some(index) => self.open_profile_tab(index, cx),
                        None => {
                            println!(
                                "dropterm: plugins: tabs new dropped: no profile named {name}"
                            );
                        }
                    }
                }
            },
            TabVerb::Select { tab } => {
                if let Some(id) = self.standing_tab("select", tab) {
                    self.select_tab(id, cx);
                }
            }
            TabVerb::Close { tab } => {
                if let Some(id) = self.standing_tab("close", tab) {
                    self.request_close_windowless(id, cx);
                }
            }
            TabVerb::Rename { tab, title } => {
                if let Some(id) = self.standing_tab("rename", tab)
                    && self.tabs.commit_rename(id, &title)
                {
                    println!(
                        "dropterm: plugins: tab {id:?} renamed -> {title:?} at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            TabVerb::Duplicate { tab } => {
                if let Some(id) = self.standing_tab("duplicate", tab) {
                    self.duplicate_tab(id, cx);
                }
            }
            TabVerb::Move { tab, to } => {
                let row = self
                    .tabs
                    .records()
                    .iter()
                    .position(|record| record.id.0 == tab);
                match row {
                    None => println!("dropterm: plugins: tabs move dropped: tab {tab} is gone"),
                    Some(from) if self.tabs.records()[from].pinned => {
                        println!("dropterm: plugins: tabs move dropped: tab {tab} is pinned");
                    }
                    // The row it already holds: nothing to do, and
                    // nothing to say.
                    Some(from) if from == to => {}
                    Some(_) if to >= self.tabs.records().len() => println!(
                        "dropterm: plugins: tabs move dropped: tab {tab} cannot move to index {to} of {}",
                        self.tabs.records().len()
                    ),
                    // The drag's own drop.
                    Some(_) => self.tab_moved(TabId(tab), to, cx),
                }
            }
            TabVerb::Pin { tab } => {
                if let Some(id) = self.standing_tab("pin", tab)
                    && self.tabs.toggle_pin(id)
                {
                    println!(
                        "dropterm: plugins: tab {id:?} pin toggled at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            TabVerb::Label { tab, label } => {
                if let Some(id) = self.standing_tab("label", tab)
                    && self.tabs.set_label(id, label)
                {
                    println!(
                        "dropterm: plugins: tab {id:?} label written at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
        }
    }
}
