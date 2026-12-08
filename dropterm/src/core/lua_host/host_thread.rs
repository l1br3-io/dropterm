// SPDX-License-Identifier: GPL-3.0-only

//! The host thread's life: shared state, activation, generations, the timeout bounds.

use super::dispatch::{
    Audience, CommandOwner, RunKind, ask_link_open, command_owner, dispatch, load_scripts,
    query_panel_views, query_tab_chips, query_tab_rows, query_tab_titles, run_command,
    scope_admits, seat_owner, sync_panel_views, tab_audience,
};
use super::port::install_port;
use super::{
    Activation, Arc, BTreeSet, CLIPBOARD_CHANGE_EVENT, Cell, Duration, HARD_CAP,
    HOOK_EVERY_N_INSTRUCTIONS, HookTriggers, HostCommand, HostEvent, IDLE_POLL, InputSlots,
    Instant, JobRegistry, JobTable, LINK_HOVER_EVENT, Lua, LuaOptions, LuaSerdeExt, Mutex, Path,
    PathBuf, PluginScan, ProgressItem, ProgressSeat, Rc, Receiver, RecvTimeoutError, RefCell,
    SOFT_BOUND, STARTUP_WINDOW_MS, STATE_FILE_NAME, ScannedPlugin, Sender, SharedJobs, StateValues,
    StdLib, StoreValues, TabLabel, TabRowsAsk, TabScopes, Table, Value, VmState,
    clipboard_watchers, end_running_jobs, fmt, job_shutdown_line, leave_payload, link_watchers,
    lock_slots, log, plugins_manifest, read_state, slots,
};

/// The settings values the shell pushed, shared between the host thread's
/// state and the interpreter's port closures, so a scripted `emit`'s
/// dispatch resolves like the host-driven ones. Single-threaded host:
/// interior mutability, no locks (the `TimeoutFrame` rule).
pub(super) type SharedSettings = std::rc::Rc<std::cell::RefCell<StoreValues>>;

/// The scan's declared registry, shared the same way: the ctx carry
/// resolves against the rows it holds.
pub(super) type SharedManifests = std::rc::Rc<std::cell::RefCell<Vec<ScannedPlugin>>>;

/// The host thread's resident state: the values loaded whole and tolerantly
/// at thread start, before the first generation, and lived in across every
/// interpreter generation, so no teardown touches them, beside the dirty
/// mark its flush reads. A `set` lands in the values at once and on disk
/// once its unit of work ends, however many sets the unit made.
#[derive(Default)]
pub(super) struct ResidentState {
    pub(super) values: StateValues,
    /// Set by every write; cleared by the flush that lands it.
    pub(super) dirty: bool,
}

/// The resident state, shared between the host thread and every
/// generation's port closures the settings carry's way.
pub(super) type SharedState = std::rc::Rc<std::cell::RefCell<ResidentState>>;

/// One interpreter generation's progress seat: shared between the
/// generation, which reports what stood when it dies, and its port's three
/// verbs.
pub(super) type SharedProgress = std::rc::Rc<std::cell::RefCell<ProgressSeat>>;

/// The tab mirror: the fleet's tab ids as the shell last pushed them,
/// shared between the host thread and every generation's port closures the
/// settings carry's way.
pub(super) type SharedTabs = std::rc::Rc<std::cell::RefCell<Vec<u32>>>;

/// The tab snapshot: the fleet's rows as the shell last pushed them,
/// shared the tab mirror's way. Every generation's `tabs.list()` reads
/// it, and it starts empty, before the first fleet crosses.
pub(super) type SharedTabSnapshot = std::rc::Rc<std::cell::RefCell<Vec<TabRowsAsk>>>;

/// The Panel mirror: the ids of the Panels that stand as the shell last
/// pushed them, shared between the host thread and every generation's port
/// closures the tab mirror's way.
pub(super) type SharedPanels = std::rc::Rc<std::cell::RefCell<Vec<String>>>;

/// The per-tab plugin scopes: the map as the shell last pushed it, shared
/// between the host thread (whose arms gate on it) and every generation's
/// port closures (a scripted `emit` resolves its audience the way the
/// host-driven `Emit` does). It lives outside every generation, so a reload
/// keeps it.
pub(super) type SharedTabScopes = std::rc::Rc<std::cell::RefCell<TabScopes>>;

/// The labels mirror: each labelled tab's id and label as the shell last
/// pushed them, in strip order. Host-thread state like the scopes: the
/// shell's pushes replace it, no load rides it, and a reload keeps it.
type SharedTabLabels = std::rc::Rc<std::cell::RefCell<Vec<(u32, TabLabel)>>>;

/// The channels this generation opened: each as the `(plugin, panel)` its
/// open named, written by the `output` port beside its event and read by
/// the `panels` port. It dies with the generation, since the shell's mirror
/// carries what outlived one.
pub(super) type SharedChannels = std::rc::Rc<std::cell::RefCell<Vec<(String, Option<String>)>>>;

/// Write the resident state back if a write marked it: the one flush,
/// called wherever a unit of work ends. A clean store costs nothing. A
/// failed write costs one line and keeps the mark, so the next unit
/// retries.
fn flush_state(state: &SharedState, path: &Path, events: &Sender<HostEvent>) {
    let mut state = state.borrow_mut();
    if !state.dirty {
        return;
    }
    match plugins_manifest::write_state(path, &state.values) {
        Ok(()) => state.dirty = false,
        Err(err) => log(
            events,
            format!(
                "{STATE_FILE_NAME} would not write: {err}; retrying after the next unit of work"
            ),
        ),
    }
}

/// Flushes the resident state when the host thread leaves it. Every exit
/// path drops this on the way out, a port that will not install or a dead
/// command channel, so none has to remember the flush, and a return added
/// later cannot forget it.
struct FlushOnExit {
    state: SharedState,
    path: PathBuf,
    events: Sender<HostEvent>,
}

impl Drop for FlushOnExit {
    fn drop(&mut self) {
        flush_state(&self.state, &self.path, &self.events);
    }
}

/// Ends every job still running when the host thread leaves the loop,
/// on whatever path: the guard is for an exit that comes early, a panic
/// or a return added later. By the loop's own exit, a command channel
/// every sender has left, every job has ended already, since a worker
/// holds a sender until its job has. Every exit path drops this on the
/// way out, the rule `FlushOnExit` follows. The registry is the owner's
/// (`LuaHost`'s), so this end and its drop reach the same jobs; one
/// line says how many ended, when any did.
struct EndJobsOnExit {
    registry: JobRegistry,
    events: Sender<HostEvent>,
}

