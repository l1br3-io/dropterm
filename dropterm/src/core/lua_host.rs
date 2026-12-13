// SPDX-License-Identifier: GPL-3.0-only

//! The Tier-1 Lua runtime every scriptable surface stands on: one dedicated
//! host thread owning one mlua interpreter for its life, speaking
//! `std::sync::mpsc` both ways, commands in and `dropterm:` log lines out.
//! The UI thread never executes Lua and never blocks on the host, the
//! divergence from `WezTerm`'s GUI-thread Lua that is this module's reason
//! to exist, and no tokio channel crosses the bridge, so no foreign-thread
//! waker can reach the foreground executor's pump.
//!
//! Inside scripts, `require('dropterm')` yields the bus port:
//! `dropterm.on(event, handler)` registers into a registry table
//! (`WezTerm`'s design) and `dropterm.emit(event, payload)` dispatches to
//! every handler registered for that event, script to script on the host
//! thread. Host-side delivery arrives as [`HostCommand::Emit`] on the same
//! dispatch path. Scripts are the user's own config executing as the user:
//! the complete Lua 5.4 stdlib, no sandbox, stated plainly in the docs.
//!
//! Lazy by design: constructing [`LuaHost`] builds channels and nothing
//! else, so there is no thread, no scan and no log. The first command
//! materializes the host thread, which then scans the plugins dir (one
//! directory per plugin holding `plugin.lua`, sorted by name) and loads
//! each script; a load error or a handler raise costs exactly one log line
//! and never takes a sibling script or the host down with it.
//!
//! The clipboard watch is no construction's: [`LuaHost::watch_clipboard`]
//! installs it over a session factory, and it stays inert until the shell
//! feeds it a permitted set. Its thread is the one beside the host's, and a
//! change it reads enters as [`HostCommand::ClipboardChange`] through the
//! handle's inlet.
//!
//! Background jobs (plugin-jobs spec): `dropterm.spawn` starts a command
//! through the system shell on its own worker thread and answers its id
//! at once. The job is the host's, never the interpreter's: the worker
//! posts its result back as [`HostCommand::JobDone`], which the host
//! serves like any other command, as one ordinary bus dispatch. Three
//! guards bound a job: a timeout, thirty seconds unless `spawn` names
//! another and six hundred at most; the first 64 KiB of each stream, the
//! rest read and dropped; and sixteen jobs at once. An end, the host
//! loop's exit or its owner's drop, kills what still runs, best effort.
//!
//! Every unit of Lua work runs under a soft bound and a hard cap, enforced
//! by a debug hook that counts VM instructions. Past the soft bound a
//! dispatch is stale: one log line at the moment, its eventual result
//! discarded at the drain once query surfaces exist to ask for one. Past
//! the hard cap the interpreter is torn down and recreated, registrations
//! lost by design and scripts reloaded lazily on the next command, the
//! runaway-script escape hatch. The bounds cover Lua running on the host's
//! main thread; a script blocked inside a C call (`io.read` on a pipe) or
//! spinning inside a coroutine it created executes no main-thread VM
//! instructions to trip the hook. Full trust means the docs say so plainly
//! rather than claim a sandbox.
//!
//! Hot reload: a recursive `notify` watch on the plugins dir queues a
//! `Reload` on the command channel, so the watcher never touches the UI
//! channel. A dir event is a first work item, so the wake spawns the host
//! if it has never spawned. A `Reload` recreates the interpreter whole:
//! fresh registrations, the old ones gone with the old generation, scripts
//! rescanned at once. Under the registry-table design a re-run file could
//! not un-register its old handlers, so the whole interpreter is the only
//! sound reload unit.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::process::CommandExt;

use notify::Watcher as _;

use crate::core::clipboard::{
    CLIPBOARD_CAP, ClipboardOptions, ClipboardRefusal, ClipboardTransport, ClipboardWatcher,
    SessionFactory, WatchOut,
};
use crate::core::context_menu::MenuSite;
use crate::core::keybinds::{CommandRow, MAX_COMMAND_NAME_LEN, valid_command_name};
use crate::core::links::{LinkAsk, LinkHit, leave_payload};
use crate::core::plugins_manifest;
use crate::core::plugins_manifest::{
    Activation, PluginScan, SCRIPT_FILE_NAME, ScannedPlugin, StoreValues, clipboard_watchers,
    link_watchers,
};
use crate::core::plugins_manifest::{STATE_FILE_NAME, StateValues, read_state};
use crate::core::slots;
use crate::core::status::{
    ItemMissing, ItemStanding, ProgressItem, ProgressOpen, ProgressOptions, ProgressSeat,
    StatusInputs,
};
use crate::core::tabs::{
    TabChipValue, TabChipsAsk, TabContent, TabDecoration, TabLabel, TabRowValue, TabRowsAsk,
    TabTitleAsk, TabTitleValue, TabVerb, merge_decoration,
};
use mlua::{
    Function, HookTriggers, Lua, LuaOptions, LuaSerdeExt, MultiValue, StdLib, Table, Value, VmState,
};

mod dispatch;
mod host_thread;
mod port;
mod tables;

pub use dispatch::status_ctx;

use host_thread::host_thread;

#[cfg(test)]
use dispatch::{MAX_LINE_BYTES, install_print, sync_commands};

#[cfg(test)]
use host_thread::{
    Generation, ResidentState, SharedManifests, SharedPanels, SharedSettings, SharedState,
    SharedTabScopes, SharedTabSnapshot, SharedTabs, TimeoutFrame,
};

#[cfg(test)]
use tables::{Bounds, MAX_STATE_DEPTH, install_clipboard, parse_panel_bounds};

/// The soft bound every dispatch runs under: past it the dispatch is stale,
/// with one log line at the moment, and the eventual result, once query
/// surfaces exist to ask, is discarded at the drain so the asking surface
/// keeps its prior value and never blocks. A constant, not a config key.
/// Public for the one caller that times the same wait from its own side:
/// the shell's link open starts its timer at this bound and sends the
/// ask its end ([`HostCommand::LinkOpen`]'s `deadline`), so the shell's
/// floor and the host's walk read one clock and cannot both act.
pub const SOFT_BOUND: Duration = Duration::from_millis(100);

/// The hard cap past which the interpreter is torn down and recreated:
/// registrations lost by design, scripts reloaded lazily on the next
/// command, the runaway-script escape hatch. One log line; the host thread
/// and the terminal never notice.
const HARD_CAP: Duration = Duration::from_secs(1);

/// How often the debug hook gets a look: every N VM instructions the
/// frame's clock is checked against the bounds. Small enough that the
/// bounds land within slack of their marks, large enough that the
/// check is noise next to the work between fires.
const HOOK_EVERY_N_INSTRUCTIONS: u32 = 2_000;

/// The reserved bus event name: a scripted `emit` of this name never
/// dispatches. The host translates it into an outbound
/// [`HostEvent::SegmentsDirty`] the tick drains into a requery, so a
/// segment can pull its own refresh after computing new state.
pub const STATUS_REFRESH_EVENT: &str = "status-refresh";

/// The clipboard-change event name: delivered by the host to the handlers
/// of the plugins that declare `clipboard-watch` alone. Not reserved: a
/// scripted `emit` of the name is an ordinary bus emit under the documented
/// rule.
pub const CLIPBOARD_CHANGE_EVENT: &str = "clipboard-change";

/// The link-open event name, the chain the host walks when a link is
/// opened. Not reserved: a scripted `emit` of the name is an ordinary bus
/// emit, never an ask; only [`HostCommand::LinkOpen`] draws a reply.
pub const LINK_OPEN_EVENT: &str = "link-open";

/// The link-hover event name: delivered by the host to the handlers of the
/// plugins that declare `link-watch` alone, and only when the hovered link
/// changes. Not reserved: a scripted `emit` of the name is an ordinary bus
/// emit under the documented rule.
pub const LINK_HOVER_EVENT: &str = "link-hover";

/// The per-tab plugin scopes: for each scoped tab, the ids of the plugins
/// allowed to reach it. A tab absent from the map is on the bus. The shell
/// computes the map and pushes it whole through
/// [`HostCommand::SetTabScopes`]; the host only honors it, at every per-tab
/// dispatch.
pub type TabScopes = BTreeMap<u32, BTreeSet<String>>;