impl Drop for EndJobsOnExit {
    fn drop(&mut self) {
        let ended = end_running_jobs(&self.registry);
        if ended > 0 {
            log(&self.events, job_shutdown_line(ended));
        }
    }
}

/// The state file's path: the plugins dir's parent holds it, the settings
/// store's own rule, derived from the dir the host scans, so the two cannot
/// drift and a test's scratch plugins dir carries its own file. A plugins
/// dir with no parent falls back to the config store dir, as the shell's
/// rule does.
fn state_file_path(plugins_dir: &Path) -> PathBuf {
    plugins_dir.parent().map_or_else(
        || crate::core::config::store::store_dir().join(STATE_FILE_NAME),
        |dir| dir.join(STATE_FILE_NAME),
    )
}

/// The owner plugin's settings as a JSON object: the declared rows' keys,
/// each the stored value when it matches the row's type and the row's
/// default otherwise, so a missing key and a wrong-typed store value both
/// fail-to-default, the latter costing one line (the store is user-writable
/// config: untrusted at the merge, validated at it). A plugin with no
/// declared rows is an empty object, never a missing key; an owner no scan
/// declares (a handler whose script loaded before any scan saw it) the
/// same.
pub(super) fn settings_object(
    owner: Option<&str>,
    settings: &SharedSettings,
    manifests: &SharedManifests,
    events: &Sender<HostEvent>,
) -> serde_json::Value {
    let Some(owner) = owner else {
        return serde_json::Value::Object(serde_json::Map::new());
    };
    let manifests = manifests.borrow();
    let Some(plugin) = manifests.iter().find(|plugin| plugin.id == owner) else {
        return serde_json::Value::Object(serde_json::Map::new());
    };
    let values = settings.borrow();
    let stored = values.get(owner);
    let mut object = serde_json::Map::new();
    for row in &plugin.settings {
        let value = stored.and_then(|rows| rows.get(&row.key));
        let value = match value {
            Some(value) if plugins_manifest::value_matches_kind(&row.kind, value) => value.clone(),
            Some(_) => {
                log(
                    events,
                    format!(
                        "setting '{}.{}' is the wrong type; using the declared default",
                        owner, row.key
                    ),
                );
                row.kind.default_value()
            }
            None => row.kind.default_value(),
        };
        object.insert(row.key.clone(), value);
    }
    serde_json::Value::Object(object)
}

/// The host thread's activation state, living across generations: the
/// active set, the plugin ids whose `plugin.lua` loads on every interpreter
/// build, and the shared carries (the scan's declared registry, the
/// shell-pushed settings) the ctx merge reads. A lazy plugin that activated
/// stays active for the session (the set survives teardown and the
/// watcher's recreate); a plugin the fresh scan no longer sees drops from
/// it.
pub(super) struct ActivationState {
    pub(super) active: BTreeSet<String>,
    plugins: SharedManifests,
    settings: SharedSettings,
    /// The startup mark's ruling, once it arrives: `Some(true)`, at or
    /// under the 50 ms window, and from here on the `AfterStartup` set
    /// joins at every scan (the first one included, so a mark that arrives
    /// before the first load activates at the mark itself). `None` until
    /// then, and through a mark past the window, whose join waits for the
    /// idle window; that activation stores the same `true`.
    startup_ruling: Option<bool>,
}

impl ActivationState {
    fn new(plugins: SharedManifests, settings: SharedSettings) -> Self {
        Self {
            active: BTreeSet::new(),
            plugins,
            settings,
            startup_ruling: None,
        }
    }

    /// Fold one scan into the state: the fresh `AtStartup` set joins,
    /// the previously active plugins still present stay active, the
    /// `AfterStartup` set joins under the mark's at-window ruling, and
    /// the shared registry replaces.
    pub(super) fn apply_scan(&mut self, scan: &PluginScan) {
        (*self.plugins.borrow_mut()).clone_from(&scan.plugins);
        self.active
            .retain(|id| self.plugins.borrow().iter().any(|plugin| &plugin.id == id));
        for plugin in self.plugins.borrow().iter() {
            if plugin.activation == Activation::AtStartup
                || (plugin.activation == Activation::AfterStartup
                    && self.startup_ruling == Some(true))
            {
                self.active.insert(plugin.id.clone());
            }
        }
    }

    /// The first plugin in dir order whose manifest declares `name` and
    /// whose script has not activated, the `RunCommand` gate's lookup. Two
    /// plugins declaring one slug is not this module's rejection: the first
    /// dir-order seat wins (the advertising merge rules the same).
    pub(super) fn lazy_plugin_declaring(&self, name: &str) -> Option<String> {
        self.plugins
            .borrow()
            .iter()
            .find(|plugin| {
                plugin.activation == Activation::Lazy
                    && !self.active.contains(&plugin.id)
                    && plugin.commands.iter().any(|command| command.id == name)
            })
            .map(|plugin| plugin.id.clone())
    }

    /// Every inactive lazy plugin that declares the Panel `id`, in scan
    /// order: the wake's own answer, `lazy_plugin_declaring`'s shape over
    /// the declared Panels.
    fn lazy_plugins_declaring_panel(&self, id: &str) -> Vec<String> {
        self.plugins
            .borrow()
            .iter()
            .filter(|plugin| {
                plugin.activation == Activation::Lazy
                    && !self.active.contains(&plugin.id)
                    && plugin.panels.iter().any(|panel| panel.id == id)
            })
            .map(|plugin| plugin.id.clone())
            .collect()
    }

    /// Join every `AfterStartup` plugin to the active set, now and at every
    /// later scan, at the mark's at-window arrival or its idle activation
    /// (past the window). The registry may still be empty (the mark as the
    /// first work item): the ruling stands, and the next scan's fold
    /// carries the set in.
    fn activate_after_startup(&mut self) {
        self.startup_ruling = Some(true);
        for plugin in self.plugins.borrow().iter() {
            if plugin.activation == Activation::AfterStartup {
                self.active.insert(plugin.id.clone());
            }
        }
    }
}

/// What [`pull_command`] found: one command, an idle queue observed
/// while a deferred activation pends, or a dead channel (shutdown).
enum Pulled {
    Command(HostCommand),
    Idle,
    Dead,
}

/// Pull one command off the channel: a blocking recv while no deferred
/// activation pends, so the idle thread costs nothing, and a short poll
/// while one does, so that the queue-drain moment (the idle window the
/// deferred mark's ruling waits for) is observable.
fn pull_command(commands: &Receiver<HostCommand>, deferred: bool) -> Pulled {
    if deferred {
        match commands.recv_timeout(IDLE_POLL) {
            Ok(command) => Pulled::Command(command),
            Err(RecvTimeoutError::Timeout) => Pulled::Idle,
            Err(RecvTimeoutError::Disconnected) => Pulled::Dead,
        }
    } else {
        match commands.recv() {
            Ok(command) => Pulled::Command(command),
            Err(_) => Pulled::Dead,
        }
    }
}

/// The host thread's whole life: generations of interpreter, each built,
/// ported, bounded, then served strictly in arrival order: one thread, one
/// interpreter at a time, no dispatch racing another. A generation serves
/// from a scanned state: the watcher's `Reload` on a live generation
/// recreates and rescans eagerly (the host is otherwise idle, so the
/// rescan's lines land at edit time, not at some later dispatch); a
/// generation born mid-work (the spawn, or a hard-cap recreate) scans
/// before its first dispatch, so a load-time runaway costs one interpreter
/// cycle per command, never a free-spinning reload loop. Returns when a
/// generation will not build, and drops the interpreter on the way out.
/// The dead channel is the other way out in principle, but the handle's
/// drop cannot reach it: the thread holds a command sender of its own
/// (the inlet a job's result posts back through), so in the app it stands
/// until the process exits.
pub(super) fn host_thread(
    plugins_dir: &Path,
    commands: &Receiver<HostCommand>,
    events: &Sender<HostEvent>,
    panel_inputs: &Arc<Mutex<InputSlots>>,
    embedded: &[crate::core::plugins_manifest::EmbeddedPlugin],
    inlet: &Sender<HostCommand>,
    registry: JobRegistry,
) {
    let frame = Rc::new(TimeoutFrame::new());
    let mut first_generation = true;
    // Set by a `Reload` on a live generation: the next generation
    // loads eagerly at build (the rescan is the work).
    let mut rescan_now = false;
    // The shared carries: the owner stamp and the settings merge's two
    // sources, shared between the state and every generation's port
    // closures.
    let current_plugin = Rc::new(std::cell::RefCell::new(None));
    let settings: SharedSettings = Rc::new(std::cell::RefCell::new(StoreValues::new()));
    let manifests: SharedManifests = Rc::new(std::cell::RefCell::new(Vec::new()));
    // The tab mirror is the same kind of carry: the shell pushes it, every
    // generation's port reads it, and it starts empty, before the first
    // fleet crosses.
    let tab_mirror: SharedTabs = Rc::new(std::cell::RefCell::new(Vec::new()));
    // The tab snapshot starts empty the same way: the shell pushes it,
    // and every generation's `tabs.list()` reads it.
    let tab_snapshot: SharedTabSnapshot = Rc::new(std::cell::RefCell::new(Vec::new()));
    // The Panel mirror is the tab mirror's own carry: the shell pushes it,
    // every generation's port reads it, and it starts empty, before the
    // first registry crosses.
    let panel_mirror: SharedPanels = Rc::new(std::cell::RefCell::new(Vec::new()));
    // The tab scopes are host-thread state: born empty before the first
    // generation and replaced whole by the shell's pushes, never by a load,
    // so no recreation touches them.
    let tab_scopes: SharedTabScopes = Rc::new(std::cell::RefCell::new(TabScopes::new()));
    // The labels mirror is host-thread state too: the shell pushes each
    // labelled tab's pair, every command run reads it, and a reload keeps
    // it.
    let tab_labels: SharedTabLabels = Rc::new(std::cell::RefCell::new(Vec::new()));
    // The job table is host-thread state the same way: born before the
    // first generation and lived in across every one, so a job is the
    // host's and a reload leaves it running. Its inlet is the host's own
    // command sender: a worker's post queues like any other command.
    // Its registry is the owner's, passed in, so an end reaches a job
    // wherever the thread is.
    let jobs: SharedJobs = Rc::new(std::cell::RefCell::new(JobTable::new(
        inlet.clone(),
        events.clone(),
        Arc::clone(&registry),
    )));
    // What still runs when the loop exits ends here, on every exit path.
    let _end_jobs_on_exit = EndJobsOnExit {
        registry,
        events: events.clone(),
    };
    // The resident state: loaded once, before the first generation, its
    // lines sent out here and never again. Every generation's port closures
    // share this one cell, so no teardown touches what the scripts stored.
    let state_path = state_file_path(plugins_dir);
    let (state_values, state_logs) = read_state(&state_path);
    for line in state_logs {
        log(events, line);
    }
    let shared_state: SharedState = Rc::new(std::cell::RefCell::new(ResidentState {
        values: state_values,
        dirty: false,
    }));
    let _flush_on_exit = FlushOnExit {
        state: Rc::clone(&shared_state),
        path: state_path.clone(),
        events: events.clone(),
    };
    // The activation machine's memory: the active set and the scan
    // registry, living across generations.
    let mut state = ActivationState::new(Rc::clone(&manifests), Rc::clone(&settings));
    // Set by a past-the-window `StartupMark`: the AfterStartup
    // plugins activate at the first idle window the queue drains
    // into (the poll in [`pull_command`] observes it).
    let mut deferred_activation = false;
    // An Emit, a clipboard change or a job's result found while folding a
    // Reload burst: served first on the reloaded generation. The host is
    // serial, nothing reorders, nothing drops.
    let mut held: Option<HostCommand> = None;
    // The item that stood when the last generation died: its successor's
    // birth clears the seat and names it once.
    let mut stood: Option<ProgressItem> = None;
    loop {
        // The last unit's writes land before a rebuild starts (a
        // tripped cap, a reload): the rebuild can be long, and a
        // generation that will not build is the thread's last.
        flush_state(&shared_state, &state_path, events);
        let Some(generation) = Generation::build(
            events,
            &frame,
            &current_plugin,
            &settings,
            &manifests,
            &shared_state,
            &tab_mirror,
            &tab_snapshot,
            &panel_mirror,
            &tab_scopes,
            &jobs,
        ) else {
            return;
        };
        if first_generation {
            log(events, "host thread up");
            first_generation = false;
        }
        // A fresh interpreter is a fresh sheet registry: every runtime
        // sheet died with the old generation. One marker per birth, before
        // any script loads, and the shell drops all runtime sheets
        // (manifest sheets stand).
        let _ = events.send(HostEvent::StylesReset);
        // A fresh interpreter is an empty progress seat too: the report
        // clears the chip with the sheets, before any script loads, and one
        // line names the item the old interpreter left standing.
        let _ = events.send(HostEvent::Progress { item: None });
        if let Some(item) = stood.take() {
            log(
                events,
                format!(
                    "progress '{}' cleared: the interpreter was reloaded",
                    item.id
                ),
            );
        }
        // The one load path: the same arguments every arm passes,
        // a local closure over the generation's registry tables.
        let load = |state: &mut ActivationState| {
            load_scripts(
                &generation.lua,
                &generation.tab_title,
                &generation.tab_chips,
                &generation.tab_rows,
                &generation.commands,
                &generation.panel_views,
                plugins_dir,
                embedded,
                events,
                &frame,
                state,
                &generation.current_plugin,
            );
        };
        // Whether this generation's scripts have been loaded: a fresh
        // generation scans before it first serves, so the spawn, the
        // hard cap, and the wake all share one lazy path.
        let mut scanned = false;
        if rescan_now {
            load(&mut state);
            // The eager rescan IS this generation's load: mark it scanned
            // so the first dispatch never loads a second copy beside it,
            // which would double every registration.
            scanned = true;
            rescan_now = false;
            if frame.hard_tripped.get() {
                // The rescan's own load ran away: recreate WITHOUT the
                // eager rescan. The fresh generation scans before its next
                // dispatch (the spin guard).
                stood = generation.progress.borrow().item().cloned();
                continue;
            }
        }
        let mut reload_requested = false;
        loop {
            // The last unit's writes land before the thread can block
            // on its next command: an idle host never sits on an
            // unwritten store.
            flush_state(&shared_state, &state_path, events);
            let command = match held.take().map_or_else(
                || pull_command(commands, deferred_activation),
                Pulled::Command,
            ) {
                Pulled::Command(command) => command,
                Pulled::Idle => {
                    // The deferred mark's ruling, served the moment the
                    // queue drains into the idle window: the
                    // AfterStartup plugins join the active set, and the
                    // ruled recreation unit carries them in.
                    deferred_activation = false;
                    state.activate_after_startup();
                    if scanned {
                        reload_requested = true;
                        break;
                    }
                    load(&mut state);
                    scanned = true;
                    if frame.hard_tripped.get() {
                        break;
                    }
                    continue;
                }
                Pulled::Dead => break,
            };
            match command {
                HostCommand::Emit { event, payload } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    match generation.lua.to_value(&payload) {
                        Ok(value) => {
                            frame.begin(true, format_args!("a handler for '{event}'"));
                            // The verb's ctx: a payload carrying the engine
                            // events' tab shape names the pane send_text
                            // writes to.
                            if let Some(tab) = payload
                                .get("tab")
                                .and_then(serde_json::Value::as_u64)
                                .and_then(|tab| u32::try_from(tab).ok())
                            {
                                frame.ctx_tab.set(Some(tab));
                            }
                            // The audience resolves after the ctx tab is
                            // set and before the dispatch: resolved any
                            // earlier it would read the tab `begin`
                            // cleared, and a scoped tab would reach the
                            // bus.
                            let scopes = tab_scopes.borrow();
                            dispatch(
                                &generation.lua,
                                events,
                                &generation.registry,
                                &event,
                                &value,
                                &frame,
                                &generation.settings,
                                &generation.manifests,
                                Audience::under_ctx_tab(&scopes, &frame),
                            );
                        }
                        Err(err) => log(
                            events,
                            format!("payload for '{event}' would not convert: {err}"),
                        ),
                    }
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::JobDone { event, tab, result } => {
                    // A delivered result frees the job's place, the count
                    // the ceiling keeps: one held across a reload burst
                    // holds its place until it is served here.
                    jobs.borrow_mut().finished();
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    match generation.lua.to_value(&result) {
                        Ok(value) => {
                            frame.begin(true, format_args!("a handler for '{event}'"));
                            // The job's ctx is the tab its `spawn` ran
                            // for, so a handler's calls act on that tab;
                            // the audience resolves after it is set and
                            // before the dispatch, the Emit arm's order.
                            // A tab with no scope, or no tab, is the bus.
                            if let Some(tab) = tab {
                                frame.ctx_tab.set(Some(tab));
                            }
                            let scopes = tab_scopes.borrow();
                            dispatch(
                                &generation.lua,
                                events,
                                &generation.registry,
                                &event,
                                &value,
                                &frame,
                                &generation.settings,
                                &generation.manifests,
                                Audience::under_ctx_tab(&scopes, &frame),
                            );
                        }
                        Err(err) => log(
                            events,
                            format!("the result of job {} would not convert: {err}", result.id),
                        ),
                    }
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::QueryTabTitles { token, tabs } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    let scopes = tab_scopes.borrow();
                    query_tab_titles(&generation, token, &tabs, &scopes, events, &frame);
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::LinkOpen {
                    token,
                    tab,
                    link,
                    deadline,
                } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    let scopes = tab_scopes.borrow();
                    ask_link_open(
                        &generation,
                        token,
                        tab,
                        &link,
                        deadline,
                        &scopes,
                        events,
                        &frame,
                    );
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::LinkHover { tab, link } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    // The payload: the shared shape without a via, since
                    // hover has one origin, or the leave's tab alone.
                    let json = match &link {
                        Some(hit) => hit.payload(tab, None),
                        None => leave_payload(tab),
                    };
                    let payload = match generation.lua.to_value(&json) {
                        Ok(payload) => payload,
                        Err(err) => {
                            log(
                                events,
                                format!(
                                    "the payload for '{LINK_HOVER_EVENT}' would not convert: {err}"
                                ),
                            );
                            continue;
                        }
                    };
                    frame.begin(true, format_args!("a handler for '{LINK_HOVER_EVENT}'"));
                    // The ctx tab is the hovered pane, so a handler's
                    // calls act on the tab under the pointer; the
                    // audience resolves after it is set, the Emit arm's
                    // order.
                    frame.ctx_tab.set(Some(tab));
                    let scopes = tab_scopes.borrow();
                    // The watch's audience: the link-watch declarers,
                    // narrowed by the tab's scope. A scoped tab asks only
                    // its allowed watchers, an unscoped one all of them.
                    let permitted = link_watchers(&state.plugins.borrow());
                    let audience: BTreeSet<String> = match tab_audience(&scopes, &frame) {
                        Some(allowed) => permitted.intersection(allowed).cloned().collect(),
                        None => permitted,
                    };
                    // Watch-only: `dispatch` drops what returns, and
                    // no reply arm exists for a hover.
                    dispatch(
                        &generation.lua,
                        events,
                        &generation.registry,
                        LINK_HOVER_EVENT,
                        &payload,
                        &frame,
                        &generation.settings,
                        &generation.manifests,
                        Audience::Plugins(&audience),
                    );
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::QueryTabChips { token, tabs } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    let scopes = tab_scopes.borrow();
                    query_tab_chips(&generation, token, &tabs, &scopes, events, &frame);
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::QueryTabRows { token, tabs } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    query_tab_rows(&generation, token, &tabs, events, &frame);
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::PanelAsk {
                    token,
                    views,
                    mirror,
                } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    query_panel_views(&generation, token, &views, &mirror, events, &frame);
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::RunCommand { name, tab } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    // The scope gate, ahead of the activation gate
                    // ([`scope_refusal`]).
                    if let Some(line) =
                        scope_refusal(&generation, &state, &name, tab, &tab_scopes.borrow())
                    {
                        log(events, line);
                        continue;
                    }
                    // The activation gate: a name a not-yet-active lazy
                    // plugin declares activates that plugin. The ruled
                    // recreation loads its script, and this press re-serves
                    // on the fresh generation (first press pays the load;
                    // fire-and-forget stands, the load happens host-side).
                    if let Some(plugin_id) = state.lazy_plugin_declaring(&name) {
                        log(
                            events,
                            format!("{plugin_id}: activating for command '{name}'"),
                        );
                        state.active.insert(plugin_id);
                        held = Some(HostCommand::RunCommand { name, tab });
                        reload_requested = true;
                        break;
                    }
                    let labels = tab_labels.borrow();
                    run_command(
                        &generation,
                        &name,
                        tab,
                        &labels,
                        RunKind::Press,
                        events,
                        &frame,
                    );
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::RunLinkCommand { name, tab, args } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    // `RunCommand`'s two gates in its order, the link's
                    // args riding along: the scope gate, then the
                    // activation gate and its re-hold, the args riding
                    // whole into the fresh generation the way a menu
                    // run's site does.
                    if let Some(line) =
                        scope_refusal(&generation, &state, &name, tab, &tab_scopes.borrow())
                    {
                        log(events, line);
                        continue;
                    }
                    if let Some(plugin_id) = state.lazy_plugin_declaring(&name) {
                        log(
                            events,
                            format!("{plugin_id}: activating for command '{name}'"),
                        );
                        state.active.insert(plugin_id);
                        held = Some(HostCommand::RunLinkCommand { name, tab, args });
                        reload_requested = true;
                        break;
                    }
                    let labels = tab_labels.borrow();
                    run_command(
                        &generation,
                        &name,
                        tab,
                        &labels,
                        RunKind::Link(&args),
                        events,
                        &frame,
                    );
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::WakePanel { id } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    // The summon's own activation gate: the command
                    // press's, over the declared Panels. Nothing is
                    // re-held: the shell performs the summon at the first
                    // views report that follows the reload. Waking nobody,
                    // one bare views report answers, so a parked summon is
                    // never left waiting.
                    let declarers = state.lazy_plugins_declaring_panel(&id);
                    if declarers.is_empty() {
                        sync_panel_views(&generation.panel_views, events);
                        continue;
                    }
                    for plugin_id in declarers {
                        log(events, format!("{plugin_id}: activating for panel '{id}'"));
                        state.active.insert(plugin_id);
                    }
                    reload_requested = true;
                    break;
                }
                HostCommand::RunMenuCommand { name, tab, site } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    // The palette press's own gate and re-hold, the
                    // site riding whole into the fresh generation.
                    if let Some(plugin_id) = state.lazy_plugin_declaring(&name) {
                        log(
                            events,
                            format!("{plugin_id}: activating for command '{name}'"),
                        );
                        state.active.insert(plugin_id);
                        held = Some(HostCommand::RunMenuCommand { name, tab, site });
                        reload_requested = true;
                        break;
                    }
                    let labels = tab_labels.borrow();
                    run_command(
                        &generation,
                        &name,
                        tab,
                        &labels,
                        RunKind::Menu(&site),
                        events,
                        &frame,
                    );
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::SettingsSync { values } => {
                    // Passive data: the carry replaces, no load rides
                    // it. The next dispatch resolves against it.
                    *state.settings.borrow_mut() = values;
                }
                HostCommand::TabsSync { tabs } => {
                    // Passive data, as the settings push: the carry
                    // replaces, and no load rides it.
                    *tab_mirror.borrow_mut() = tabs;
                }
                HostCommand::TabsSnapshot { tabs } => {
                    // Passive data, the tab mirror's push again: the
                    // carry replaces, and no load rides it.
                    *tab_snapshot.borrow_mut() = tabs;
                }
                HostCommand::TabLabelsSync { labels } => {
                    // Passive data, the tab mirror's push again: the
                    // carry replaces, and no load rides it.
                    *tab_labels.borrow_mut() = labels;
                }
                HostCommand::PanelsSync { panels } => {
                    // Passive data, the tab mirror's push again.
                    *panel_mirror.borrow_mut() = panels;
                }
                HostCommand::SetTabScopes { scopes } => {
                    // Passive data, the mirrors' push again: the whole
                    // map replaces, and the next per-tab dispatch
                    // resolves against it.
                    *tab_scopes.borrow_mut() = scopes;
                }
                HostCommand::StartupMark { elapsed_ms } => {
                    if elapsed_ms <= STARTUP_WINDOW_MS {
                        // At or under the window: the AfterStartup
                        // plugins activate at the mark.
                        state.activate_after_startup();
                        if scanned {
                            reload_requested = true;
                            break;
                        }
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    } else {
                        // Past it: the activation defers to the idle
                        // window (the poll observes the drain).
                        deferred_activation = true;
                    }
                }
                HostCommand::PanelInput {
                    view,
                    field,
                    submit,
                } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    // A change's wake takes its slot first, whatever
                    // follows: the next change of the field must find
                    // the slot free to queue its own wake.
                    let (kind, text) = if let Some(text) = submit {
                        ("input:submit", text)
                    } else {
                        let text = lock_slots(panel_inputs).remove(&(view.clone(), field.clone()));
                        let Some(text) = text else {
                            log(
                                events,
                                format!("panel input on '{view}' had no change queued"),
                            );
                            continue;
                        };
                        ("input:change", text)
                    };
                    // The registry is the truth about who answers: the
                    // view's owner, read as the ask reads it.
                    let owner = generation
                        .panel_views
                        .get::<Table>(view.clone())
                        .ok()
                        .and_then(|entry| entry.get::<Option<String>>("owner").ok().flatten());
                    let Some(owner) = owner else {
                        log(
                            events,
                            format!(
                                "panel input on view '{view}' reached nobody: the view is not registered"
                            ),
                        );
                        continue;
                    };
                    // The contract's SlotEvent, five keys. No ctx tab
                    // is ever set on this dispatch, so a handler's
                    // send_text keeps its standing drop.
                    let payload = slots::SlotEvent {
                        surface: "panel".to_owned(),
                        slot: view.clone(),
                        element_id: field.clone(),
                        kind: kind.to_owned(),
                        request_id: None,
                        value: Some(text),
                    };
                    let Ok(value) = generation.lua.to_value(&payload) else {
                        log(
                            events,
                            format!("a panel input on '{view}' would not convert"),
                        );
                        continue;
                    };
                    frame.begin(true, format_args!("a handler for '{}'", slots::SLOT_EVENT));
                    let audience = BTreeSet::from([owner]);
                    dispatch(
                        &generation.lua,
                        events,
                        &generation.registry,
                        slots::SLOT_EVENT,
                        &value,
                        &frame,
                        &generation.settings,
                        &generation.manifests,
                        Audience::Plugins(&audience),
                    );
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::PanelChip { view, chip } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    // The registry is the truth about who answers: the
                    // view's owner, read as the ask reads it. The
                    // press is the owner's alone, the fields' rule
                    // and not the rows' bus-wide one.
                    let owner = generation
                        .panel_views
                        .get::<Table>(view.clone())
                        .ok()
                        .and_then(|entry| entry.get::<Option<String>>("owner").ok().flatten());
                    let Some(owner) = owner else {
                        log(
                            events,
                            format!(
                                "panel chip press on view '{view}' reached nobody: \
                                 the view is not registered"
                            ),
                        );
                        continue;
                    };
                    // The contract's SlotEvent, five keys. No ctx tab
                    // is ever set on this dispatch, so a handler's
                    // send_text keeps its standing drop.
                    let payload = slots::SlotEvent {
                        surface: "panel".to_owned(),
                        slot: view.clone(),
                        element_id: chip.clone(),
                        kind: "chip:press".to_owned(),
                        request_id: None,
                        value: None,
                    };
                    let Ok(value) = generation.lua.to_value(&payload) else {
                        log(
                            events,
                            format!("a panel chip press on '{view}' would not convert"),
                        );
                        continue;
                    };
                    frame.begin(true, format_args!("a handler for '{}'", slots::SLOT_EVENT));
                    let audience = BTreeSet::from([owner]);
                    dispatch(
                        &generation.lua,
                        events,
                        &generation.registry,
                        slots::SLOT_EVENT,
                        &value,
                        &frame,
                        &generation.settings,
                        &generation.manifests,
                        Audience::Plugins(&audience),
                    );
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::TabChip { tab, chip } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    // The seat is the truth about who answers: the
                    // plugin holding `dropterm.tab_rows`, read as the
                    // queries read it. The press is the owner's alone.
                    let Some(owner) = seat_owner(&generation.tab_rows) else {
                        log(
                            events,
                            format!(
                                "tab chip press on tab {tab} reached nobody: \
                                 no tab rows source is registered"
                            ),
                        );
                        continue;
                    };
                    // No ctx tab is ever set on this dispatch, so a
                    // handler's send_text keeps its standing drop.
                    let payload = TabChipEvent {
                        surface: "tab",
                        slot: tab,
                        element_id: chip.clone(),
                        kind: "chip:press",
                    };
                    let Ok(value) = generation.lua.to_value(&payload) else {
                        log(
                            events,
                            format!("a tab chip press on tab {tab} would not convert"),
                        );
                        continue;
                    };
                    frame.begin(true, format_args!("a handler for '{}'", slots::SLOT_EVENT));
                    let audience = BTreeSet::from([owner]);
                    dispatch(
                        &generation.lua,
                        events,
                        &generation.registry,
                        slots::SLOT_EVENT,
                        &value,
                        &frame,
                        &generation.settings,
                        &generation.manifests,
                        Audience::Plugins(&audience),
                    );
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::ClipboardChange { text } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    // The payload is a table of one key, built by hand:
                    // a string needs no serde bridge. No ctx tab is
                    // ever set on this dispatch, so a handler's
                    // send_text keeps its standing drop.
                    let built = generation.lua.create_table().and_then(|table| {
                        table.set("text", text)?;
                        Ok(table)
                    });
                    let payload = match built {
                        Ok(table) => Value::Table(table),
                        Err(err) => {
                            log(
                                events,
                                format!(
                                    "the payload for '{CLIPBOARD_CHANGE_EVENT}' would not build: {err}"
                                ),
                            );
                            continue;
                        }
                    };
                    frame.begin(
                        true,
                        format_args!("a handler for '{CLIPBOARD_CHANGE_EVENT}'"),
                    );
                    // The audience is the host's own scan, the way a
                    // handler's settings are: the plugins that declare
                    // `clipboard-watch`, and nobody else.
                    let permitted = clipboard_watchers(&state.plugins.borrow());
                    dispatch(
                        &generation.lua,
                        events,
                        &generation.registry,
                        CLIPBOARD_CHANGE_EVENT,
                        &payload,
                        &frame,
                        &generation.settings,
                        &generation.manifests,
                        Audience::Plugins(&permitted),
                    );
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
                HostCommand::Reload => {
                    // One edit lands as a burst of events (a truncate-write
                    // is two Modifys on inotify): fold the burst into this
                    // one reload. The rescan reads current disk, so every
                    // queued follower is redundant, and an Emit, a
                    // clipboard change or a job's result hiding among them
                    // is held and served on the reloaded generation. The
                    // short window catches followers still crossing the
                    // channel.
                    loop {
                        match commands.recv_timeout(Duration::from_millis(10)) {
                            Ok(HostCommand::Reload) => {}
                            Ok(
                                event @ (HostCommand::Emit { .. }
                                | HostCommand::ClipboardChange { .. }
                                | HostCommand::JobDone { .. }
                                | HostCommand::LinkHover { .. }),
                            ) => {
                                held = Some(event);
                                break;
                            }
                            Ok(
                                query @ (HostCommand::QueryTabTitles { .. }
                                | HostCommand::QueryTabChips { .. }
                                | HostCommand::QueryTabRows { .. }
                                | HostCommand::PanelAsk { .. }
                                | HostCommand::LinkOpen { .. }),
                            ) => {
                                held = Some(query);
                                break;
                            }
                            // A command press (a link's among them), a rail
                            // field's event, a chip's press, a startup
                            // mark, a Panel's wake, or a passive push
                            // (either mirror's, the tab snapshot's, the
                            // settings', or the tab scopes') riding a
                            // reload burst is held the same way: served on
                            // the reloaded generation, whose registry is
                            // the truth about who answers and whose carry
                            // the push replaces.
                            Ok(
                                run @ (HostCommand::RunCommand { .. }
                                | HostCommand::RunMenuCommand { .. }
                                | HostCommand::RunLinkCommand { .. }
                                | HostCommand::PanelInput { .. }
                                | HostCommand::PanelChip { .. }
                                | HostCommand::TabChip { .. }
                                | HostCommand::StartupMark { .. }
                                | HostCommand::WakePanel { .. }
                                | HostCommand::SettingsSync { .. }
                                | HostCommand::TabsSync { .. }
                                | HostCommand::TabsSnapshot { .. }
                                | HostCommand::TabLabelsSync { .. }
                                | HostCommand::PanelsSync { .. }
                                | HostCommand::SetTabScopes { .. }),
                            ) => {
                                held = Some(run);
                                break;
                            }
                            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                                break;
                            }
                        }
                    }
                    if scanned {
                        // A live generation: recreate whole (the picked
                        // reload unit).
                        reload_requested = true;
                        break;
                    }
                    // The spawning wake itself: this generation has never
                    // loaded anything, so the scan IS the reload: no
                    // duplicate beside it.
                    load(&mut state);
                    scanned = true;
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
            }
        }
        // What this generation leaves on its progress seat rides to the
        // next birth's report and line.
        stood = generation.progress.borrow().item().cloned();
        if reload_requested {
            rescan_now = true;
            continue;
        }
        // The inner loop exits only on a tripped hard cap (recreate)
        // or a dead command channel (the handle dropped: shut down).
        if !frame.hard_tripped.get() {
            return;
        }
    }
}