/// One item of work for the host thread. The UI never blocks on the answer:
/// a dispatch is fire-and-forget, and a query surface's reply lands as a
/// new [`HostEvent`] arm matched by token, stale until it arrives. The
/// vocabulary stays closed: new commands join as new arms with the module
/// that needs them, never by widening these semantics.
pub enum HostCommand {
    /// Deliver an event to every handler registered for it. Host-side
    /// injections, a scripted `emit`, and the terminal events the handle
    /// forwards all ride this same path.
    Emit {
        /// The event name `dropterm.on` registered under.
        event: String,
        /// The payload, converted to a Lua value at the port via mlua's
        /// serde bridge.
        payload: serde_json::Value,
    },
    /// Rescan the plugins dir and reload at the dir watcher's wake,
    /// recreating the interpreter whole: fresh registrations, the old ones
    /// gone with the old generation. That whole-interpreter unit is the
    /// picked reload semantics: under the registry-table design a re-run
    /// file could not un-register its old handlers, so there is no sound
    /// smaller unit.
    Reload,
    /// Ask the tab-title provider for every entry, one interpreter trip.
    /// The reply lands as [`HostEvent::TabTitles`] matched by token; a tab
    /// the provider raised on omits from the reply, so the asking tab keeps
    /// its prior title, and a trip past the soft bound replies stale,
    /// dropped whole at the drain.
    QueryTabTitles {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// The due tabs: each entry's id, raw OSC 0/2 report (the empty
        /// string when unset), folder, and profile name, the `{ tab, title,
        /// cwd, profile }` ctx the provider derives from.
        tabs: Vec<TabTitleAsk>,
    },
    /// Ask every strip decoration source, once each. The reply lands as
    /// [`HostEvent::TabChips`] matched by token: a tab some source was
    /// asked about gets the merged decoration or `None` (that tab clears),
    /// a tab no source may reach is omitted (it keeps its prior
    /// decoration), and any trip past the soft bound replies stale, dropped
    /// whole at the drain.
    QueryTabChips {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// Every tab's row, in strip order: the tab list's state each
        /// source reads the part of its owner's scope admits.
        tabs: Vec<TabChipsAsk>,
    },
    /// Ask the tab rows source over every tab, one interpreter trip. The
    /// reply lands as [`HostEvent::TabRows`] matched by token; a tab whose
    /// entry the source malformed omits from the reply (that tab keeps its
    /// prior content), and a trip past the soft bound replies stale,
    /// dropped whole at the drain.
    QueryTabRows {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// Every tab's row, in strip order: the tab list's state the
        /// source reads.
        tabs: Vec<TabRowsAsk>,
    },
    /// Ask every registered panel view for its content, one interpreter
    /// trip. The reply lands as [`HostEvent::PanelAnswer`] matched by
    /// token; a view the handler raised on omits from the reply, so the
    /// rail keeps its prior content, and a trip past the soft bound replies
    /// stale, dropped whole at the drain.
    PanelAsk {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// The due views' ids, in registration order.
        views: Vec<String>,
        /// The status mirror: the facts a view seated in a band receives
        /// beside its settings, flattened into its ctx. A rail view's ctx
        /// does not carry it.
        mirror: serde_json::Value,
    },
    /// Run one registered command's handler, fire-and-forget: no reply arm
    /// exists to wait on. The handler receives `{ tab, settings }`, plus
    /// `label` when the tab has one; the soft/hard bounds cover the run. An
    /// unknown name (registered then reloaded away between binding and
    /// press, or never registered) dispatches to nobody with one line. A
    /// name a lazy plugin's manifest declares activates that plugin first:
    /// the interpreter recreation loads its script, and the press re-serves
    /// on the fresh generation.
    RunCommand {
        /// The command's slug, the registry key. Its `script/<name>` id is
        /// the keybind file's vocabulary; the host knows names.
        name: String,
        /// The invoking tab's id, the handler's whole ctx.
        tab: u32,
    },
    /// The `RunCommand` dispatch a `dropterm://` link makes, the link's
    /// arguments beside it. A new arm again, never a widened
    /// `RunCommand`: this run's ctx is `{ tab, settings, args }`, `args` a
    /// table of strings, and the chord's and the menu's stay as they
    /// are. The scope gate, the lazy gate, the re-hold, and the nobody
    /// line are `RunCommand`'s own.
    RunLinkCommand {
        /// The command's slug: the palette row's `script/<name>` id, the
        /// registry key.
        name: String,
        /// The invoking tab's id.
        tab: u32,
        /// The link's query, each value a string, in the address's order.
        args: Vec<(String, String)>,
    },
    /// The `RunCommand` dispatch with the menu's site beside it. A new arm,
    /// never a widened `RunCommand`: a palette's or a chord's ctx stays `{
    /// tab, settings }` byte for byte, and this run's gains `selection`,
    /// `word`, and `cwd`. The lazy gate, the re-hold, and the nobody line
    /// are `RunCommand`'s own.
    RunMenuCommand {
        /// The command's slug: the menu row's `command`, the registry key.
        name: String,
        /// The invoking tab's id.
        tab: u32,
        /// What the open learned about the click, frozen into the pick.
        site: MenuSite,
    },
    /// The shell's startup mark, sent once at the first painted frame:
    /// `elapsed_ms` is how long boot took at the mark. At or under the 50
    /// ms window the `on_startup_finished` plugins activate right here;
    /// past it the activation defers to the first idle window the command
    /// queue drains into (VS Code's measured rule). Only sent when the
    /// plugins dir stood at boot, so a no-plugins session stays quiet.
    StartupMark {
        /// Boot-to-first-frame milliseconds at the mark.
        elapsed_ms: u64,
    },
    /// The shell's settings push: the store's current per-plugin values,
    /// sent at boot and on every settings save. The host holds them and
    /// merges the dispatching plugin's values-with-defaults into every ctx.
    /// Passive data, so no load rides it. The host never watches the file;
    /// the next launch reads an external edit.
    SettingsSync {
        /// The whole store's values, keyed by plugin id.
        values: StoreValues,
    },
    /// The tab mirror's push: the fleet's tab ids in strip order, the carry
    /// the `dropterm.tabs` verbs check their arguments against. Passive as
    /// [`HostCommand::SettingsSync`]: the carry replaces, no load rides it,
    /// and the shell pushes it at every fleet change.
    TabsSync {
        /// The tab ids, in strip order.
        tabs: Vec<u32>,
    },
    /// The tab snapshot's push: the fleet's rows in strip order, the
    /// rows `tabs.list()` answers. Passive as [`HostCommand::TabsSync`]:
    /// the carry replaces, no load rides it, and the shell pushes it
    /// whenever a row differs from the last push. Host-thread state, so
    /// a `Reload` keeps it.
    TabsSnapshot {
        /// Every tab's row, in strip order: the `tab_rows` ask's own
        /// row.
        tabs: Vec<TabRowsAsk>,
    },
    /// The Panel mirror's push: the ids of the Panels that stand in the
    /// shell's registry, one of the reads the `dropterm.panels` calls judge
    /// their id by. Passive as [`HostCommand::TabsSync`]: the carry
    /// replaces, no load rides it, and the shell pushes it whenever its
    /// registry changes.
    PanelsSync {
        /// The Panel ids, in the registry's row order.
        panels: Vec<String>,
    },
    /// The shell's per-tab plugin scope push: for each tab it lists, the
    /// only plugins whose handlers, commands, and title or chips seat may
    /// reach that tab. The whole map replaces (the shell sends the whole
    /// truth, never a per-tab merge); a tab absent from it stands on the
    /// bus. Passive as [`HostCommand::TabsSync`]: no load rides it, and
    /// every later per-tab dispatch resolves against it. It is host-thread
    /// state, not interpreter state, so a `Reload` keeps it.
    SetTabScopes {
        /// Each scoped tab's allowed plugin ids.
        scopes: TabScopes,
    },
    /// The shell's label push: every labelled tab's id and label, in strip
    /// order. Passive as [`HostCommand::TabsSync`]: the carry replaces, no
    /// load rides it, and every later command run resolves its ctx tab's
    /// `label` against it. Host-thread state, so a `Reload` keeps it.
    TabLabelsSync {
        /// Each labelled tab's id and label.
        labels: Vec<(u32, TabLabel)>,
    },
    /// One rail field's event, delivered to the view's owning plugin alone.
    /// A change sends a wake with `submit: None`, its newest text waiting
    /// in the shared slot; Enter sends `submit: Some(text)`, its own text
    /// riding the command. The host reads the owner off the view's registry
    /// entry, as the ask does.
    PanelInput {
        /// The view the field paints in.
        view: String,
        /// The field's own id, the event's `element_id`.
        field: String,
        /// An Enter's text; `None` for a change's wake.
        submit: Option<String>,
    },
    /// A chip's press: delivered to the view's owning plugin alone, as the
    /// contract's five-key `slot-event`.
    PanelChip {
        /// The view the chip paints in.
        view: String,
        /// The chip's own id, the event's `element_id`.
        chip: String,
    },
    /// A chip's press inside a tab row: delivered to the plugin holding the
    /// `dropterm.tab_rows` seat alone, as a `slot-event` whose `slot` is
    /// the tab's id, a number.
    TabChip {
        /// The tab the chip paints in.
        tab: u32,
        /// The chip's own id, the event's `element_id`.
        chip: String,
    },
    /// The clipboard's text changed: delivered to the handlers of the
    /// plugins that declare `clipboard-watch` alone. `text` is what
    /// `clipboard.read()` would return, at most [`CLIPBOARD_CAP`] bytes.
    /// The watch reads it off the host thread; the host resolves the
    /// audience off its own scan. No ctx tab rides it, so a handler's
    /// `send_text` keeps its standing drop: an event nobody typed cannot
    /// type into a pane.
    ClipboardChange {
        /// The clipboard's new text, trailing newline included.
        text: String,
    },
    /// Summon the Panel `id`: every inactive lazy plugin that declares it
    /// activates, as a command press activates its declarer, and the summon
    /// is performed by the shell at the first views report that follows the
    /// reload. Waking nobody, the host sends one views report, so a parked
    /// summon always has the report it waits for.
    WakePanel {
        /// The Panel's id, the slug its declaration carries.
        id: String,
    },
    /// Ask the `link-open` chain for one link: the reply lands as
    /// [`HostEvent::LinkAnswer`] matched by token. User plugins answer in
    /// load order and `core-links` answers last; the first `handled` or
    /// `warn` wins and the handlers behind it never run. A chain nobody
    /// claims replies `Pass` at once. Only plugins inside the tab's scope
    /// are asked.
    LinkOpen {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// The tab the link was opened from: the scope key, and the
        /// payload's `tab`.
        tab: u32,
        /// What was opened, and how.
        link: LinkAsk,
        /// When the shell's own wait for this ask ends, the send's
        /// instant plus [`SOFT_BOUND`]: the host reads the same
        /// clock, so an ask it reaches late is stale before anyone is
        /// asked, and a handler's call past this instant is dropped.
        deadline: Instant,
    },
    /// The hovered link changed, or the pointer left the last link:
    /// delivered to the handlers of the plugins that declare `link-watch`
    /// alone, and only inside the tab's scope. `None` is the leave.
    /// Watch-only: the handlers' returns are dropped and no reply is ever
    /// sent. The shell sends it only while some loaded plugin declares the
    /// permission, so motion over plain text never wakes the host.
    LinkHover {
        /// The tab the pointer is over: the scope key, and the
        /// payload's `tab`.
        tab: u32,
        /// The link now under the pointer, or `None` for the leave.
        link: Option<LinkHit>,
    },
    /// One finished job (plugin-jobs spec): the worker thread's post
    /// into the inlet. The interpreter may have been recreated since the
    /// job started; the event is the job's, so the reloaded handlers
    /// receive it.
    JobDone {
        /// The event name `spawn` was given.
        event: String,
        /// The tab the job was started for: its scope at delivery. `None`
        /// is the bus.
        tab: Option<u32>,
        /// The closed result keyset, as the payload carries it.
        result: JobResult,
    },
}