/// The payload of a tab chip's press: the four-key `slot-event` shape with
/// `slot` a number, the tab's id. [`slots::SlotEvent`] keeps its string
/// slot for every other surface.
#[derive(serde::Serialize)]
struct TabChipEvent {
    surface: &'static str,
    slot: u32,
    element_id: String,
    kind: &'static str,
}

/// One timeout frame per top-level unit of Lua work, a command's dispatch
/// or a file's load, shared between the host loop that begins it and the
/// debug hook that watches it. Same thread, an `Rc`: interior mutability
/// only, no synchronization (the serial host).
#[derive(Debug)]
pub(super) struct TimeoutFrame {
    /// When this unit of work began.
    pub(super) started: Cell<Instant>,
    /// What the timeout lines call the work ("a handler for 'x'",
    /// "loading x.lua").
    label: RefCell<String>,
    /// The stale line fires once per unit, and the same flag is the
    /// dispatch's stale mark: the port's `open_url`, `hide` and `run`
    /// read it and drop their call once a unit has tripped past the
    /// soft bound (link-open).
    pub(super) soft_logged: Cell<bool>,
    /// When this unit goes stale: its start plus the soft bound, or
    /// for a link ask the deadline the shell sent with it. The hook
    /// looks every [`HOOK_EVERY_N_INSTRUCTIONS`] instructions; the
    /// port's gate reads the clock against this between its looks,
    /// where a handler back from a C call has none to hand it.
    pub(super) soft_deadline: Cell<Instant>,
    /// Set by the hook at the hard cap; the host loop's signal to
    /// recreate the interpreter.
    pub(super) hard_tripped: Cell<bool>,
    /// Dispatches arm the soft bound; loads run under the hard cap only,
    /// because a slow load has no result to go stale.
    soft_armed: Cell<bool>,
    /// The dispatch's ctx tab: the pane `dropterm.send_text` writes to.
    /// `begin` clears it (a unit without a tab, a load or a segment query,
    /// holds none, and a load-time call drops with one line); the
    /// host-driven entries set it right after (`RunCommand` always; an
    /// `Emit` whose payload carries the engine events' tab shape). A
    /// scripted `emit` nested inside a handler never begins a unit, so the
    /// enclosing dispatch's tab stands: nested emits inherit, by design.
    pub(super) ctx_tab: Cell<Option<u32>>,
    /// The dispatching plugin's id: set from the registry entry's owner
    /// before each handler call and restored after it. The restore is what
    /// keeps a nested emit from leaving the sibling's owner on the frame.
    ctx_plugin: RefCell<Option<String>>,
}