/// What the `link-open` chain decided: the first decided answer of the
/// walk, or the walk's pass when nobody decided. The shell acts on it; the
/// host only carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkAnswer {
    /// A `{ handled = true }`: the plugin takes the link.
    Claimed,
    /// A `{ warn = 'text' }`: the plugin refuses it, the text the
    /// verdict shows.
    Warn(String),
    /// Nothing decided: every handler passed, every handler was out
    /// of scope, or no handler stood for the event at all.
    Pass,
}

/// One finished job's result (plugin-jobs spec): the closed keyset the
/// event `spawn` was told to deliver under carries, exactly `id`,
/// `exit_code`, `stdout`, `stderr` and `timed_out`. Pinned on both sides
/// of the bridge: here, the stub's `dropterm.JobResult`, and a Lua
/// fixture that counts the payload's keys.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct JobResult {
    /// The job's id, the number `spawn` returned.
    pub id: u32,
    /// The command's exit status; `-1` when the job could not start or
    /// ended without one.
    pub exit_code: i32,
    /// The first 64 KiB of what the command wrote to stdout.
    pub stdout: String,
    /// The same for its errors, or the error that kept it from starting.
    pub stderr: String,
    /// `true` when the job's timeout ended the command.
    pub timed_out: bool,
}

/// The shell every job runs through, what `os.execute` uses: `/bin/sh -c`
/// on Unix and `cmd /C` on Windows. The program and its one flag.
#[cfg(unix)]
const JOB_SHELL: (&str, &str) = ("/bin/sh", "-c");
#[cfg(windows)]
const JOB_SHELL: (&str, &str) = ("cmd", "/C");

/// The guards over a job (plugin-jobs spec): the time a command may run
/// when `spawn` gives none and the most it may give, in seconds; how many
/// jobs may stand at once; and how much of each stream is kept, in
/// bytes, the rest read and dropped.
const JOB_TIMEOUT_SECS: u32 = 30;
const JOB_TIMEOUT_MAX_SECS: u32 = 600;
const JOB_LIMIT: usize = 16;
const JOB_STREAM_CAP: usize = 64 * 1024;

/// How often a running job is asked whether it ended, between the
/// deadline's checks: a small step, so a command that finished is
/// gathered soon and one that overruns is killed near its deadline.
const JOB_POLL: Duration = Duration::from_millis(25);

/// The host thread's job table (plugin-jobs spec): the id the next
/// `spawn` hands out, how many jobs stand started and undelivered (what
/// the ceiling counts), the inlet a finished job's result posts back
/// through, the outbound stream its lines ride, and the registry of the
/// commands still running, the owner's from its construction, so an end
/// reaches it wherever the host thread is. Host-thread state like the
/// tab scopes: born before the first generation and lived in across
/// every one, so a job is the host's and never the interpreter's.
/// Single-threaded host: interior mutability, no locks (the `TimeoutFrame`
/// rule).
pub(super) struct JobTable {
    next_id: u32,
    running: usize,
    inlet: Sender<HostCommand>,
    events: Sender<HostEvent>,
    registry: JobRegistry,
}

/// The job table, shared between the host thread and every generation's
/// port closures the other carries' way.
pub(super) type SharedJobs = Rc<RefCell<JobTable>>;

impl JobTable {
    /// `registry` is the owner's ([`LuaHost`]'s): the host thread and
    /// every worker enter their jobs into the one list, so the guard at
    /// the loop's exit and the owner's drop end the same jobs.
    fn new(inlet: Sender<HostCommand>, events: Sender<HostEvent>, registry: JobRegistry) -> Self {
        Self {
            next_id: 0,
            running: 0,
            inlet,
            events,
            registry,
        }
    }

    /// Start `command` on its own worker thread and answer its id at
    /// once: the host thread never waits on the job. `None` is a refusal
    /// at exactly one line, no job started. The job holds one of the
    /// [`JOB_LIMIT`] places until its result is delivered
    /// ([`Self::finished`]). `tab` is the ctx tab of the dispatch that
    /// called: the result delivers under its scope, on the bus for `None`.
    fn start(
        &mut self,
        command: String,
        event: String,
        timeout: Option<f64>,
        tab: Option<u32>,
    ) -> Option<u32> {
        if self.running >= JOB_LIMIT {
            log(
                &self.events,
                format!("spawn rejected: {JOB_LIMIT} jobs already run"),
            );
            return None;
        }
        let Some(id) = self.next_id.checked_add(1) else {
            log(&self.events, "spawn rejected: every job id is spent");
            return None;
        };
        let (limit, clamp) = job_limit(timeout);
        let inlet = self.inlet.clone();
        let events = self.events.clone();
        let registry = Arc::clone(&self.registry);
        let worker = thread::Builder::new()
            .name(format!("dropterm-job-{id}"))
            .spawn(move || {
                let result = run_job(
                    id,
                    JOB_SHELL.0,
                    &[JOB_SHELL.1],
                    &command,
                    limit,
                    &events,
                    &registry,
                );
                // After an end there is no result to post. The host's
                // owner is gone, and the thread that serves commands
                // outlives it: a handler woken to the result could only
                // spawn again into the same end, and nothing would stop
                // the loop. The job itself was killed at its entry.
                if jobs_ended(&registry) {
                    return;
                }
                // A dead inlet (shutdown) drops the result with it, as it
                // drops every command; the job was never the drain's.
                let _ = inlet.send(HostCommand::JobDone { event, tab, result });
            });
        if let Err(err) = worker {
            log(
                &self.events,
                format!("spawn rejected: job {id} would not start a thread: {err}"),
            );
            return None;
        }
        // A clamp's line rides once the job stands: a refusal above is
        // the call's one line, and this is the started job's.
        if let Some(clamp) = clamp {
            log(&self.events, clamp);
        }
        self.next_id = id;
        self.running += 1;
        Some(id)
    }

    /// A job's result was delivered: its place is the next `spawn`'s.
    fn finished(&mut self) {
        self.running = self.running.saturating_sub(1);
    }
}

/// The time a job may run, from what `spawn` was given: nothing is the
/// default; a number inside zero to [`JOB_TIMEOUT_MAX_SECS`] is the
/// job's own; one outside clamps to the bound it crossed, and NaN,
/// which is a number to Lua and to no bound, to the default. Answers
/// the limit and, when a clamp happened, the one line that says so.
fn job_limit(timeout: Option<f64>) -> (Duration, Option<String>) {
    let Some(given) = timeout else {
        return (Duration::from_secs(u64::from(JOB_TIMEOUT_SECS)), None);
    };
    let clamped = match given {
        secs if secs.is_nan() => Some(JOB_TIMEOUT_SECS),
        secs if secs < 0.0 => Some(0),
        secs if secs > f64::from(JOB_TIMEOUT_MAX_SECS) => Some(JOB_TIMEOUT_MAX_SECS),
        _ => None,
    };
    match clamped {
        None => (Duration::from_secs_f64(given), None),
        Some(secs) => (
            Duration::from_secs(u64::from(secs)),
            Some(format!(
                "spawn: timeout {given} is outside 0 to {JOB_TIMEOUT_MAX_SECS} seconds, {secs} used"
            )),
        ),
    }
}

/// One job as its runner stands it in the registry: the id its result
/// will carry and the command's child, behind the lock every holder
/// shares it through (the runner asks it whether it ended, a shutdown
/// ends it).
struct RunningJob {
    id: u32,
    child: Arc<Mutex<Child>>,
}

/// Every job still running (plugin-jobs spec): the runner enters its job
/// once the shell has started it and removes it once the command has
/// ended, so the list is exactly what an end has to end. `closed` is the
/// end's mark, set before the end's first kill: from then on a job that
/// enters the list is one whose start only raced the end, and it is
/// killed as it enters ([`register_job`]).
#[derive(Default)]
struct JobList {
    running: Vec<RunningJob>,
    closed: bool,
}

/// The registry: the owner's ([`LuaHost`]) from its construction and
/// shared with the worker threads and the host thread, so behind a
/// lock; plain data, like the input slots: a poisoned lock is recovered
/// and never carried on. Two ends empty it, the host thread's exit and
/// the owner's drop, which is the app's own exit.
type JobRegistry = Arc<Mutex<JobList>>;

/// Take the registry, or one registered child, whatever a panicking
/// holder left behind: both are plain data, true after a panic too.
fn lock_registry(registry: &JobRegistry) -> std::sync::MutexGuard<'_, JobList> {
    registry
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn lock_child(child: &Arc<Mutex<Child>>) -> std::sync::MutexGuard<'_, Child> {
    child
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Stand job `id`'s child in the registry, and take the job out again.
/// On a registry that has ended there is no standing: the job is one
/// the end meant to cover and its start only raced the end, so it is
/// killed as it enters and the list stays as the end left it. The
/// registry's lock is let go before the child's is taken.
fn register_job(registry: &JobRegistry, id: u32, child: &Arc<Mutex<Child>>) {
    let ended = {
        let mut list = lock_registry(registry);
        if list.closed {
            true
        } else {
            list.running.push(RunningJob {
                id,
                child: Arc::clone(child),
            });
            false
        }
    };
    if ended {
        kill_job(&mut lock_child(child));
    }
}

/// Whether an end came: nothing registers from here, and a job that
/// ends here has no result to post.
fn jobs_ended(registry: &JobRegistry) -> bool {
    lock_registry(registry).closed
}

fn unregister_job(registry: &JobRegistry, id: u32) {
    lock_registry(registry).running.retain(|job| job.id != id);
}

/// End every job still running (plugin-jobs spec, best effort). The end
/// is marked first, so a job still on its way in is killed at its
/// entry ([`register_job`]); the registry is emptied at once, so no
/// kill lands twice; each registered command is ended the way the
/// deadline ends one (the whole process group on Unix); and the count
/// is the caller's, for its line. Each runner reaps its own child: its
/// next question, or its reap after a deadline, sees the end. Two
/// callers, the host thread's exit guard and the owner's drop, and
/// neither waits for a reap.
fn end_running_jobs(registry: &JobRegistry) -> usize {
    let running = {
        let mut list = lock_registry(registry);
        list.closed = true;
        std::mem::take(&mut list.running)
    };
    for job in &running {
        kill_job(&mut lock_child(&job.child));
    }
    running.len()
}

/// The line an end costs when it ended anything: how many jobs, in the
/// host's words. The caller adds the `dropterm: plugins:` prefix.
fn job_shutdown_line(ended: usize) -> String {
    format!(
        "job shutdown: {ended} running job{} ended",
        if ended == 1 { "" } else { "s" }
    )
}

/// A job's command as the shell started it: the child, behind the lock
/// the registry shares it through, and the two threads reading its
/// streams.
struct SpawnedJob {
    child: Arc<Mutex<Child>>,
    stdout: Option<thread::JoinHandle<Vec<u8>>>,
    stderr: Option<thread::JoinHandle<Vec<u8>>>,
}