impl TimeoutFrame {
    pub(super) fn new() -> Self {
        Self {
            started: Cell::new(Instant::now()),
            label: RefCell::new(String::new()),
            soft_logged: Cell::new(false),
            soft_deadline: Cell::new(Instant::now()),
            hard_tripped: Cell::new(false),
            soft_armed: Cell::new(false),
            ctx_tab: Cell::new(None),
            ctx_plugin: RefCell::new(None),
        }
    }

    /// Begin one unit of work: restart the clock, reset the flags,
    /// name the unit for the timeout lines.
    pub(super) fn begin(&self, soft_armed: bool, label: impl fmt::Display) {
        self.started.set(Instant::now());
        self.soft_armed.set(soft_armed);
        self.soft_logged.set(false);
        self.soft_deadline.set(self.started.get() + SOFT_BOUND);
        self.hard_tripped.set(false);
        self.ctx_tab.set(None);
        *self.ctx_plugin.borrow_mut() = None;
        *self.label.borrow_mut() = label.to_string();
    }

    /// Whether this unit is past its soft bound: the hook's mark, or
    /// the clock against the unit's deadline. A unit that armed no
    /// soft bound (a load) never is.
    pub(super) fn past_soft_bound(&self) -> bool {
        self.soft_logged.get()
            || (self.soft_armed.get() && Instant::now() >= self.soft_deadline.get())
    }