/// Start `command` through the shell `program` with `args`, stdin closed
/// and both pipes read from the first moment. The command leads a
/// process group of its own, so a kill takes the children it started
/// with it.
fn spawn_job(program: &str, args: &[&str], command: &str) -> std::io::Result<SpawnedJob> {
    let mut shell = Command::new(program);
    shell
        .args(args)
        .arg(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    shell.process_group(0);
    crate::core::suppress_console_window(&mut shell);
    let mut child = shell.spawn()?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    Ok(SpawnedJob {
        child: Arc::new(Mutex::new(child)),
        stdout,
        stderr,
    })
}

/// Run one job to its end, on the worker thread that calls it: the
/// command through the shell `program` with `args`, stdin closed and the
/// two streams read at the same time, the first [`JOB_STREAM_CAP`] bytes
/// of each kept and the rest read and dropped, so a command writing to
/// both never blocks on a full pipe. Past `limit` the command is killed
/// and the result says so. The job stands in the `registry` from its
/// start to its end, so a shutdown can end it meanwhile, and its entry
/// goes with its end, a timeout's included. A job that cannot start, or
/// whose status would not read, is the `-1` shape (`exit_code` of -1, an
/// empty `stdout`, the error in `stderr`, `timed_out` of false) at
/// exactly one line, so its event still arrives and a handler waiting on
/// it never waits for good. Its own function over program and arguments,
/// so a test can pass a shell path that does not exist.
fn run_job(
    id: u32,
    program: &str,
    args: &[&str],
    command: &str,
    limit: Duration,
    events: &Sender<HostEvent>,
    registry: &JobRegistry,
) -> JobResult {
    let started = match spawn_job(program, args, command) {
        Ok(started) => started,
        Err(err) => return unfinished(id, "could not start", &err, events),
    };
    register_job(registry, id, &started.child);
    let ended = supervise_job(&started, limit);
    unregister_job(registry, id);
    // The readers end when every writer closed: the command's own end,
    // or the group's.
    let stdout = stream_text(started.stdout);
    let stderr = stream_text(started.stderr);
    match ended {
        Ok((status, timed_out)) => JobResult {
            id,
            exit_code: status.code().unwrap_or(-1),
            stdout,
            stderr,
            timed_out,
        },
        Err(err) => unfinished(id, "would not finish", &err, events),
    }
}

/// The `-1` shape of a job that got no status to report, at the one line
/// that says what went wrong.
fn unfinished(id: u32, what: &str, err: &std::io::Error, events: &Sender<HostEvent>) -> JobResult {
    log(events, format!("job {id} {what}: {err}"));
    JobResult {
        id,
        exit_code: -1,
        stdout: String::new(),
        stderr: err.to_string(),
        timed_out: false,
    }
}

/// Wait for a started job to end, asking its child every [`JOB_POLL`]
/// until it has. Past `limit` the job is killed and reaped, and the
/// answer says it timed out. The child's lock is held for one question at
/// a time, so a shutdown's kill takes it between two. The error is a
/// question that could not be answered: the job is killed and reaped all
/// the same, so no command outlives it.
fn supervise_job(started: &SpawnedJob, limit: Duration) -> std::io::Result<(ExitStatus, bool)> {
    let deadline = Instant::now() + limit;
    loop {
        let asked = lock_child(&started.child).try_wait();
        match asked {
            Ok(Some(status)) => return Ok((status, false)),
            Ok(None) if Instant::now() < deadline => thread::sleep(JOB_POLL),
            Ok(None) => {
                let mut child = lock_child(&started.child);
                kill_job(&mut child);
                return child.wait().map(|status| (status, true));
            }
            Err(err) => {
                // The question itself failed: end what was started all
                // the same, so no command outlives its job.
                let mut child = lock_child(&started.child);
                kill_job(&mut child);
                let _ = child.wait();
                return Err(err);
            }
        }
    }
}

/// Read one of a job's streams on its own thread: the first
/// [`JOB_STREAM_CAP`] bytes are kept and the rest is read and dropped,
/// so the command never blocks on a full pipe. Answers `None` when there
/// was no pipe to read (std's shape for a stream the shell was asked
/// for), and otherwise the thread gathering it.
fn drain(stream: Option<impl io::Read + Send + 'static>) -> Option<thread::JoinHandle<Vec<u8>>> {
    let mut stream = stream?;
    Some(thread::spawn(move || {
        let mut kept = Vec::new();
        // A read that fails keeps what it had: the stream is the
        // command's, and the command is gone.
        let mut head = io::Read::take(&mut stream, JOB_STREAM_CAP as u64);
        let _ = io::Read::read_to_end(&mut head, &mut kept);
        let _ = io::copy(&mut stream, &mut io::sink());
        kept
    }))
}

/// One stream's gathered text: what its reader kept, decoded lossy, and
/// never more than [`JOB_STREAM_CAP`] bytes, so a character the cap
/// split is left out whole. A reader that is missing, or that ended by
/// panicking, gathered nothing.
fn stream_text(reader: Option<thread::JoinHandle<Vec<u8>>>) -> String {
    let Some(reader) = reader else {
        return String::new();
    };
    let kept = reader.join().unwrap_or_default();
    let mut text = String::from_utf8_lossy(&kept).into_owned();
    if text.len() > JOB_STREAM_CAP {
        let mut end = JOB_STREAM_CAP;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

/// End a running job's command. On Unix the command leads a process
/// group of its own and the whole group is signalled, so the children it
/// started end with it; on Windows the child alone is, a limit the docs
/// state. A signal that fails (the group already gone) is an outcome
/// this path accepts: the reap that follows is what counts, at the
/// deadline the runner's own.
#[cfg(unix)]
fn kill_job(child: &mut Child) {
    let Ok(pid) = i32::try_from(child.id()) else {
        return;
    };
    // SAFETY: `kill` reads no memory; it delivers a signal to one
    // process group, the negative id says which. The group is the one
    // `spawn_job` gave the job's own child to lead, and nothing else was
    // ever put in it. At the deadline the child is not reaped yet. At an
    // end, the loop's exit or the owner's drop, the registry holds a job
    // until its runner has reaped it, so the id can have been handed on
    // only in the moment between that reap and the removal: the best
    // effort the spec names.
    unsafe {
        libc::kill(-pid, libc::SIGKILL);
    }
}

#[cfg(windows)]
fn kill_job(child: &mut Child) {
    let _ = child.kill();
}

/// The startup budget the `on_startup_finished` activation measures
/// against: VS Code's measured 50 ms.
const STARTUP_WINDOW_MS: u64 = 50;

/// How often the deferred activation's poll wakes while waiting for
/// the idle window: small enough that the deferral lands promptly
/// after the queue drains, large enough that the wake is noise. The
/// poll lives only between the deferred mark and the activation —
/// after it the loop returns to a blocking recv.
const IDLE_POLL: Duration = Duration::from_millis(25);

/// The right rail's container word: the rail a view's `container` names to
/// seat at the drawer's right edge.
pub const RIGHT_RAIL: &str = "right-rail";

/// The left rail's container word: the second edge rail, seated at the
/// drawer's left edge behind `left_rail_enabled`.
pub const LEFT_RAIL: &str = "left-rail";

/// The edge rail a panel view seats on: a view's `container` word, typed.
/// The author's word decides the rail, and the registry's row carries that
/// word, so the seat is read off it ([`PanelSeat::of`]) and never stored
/// beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelSeat {
    RightRail,
    LeftRail,
}

impl PanelSeat {
    /// The rail `container` names. `None` for every other word: the
    /// strip's, a band's id, or one the port refuses.
    pub fn of(container: &str) -> Option<Self> {
        if container == RIGHT_RAIL {
            Some(Self::RightRail)
        } else if container == LEFT_RAIL {
            Some(Self::LeftRail)
        } else {
            None
        }
    }

    /// The rail's container word, as a view registers with it and the
    /// registry's row carries it.
    pub fn word(self) -> &'static str {
        match self {
            Self::RightRail => RIGHT_RAIL,
            Self::LeftRail => LEFT_RAIL,
        }
    }
}

/// One registered panel view's sync row: the view's id, its section title,
/// and the container it is seated in, which is the rail's word, the
/// strip's, or a band's id. One id holds one seat across them all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelViewRow {
    pub id: String,
    pub title: String,
    pub container: String,
    /// The Panel the view named at its registration: `None` when it named
    /// none, or sits outside the rail.
    pub panel: Option<String>,
    /// The plugin that registered the view: the dispatching plugin
    /// on the frame, which is the load stamp while a script loads.
    /// `None` for a view registered under no plugin.
    pub plugin: Option<String>,
}

impl PanelViewRow {
    /// The edge rail the view seats on: `None` for a view seated in the
    /// strip or a band.
    pub fn seat(&self) -> Option<PanelSeat> {
        PanelSeat::of(&self.container)
    }
}

/// One panel view's answer off the host: the asked view's id and its parsed
/// content. `None` is a nil, the hide-this-round decision. A raising or
/// unusable answer omits its id, so the rail keeps that view's prior
/// content.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelAnswerRow {
    pub id: String,
    pub content: Option<crate::core::slots::PanelContent>,
}

/// One call of the `dropterm.panels` table: what the script asked the shell
/// to do with a Panel. The shell applies it through the path the user's own
/// controls take, so nothing is decided twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelCall {
    /// Perform the Panel's declared act, with `reveal`'s fallback.
    Open,
    /// Pop the Panel out, whatever the declared act.
    Float,
    /// Return the Panel to the rail.
    Dock,
}

impl PanelCall {
    /// The call's name, as Lua spells it and the log lines carry it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Float => "float",
            Self::Dock => "dock",
        }
    }
}