    /// Stamp `owner` as the dispatching plugin for the enclosing
    /// scope; the guard restores the prior stamp when it drops.
    pub(super) fn stamp_plugin(&self, owner: Option<String>) -> PluginStamp<'_> {
        PluginStamp {
            frame: self,
            prior: self.ctx_plugin.replace(owner),
        }
    }

    /// A copy of the stamp, the plugin whose handler is dispatching, for a
    /// verb that runs under it.
    pub(super) fn dispatching_plugin(&self) -> Option<String> {
        self.ctx_plugin.borrow().clone()
    }
}

/// The scope guard [`TimeoutFrame::stamp_plugin`] hands back: the frame's
/// owner stamp is the handler's until this drops, then the prior stamp
/// returns, on every exit path, a raise and the hard cap's abort included.
pub(super) struct PluginStamp<'a> {
    frame: &'a TimeoutFrame,
    prior: Option<String>,
}

impl Drop for PluginStamp<'_> {
    fn drop(&mut self) {
        *self.frame.ctx_plugin.borrow_mut() = self.prior.take();
    }
}

/// One interpreter generation: the `Lua` instance plus its port's
/// registries (the event-bus table behind `dropterm.on`/`emit`, the
/// tab-title provider seat behind `dropterm.tab_title`, the decoration seat
/// behind `dropterm.tab_chips`, the tab rows seat behind
/// `dropterm.tab_rows`, and the command registry behind
/// `dropterm.command`), plus the owner stamp the loader sets around each
/// script's exec (every registration reads it into its entry's `owner`
/// field: the ctx carry's routing) and the shared carries the ctx merges
/// resolve against. Generation 1 is born at spawn; every later one is a
/// recreate, on a hard cap, a `Reload`, or an activation (a lazy plugin's
/// or the startup mark's), with fresh state and no registrations.
pub(super) struct Generation {
    pub(super) lua: Lua,
    pub(super) registry: Table,
    pub(super) tab_title: Table,
    pub(super) tab_chips: Table,
    pub(super) tab_rows: Table,
    pub(super) commands: Table,
    pub(super) panel_views: Table,
    current_plugin: Rc<std::cell::RefCell<Option<String>>>,
    pub(super) settings: SharedSettings,
    pub(super) manifests: SharedManifests,
    /// This generation's progress seat: the host loop reads what stood on
    /// it when the generation dies.
    progress: SharedProgress,
}

impl Generation {
    /// Build a fresh interpreter with the port and the timeout bounds
    /// installed. `None` is the nothing-scriptable-remains case: the
    /// port or the bounds refusing to install costs one line and ends
    /// the host thread.
    #[expect(
        clippy::too_many_arguments,
        reason = "one argument per shared carry the port reads: the owner stamp, the settings, the manifests, the state, the two mirrors, the tab snapshot, the tab scopes, and the jobs"
    )]
    pub(super) fn build(
        events: &Sender<HostEvent>,
        frame: &Rc<TimeoutFrame>,
        current_plugin: &Rc<std::cell::RefCell<Option<String>>>,
        settings: &SharedSettings,
        manifests: &SharedManifests,
        state: &SharedState,
        tabs: &SharedTabs,
        tab_snapshot: &SharedTabSnapshot,
        panels: &SharedPanels,
        tab_scopes: &SharedTabScopes,
        jobs: &SharedJobs,
    ) -> Option<Generation> {
        // SAFETY: `StdLib::ALL` loads the unsafe io/os/debug libraries.
        // That is the ratified trust model: plugins are the user's own
        // config executing as the user, no sandbox claimed anywhere, and
        // the docs state it plainly. Nothing untrusted crosses this state
        // from the host's side.
        let lua = unsafe { Lua::unsafe_new_with(StdLib::ALL, LuaOptions::new()) };
        // One progress seat per generation: a chip never outlives the
        // interpreter that opened it.
        let progress: SharedProgress = Rc::new(RefCell::new(ProgressSeat::default()));
        let (registry, tab_title, tab_chips, tab_rows, commands, panel_views) = match install_port(
            &lua,
            events,
            frame,
            current_plugin,
            settings,
            manifests,
            state,
            tabs,
            tab_snapshot,
            panels,
            tab_scopes,
            jobs,
            &progress,
        ) {
            Ok(registries) => registries,
            Err(err) => {
                log(
                    events,
                    format!("the dropterm port would not install: {err}"),
                );
                return None;
            }
        };
        if let Err(err) = install_bounds(&lua, events, frame) {
            log(
                events,
                format!("the timeout bounds would not install: {err}"),
            );
            return None;
        }
        Some(Generation {
            lua,
            registry,
            tab_title,
            tab_chips,
            tab_rows,
            commands,
            panel_views,
            current_plugin: Rc::clone(current_plugin),
            settings: Rc::clone(settings),
            manifests: Rc::clone(manifests),
            progress,
        })
    }
}