/// Where a plugin suggests its Panel first opens: `x`, `y`, `width`, and
/// `height` in pixels, as the port read them. A first-open default: it
/// applies only while the state file holds nothing for the Panel, and the
/// clamp is the shell's, which alone knows the drop-down's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelSuggestion {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// One observation out of the host thread. The query surfaces' replies and
/// reports join as new arms with the modules that ask for them, and the
/// vocabulary stays closed as `HostCommand`'s does.
#[derive(Debug)]
pub enum HostEvent {
    /// One `dropterm:` evidence line: host up, each script loaded,
    /// each error with its file, each script's forwarded `print`.
    Log(String),
    /// A script pulled its own refresh: [`STATUS_REFRESH_EVENT`],
    /// translated, never dispatched, into this outbound request. The tick
    /// drains it into the rail's re-ask.
    SegmentsDirty,
    /// Every due tab's answers to one [`HostCommand::QueryTabTitles`],
    /// matched by token: `Some` is the provider's title, the empty string
    /// honored verbatim; `None` a nil, the default-title fallback. A tab
    /// the provider raised on is absent (its prior title keeps rendering),
    /// a raising trip costs one line, and `stale` marks a trip that
    /// outlived the soft bound, which the drain drops whole.
    TabTitles {
        token: u64,
        stale: bool,
        values: Vec<TabTitleValue>,
    },
    /// The tab-title provider seat's truth at every load/reload, one report
    /// at every registry change: `true` when a `dropterm.tab_title` handler
    /// stands, `false` after a reload into none (the asking side keeps its
    /// prior titles across the gap and stops asking).
    TabTitleProvider { present: bool },
    /// Every asked tab's decoration off one [`HostCommand::QueryTabChips`],
    /// matched by token: `Some` is the decoration the sources' answers
    /// merged, the later registration's key standing on a clash, and `None`
    /// is none (no source set a key: the entry was absent, nil, empty,
    /// malformed, or its source raised), which clears. A tab no source was
    /// asked about, its scope admitting none of them, is absent and keeps
    /// its prior. A raising source costs one line and lands nothing of its
    /// own, and `stale` marks a trip that outlived the soft bound: the
    /// drain drops the whole reply.
    TabChips {
        token: u64,
        stale: bool,
        values: Vec<TabChipValue>,
    },
    /// The decoration seat's report at every load/reload: the owners of
    /// every `dropterm.tab_chips` source, in registration order, which is
    /// the walk's order, so another order is another merge; `None` for an
    /// entry no loader stamped, and empty after a reload into none. The
    /// shell keeps the last list: an empty one closes the asking gate, the
    /// same non-empty one again is no arrival, and a different one arms one
    /// whole-list re-ask.
    TabChipsProvider { sources: Vec<Option<String>> },
    /// The tab rows seat's truth at every load/reload: `true` when a
    /// `dropterm.tab_rows` handler stands, `false` after a reload into
    /// none.
    TabRowsProvider { present: bool },
    /// Every tab's content off one [`HostCommand::QueryTabRows`], matched
    /// by token: `None` is the app's own tab (the entry was absent, nil, or
    /// empty), `Some` the class, the wrap choice, and the rows. A tab whose
    /// entry the source malformed is absent (its prior content keeps), a
    /// raising trip costs one line and lands nothing, and `stale` marks a
    /// trip that outlived the soft bound: the drain drops the whole reply.
    TabRows {
        token: u64,
        stale: bool,
        values: Vec<TabRowValue>,
    },
    /// One `dropterm.tabs` verb the port took: the call answered `true`,
    /// and the shell applies it through the path the strip's own callback
    /// takes. A refusal only the shell can know (a tab gone since the
    /// mirror's last push, a pinned tab's move) is said there, at one line.
    TabVerb(TabVerb),
    /// The live script-command set, in registration order, at every
    /// load/reload, one report at every registry change, for the keybind
    /// editor's runtime rows: name, description, and the owning plugin (the
    /// handlers stay host-side; the shell never calls them itself). The
    /// empty set is a report too: a reload into no commands clears the row
    /// set with it, while any persisted `script/<name>` bindings stay in
    /// the file, inert.
    CommandsSync { commands: Vec<CommandRow> },
    /// One `dropterm.styles(rules)` call: the caller's whole runtime sheet,
    /// parsed host-side by the shared validator: one report replaces that
    /// plugin's sheet whole.
    StylesSync {
        plugin: String,
        rules: Vec<crate::core::style_engine::Rule>,
    },
    /// The interpreter's birth (every generation, including the first):
    /// every runtime sheet is dead with the interpreter that held it, so
    /// the shell drops all runtime sheets, manifest sheets standing. One
    /// marker per generation, before any script loads.
    StylesReset,
    /// One `dropterm.send_text` request: fire-and-forget the other way. The
    /// tick drain writes the bytes to the named pane's PTY as raw input
    /// (the typed-input path, no bracketed paste), and a dead tab drops
    /// with one line. The tab is the handler's ctx tab: the pane the
    /// command was invoked on, or the event's own tab for a bus handler.
    SendText {
        /// The destination pane's id.
        tab: u32,
        /// The exact bytes the script asked for, verbatim.
        text: String,
    },
    /// The live panel-view set, one report at every registry change, for
    /// the rail's titled sections: one row per registered view, id + title,
    /// in registration order; empty after a reload into an empty dir (the
    /// rail clears with it).
    PanelViewsSync { views: Vec<PanelViewRow> },
    /// Every due view's answers to one [`HostCommand::PanelAsk`], matched
    /// by token: `Some` is the parsed content; `None` a nil, the
    /// hide-this-round decision. A view the handler raised on is absent
    /// (its prior content keeps rendering), a raising trip costs one line,
    /// and `stale` marks a trip that outlived the soft bound, which the
    /// drain drops whole.
    PanelAnswer {
        token: u64,
        stale: bool,
        values: Vec<PanelAnswerRow>,
    },
    /// One `dropterm.dialog` request: the script opens a modal,
    /// fire-and-forget the other way, and the drain mounts it and presses
    /// return over [`SLOT_EVENT`]. The spec was validated at the port, so a
    /// bad shape never reaches this arm. A second request replaces the
    /// first, under the shell's one-live-seat rule.
    OpenDialog {
        /// The validated spec, whole.
        spec: crate::core::slots::DialogSpec,
    },
    /// One `dropterm.output(name)` call: the calling plugin reached for a
    /// channel. Fire-and-forget, and the drain gives it a rail seat on
    /// first creation only. The name is a slug, validated at the port; the
    /// plugin is the frame's stamp, so a handler's channel is its own
    /// plugin's.
    OutputOpen {
        /// The plugin that called — the dispatching handler's owner.
        plugin: String,
        /// The channel's slug — its section's title.
        name: String,
        /// The Panel the call named for the channel: `None` when the call
        /// named none. Sent on every successful call, so the latest call
        /// sets the channel's Panel.
        panel: Option<String>,
    },
    /// One `:line(text)` call on a channel handle: a line for the named
    /// channel, already capped at the port. The identity is the handle's
    /// own, fixed at the open.
    OutputLine {
        /// The plugin that opened the channel.
        plugin: String,
        /// The channel's slug.
        name: String,
        /// The line's text, verbatim up to the byte cap.
        text: String,
    },
    /// One `:clear()` call on a channel handle: the named channel empties;
    /// its seat stands.
    OutputClear {
        /// The plugin that opened the channel.
        plugin: String,
        /// The channel's slug.
        name: String,
    },
    /// One `dropterm.panels` call the port took: the call answered `true`,
    /// and the shell applies it through the path the user's own controls
    /// take, the palette row's and the buttons'. A refusal only the shell
    /// can know (a Panel gone since the mirror's last push) is said there,
    /// at one line.
    PanelVerb {
        /// The call the script made.
        call: PanelCall,
        /// The Panel it named, a slug.
        panel: String,
        /// Where the plugin suggested the Panel first opens: `None`
        /// when it suggested nothing, or suggested a malformed table
        /// (said at one line). The shell applies it only on an
        /// opening, while its state file holds nothing for the Panel.
        bounds: Option<PanelSuggestion>,
    },
    /// The script progress seat's whole item: one report on every change,
    /// and `None` at every interpreter birth beside
    /// [`HostEvent::StylesReset`], so a chip never outlives the interpreter
    /// that opened it. The shell mirrors it and never computes progress of
    /// its own.
    Progress {
        /// The item now standing, or `None` when the seat is empty.
        item: Option<ProgressItem>,
    },
    /// The [`HostCommand::LinkOpen`] chain's one answer, matched by token:
    /// `Claimed` or `Warn` settles the open, `Pass` hands it to the shell's
    /// floor. `stale` marks a trip that outlived the soft bound, which the
    /// drain drops whole.
    LinkAnswer {
        /// The ask's match key.
        token: u64,
        /// What the chain decided.
        answer: LinkAnswer,
        /// Whether the trip outlived the soft bound.
        stale: bool,
    },
    /// One `dropterm.open_url(url, opts)` request: fire-and-forget the
    /// other way, the drain opening the address through the shell's opener,
    /// and a refusal is said there, at one line. The shape was validated at
    /// the port, so a bad one never reaches this arm.
    OpenUrl {
        /// The address to open, verbatim.
        url: String,
        /// Whether the shell hides once the address opened: the
        /// script's `opts.hide`, `false` when the call gave none.
        hide: bool,
    },
    /// One `dropterm.hide()` request: the drain rides the hide funnel the
    /// user's own hide takes. The call takes no argument, so nothing is
    /// validated.
    Hide,
    /// One `dropterm.run(name, opts)` request: the drain runs the palette
    /// row of that id on the tab through the one place a row runs by id.
    /// `tab` is the ctx tab; a call with none is dropped at the port, with
    /// one line. `args` are the options table's (`opts.args`, every value a
    /// string), empty when the call gave none (dropterm-scheme spec).
    RunRow {
        /// The tab the dispatch ran on: the row's target.
        tab: u32,
        /// The palette row's id, verbatim.
        name: String,
        /// The row's arguments from the options table, empty when the call
        /// gave none.
        args: Vec<(String, String)>,
    },
}

/// The pre-spawn halves of both channels, waiting inside the gate
/// for the first `send` to hand them to the host thread.
type DormantChannels = Option<(Receiver<HostCommand>, Sender<HostEvent>)>;

/// The rail fields' newest-text slots: per (view, field) the text of the
/// change whose wake stands queued, and no entry when none does. The UI
/// thread writes a slot before it sends the wake and replaces its text
/// while the wake stands; the host thread takes the slot when it serves the
/// wake. So one change per field is ever queued, and each dispatch reads
/// the newest text at its start. Plain data: a poisoned lock is recovered
/// here, never carried into the UI thread.
type InputSlots = std::collections::HashMap<(String, String), String>;