/// The scope gate a command run passes ahead of its activation gate, so
/// an excluded command never wakes the lazy plugin that declares it: the
/// line to log when `tab`'s plugin scope leaves `name`'s plugin out,
/// `None` when the run goes on. A name nobody would answer is not gated:
/// there is no owner to hold to a scope, and the run logs its own nobody
/// line. The chord run's gate and the link run's are this one.
fn scope_refusal(
    generation: &Generation,
    state: &ActivationState,
    name: &str,
    tab: u32,
    scopes: &TabScopes,
) -> Option<String> {
    let CommandOwner::Plugin(owner) = command_owner(&generation.commands, state, name) else {
        return None;
    };
    if scope_admits(scopes, tab, owner.as_deref()) {
        return None;
    }
    Some(match owner.as_deref() {
        Some(owner) => {
            format!("command '{name}' dropped: {owner} is outside tab {tab}'s plugin scope")
        }
        None => format!(
            "command '{name}' dropped: an ownerless command is outside tab {tab}'s plugin scope"
        ),
    })
}

/// Arm the lifecycle machine on the interpreter: a debug hook fires every
/// [`HOOK_EVERY_N_INSTRUCTIONS`] VM instructions and checks the frame's
/// clock. Past the soft bound (when armed) it logs the stale line once and
/// lets the work run on; past the hard cap it logs the reload line and
/// raises, the error propagating out of the executing Lua, the
/// execution-limit technique `mlua` documents. Instruction counting is the
/// sound mechanism: cooperative bounds cannot stop `while true do end`. Its
/// honest limits (a script blocked inside a C call, or spinning inside a
/// coroutine it created, runs no main-thread VM instructions to trip the
/// hook) belong to the full-trust model and are stated in the docs, not
/// solved here.
fn install_bounds(
    lua: &Lua,
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
) -> mlua::Result<()> {
    let hook_events = events.clone();
    let hook_frame = frame.clone();
    lua.set_hook(
        HookTriggers::new().every_nth_instruction(HOOK_EVERY_N_INSTRUCTIONS),
        move |_lua, _debug| {
            let elapsed = hook_frame.started.get().elapsed();
            if elapsed >= HARD_CAP {
                hook_frame.hard_tripped.set(true);
                log(
                    &hook_events,
                    format!(
                        "{} ran past the hard cap ({HARD_CAP:?}), reloading the interpreter",
                        hook_frame.label.borrow(),
                    ),
                );
                return Err(mlua::Error::RuntimeError(
                    "the dropterm hard cap was exceeded".into(),
                ));
            }
            if hook_frame.soft_armed.get()
                && !hook_frame.soft_logged.get()
                && Instant::now() >= hook_frame.soft_deadline.get()
            {
                hook_frame.soft_logged.set(true);
                log(
                    &hook_events,
                    format!(
                        "{} ran past the soft bound ({SOFT_BOUND:?}), going stale",
                        hook_frame.label.borrow(),
                    ),
                );
            }
            Ok(VmState::Continue)
        },
    )
}