fn lock_slots(slots: &Arc<Mutex<InputSlots>>) -> std::sync::MutexGuard<'_, InputSlots> {
    slots
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The Lua host handle. Construction is free, channels and nothing else,
/// and the first [`LuaHost::send`] materializes the thread: no command, no
/// thread, no scan, no log. The shell is its one owner. The thread
/// outlives the handle: it holds a command sender of its own (the inlet
/// a job's result posts back through, `spawn_from_gate`), so the handle's
/// drop leaves the channel open and the thread parked on its next
/// command until the process exits. The jobs still running are the
/// handle's from construction, and its drop ends them: the app's exit.
pub struct LuaHost {
    /// The plugins dir the first scan (and every future reload) reads: one
    /// plugin dir per child, the dir-per-plugin layout.
    plugins_dir: PathBuf,
    /// The plugins the binary ships inside itself, which every load puts in
    /// front of the dir's scan. Empty for a host built over a dir alone.
    embedded: &'static [crate::core::plugins_manifest::EmbeddedPlugin],
    /// The gate: the channel halves sit here until the first `send` takes
    /// them (never replaces them); `None` is the spawned marker. Arc-shared
    /// with the dir watcher so its feed can stay dormant-preserving.
    dormant: Arc<Mutex<DormantChannels>>,
    /// The command inlet for the host thread's life.
    commands: Mutex<Sender<HostCommand>>,
    /// The host's outbound stream, drained without blocking by
    /// [`LuaHost::try_event`] on the shell's tick.
    events: Receiver<HostEvent>,
    /// The rail fields' newest-text slots, the one state the UI thread and
    /// the host thread share beyond the two channels.
    panel_inputs: Arc<Mutex<InputSlots>>,
    /// The clipboard watch's owner: `None` until
    /// [`LuaHost::watch_clipboard`] arms it, so no construction reaches the
    /// live session.
    clipboard: Option<ClipboardWatcher>,
    /// Every job still running, the registry from construction: the host
    /// thread's table and every worker enter their jobs into it, and
    /// dropping the host ends what stands (plugin-jobs spec).
    jobs: JobRegistry,
}

impl LuaHost {
    /// Build the host handle over `plugins_dir`. Nothing spawns, nothing
    /// scans, nothing logs, so boot stays byte-identical to a no-plugins
    /// run until the first command arrives.
    pub fn new(plugins_dir: impl Into<PathBuf>) -> Self {
        let (commands, command_rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        Self {
            plugins_dir: plugins_dir.into(),
            embedded: &[],
            dormant: Arc::new(Mutex::new(Some((command_rx, event_tx)))),
            commands: Mutex::new(commands),
            events,
            panel_inputs: Arc::new(Mutex::new(InputSlots::new())),
            clipboard: None,
            jobs: JobRegistry::default(),
        }
    }

    /// Build the host over `plugins_dir`, carrying the binary's embedded
    /// plugins: each loads first at every load, its script read from
    /// memory. `boot` builds the app's host this way. Lazy as `new` is.
    pub fn with_embedded(
        plugins_dir: impl Into<PathBuf>,
        embedded: &'static [crate::core::plugins_manifest::EmbeddedPlugin],
    ) -> Self {
        let mut host = Self::new(plugins_dir);
        host.embedded = embedded;
        host
    }

    /// The embedded plugins the host carries: the shell reads them back to
    /// merge into its own scans.
    pub fn embedded(&self) -> &'static [crate::core::plugins_manifest::EmbeddedPlugin] {
        self.embedded
    }

    /// Offer one rail field's text to the host. A change keeps its newest
    /// text in the field's slot and wakes the host only when no change of
    /// that field stands queued, so a burst behind a slow handler is one
    /// pending change; an Enter always sends, its text riding the command.
    /// Fire-and-forget like [`Self::send`], which it rides: the first call
    /// spawns the host.
    pub fn panel_input(&self, view: &str, field: &str, text: impl Into<String>, enter: bool) {
        let text = text.into();
        let key = (view.to_owned(), field.to_owned());
        if enter {
            self.send(HostCommand::PanelInput {
                view: view.to_owned(),
                field: field.to_owned(),
                submit: Some(text),
            });
            return;
        }
        let wake = {
            let mut slots = lock_slots(&self.panel_inputs);
            match slots.entry(key) {
                std::collections::hash_map::Entry::Occupied(slot) => {
                    slot.into_mut().clone_from(&text);
                    false
                }
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(text);
                    true
                }
            }
        };
        if wake {
            self.send(HostCommand::PanelInput {
                view: view.to_owned(),
                field: field.to_owned(),
                submit: None,
            });
        }
    }

    /// A chip's press in a band: reaches the view's owning plugin alone, as
    /// `chip:press`.
    pub fn panel_chip(&self, view: &str, chip: &str) {
        self.send(HostCommand::PanelChip {
            view: view.to_owned(),
            chip: chip.to_owned(),
        });
    }

    /// A chip's press inside a tab row: reaches the plugin holding the
    /// `dropterm.tab_rows` seat alone, as `chip:press` with the tab's id.
    pub fn tab_chip(&self, tab: u32, chip: &str) {
        self.send(HostCommand::TabChip {
            tab,
            chip: chip.to_owned(),
        });
    }

    /// Arm the clipboard watch: the owner is built over `sessions`, a
    /// watch's lines print as the host's own lines do, and a change the
    /// watch reads rides the handle's inlet as
    /// [`HostCommand::ClipboardChange`], the host's first work item when
    /// none came before. `run` passes
    /// [`crate::core::clipboard::data_control_sessions`] and nothing else
    /// may; a test passes a fake.
    pub fn watch_clipboard(&mut self, sessions: SessionFactory) {
        let handle = self.handle();
        self.clipboard = Some(ClipboardWatcher::new(
            sessions,
            Arc::new(move |out| match out {
                WatchOut::Line(line) => println!("dropterm: plugins: {line}"),
                WatchOut::Change(text) => handle.clipboard_change(text),
            }),
        ));
    }

    /// Feed the clipboard watch the permitted set: the shell calls it after
    /// each of its scans, so the watch stands while any scanned plugin
    /// declares `clipboard-watch`. A no-op while unarmed.
    pub fn clipboard_watch_permitted(&self, permitted: &BTreeSet<String>) {
        if let Some(watch) = &self.clipboard {
            watch.reconcile(permitted);
        }
    }

    /// Deliver one command, spawning the host first if it has never been
    /// spawned. Never blocks on the answer: the command crosses the channel
    /// and control returns. A host that is gone costs the one line and
    /// nothing else.
    pub fn send(&self, command: HostCommand) {
        if !self.try_send(command) {
            // The host thread is gone (spawn failure or a panic) and
            // the channel that would carry the word died with it.
            println!("dropterm: plugins: host thread is gone; command dropped");
        }
    }

    /// [`Self::send`]'s delivery with its outcome: `true` once the command
    /// crossed, `false` when the host thread is gone (a spawn failure or a
    /// panic took the channel with it). A caller with a floor under the
    /// host — the shell's link open (link-open) — runs the floor at once
    /// instead of waiting on an answer that cannot come.
    pub fn try_send(&self, command: HostCommand) -> bool {
        self.spawn_if_dormant();
        self.commands
            .lock()
            .expect("the lua host gate is only contended briefly")
            .send(command)
            .is_ok()
    }

    /// A host whose thread is gone before it was ever asked: the gate
    /// spent and the inlet closed, so [`Self::try_send`] answers `false`
    /// for every command and [`Self::try_event`] reads nothing, forever.
    /// Only a headless test builds one, to stand a dead host in for the
    /// live one (the shell's link-open pins); no runtime path calls it,
    /// and it is kept out of the docs.
    #[doc(hidden)]
    pub fn dead() -> Self {
        let (commands, _) = mpsc::channel();
        let (_, events) = mpsc::channel();
        Self {
            plugins_dir: PathBuf::new(),
            embedded: &[],
            dormant: Arc::new(Mutex::new(None)),
            commands: Mutex::new(commands),
            events,
            panel_inputs: Arc::new(Mutex::new(InputSlots::new())),
            clipboard: None,
            jobs: JobRegistry::default(),
        }
    }

    /// Drain one outbound event without blocking; the shell's tick calls
    /// this in a loop beside `tray_actions`/`pane_signals`. An empty or
    /// dead channel reads as no event: the drain never waits, so no
    /// foreign-thread wake can ever reach the UI.
    pub fn try_event(&self) -> Option<HostEvent> {
        self.events.try_recv().ok()
    }

    /// Whether the first command has materialized the host thread.
    pub fn spawned(&self) -> bool {
        self.dormant
            .lock()
            .expect("the lua host gate is only contended briefly")
            .is_none()
    }

    /// The plugins dir this host scans, the shell's gate for its boot
    /// query: a dir that stood at launch is the feature's signal; one that
    /// appears mid-run is the next launch's, the watcher's own rule.
    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    /// Materialize the host thread if it never has been: the first
    /// command pays the interpreter. Taking the dormant halves under
    /// the lock makes the first caller the only spawner.
    fn spawn_if_dormant(&self) {
        let commands = self
            .commands
            .lock()
            .expect("the lua host gate is only contended briefly");
        spawn_from_gate(
            &self.dormant,
            &self.plugins_dir,
            &self.panel_inputs,
            self.embedded,
            &commands,
            &self.jobs,
        );
    }

    /// The pane-side inlet: the command half without the outbound stream.
    /// The shell keeps the drain on its tick, so a handle can only speak to
    /// the host, never read its answers. The dir-gate lives at the handoff:
    /// the shell clones this only when the plugins dir stood at boot.
    pub fn handle(&self) -> LuaHostHandle {
        LuaHostHandle {
            dormant: Arc::clone(&self.dormant),
            commands: self
                .commands
                .lock()
                .expect("the lua host gate is only contended briefly")
                .clone(),
            plugins_dir: self.plugins_dir.clone(),
            embedded: self.embedded,
            panel_inputs: Arc::clone(&self.panel_inputs),
            jobs: Arc::clone(&self.jobs),
        }
    }

    /// Watch the plugins dir recursively, since scripts sit one level down
    /// (`plugins/<id>/plugin.lua`) and a flat watch would miss every script
    /// edit, and queue a [`HostCommand::Reload`] on each content-changing
    /// event. The watcher feeds the host's command channel, never the UI's
    /// event channel, and pings `shell_wake` beside it, the shell's
    /// manifest rescan's own signal (the advertising rows re-merge at the
    /// same reload). A dir event is a first work item, so the wake spawns
    /// the host if it has never spawned; the owning wake's scan is the
    /// load, with no duplicate beside it. Returns the watcher guard
    /// (dropping it stops watching). A dir that does not exist is the
    /// silent first-run norm and returns `None`; any other failure costs
    /// one line.
    pub fn watch_plugins_dir(&self, shell_wake: Sender<()>) -> Option<notify::RecommendedWatcher> {
        let commands = self
            .commands
            .lock()
            .expect("the lua host gate is only contended briefly")
            .clone();
        let dormant = Arc::clone(&self.dormant);
        let plugins_dir = self.plugins_dir.clone();
        let panel_inputs = Arc::clone(&self.panel_inputs);
        let jobs = Arc::clone(&self.jobs);
        let embedded = self.embedded;
        let mut watcher =
            match notify::recommended_watcher(move |event: Result<notify::Event, notify::Error>| {
                // Only content-changing events reload. notify's inotify
                // mask includes OPEN, so the host's own scan (one read_dir
                // plus a read_to_string per script) would feed itself a
                // Reload per read and loop forever. Reads are Access
                // events; writes, drops, and removals are
                // Create/Modify/Remove.
                let changes_content = match event {
                    Ok(event) => matches!(
                        event.kind,
                        notify::EventKind::Create(_)
                            | notify::EventKind::Modify(_)
                            | notify::EventKind::Remove(_)
                    ),
                    Err(_) => false, // a watcher error is not a change; the next real event reloads
                };
                if changes_content {
                    spawn_from_gate(
                        &dormant,
                        &plugins_dir,
                        &panel_inputs,
                        embedded,
                        &commands,
                        &jobs,
                    );
                    let _ = commands.send(HostCommand::Reload);
                    let _ = shell_wake.send(());
                }
            }) {
                Ok(watcher) => watcher,
                Err(err) => {
                    println!("dropterm: plugins: watcher failed: {err:?}");
                    return None;
                }
            };
        match watcher.watch(&self.plugins_dir, notify::RecursiveMode::Recursive) {
            Ok(()) => Some(watcher),
            Err(err) => {
                if matches!(
                    &err.kind,
                    notify::ErrorKind::Io(io_err) if io_err.kind() == io::ErrorKind::NotFound
                ) {
                    return None;
                }
                println!("dropterm: plugins: watch failed: {err:?}");
                None
            }
        }
    }
}

/// The owner's exit ends what still runs (plugin-jobs spec, best effort;
/// the owner's ruling of 2026-12-08). The registry is the host's from its
/// construction, so the jobs that stand when the shell drops it, the
/// app's own exit, end here: one kill call a job, no wait for a reap,
/// which is each runner's own. One line says how many, on stdout: the
/// outbound channel's reading end is a field of this struct, and nothing
/// drains it any more. A raw write over `println!`, since a panic inside
/// `drop` at the app's exit would cost more than a line nobody reads.
impl Drop for LuaHost {
    fn drop(&mut self) {
        use std::io::Write;
        let ended = end_running_jobs(&self.jobs);
        if ended == 0 {
            return;
        }
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "dropterm: plugins: {}", job_shutdown_line(ended));
    }
}

/// Take the dormant channel halves and spawn the host thread, the shared
/// spawner for the first [`LuaHost::send`] and the watcher's wake, both of
/// them first work items. A no-op once spawned: the gate is spent.
/// `inlet` is the command sender, which the host hands a job's worker so
/// its result can post back, and `jobs` the owner's registry, which the
/// host's job table enters its jobs into.
fn spawn_from_gate(
    dormant: &Arc<Mutex<DormantChannels>>,
    plugins_dir: &Path,
    panel_inputs: &Arc<Mutex<InputSlots>>,
    embedded: &'static [crate::core::plugins_manifest::EmbeddedPlugin],
    inlet: &Sender<HostCommand>,
    jobs: &JobRegistry,
) {
    let Some((commands, events)) = dormant
        .lock()
        .expect("the lua host gate is only contended briefly")
        .take()
    else {
        return;
    };
    let plugins_dir = plugins_dir.to_owned();
    let panel_inputs = Arc::clone(panel_inputs);
    let inlet = inlet.clone();
    let jobs = Arc::clone(jobs);
    let spawned = thread::Builder::new()
        .name("dropterm-lua-host".to_owned())
        .spawn(move || {
            host_thread(
                &plugins_dir,
                &commands,
                &events,
                &panel_inputs,
                embedded,
                &inlet,
                jobs,
            );
        });
    if let Err(err) = spawned {
        println!("dropterm: plugins: host thread failed to spawn: {err}");
    }
}

/// The pane-side half of [`LuaHost`]: the command inlet every pane forwards
/// terminal events through, without the outbound stream. The shell keeps
/// [`LuaHost::try_event`] on its tick, so a handle speaks to the host and
/// never reads it. Clone-cheap and shared freely; the quiet-by-default gate
/// lives at the handoff, where the shell clones one only when the plugins
/// dir stood at boot. A pane holding no handle cannot send, so a no-plugins
/// session's channel never materializes.
#[derive(Clone)]
pub struct LuaHostHandle {
    /// The gate the first send takes: a handle's first command can be the
    /// host's spawning work item.
    dormant: Arc<Mutex<DormantChannels>>,
    /// The command inlet, a clone of the owner's.
    commands: Sender<HostCommand>,
    /// The dir the first send's scan reads.
    plugins_dir: PathBuf,
    /// The embedded plugins the first send's load puts first, the owner's
    /// list.
    embedded: &'static [crate::core::plugins_manifest::EmbeddedPlugin],
    /// The rail fields' newest-text slots, for the spawning wake.
    panel_inputs: Arc<Mutex<InputSlots>>,
    /// The owner's job registry, for the same spawning.
    jobs: JobRegistry,
}

impl LuaHostHandle {
    /// Deliver one event to every handler registered under it,
    /// fire-and-forget, spawning the host first if this is the channel's
    /// first command. The send is the work item; the caller never waits on
    /// an answer.
    pub fn emit(&self, event: &str, payload: serde_json::Value) {
        self.send(HostCommand::Emit {
            event: event.to_owned(),
            payload,
        });
    }

    /// Deliver one clipboard change: the watch's change enters the inlet as
    /// every event does.
    pub(crate) fn clipboard_change(&self, text: String) {
        self.send(HostCommand::ClipboardChange { text });
    }

    /// The inlet's send, `emit`'s own: the command crosses, spawning
    /// the host first when it is the channel's first.
    fn send(&self, command: HostCommand) {
        spawn_from_gate(
            &self.dormant,
            &self.plugins_dir,
            &self.panel_inputs,
            self.embedded,
            &self.commands,
            &self.jobs,
        );
        let alive = self.commands.send(command).is_ok();
        if !alive {
            // The host thread is gone and the channel that would carry the
            // word died with it; the same one line [`LuaHost::send`] pays.
            println!("dropterm: plugins: host thread is gone; command dropped");
        }
    }
}

/// One `dropterm:` evidence line onto the outbound channel. A send
/// failure means the drain side is gone (shutdown); panicking a host
/// thread over a log line would be worse.
fn log(events: &Sender<HostEvent>, text: impl fmt::Display) {
    let _ = events.send(HostEvent::Log(format!("dropterm: plugins: {text}")));
}

#[cfg(test)]
mod tests;
