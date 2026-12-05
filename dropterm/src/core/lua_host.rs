// SPDX-License-Identifier: GPL-3.0-only

//! The Tier-1 Lua runtime every scriptable surface stands on
//! (lua-host spec, the plugins initiative's foundation): one
//! dedicated host thread owning one mlua interpreter for its life,
//! speaking `std::sync::mpsc` both ways — commands in, `dropterm:`
//! log lines out. The UI thread never executes Lua and never blocks
//! on the host (the pty-test-gate divergence from `WezTerm`'s GUI-thread
//! Lua is this module's reason to exist), and no tokio channel crosses
//! the bridge, so no foreign-thread waker can reach the foreground
//! executor's pump.
//!
//! Inside scripts, `require('dropterm')` yields the bus port:
//! `dropterm.on(event, handler)` registers into a registry table
//! (`WezTerm`'s design) and `dropterm.emit(event, payload)` dispatches
//! to every handler registered for that event — script-to-script on
//! the host thread. Host-side delivery arrives as
//! [`HostCommand::Emit`] on the same dispatch path (`event-hooks`
//! later). Scripts are the user's own config executing as the user:
//! the complete Lua 5.4 stdlib, no sandbox, stated plainly in the
//! docs.
//!
//! Lazy by design: constructing [`LuaHost`] builds channels and
//! nothing else — no thread, no scan, no log. The first command
//! materializes the host thread, which then scans the plugins dir
//! (flat, `.lua` files only, sorted by name) and loads each script; a
//! load error or a handler raise costs exactly one log line and never
//! takes a sibling script or the host down with it.
//!
//! The clipboard watch (clipboard-signal spec) is no construction's:
//! [`LuaHost::watch_clipboard`] installs it over a session factory,
//! and it stays inert until the shell feeds it a permitted set. Its
//! thread is the one beside the host's, and a change it reads enters
//! as [`HostCommand::ClipboardChange`] through the handle's inlet.
//!
//! The lifecycle machine (task L2): every unit of Lua work runs under
//! a soft bound and a hard cap, enforced by a debug hook that counts
//! VM instructions. Past the soft bound a dispatch is stale — one log
//! line at the moment, its eventual result discarded at the drain once
//! query surfaces exist to ask for one. Past the hard cap the
//! interpreter is torn down and recreated: registrations lost by
//! design, scripts reloaded lazily on the next command — the
//! runaway-script escape hatch. The bounds cover Lua running on the
//! host's main thread; a script blocked inside a C call (`io.read` on
//! a pipe) or spinning inside a coroutine it created executes no
//! main-thread VM instructions to trip the hook. Full trust means the
//! docs say so plainly rather than claim a sandbox.
//!
//! Hot reload (task L3): a non-recursive `notify` watch on the
//! plugins dir queues a `Reload` on the command channel — the watcher
//! never touches the UI channel and never spawns the host. A
//! `Reload` recreates the interpreter whole: fresh registrations, the
//! old ones gone with the old generation (under the registry-table
//! design a re-run file could not un-register its old handlers, so
//! the whole interpreter is the only sound reload unit), scripts
//! rescanned at once.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify::Watcher as _;

use crate::core::clipboard::{
    CLIPBOARD_CAP, ClipboardOptions, ClipboardRefusal, ClipboardTransport, ClipboardWatcher,
    DataControl, SessionFactory, WatchOut,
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

/// The soft bound every dispatch runs under (task L2): past it the
/// dispatch is stale — one log line at the moment, and the eventual
/// result, once query surfaces exist to ask, is discarded at the drain
/// so the asking surface keeps its prior value (stale-degrade, never
/// block). A constant, not a config key (spec assumption 3).
const SOFT_BOUND: Duration = Duration::from_millis(100);

/// The hard cap past which the interpreter is torn down and recreated:
/// registrations lost by design (spec assumption 7), scripts reloaded
/// lazily on the next command — the runaway-script escape hatch. One
/// log line; the host thread and the terminal never notice.
const HARD_CAP: Duration = Duration::from_secs(1);

/// How often the debug hook gets a look: every N VM instructions the
/// frame's clock is checked against the bounds. Small enough that the
/// bounds land within slack of their marks, large enough that the
/// check is noise next to the work between fires.
const HOOK_EVERY_N_INSTRUCTIONS: u32 = 2_000;

/// The reserved bus event name (status-segments spec, proposed at
/// intake): a scripted `emit` of this name never dispatches — the
/// host translates it into an outbound [`HostEvent::SegmentsDirty`]
/// the tick drains into a requery, so a segment can pull its own
/// refresh after computing new state.
pub const STATUS_REFRESH_EVENT: &str = "status-refresh";

/// The clipboard-change event name (clipboard-signal spec): delivered
/// by the host to the handlers of the plugins that declare
/// `clipboard-watch` alone. Not reserved: a scripted `emit` of the
/// name is an ordinary bus emit under the documented rule.
pub const CLIPBOARD_CHANGE_EVENT: &str = "clipboard-change";

/// The link-open event name (clickable-text spec, link-hooks Task 3):
/// the chain the host walks when a link is opened. Not reserved: a
/// scripted `emit` of the name is an ordinary bus emit, never an ask
/// — only [`HostCommand::LinkOpen`] draws a reply.
pub const LINK_OPEN_EVENT: &str = "link-open";

/// The link-hover event name (clickable-text spec, link-hooks Task
/// 4): delivered by the host to the handlers of the plugins that
/// declare `link-watch` alone, and only when the hovered link
/// changes. Not reserved: a scripted `emit` of the name is an
/// ordinary bus emit under the documented rule.
pub const LINK_HOVER_EVENT: &str = "link-hover";

/// The per-tab plugin scopes (plugin-audience): for each scoped tab,
/// the ids of the plugins allowed to reach it. A tab absent from the
/// map is on the bus. The shell computes the map and pushes it whole
/// through [`HostCommand::SetTabScopes`]; the host only honors it, at
/// every per-tab dispatch.
pub type TabScopes = BTreeMap<u32, BTreeSet<String>>;

/// One item of work for the host thread. The UI never blocks on the
/// answer: a dispatch is fire-and-forget, and a future query
/// surface's reply lands as a new [`HostEvent`] arm matched by token
/// — stale until it arrives (the soft-timeout contract, task L2).
/// The vocabulary stays closed: new commands join as new arms with
/// the module that needs them, never by widening these semantics.
pub enum HostCommand {
    /// Deliver an event to every handler registered for it —
    /// host-side injections now, scripted `emit` and `event-hooks`
    /// both riding this same path.
    Emit {
        /// The event name `dropterm.on` registered under.
        event: String,
        /// The payload, converted to a Lua value at the port via
        /// mlua's serde bridge (the spec's "payloads are Lua tables"
        /// rule).
        payload: serde_json::Value,
    },
    /// Rescan the plugins dir and reload: the dir watcher's wake on
    /// any event (task L3), recreating the interpreter whole — fresh
    /// registrations, the old ones gone with the old generation. That
    /// whole-interpreter unit is the picked reload semantics: under
    /// the registry-table design a re-run file could not un-register
    /// its old handlers, so there is no sound smaller unit.
    Reload,
    /// Ask the tab-title provider for every entry, one interpreter
    /// trip (tab-titles spec). The reply lands as
    /// [`HostEvent::TabTitles`] matched by token; a tab the provider
    /// raised on omits from the reply — the asking tab keeps its
    /// prior title — and a trip past the soft bound replies stale,
    /// dropped whole at the drain.
    QueryTabTitles {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// The due tabs: each entry's id, raw OSC 0/2 report (the
        /// empty string when unset), folder, and profile name — the
        /// `{ tab, title, cwd, profile }` ctx the provider derives
        /// from.
        tabs: Vec<TabTitleAsk>,
    },
    /// Ask every strip decoration source, once each (panel-bands
    /// decision 13, tab-chips-compose). The reply lands as
    /// [`HostEvent::TabChips`] matched by token: a tab some source was
    /// asked about gets the merged decoration or `None` (that tab
    /// clears), a tab no source may reach is omitted (it keeps its
    /// prior decoration), and any trip past the soft bound replies
    /// stale, dropped whole at the drain.
    QueryTabChips {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// Every tab's row, in strip order: the tab list's state each
        /// source reads the part of its owner's scope admits.
        tabs: Vec<TabChipsAsk>,
    },
    /// Ask the tab rows source over every tab, one interpreter trip
    /// (tab-rows spec). The reply lands as [`HostEvent::TabRows`]
    /// matched by token; a tab whose entry the source malformed omits
    /// from the reply (that tab keeps its prior content), and a trip
    /// past the soft bound replies stale, dropped whole at the drain.
    QueryTabRows {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// Every tab's row, in strip order: the tab list's state the
        /// source reads.
        tabs: Vec<TabRowsAsk>,
    },
    /// Ask every registered panel view for its content, one
    /// interpreter trip (panel-slot spec). The reply lands as
    /// [`HostEvent::PanelAnswer`] matched by token; a view the
    /// handler raised on omits from the reply — the rail keeps its
    /// prior content — and a trip past the soft bound replies stale,
    /// dropped whole at the drain.
    PanelAsk {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// The due views' ids, in registration order.
        views: Vec<String>,
        /// The status mirror (panel-bands ruling 28): the facts a view
        /// seated in a band receives beside its settings, flattened
        /// into its ctx. A rail view's ctx does not carry it.
        mirror: serde_json::Value,
    },
    /// Run one registered command's handler (script-commands spec) —
    /// fire-and-forget: no reply arm exists to wait on. The handler
    /// receives `{ tab, settings }`, plus `label` when the tab has one
    /// (tab-labels); the soft/hard bounds cover the run. An unknown
    /// name (registered then reloaded away between binding and press,
    /// or never registered) dispatches to nobody with one line. A name
    /// a lazy plugin's manifest declares activates that plugin first:
    /// the interpreter recreation loads its script, and the press
    /// re-serves on the fresh generation (the activation machine,
    /// SPEC-plugin-manifest).
    RunCommand {
        /// The command's slug — the registry key (its `script/<name>`
        /// id is the keybind file's vocabulary; the host knows names).
        name: String,
        /// The invoking tab's id — the handler's whole ctx.
        tab: u32,
    },
    /// The `RunCommand` dispatch with the menu's site beside it
    /// (context-menu-rows spec). A new arm, never a widened
    /// `RunCommand`: a palette's or a chord's ctx stays `{ tab,
    /// settings }` byte for byte, and this run's gains `selection`,
    /// `word`, and `cwd`. The lazy gate, the re-hold, and the nobody
    /// line are `RunCommand`'s own.
    RunMenuCommand {
        /// The command's slug — the menu row's `command`, the registry
        /// key.
        name: String,
        /// The invoking tab's id.
        tab: u32,
        /// What the open learned about the click, frozen into the pick.
        site: MenuSite,
    },
    /// The shell's startup mark, sent once at the first painted
    /// frame (plugin-manifest spec): `elapsed_ms` is how long boot
    /// took at the mark. At or under the 50 ms window the
    /// `on_startup_finished` plugins activate right here; past it the
    /// activation defers to the first idle window the command queue
    /// drains into (VS Code's measured rule). Only sent when the
    /// plugins dir stood at boot, so a no-plugins session keeps the
    /// quiet-by-default pin.
    StartupMark {
        /// Boot-to-first-frame milliseconds at the mark.
        elapsed_ms: u64,
    },
    /// The shell's settings push (plugin-manifest PM4): the store's
    /// current per-plugin values, sent at boot and on every settings
    /// save. The host holds them and merges the dispatching plugin's
    /// values-with-defaults into every ctx. Passive data — no load
    /// rides it; the external-edit ruling stands (the host never
    /// watches the file, the next launch reads it).
    SettingsSync {
        /// The whole store's values, keyed by plugin id.
        values: StoreValues,
    },
    /// The tab mirror's push (panel-bands decision 16): the fleet's
    /// tab ids in strip order, the carry the `dropterm.tabs` verbs
    /// check their arguments against. Passive as
    /// [`HostCommand::SettingsSync`]: the carry replaces, no load
    /// rides it, and the shell pushes it at every fleet change.
    TabsSync {
        /// The tab ids, in strip order.
        tabs: Vec<u32>,
    },
    /// The Panel mirror's push (panel-verbs spec): the ids of the
    /// Panels that stand in the shell's registry, one of the reads
    /// the `dropterm.panels` calls judge their id by. Passive as
    /// [`HostCommand::TabsSync`]: the carry replaces, no load rides
    /// it, and the shell pushes it whenever its registry changes.
    PanelsSync {
        /// The Panel ids, in the registry's row order.
        panels: Vec<String>,
    },
    /// The shell's per-tab plugin scope push (plugin-audience): for
    /// each tab it lists, the only plugins whose handlers, commands,
    /// and title or chips seat may reach that tab. The whole map
    /// replaces (the shell sends the whole truth, never a per-tab
    /// merge); a tab absent from it stands on the bus. Passive as
    /// [`HostCommand::TabsSync`]: no load rides it, and every later
    /// per-tab dispatch resolves against it. It is host-thread state,
    /// not interpreter state, so a `Reload` keeps it.
    SetTabScopes {
        /// Each scoped tab's allowed plugin ids.
        scopes: TabScopes,
    },
    /// The shell's label push (tab-labels): every labelled tab's id
    /// and label, in strip order. Passive as [`HostCommand::TabsSync`]:
    /// the carry replaces, no load rides it, and every later command
    /// run resolves its ctx tab's `label` against it. Host-thread
    /// state, so a `Reload` keeps it.
    TabLabelsSync {
        /// Each labelled tab's id and label.
        labels: Vec<(u32, TabLabel)>,
    },
    /// One rail field's event (panel-controls spec), delivered to the
    /// view's owning plugin alone. A change sends a wake with
    /// `submit: None`, its newest text waiting in the shared slot;
    /// Enter sends `submit: Some(text)`, its own text riding the
    /// command. The host reads the owner off the view's registry
    /// entry, as the ask does.
    PanelInput {
        /// The view the field paints in.
        view: String,
        /// The field's own id, the event's `element_id`.
        field: String,
        /// An Enter's text; `None` for a change's wake.
        submit: Option<String>,
    },
    /// A chip's press (panel-bands): delivered to the view's owning
    /// plugin alone, as the contract's five-key `slot-event`.
    PanelChip {
        /// The view the chip paints in.
        view: String,
        /// The chip's own id, the event's `element_id`.
        chip: String,
    },
    /// A chip's press inside a tab row (tab-rows spec): delivered to
    /// the plugin holding the `dropterm.tab_rows` seat alone, as a
    /// `slot-event` whose `slot` is the tab's id, a number.
    TabChip {
        /// The tab the chip paints in.
        tab: u32,
        /// The chip's own id, the event's `element_id`.
        chip: String,
    },
    /// The clipboard's text changed (clipboard-signal spec): delivered
    /// to the handlers of the plugins that declare `clipboard-watch`
    /// alone. `text` is what `clipboard.read()` would return, at most
    /// [`CLIPBOARD_CAP`] bytes. The watch reads it off the host
    /// thread; the host resolves the audience off its own scan. No ctx
    /// tab rides it, so a handler's `send_text` keeps its standing
    /// drop: an event nobody typed cannot type into a pane.
    ClipboardChange {
        /// The clipboard's new text, trailing newline included.
        text: String,
    },
    /// Summon the Panel `id` (panel-float decision 7): every inactive
    /// lazy plugin that declares it activates, as a command press
    /// activates its declarer, and the summon is performed by the
    /// shell at the first views report that follows the reload.
    /// Waking nobody, the host sends one views report, so a parked
    /// summon always has the report it waits for.
    WakePanel {
        /// The Panel's id, the slug its declaration carries.
        id: String,
    },
    /// Ask the `link-open` chain for one link (clickable-text spec):
    /// the reply lands as [`HostEvent::LinkAnswer`] matched by token.
    /// User plugins answer in load order and `core-links` answers
    /// last; the first `handled` or `warn` wins and the handlers
    /// behind it never run. A chain nobody claims replies `Pass` at
    /// once. Only plugins inside the tab's scope are asked.
    LinkOpen {
        /// The drain-side match key; the reply carries it back.
        token: u64,
        /// The tab the link was opened from: the scope key, and the
        /// payload's `tab`.
        tab: u32,
        /// What was opened, and how.
        link: LinkAsk,
    },
    /// The hovered link changed, or the pointer left the last link
    /// (clickable-text spec, link-hooks Task 4): delivered to the
    /// handlers of the plugins that declare `link-watch` alone, and
    /// only inside the tab's scope. `None` is the leave. Watch-only:
    /// the handlers' returns are dropped and no reply is ever sent.
    /// The shell sends it only while some loaded plugin declares the
    /// permission, so motion over plain text never wakes the host.
    LinkHover {
        /// The tab the pointer is over: the scope key, and the
        /// payload's `tab`.
        tab: u32,
        /// The link now under the pointer, or `None` for the leave.
        link: Option<LinkHit>,
    },
}

/// What the `link-open` chain decided (clickable-text spec, link-hooks
/// Task 3): the first decided answer of the walk, or the walk's pass
/// when nobody decided. The shell acts on it; the host only carries
/// it.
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

/// The startup budget the `on_startup_finished` ruling measures
/// against (SPEC-plugin-manifest: VS Code's measured 50 ms).
const STARTUP_WINDOW_MS: u64 = 50;

/// How often the deferred activation's poll wakes while waiting for
/// the idle window: small enough that the deferral lands promptly
/// after the queue drains, large enough that the wake is noise. The
/// poll lives only between the deferred mark and the activation —
/// after it the loop returns to a blocking recv.
const IDLE_POLL: Duration = Duration::from_millis(25);

/// The right rail's container word (panel-slot): the rail a view's
/// `container` names to seat at the drawer's right edge.
pub const RIGHT_RAIL: &str = "right-rail";

/// The left rail's container word (left-rail spec): the second edge
/// rail, seated at the drawer's left edge behind `left_rail_enabled`.
pub const LEFT_RAIL: &str = "left-rail";

/// The edge rail a panel view seats on (left-rail spec): a view's
/// `container` word, typed. The author's word decides the rail, and
/// the registry's row carries that word, so the seat is read off it
/// ([`PanelSeat::of`]) and never stored beside it.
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

/// One registered panel view's sync row (panel-slot spec): the
/// view's id, its section title, and the container it is seated in
/// (panel-bands): the rail's word, the strip's, or a band's id. One
/// id holds one seat across them all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelViewRow {
    pub id: String,
    pub title: String,
    pub container: String,
    /// The Panel the view named at its registration (panel-float
    /// spec): `None` when it named none, or sits outside the rail.
    pub panel: Option<String>,
    /// The plugin that registered the view: the dispatching plugin
    /// on the frame, which is the load stamp while a script loads.
    /// `None` for a view registered under no plugin.
    pub plugin: Option<String>,
}

impl PanelViewRow {
    /// The edge rail the view seats on (left-rail spec): `None` for a
    /// view seated in the strip or a band.
    pub fn seat(&self) -> Option<PanelSeat> {
        PanelSeat::of(&self.container)
    }
}

/// One panel view's answer off the host (panel-slot spec): the
/// asked view's id and its parsed content — `None` is a nil, the
/// hide-this-round decision. A raising or unusable answer omits its
/// id — the rail keeps that view's prior content.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelAnswerRow {
    pub id: String,
    pub content: Option<crate::core::slots::PanelContent>,
}

/// One call of the `dropterm.panels` table (panel-verbs spec): what
/// the script asked the shell to do with a Panel. The shell applies
/// it through the path the user's own controls take, so nothing is
/// decided twice.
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

/// Where a plugin suggests its Panel first opens (panel-verbs decision
/// 8): `x`, `y`, `width`, and `height` in pixels, as the port read
/// them. A first-open default: it applies only while the state file
/// holds nothing for the Panel, and the clamp is the shell's, which
/// alone knows the drop-down's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelSuggestion {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// One observation out of the host thread. v1 carried only the log;
/// the query surfaces' replies and reports join as new arms with the
/// modules that ask for them (the same closed-extension rule).
#[derive(Debug)]
pub enum HostEvent {
    /// One `dropterm:` evidence line: host up, each script loaded,
    /// each error with its file, each script's forwarded `print`.
    Log(String),
    /// A script pulled its own refresh: [`STATUS_REFRESH_EVENT`],
    /// translated, never dispatched, into this outbound request. The
    /// tick drains it into the rail's re-ask (panel-slot).
    SegmentsDirty,
    /// Every due tab's answers to one [`HostCommand::QueryTabTitles`],
    /// matched by token (tab-titles spec): `Some` is the provider's
    /// title — the empty string honored verbatim, spec OQ-1's pin —
    /// `None` a nil, the default-title fallback. A tab the provider
    /// raised on is absent (its prior title keeps rendering), a
    /// raising trip costs one line, and `stale` marks a trip that
    /// outlived the soft bound — the drain drops the whole reply.
    TabTitles {
        token: u64,
        stale: bool,
        values: Vec<TabTitleValue>,
    },
    /// The tab-title provider seat's truth at every load/reload
    /// (tab-titles spec), one report at every registry change:
    /// `true` when a `dropterm.tab_title` handler
    /// stands, `false` after a reload into none (the asking side
    /// keeps its prior titles across the gap and stops asking).
    TabTitleProvider { present: bool },
    /// Every asked tab's decoration off one [`HostCommand::QueryTabChips`],
    /// matched by token (panel-bands decision 13, tab-chips-compose):
    /// `Some` is the decoration the sources' answers merged, the later
    /// registration's key standing on a clash, and `None` is none (no
    /// source set a key: the entry was absent, nil, empty, malformed,
    /// or its source raised), which clears. A tab no source was asked
    /// about, its scope admitting none of them, is absent and keeps
    /// its prior. A raising source costs one line and lands nothing of
    /// its own, and `stale` marks a trip that outlived the soft bound:
    /// the drain drops the whole reply.
    TabChips {
        token: u64,
        stale: bool,
        values: Vec<TabChipValue>,
    },
    /// The decoration seat's report at every load/reload (panel-bands
    /// decision 13, tab-chips-compose): the owners of every
    /// `dropterm.tab_chips` source, in registration order — the walk's
    /// order, so another order is another merge — `None` for an entry
    /// no loader stamped, and empty after a reload into none. The shell
    /// keeps the last list: an empty one closes the asking gate, the
    /// same non-empty one again is no arrival, and a different one arms
    /// one whole-list re-ask.
    TabChipsProvider { sources: Vec<Option<String>> },
    /// The tab rows seat's truth at every load/reload (tab-rows spec):
    /// `true` when a `dropterm.tab_rows` handler stands, `false` after
    /// a reload into none.
    TabRowsProvider { present: bool },
    /// Every tab's content off one [`HostCommand::QueryTabRows`],
    /// matched by token (tab-rows spec): `None` is the app's own tab
    /// (the entry was absent, nil, or empty), `Some` the class, the
    /// wrap choice, and the rows. A tab whose entry the source
    /// malformed is absent (its prior content keeps), a raising trip
    /// costs one line and lands nothing, and `stale` marks a trip that
    /// outlived the soft bound: the drain drops the whole reply.
    TabRows {
        token: u64,
        stale: bool,
        values: Vec<TabRowValue>,
    },
    /// One `dropterm.tabs` verb the port took (panel-bands decision
    /// 16): the call answered `true`, and the shell applies it
    /// through the path the strip's own callback takes. A refusal
    /// only the shell can know (a tab gone since the mirror's last
    /// push, a pinned tab's move) is said there, at one line.
    TabVerb(TabVerb),
    /// The live script-command set, in registration order, at every
    /// load/reload (script-commands spec), one report at every
    /// registry change, for the keybind editor's runtime rows: name,
    /// description, and the owning plugin (the handlers stay
    /// host-side; the shell never calls them itself). Empty included —
    /// a reload into no commands clears the row set with it, while any
    /// persisted `script/<name>` bindings stay in the file, inert.
    CommandsSync { commands: Vec<CommandRow> },
    /// One `dropterm.styles(rules)` call (style-engine SE3): the
    /// caller's whole runtime sheet, parsed host-side by the shared
    /// validator: one report replaces that plugin's sheet whole.
    StylesSync {
        plugin: String,
        rules: Vec<crate::core::style_engine::Rule>,
    },
    /// The interpreter's birth (every generation, including the
    /// first): every runtime sheet is dead with the interpreter that
    /// held it — the shell drops all runtime sheets, manifest sheets
    /// standing. One marker per generation, before any script loads.
    StylesReset,
    /// One `dropterm.send_text` request (script-commands spec):
    /// fire-and-forget the other way — the tick drain writes the
    /// bytes to the named pane's PTY as raw input (the typed-input
    /// path, no bracketed paste), and a dead tab drops with one
    /// line. The tab is the handler's ctx tab: the pane the command
    /// was invoked on, or the event's own tab for a bus handler.
    SendText {
        /// The destination pane's id.
        tab: u32,
        /// The exact bytes the script asked for, verbatim.
        text: String,
    },
    /// The live panel-view set (panel-slot spec), one report at every
    /// registry change, for the rail's titled sections: one row per registered
    /// view, id + title, in registration order; empty after a reload
    /// into an empty dir (the rail clears with it).
    PanelViewsSync { views: Vec<PanelViewRow> },
    /// Every due view's answers to one [`HostCommand::PanelAsk`],
    /// matched by token (panel-slot spec): `Some` is the parsed
    /// content — `None` a nil, the hide-this-round decision. A view
    /// the handler raised on is absent (its prior content keeps
    /// rendering), a raising trip costs one line, and `stale` marks
    /// a trip that outlived the soft bound — the drain drops the
    /// whole reply.
    PanelAnswer {
        token: u64,
        stale: bool,
        values: Vec<PanelAnswerRow>,
    },
    /// One `dropterm.dialog` request (dialog-slot spec): the script
    /// opens a modal — fire-and-forget the other way, the drain
    /// mounts it and presses return over [`SLOT_EVENT`]. The spec
    /// validated at the port; a second request replaces (the shell's
    /// one-live-seat rule), a bad shape never reaches this arm.
    OpenDialog {
        /// The validated spec, whole.
        spec: crate::core::slots::DialogSpec,
    },
    /// One `dropterm.output(name)` call (output-channels spec): the
    /// calling plugin reached for a channel — fire-and-forget, the
    /// drain giving it a rail seat on first creation only. The name is
    /// a slug, validated at the port; the plugin is the frame's
    /// stamp, so a handler's channel is its own plugin's.
    OutputOpen {
        /// The plugin that called — the dispatching handler's owner.
        plugin: String,
        /// The channel's slug — its section's title.
        name: String,
        /// The Panel the call named for the channel (panel-float
        /// spec): `None` when the call named none. Sent on every
        /// successful call, so the latest call sets the channel's Panel.
        panel: Option<String>,
    },
    /// One `:line(text)` call on a channel handle (output-channels
    /// spec): a line for the named channel, already capped at the
    /// port. The identity is the handle's own, fixed at the open.
    OutputLine {
        /// The plugin that opened the channel.
        plugin: String,
        /// The channel's slug.
        name: String,
        /// The line's text, verbatim up to the byte cap.
        text: String,
    },
    /// One `:clear()` call on a channel handle (output-channels
    /// spec): the named channel empties; its seat stands.
    OutputClear {
        /// The plugin that opened the channel.
        plugin: String,
        /// The channel's slug.
        name: String,
    },
    /// One `dropterm.panels` call the port took (panel-verbs spec):
    /// the call answered `true`, and the shell applies it through the
    /// path the user's own controls take, the palette row's and the
    /// buttons'. A refusal only the shell can know (a Panel gone
    /// since the mirror's last push) is said there, at one line.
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
    /// The script progress seat's whole item (progress-slot spec):
    /// one report on every change, and `None` at every interpreter
    /// birth beside [`HostEvent::StylesReset`], so a chip never
    /// outlives the interpreter that opened it. The shell mirrors it
    /// and never computes progress of its own.
    Progress {
        /// The item now standing, or `None` when the seat is empty.
        item: Option<ProgressItem>,
    },
    /// The [`HostCommand::LinkOpen`] chain's one answer, matched by
    /// token (clickable-text spec): `Claimed` or `Warn` settles the
    /// open, `Pass` hands it to the shell's floor. `stale` marks a
    /// trip that outlived the soft bound — the drain drops it whole.
    LinkAnswer {
        /// The ask's match key.
        token: u64,
        /// What the chain decided.
        answer: LinkAnswer,
        /// Whether the trip outlived the soft bound.
        stale: bool,
    },
    /// One `dropterm.open_url(url, opts)` request (clickable-text spec,
    /// link-hooks criterion 7): fire-and-forget the other way, the drain
    /// opening the address through the shell's opener — a refusal is
    /// said there, at one line. The shape was validated at the port, so
    /// a bad one never reaches this arm.
    OpenUrl {
        /// The address to open, verbatim.
        url: String,
        /// Whether the shell hides once the address opened: the
        /// script's `opts.hide`, `false` when the call gave none.
        hide: bool,
    },
    /// One `dropterm.hide()` request (clickable-text spec, link-hooks
    /// criterion 7): the drain rides the hide funnel the user's own hide
    /// takes. The call takes no argument, so nothing is validated.
    Hide,
    /// One `dropterm.run(name)` request (clickable-text spec, link-hooks
    /// criterion 7): the drain runs the palette row of that id on the
    /// tab through the one place a row runs by id. `tab` is the ctx
    /// tab — a call with none dropped at the port, with one line — and
    /// `args` is empty until dropterm-scheme gives the call its
    /// arguments.
    RunRow {
        /// The tab the dispatch ran on: the row's target.
        tab: u32,
        /// The palette row's id, verbatim.
        name: String,
        /// The row's arguments: empty at this commit.
        args: Vec<(String, String)>,
    },
}

/// The pre-spawn halves of both channels, waiting inside the gate
/// for the first `send` to hand them to the host thread.
type DormantChannels = Option<(Receiver<HostCommand>, Sender<HostEvent>)>;

/// The rail fields' newest-text slots (panel-controls spec): per
/// (view, field) the text of the change whose wake stands queued, and
/// no entry when none does. The UI thread writes a slot before it
/// sends the wake and replaces its text while the wake stands; the
/// host thread takes the slot when it serves the wake. So one change
/// per field is ever queued, and each dispatch reads the newest text
/// at its start. Plain data: a poisoned lock is recovered here, never
/// carried into the UI thread.
type InputSlots = std::collections::HashMap<(String, String), String>;

fn lock_slots(slots: &Arc<Mutex<InputSlots>>) -> std::sync::MutexGuard<'_, InputSlots> {
    slots
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The Lua host handle. Construction is free — channels, nothing
/// else — and the first [`LuaHost::send`] materializes the thread:
/// no command, no thread, no scan, no log (the lazy pin, spec
/// assumption 4). One owner (the shell, task L4); the thread lives
/// until the handle drops, then takes its interpreter with it.
pub struct LuaHost {
    /// The plugins dir the first scan (and every future reload)
    /// reads — one plugin dir per child, the dir-per-plugin layout.
    plugins_dir: PathBuf,
    /// The plugins the binary ships inside itself (panel-bands spec),
    /// which every load puts in front of the dir's scan. Empty for a
    /// host built over a dir alone: every host pin's baseline.
    embedded: &'static [crate::core::plugins_manifest::EmbeddedPlugin],
    /// The gate: the channel halves sit here until the first `send`
    /// takes them (never replaces them); `None` is the spawned
    /// marker. Arc-shared with the dir watcher (task L3) so its
    /// feed can stay dormant-preserving.
    dormant: Arc<Mutex<DormantChannels>>,
    /// The command inlet for the host thread's life.
    commands: Mutex<Sender<HostCommand>>,
    /// The host's outbound stream, drained without blocking by
    /// [`LuaHost::try_event`] on the shell's tick (task L4).
    events: Receiver<HostEvent>,
    /// The rail fields' newest-text slots (panel-controls spec), the
    /// one state the UI thread and the host thread share beyond the
    /// two channels.
    panel_inputs: Arc<Mutex<InputSlots>>,
    /// The clipboard watch's owner (clipboard-signal spec): `None`
    /// until [`LuaHost::watch_clipboard`] arms it, so no construction
    /// reaches the live session.
    clipboard: Option<ClipboardWatcher>,
}

impl LuaHost {
    /// Build the host handle over `plugins_dir`. Nothing spawns,
    /// nothing scans, nothing logs — boot stays byte-identical to a
    /// no-plugins run until the first command arrives.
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
        }
    }

    /// Build the host over `plugins_dir`, carrying the binary's
    /// embedded plugins (panel-bands spec): each loads first at every
    /// load, its script read from memory. `boot` builds the app's
    /// host this way and nothing else does; [`Self::new`] is every
    /// other construction's baseline. Lazy as `new` is.
    pub fn with_embedded(
        plugins_dir: impl Into<PathBuf>,
        embedded: &'static [crate::core::plugins_manifest::EmbeddedPlugin],
    ) -> Self {
        Self {
            embedded,
            ..Self::new(plugins_dir)
        }
    }

    /// The embedded plugins the host carries (panel-bands spec): the
    /// shell reads them back to merge into its own scans.
    pub fn embedded(&self) -> &'static [crate::core::plugins_manifest::EmbeddedPlugin] {
        self.embedded
    }

    /// Offer one rail field's text to the host (panel-controls spec).
    /// A change keeps its newest text in the field's slot and wakes
    /// the host only when no change of that field stands queued, so a
    /// burst behind a slow handler is one pending change; an Enter
    /// always sends, its text riding the command. Fire-and-forget
    /// like [`Self::send`], which it rides: the first call spawns the
    /// host.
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

    /// A chip's press in a band (panel-bands): reaches the view's
    /// owning plugin alone, as `chip:press`.
    pub fn panel_chip(&self, view: &str, chip: &str) {
        self.send(HostCommand::PanelChip {
            view: view.to_owned(),
            chip: chip.to_owned(),
        });
    }

    /// A chip's press inside a tab row (tab-rows spec): reaches the
    /// plugin holding the `dropterm.tab_rows` seat alone, as
    /// `chip:press` with the tab's id.
    pub fn tab_chip(&self, tab: u32, chip: &str) {
        self.send(HostCommand::TabChip {
            tab,
            chip: chip.to_owned(),
        });
    }

    /// Arm the clipboard watch (clipboard-signal spec): the owner is
    /// built over `sessions`, a watch's lines print as the host's own
    /// lines do, and a change the watch reads rides the handle's inlet
    /// as [`HostCommand::ClipboardChange`], the host's first work item
    /// when none came before. `run` passes
    /// [`crate::core::clipboard::data_control_sessions`] and nothing
    /// else may; a pin passes a fake.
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

    /// Feed the clipboard watch the permitted set (clipboard-signal
    /// spec): the shell calls it after each of its scans, so the watch
    /// stands while any scanned plugin declares `clipboard-watch`. A
    /// no-op while unarmed.
    pub fn clipboard_watch_permitted(&self, permitted: &BTreeSet<String>) {
        if let Some(watch) = &self.clipboard {
            watch.reconcile(permitted);
        }
    }

    /// Deliver one command, spawning the host first if it has never
    /// been spawned. Never blocks on the answer — the command
    /// crosses the channel and control returns (the spec's
    /// fire-and-forget rule).
    pub fn send(&self, command: HostCommand) {
        self.spawn_if_dormant();
        let alive = self
            .commands
            .lock()
            .expect("the lua host gate is only contended briefly")
            .send(command)
            .is_ok();
        if !alive {
            // The host thread is gone (spawn failure or a panic) and
            // the channel that would carry the word died with it.
            println!("dropterm: plugins: host thread is gone; command dropped");
        }
    }

    /// Drain one outbound event without blocking — the shell's tick
    /// calls this in a loop beside `tray_actions`/`pane_signals`. An
    /// empty or dead channel reads as no event: the drain never
    /// waits, so no foreign-thread wake can ever reach the UI.
    pub fn try_event(&self) -> Option<HostEvent> {
        self.events.try_recv().ok()
    }

    /// Whether the first command has materialized the host thread —
    /// the lazy pin's observation point.
    pub fn spawned(&self) -> bool {
        self.dormant
            .lock()
            .expect("the lua host gate is only contended briefly")
            .is_none()
    }

    /// The plugins dir this host scans — the shell's gate for its
    /// boot query (a dir that stood at launch is the feature's
    /// signal; one that appears mid-run is the next launch's, the
    /// watcher's own rule).
    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    /// Materialize the host thread if it never has been: the first
    /// command pays the interpreter. Taking the dormant halves under
    /// the lock makes the first caller the only spawner.
    fn spawn_if_dormant(&self) {
        spawn_from_gate(
            &self.dormant,
            &self.plugins_dir,
            &self.panel_inputs,
            self.embedded,
        );
    }

    /// The pane-side inlet (event-hooks spec): the command half
    /// without the outbound stream — the shell keeps the drain on its
    /// tick, so a handle can only speak to the host, never read its
    /// answers. The dir-gate lives at the handoff: the shell clones
    /// this only when the plugins dir stood at boot.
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
        }
    }

    /// Watch the plugins dir recursively — the dir-per-plugin break
    /// (plugin-manifest spec) moved the scripts one level down
    /// (`plugins/<id>/plugin.lua`), so a flat watch would miss every
    /// script edit — and queue a [`HostCommand::Reload`] on any
    /// content-changing event (task L3): the watcher feeds the host's
    /// command channel — never the UI's event channel — and pings
    /// `shell_wake` beside it, the shell's manifest rescan's own
    /// signal (the advertising rows re-merge at the same reload). A
    /// dir event is a first work item (spec assumption 4: "first
    /// event to deliver, first query, first watcher wake"), so the
    /// wake spawns the host if it has never spawned — the owning
    /// wake's scan is the load, with no duplicate beside it. Returns
    /// the watcher guard (dropping it stops watching); a dir that
    /// cannot be watched is `None` — missing is the silent first-run
    /// norm (the theme-files posture), anything else costs one line.
    pub fn watch_plugins_dir(&self, shell_wake: Sender<()>) -> Option<notify::RecommendedWatcher> {
        let commands = self
            .commands
            .lock()
            .expect("the lua host gate is only contended briefly")
            .clone();
        let dormant = Arc::clone(&self.dormant);
        let plugins_dir = self.plugins_dir.clone();
        let panel_inputs = Arc::clone(&self.panel_inputs);
        let embedded = self.embedded;
        let mut watcher =
            match notify::recommended_watcher(move |event: Result<notify::Event, notify::Error>| {
                // Only content-changing events reload. notify's inotify
                // mask includes OPEN, so the host's own scan — one
                // read_dir plus a read_to_string per script — would feed
                // itself a Reload per read and loop forever (found live:
                // a self-sustaining rescan flood pinned the CPU and
                // starved the quiet-window drain). Reads are Access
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
                    spawn_from_gate(&dormant, &plugins_dir, &panel_inputs, embedded);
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

/// Take the dormant channel halves and spawn the host thread — the
/// shared spawner for the first [`LuaHost::send`] and the watcher's
/// wake (both are first work items, spec assumption 4). A no-op once
/// spawned: the gate is spent.
fn spawn_from_gate(
    dormant: &Arc<Mutex<DormantChannels>>,
    plugins_dir: &Path,
    panel_inputs: &Arc<Mutex<InputSlots>>,
    embedded: &'static [crate::core::plugins_manifest::EmbeddedPlugin],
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
    let spawned = thread::Builder::new()
        .name("dropterm-lua-host".to_owned())
        .spawn(move || host_thread(&plugins_dir, &commands, &events, &panel_inputs, embedded));
    if let Err(err) = spawned {
        println!("dropterm: plugins: host thread failed to spawn: {err}");
    }
}

/// The pane-side half of [`LuaHost`] (event-hooks spec): the command
/// inlet every pane forwards terminal events through, without the
/// outbound stream — the shell keeps [`LuaHost::try_event`] on its
/// tick, so a handle speaks to the host and never reads it.
/// Clone-cheap and shared freely; the quiet-by-default gate lives at
/// the handoff, where the shell clones one only when the plugins dir
/// stood at boot — a pane holding no handle cannot send, so a
/// no-plugins session's channel never even materializes.
#[derive(Clone)]
pub struct LuaHostHandle {
    /// The gate the first send takes: a handle's first command can be
    /// the host's spawning work item (the lazy contract).
    dormant: Arc<Mutex<DormantChannels>>,
    /// The command inlet, a clone of the owner's.
    commands: Sender<HostCommand>,
    /// The dir the first send's scan reads.
    plugins_dir: PathBuf,
    /// The embedded plugins the first send's load puts first
    /// (panel-bands spec), the owner's list.
    embedded: &'static [crate::core::plugins_manifest::EmbeddedPlugin],
    /// The rail fields' newest-text slots, for the spawning wake.
    panel_inputs: Arc<Mutex<InputSlots>>,
}

impl LuaHostHandle {
    /// Deliver one event to every handler registered under it —
    /// fire-and-forget, spawning the host first if this is the
    /// channel's first command. The send is the work item; the caller
    /// never waits on an answer.
    pub fn emit(&self, event: &str, payload: serde_json::Value) {
        self.send(HostCommand::Emit {
            event: event.to_owned(),
            payload,
        });
    }

    /// Deliver one clipboard change (clipboard-signal spec): the
    /// watch's change enters the inlet as every event does.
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
        );
        let alive = self.commands.send(command).is_ok();
        if !alive {
            // The host thread is gone and the channel that would
            // carry the word died with it — the same one line
            // [`LuaHost::send`] pays.
            println!("dropterm: plugins: host thread is gone; command dropped");
        }
    }
}

/// The settings values the shell pushed (plugin-manifest PM4), shared
/// between the host thread's state and the interpreter's port
/// closures — a scripted `emit`'s dispatch resolves like the
/// host-driven ones. Single-threaded host: interior mutability, no
/// locks (the `TimeoutFrame` rule).
type SharedSettings = std::rc::Rc<std::cell::RefCell<StoreValues>>;

/// The scan's declared registry, shared the same way — the ctx carry
/// resolves against the rows it holds.
type SharedManifests = std::rc::Rc<std::cell::RefCell<Vec<ScannedPlugin>>>;

/// The host thread's resident state (plugin-storage spec): the values
/// loaded whole and tolerantly at thread start, before the first
/// generation, and lived in across every interpreter generation — no
/// teardown touches them — beside the dirty mark its flush reads. A
/// `set` lands in the values at once and on disk once its unit of work
/// ends, however many sets the unit made.
#[derive(Default)]
struct ResidentState {
    values: StateValues,
    /// Set by every write; cleared by the flush that lands it.
    dirty: bool,
}

/// The resident state, shared between the host thread and every
/// generation's port closures the settings carry's way.
type SharedState = std::rc::Rc<std::cell::RefCell<ResidentState>>;

/// One interpreter generation's progress seat (progress-slot spec):
/// shared between the generation, which reports what stood when it
/// dies, and its port's three verbs.
type SharedProgress = std::rc::Rc<std::cell::RefCell<ProgressSeat>>;

/// The tab mirror (panel-bands decision 16): the fleet's tab ids
/// as the shell last pushed them, shared between the host thread
/// and every generation's port closures the settings carry's way.
type SharedTabs = std::rc::Rc<std::cell::RefCell<Vec<u32>>>;

/// The Panel mirror (panel-verbs spec): the ids of the Panels that
/// stand as the shell last pushed them, shared between the host
/// thread and every generation's port closures the tab mirror's way.
type SharedPanels = std::rc::Rc<std::cell::RefCell<Vec<String>>>;

/// The per-tab plugin scopes (plugin-audience): the map as the shell
/// last pushed it, shared between the host thread (whose arms gate on
/// it) and every generation's port closures (a scripted `emit`
/// resolves its audience the way the host-driven `Emit` does). It
/// lives outside every generation, so a reload keeps it.
type SharedTabScopes = std::rc::Rc<std::cell::RefCell<TabScopes>>;

/// The labels mirror (tab-labels): each labelled tab's id and label
/// as the shell last pushed them, in strip order. Host-thread state
/// like the scopes — the shell's pushes replace it, no load rides it,
/// and a reload keeps it.
type SharedTabLabels = std::rc::Rc<std::cell::RefCell<Vec<(u32, TabLabel)>>>;

/// The channels this generation opened (panel-verbs spec): each as
/// the `(plugin, panel)` its open named, written by the `output` port
/// beside its event and read by the `panels` port. It dies with the
/// generation, since the shell's mirror carries what outlived one.
type SharedChannels = std::rc::Rc<std::cell::RefCell<Vec<(String, Option<String>)>>>;

/// Write the resident state back if a write marked it (plugin-storage
/// spec): the one flush, called wherever a unit of work ends. A clean
/// store costs nothing. A failed write costs one line and keeps the
/// mark, so the next unit retries.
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

/// Flushes the resident state when the host thread leaves it
/// (plugin-storage spec). Every exit path drops this on the way out —
/// a port that will not install, a dead command channel — so none has
/// to remember the flush, and a return added later cannot forget it.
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

/// The state file's path (plugin-storage spec): the plugins dir's
/// parent holds it, the settings store's own rule — derived from the
/// dir the host scans, so the two cannot drift and a test's scratch
/// plugins dir carries its own file. A plugins dir with no parent
/// falls back to the config store dir, as the shell's rule does.
fn state_file_path(plugins_dir: &Path) -> PathBuf {
    plugins_dir.parent().map_or_else(
        || crate::core::config::store::store_dir().join(STATE_FILE_NAME),
        |dir| dir.join(STATE_FILE_NAME),
    )
}

/// The owner plugin's settings as a JSON object (plugin-manifest
/// PM4): the declared rows' keys, each the stored value when it
/// matches the row's type and the row's default otherwise — a
/// missing key and a wrong-typed store value both fail-to-default,
/// the latter costing one line (the store is user-writable config:
/// untrusted at the merge, validated at it). A plugin with no
/// declared rows is an empty object — never a missing key; an owner
/// no scan declares (a handler whose script loaded before any scan
/// saw it) the same.
fn settings_object(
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

/// The host thread's activation state, living across generations
/// (plugin-manifest spec): the active set — the plugin ids whose
/// `plugin.lua` loads on every interpreter build — and the shared
/// carries (the scan's declared registry, the shell-pushed settings)
/// the ctx merge reads. A lazy plugin that activated stays active for
/// the session (the set survives teardown and the watcher's recreate);
/// a plugin the fresh scan no longer sees drops from it.
struct ActivationState {
    active: BTreeSet<String>,
    plugins: SharedManifests,
    settings: SharedSettings,
    /// The startup mark's ruling, once it arrives: `true` — at or
    /// under the 50 ms window, the `AfterStartup` set joins at every
    /// scan from here on (the first one included, so a mark that
    /// arrives before the first load activates at the mark itself);
    /// `false` — past it, the join waits for the idle window.
    /// `None` — the mark has not arrived.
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
    fn apply_scan(&mut self, scan: &PluginScan) {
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

    /// The first plugin in dir order whose manifest declares `name`
    /// and whose script has not activated — the `RunCommand` gate's
    /// lookup. Two plugins declaring one slug is not this module's
    /// rejection: the first dir-order seat wins (the advertising
    /// merge, PM3, rules the same).
    fn lazy_plugin_declaring(&self, name: &str) -> Option<String> {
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

    /// Every inactive lazy plugin that declares the Panel `id`, in
    /// scan order (panel-float decision 7): the wake's own answer,
    /// `lazy_plugin_declaring`'s shape over the declared Panels.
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

    /// Join every `AfterStartup` plugin to the active set, now and at
    /// every later scan — the mark's at-window arrival or its idle
    /// activation (past the window). The registry may still be empty
    /// (the mark as the first work item): the ruling stands, and the
    /// next scan's fold carries the set in.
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

/// Pull one command off the channel: a blocking recv while no
/// deferred activation pends — the idle thread costs nothing — and a
/// short poll while one does, so the queue-drain moment (the idle
/// window the deferred mark's ruling waits for) is observable.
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

/// The host thread's whole life: generations of interpreter, each
/// built, ported, bounded, then served strictly in arrival order — one
/// thread, one interpreter at a time, no dispatch racing another (spec
/// assumption 8). A generation serves from a scanned state: the
/// watcher's `Reload` on a live generation recreates and rescans
/// eagerly (the host is otherwise idle — the rescan's lines land at
/// edit time, not at some later dispatch); a generation born mid-work
/// (the spawn, or a hard-cap recreate) scans before its first
/// dispatch, so a load-time runaway costs one interpreter cycle per
/// command, never a free-spinning reload loop. Returns when the
/// handle drops (the command channel dies) and drops the interpreter
/// on the way out.
fn host_thread(
    plugins_dir: &Path,
    commands: &Receiver<HostCommand>,
    events: &Sender<HostEvent>,
    panel_inputs: &Arc<Mutex<InputSlots>>,
    embedded: &[crate::core::plugins_manifest::EmbeddedPlugin],
) {
    let frame = Rc::new(TimeoutFrame::new());
    let mut first_generation = true;
    // Set by a `Reload` on a live generation: the next generation
    // loads eagerly at build (the rescan is the work).
    let mut rescan_now = false;
    // The shared carries (plugin-manifest PM4): the owner stamp and
    // the settings merge's two sources, shared between the state and
    // every generation's port closures.
    let current_plugin = Rc::new(std::cell::RefCell::new(None));
    let settings: SharedSettings = Rc::new(std::cell::RefCell::new(StoreValues::new()));
    let manifests: SharedManifests = Rc::new(std::cell::RefCell::new(Vec::new()));
    // The tab mirror (panel-bands decision 16) is the same kind of
    // carry: the shell pushes it, every generation's port reads it,
    // and it starts empty, before the first fleet crosses.
    let tab_mirror: SharedTabs = Rc::new(std::cell::RefCell::new(Vec::new()));
    // The Panel mirror (panel-verbs spec) is the tab mirror's own
    // carry: the shell pushes it, every generation's port reads it,
    // and it starts empty, before the first registry crosses.
    let panel_mirror: SharedPanels = Rc::new(std::cell::RefCell::new(Vec::new()));
    // The tab scopes (plugin-audience) are host-thread state: born
    // empty before the first generation and replaced whole by the
    // shell's pushes, never by a load, so no recreation touches them.
    let tab_scopes: SharedTabScopes = Rc::new(std::cell::RefCell::new(TabScopes::new()));
    // The labels mirror (tab-labels) is host-thread state too: the
    // shell pushes each labelled tab's pair, every command run reads
    // it, and a reload keeps it.
    let tab_labels: SharedTabLabels = Rc::new(std::cell::RefCell::new(Vec::new()));
    // The resident state (plugin-storage spec): loaded once, before
    // the first generation, its lines sent out here and never again —
    // every generation's port closures share this one cell, so no
    // teardown touches what the scripts stored.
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
    // The activation machine's memory (plugin-manifest spec): the
    // active set and the scan registry, living across generations.
    let mut state = ActivationState::new(Rc::clone(&manifests), Rc::clone(&settings));
    // Set by a past-the-window `StartupMark`: the AfterStartup
    // plugins activate at the first idle window the queue drains
    // into (the poll in [`pull_command`] observes it).
    let mut deferred_activation = false;
    // An Emit or a clipboard change found while folding a Reload
    // burst: served first on the reloaded generation — the host is
    // serial, nothing reorders, nothing drops.
    let mut held: Option<HostCommand> = None;
    // The item that stood when the last generation died (progress-slot
    // spec): its successor's birth clears the seat and names it once.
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
            &panel_mirror,
            &tab_scopes,
        ) else {
            return;
        };
        if first_generation {
            log(events, "host thread up");
            first_generation = false;
        }
        // A fresh interpreter is a fresh sheet registry (style-engine
        // SE3): every runtime sheet died with the old generation —
        // one marker per birth, before any script loads, and the
        // shell drops all runtime sheets (manifest sheets stand).
        let _ = events.send(HostEvent::StylesReset);
        // A fresh interpreter is an empty progress seat too
        // (progress-slot spec): the report clears the chip with the
        // sheets, before any script loads, and one line names the
        // item the old interpreter left standing.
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
            // The eager rescan IS this generation's load — mark it
            // scanned so the first dispatch never loads a second
            // copy beside it (found at status-segments SG1: a doubled
            // load doubled every registration).
            scanned = true;
            rescan_now = false;
            if frame.hard_tripped.get() {
                // The rescan's own load ran away: recreate WITHOUT the
                // eager rescan — the fresh generation scans before its
                // next dispatch (the spin guard).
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
                            // The verb's ctx (script-commands spec): a
                            // payload carrying the engine events' tab
                            // shape names the pane send_text writes to.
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
                HostCommand::LinkOpen { token, tab, link } => {
                    if !scanned {
                        load(&mut state);
                        scanned = true;
                        if frame.hard_tripped.get() {
                            break;
                        }
                    }
                    let scopes = tab_scopes.borrow();
                    ask_link_open(&generation, token, tab, &link, &scopes, events, &frame);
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
                    // The payload (link-hooks Task 4): the shared shape
                    // without a via — hover has one origin — or the
                    // leave's tab alone.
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
                    // narrowed by the tab's scope — a scoped tab asks
                    // only its allowed watchers, an unscoped one all of
                    // them.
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
                    // The scope gate (plugin-audience), ahead of the
                    // activation gate so an excluded command never
                    // wakes the lazy plugin that declares it. A name
                    // nobody would answer is not gated here: there is
                    // no owner to hold to a scope, and the run below
                    // logs its own nobody line.
                    let scopes = tab_scopes.borrow();
                    if let CommandOwner::Plugin(owner) =
                        command_owner(&generation.commands, &state, &name)
                        && !scope_admits(&scopes, tab, owner.as_deref())
                    {
                        let who = match owner.as_deref() {
                            Some(owner) => format!("{owner} is outside"),
                            None => "an ownerless command is outside".to_owned(),
                        };
                        log(
                            events,
                            format!("command '{name}' dropped: {who} tab {tab}'s plugin scope"),
                        );
                        continue;
                    }
                    // The activation gate (plugin-manifest spec): a
                    // name a not-yet-active lazy plugin declares
                    // activates that plugin — the ruled recreation
                    // loads its script, and this press re-serves on
                    // the fresh generation (first press pays the
                    // load; fire-and-forget stands, the load happens
                    // host-side).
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
                    run_command(&generation, &name, tab, &labels, None, events, &frame);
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
                    // The summon's own activation gate (panel-float
                    // decision 7): the command press's, over the
                    // declared Panels. Nothing is re-held: the shell
                    // performs the summon at the first views report
                    // that follows the reload. Waking nobody, one bare
                    // views report answers, so a parked summon is never
                    // left waiting.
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
                        Some(&site),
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
                    // One edit lands as a burst of events (a
                    // truncate-write is two Modifys on inotify): fold
                    // the burst into this one reload — the rescan
                    // reads current disk, so every queued follower is
                    // redundant, and an Emit or a clipboard change
                    // hiding among them is held and served on the
                    // reloaded generation. The short window catches
                    // followers still crossing the channel.
                    loop {
                        match commands.recv_timeout(Duration::from_millis(10)) {
                            Ok(HostCommand::Reload) => {}
                            Ok(
                                event @ (HostCommand::Emit { .. }
                                | HostCommand::ClipboardChange { .. }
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
                            // A command press, a rail field's event, a
                            // chip's press, a startup mark, a Panel's
                            // wake, or a passive push (either mirror's,
                            // the settings', or the tab scopes') riding
                            // a reload burst is held the same way —
                            // served on the reloaded generation, whose
                            // registry is the truth about who answers
                            // and whose carry the push replaces.
                            Ok(
                                run @ (HostCommand::RunCommand { .. }
                                | HostCommand::RunMenuCommand { .. }
                                | HostCommand::PanelInput { .. }
                                | HostCommand::PanelChip { .. }
                                | HostCommand::TabChip { .. }
                                | HostCommand::StartupMark { .. }
                                | HostCommand::WakePanel { .. }
                                | HostCommand::SettingsSync { .. }
                                | HostCommand::TabsSync { .. }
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
                        // A live generation: recreate whole (the
                        // picked reload unit, task L3).
                        reload_requested = true;
                        break;
                    }
                    // The spawning wake itself: this generation has
                    // never loaded anything, so the scan IS the
                    // reload — no duplicate beside it.
                    load(&mut state);
                    scanned = true;
                    if frame.hard_tripped.get() {
                        break;
                    }
                }
            }
        }
        // What this generation leaves on its progress seat rides to
        // the next birth's report and line (progress-slot spec).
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

/// The payload of a tab chip's press (tab-rows spec, R6): the
/// four-key `slot-event` shape with `slot` a number, the tab's id.
/// [`slots::SlotEvent`] keeps its string slot for every other surface.
#[derive(serde::Serialize)]
struct TabChipEvent {
    surface: &'static str,
    slot: u32,
    element_id: String,
    kind: &'static str,
}

/// One timeout frame per top-level unit of Lua work — a command's
/// dispatch, a file's load — shared between the host loop that begins
/// it and the debug hook that watches it. Same thread, an `Rc`:
/// interior mutability only, no synchronization (the serial host, spec
/// assumption 8).
#[derive(Debug)]
struct TimeoutFrame {
    /// When this unit of work began.
    started: Cell<Instant>,
    /// What the timeout lines call the work ("a handler for 'x'",
    /// "loading x.lua").
    label: RefCell<String>,
    /// The stale line fires once per unit.
    soft_logged: Cell<bool>,
    /// Set by the hook at the hard cap; the host loop's signal to
    /// recreate the interpreter.
    hard_tripped: Cell<bool>,
    /// Dispatches arm the soft bound; loads run under the hard cap
    /// only — a slow load has no result to go stale.
    soft_armed: Cell<bool>,
    /// The dispatch's ctx tab — the pane `dropterm.send_text` writes
    /// to (script-commands spec). `begin` clears it (a unit without a
    /// tab — a load, a segment query — holds none, and a load-time
    /// call drops with one line); the host-driven entries set it
    /// right after (`RunCommand` always; an `Emit` whose payload
    /// carries the engine events' tab shape). A scripted `emit`
    /// nested inside a handler never begins a unit, so the enclosing
    /// dispatch's tab stands — nested emits inherit, by design.
    ctx_tab: Cell<Option<u32>>,
    /// The dispatching plugin's id (output-channels spec): set from the
    /// registry entry's owner before each handler call and restored
    /// after it. The restore is what keeps a nested emit from leaving
    /// the sibling's owner on the frame.
    ctx_plugin: RefCell<Option<String>>,
}

impl TimeoutFrame {
    fn new() -> Self {
        Self {
            started: Cell::new(Instant::now()),
            label: RefCell::new(String::new()),
            soft_logged: Cell::new(false),
            hard_tripped: Cell::new(false),
            soft_armed: Cell::new(false),
            ctx_tab: Cell::new(None),
            ctx_plugin: RefCell::new(None),
        }
    }

    /// Begin one unit of work: restart the clock, reset the flags,
    /// name the unit for the timeout lines.
    fn begin(&self, soft_armed: bool, label: impl fmt::Display) {
        self.started.set(Instant::now());
        self.soft_armed.set(soft_armed);
        self.soft_logged.set(false);
        self.hard_tripped.set(false);
        self.ctx_tab.set(None);
        *self.ctx_plugin.borrow_mut() = None;
        *self.label.borrow_mut() = label.to_string();
    }

    /// Stamp `owner` as the dispatching plugin for the enclosing
    /// scope; the guard restores the prior stamp when it drops.
    fn stamp_plugin(&self, owner: Option<String>) -> PluginStamp<'_> {
        PluginStamp {
            frame: self,
            prior: self.ctx_plugin.replace(owner),
        }
    }

    /// A copy of the stamp — the plugin whose handler is dispatching,
    /// for a verb that runs under it.
    fn dispatching_plugin(&self) -> Option<String> {
        self.ctx_plugin.borrow().clone()
    }
}

/// The scope guard [`TimeoutFrame::stamp_plugin`] hands back: the
/// frame's owner stamp is the handler's until this drops, then the
/// prior stamp returns — on every exit path, a raise and the hard
/// cap's abort included.
struct PluginStamp<'a> {
    frame: &'a TimeoutFrame,
    prior: Option<String>,
}

impl Drop for PluginStamp<'_> {
    fn drop(&mut self) {
        *self.frame.ctx_plugin.borrow_mut() = self.prior.take();
    }
}

/// One interpreter generation: the `Lua` instance plus its port's
/// registries — the event-bus table behind `dropterm.on`/`emit`, the
/// tab-title provider seat behind `dropterm.tab_title`, the
/// decoration seat behind `dropterm.tab_chips` (panel-bands decision
/// 13), the tab rows seat behind `dropterm.tab_rows` (tab-rows spec),
/// and the command registry behind `dropterm.command` — plus
/// the owner stamp the loader sets around each script's exec (every
/// registration reads it into its entry's `owner` field: the ctx
/// carry's routing,
/// plugin-manifest PM4) and the shared carries the ctx merges resolve
/// against.
/// Generation 1 is born at spawn; every later one is a hard-cap
/// recreate — fresh state, no registrations (spec assumption 7).
struct Generation {
    lua: Lua,
    registry: Table,
    tab_title: Table,
    tab_chips: Table,
    tab_rows: Table,
    commands: Table,
    panel_views: Table,
    current_plugin: Rc<std::cell::RefCell<Option<String>>>,
    settings: SharedSettings,
    manifests: SharedManifests,
    /// This generation's progress seat (progress-slot spec): the host
    /// loop reads what stood on it when the generation dies.
    progress: SharedProgress,
}

impl Generation {
    /// Build a fresh interpreter with the port and the timeout bounds
    /// installed. `None` is the nothing-scriptable-remains case: the
    /// port or the bounds refusing to install costs one line and ends
    /// the host thread.
    #[expect(
        clippy::too_many_arguments,
        reason = "one argument per shared carry the port reads: the owner stamp, the settings, the manifests, the state, the two mirrors, and the tab scopes"
    )]
    fn build(
        events: &Sender<HostEvent>,
        frame: &Rc<TimeoutFrame>,
        current_plugin: &Rc<std::cell::RefCell<Option<String>>>,
        settings: &SharedSettings,
        manifests: &SharedManifests,
        state: &SharedState,
        tabs: &SharedTabs,
        panels: &SharedPanels,
        tab_scopes: &SharedTabScopes,
    ) -> Option<Generation> {
        // SAFETY: `StdLib::ALL` loads the unsafe io/os/debug libraries.
        // That is the spec's ratified trust model (assumption 2):
        // plugins are the user's own config executing as the user, no
        // sandbox claimed anywhere — the docs state it plainly.
        // Nothing untrusted crosses this state from the host's side.
        let lua = unsafe { Lua::unsafe_new_with(StdLib::ALL, LuaOptions::new()) };
        // One progress seat per generation (progress-slot spec): a
        // chip never outlives the interpreter that opened it.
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
            panels,
            tab_scopes,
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

/// Arm the lifecycle machine on the interpreter (task L2): a debug
/// hook fires every [`HOOK_EVERY_N_INSTRUCTIONS`] VM instructions and
/// checks the frame's clock. Past the soft bound (when armed) it logs
/// the stale line once and lets the work run on; past the hard cap it
/// logs the reload line and raises, the error propagating out of the
/// executing Lua — `mlua` documents exactly this execution-limit
/// technique. Instruction counting is the mechanism the chunk named
/// as sound: cooperative bounds cannot stop `while true do end`. Its
/// honest limits — a script blocked inside a C call, or spinning
/// inside a coroutine it created, runs no main-thread VM instructions
/// to trip the hook — belong to the full-trust model and are stated in
/// the docs, not solved here.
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
            if hook_frame.soft_armed.get() && !hook_frame.soft_logged.get() && elapsed >= SOFT_BOUND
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

/// Install the `dropterm` port into the interpreter: the registry
/// table behind `dropterm.on`/`dropterm.emit` (`WezTerm`'s
/// registry-table design), the tab-title provider seat behind
/// `dropterm.tab_title` (tab-titles spec), the decoration seat behind
/// `dropterm.tab_chips` (panel-bands decision 13), the tab rows seat
/// behind `dropterm.tab_rows` (tab-rows spec), the
/// command registry behind `dropterm.command` (script-commands
/// spec), the module served to `require('dropterm')` through
/// `package.loaded` (the stdlib's own module cache — no require-path
/// widening), and the `print` forwarder. Returns the registries for
/// host-side use. Every registration stamps its entry's `owner` from
/// the loader's current-plugin cell (plugin-manifest PM4): the ctx
/// carry routes a handler's settings through the plugin that
/// registered it. The state store's verbs ride the same stamp
/// (plugin-storage spec): `dropterm.state` below. The progress
/// table behind `dropterm.progress` (progress-slot spec) is built by
/// [`install_progress`], the tab verbs behind `dropterm.tabs`
/// (panel-bands decision 16) by [`install_tabs`], the clipboard
/// verbs behind `dropterm.clipboard` (clipboard-verb spec) by
/// [`install_clipboard`], and the Panel calls behind
/// `dropterm.panels` (panel-verbs spec) by [`install_panels`].
#[expect(
    clippy::too_many_arguments,
    reason = "four params over: the port's shared carries, one per cell its closures read, the progress seat the sixth"
)]
fn install_port(
    lua: &Lua,
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
    current_plugin: &Rc<std::cell::RefCell<Option<String>>>,
    settings: &SharedSettings,
    manifests: &SharedManifests,
    state: &SharedState,
    tabs: &SharedTabs,
    panels: &SharedPanels,
    tab_scopes: &SharedTabScopes,
    progress: &SharedProgress,
) -> mlua::Result<(Table, Table, Table, Table, Table, Table)> {
    let registry = lua.create_table()?;

    let on_table = registry.clone();
    let on_owner = Rc::clone(current_plugin);
    let on = lua.create_function(move |lua, (event, handler): (String, Function)| {
        let handlers: Table =
            if let Some(existing) = on_table.get::<Option<Table>>(event.clone())? {
                existing
            } else {
                let fresh = lua.create_table()?;
                on_table.set(event, fresh.clone())?;
                fresh
            };
        // The sequence's next slot: registration order is dispatch
        // order. The entry carries its owner beside the handler — the
        // ctx carry's routing.
        let entry = lua.create_table()?;
        entry.set("handler", handler)?;
        entry.set("owner", on_owner.borrow().clone())?;
        handlers.set(handlers.raw_len() + 1, entry)?;
        Ok(())
    })?;

    let emit_registry = registry.clone();
    let emit_events = events.clone();
    let emit_frame = frame.clone();
    let emit_settings = Rc::clone(settings);
    let emit_manifests = Rc::clone(manifests);
    let emit_scopes = Rc::clone(tab_scopes);
    let emit = lua.create_function(move |lua, (event, payload): (String, Value)| {
        if event == STATUS_REFRESH_EVENT {
            // The reserved name is translated, not dispatched: the
            // dirty request the tick drains into a requery
            // (status-segments spec).
            let _ = emit_events.send(HostEvent::SegmentsDirty);
            return Ok(());
        }
        let scopes = emit_scopes.borrow();
        dispatch(
            lua,
            &emit_events,
            &emit_registry,
            &event,
            &payload,
            &emit_frame,
            &emit_settings,
            &emit_manifests,
            Audience::under_ctx_tab(&scopes, &emit_frame),
        );
        Ok(())
    })?;

    // `dropterm.status_segment` is retired (panel-bands spec, success
    // criterion 8). The name stays on the port, so a plugin that still
    // calls it costs one line and goes on loading. The line names the
    // retirement and where a status chip lives. Nothing is read
    // from the arguments beyond a name for the line, so no call can
    // raise and none takes a seat.
    let retired_events = events.clone();
    let status_segment = lua.create_function(move |_, args: mlua::MultiValue| {
        let name = args
            .front()
            .and_then(|arg| {
                arg.as_string()
                    .map(|name| String::from_utf8_lossy(&name.as_bytes()).into_owned())
            })
            .unwrap_or_else(|| "no name".to_owned());
        log(
            &retired_events,
            format!(
                "`dropterm.status_segment` is retired: '{name}' takes no seat; a status chip is a panel view with `container = '{}'`",
                crate::core::plugins_manifest::CHIPS_BAND_ID
            ),
        );
        Ok(())
    })?;

    // The tab-title provider seat: one handler, the last
    // registration wins (tab-titles spec) — titles are stable
    // keybind-independent identity, so a silent replacement would
    // read as breakage; the seat spends one line on each observable
    // step, the replacement named as such.
    let tab_title_seat = lua.create_table()?;
    let seat_for_register = tab_title_seat.clone();
    let seat_events = events.clone();
    let seat_owner = Rc::clone(current_plugin);
    let tab_title = lua.create_function(move |lua, handler: Function| {
        let replaced = seat_for_register.get::<Option<Table>>(1)?.is_some();
        let entry = lua.create_table()?;
        entry.set("handler", handler)?;
        entry.set("owner", seat_owner.borrow().clone())?;
        seat_for_register.set(1, entry)?;
        log(
            &seat_events,
            if replaced {
                "the tab title provider was replaced"
            } else {
                "a tab title provider registered"
            },
        );
        Ok(())
    })?;

    // The strip's decoration seat (panel-bands decision 13,
    // tab-chips-compose): one entry `{ handler, owner }` per plugin, in
    // registration order, since every registered source is asked and
    // the answers merge. A plugin registering again replaces its own
    // entry where it stands — the same slot, so its precedence against
    // the others never moves — and each observable step spends its
    // line, the plugin's id leading.
    let tab_chips_seat = lua.create_table()?;
    let chips_for_register = tab_chips_seat.clone();
    let chips_events = events.clone();
    let chips_owner = Rc::clone(current_plugin);
    let tab_chips = lua.create_function(move |lua, handler: Function| {
        let owner = chips_owner.borrow().clone();
        // The plugin's own entry, where it stands; a first registration
        // takes the next slot.
        let mut slot = chips_for_register.raw_len() + 1;
        let mut replaced = false;
        for stood in 1..=chips_for_register.raw_len() {
            let entry: Table = chips_for_register.get(stood)?;
            if entry.get::<Option<String>>("owner")? == owner {
                slot = stood;
                replaced = true;
                break;
            }
        }
        let entry = lua.create_table()?;
        entry.set("handler", handler)?;
        entry.set("owner", owner)?;
        chips_for_register.set(slot, entry)?;
        log(
            &chips_events,
            format!(
                "{}: {}",
                source_name(chips_owner.borrow().as_deref()),
                if replaced {
                    "the tab chips source was replaced"
                } else {
                    "a tab chips source registered"
                }
            ),
        );
        Ok(())
    })?;

    // The tab rows seat (tab-rows spec): the decoration seat's shape,
    // one handler and the last registration wins, each observable step
    // spending its line.
    let tab_rows_seat = lua.create_table()?;
    let rows_for_register = tab_rows_seat.clone();
    let rows_events = events.clone();
    let rows_owner = Rc::clone(current_plugin);
    let tab_rows = lua.create_function(move |lua, handler: Function| {
        let replaced = rows_for_register.get::<Option<Table>>(1)?.is_some();
        let entry = lua.create_table()?;
        entry.set("handler", handler)?;
        entry.set("owner", rows_owner.borrow().clone())?;
        rows_for_register.set(1, entry)?;
        log(
            &rows_events,
            if replaced {
                "the tab rows source was replaced"
            } else {
                "a tab rows source registered"
            },
        );
        Ok(())
    })?;

    // The command registry (script-commands spec): an array of
    // `{name, description, handler}` entries — the segment registry's
    // shape — with a repeated name replacing its slot's description
    // and handler in place (one live seat per name, the first
    // position kept). Names are slugs (the persisted id's charset);
    // an invalid name rejects with one line, never a raise.
    let command_table = lua.create_table()?;
    let commands_for_register = command_table.clone();
    let command_owner = Rc::clone(current_plugin);
    let command_events = events.clone();
    let command = lua.create_function(
        move |lua, (name, description, handler): (String, String, Function)| {
            if !valid_command_name(&name) {
                log(
                    &command_events,
                    format!(
                        "command '{name}' would not register: names are lowercase slugs \
                         (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters"
                    ),
                );
                return Ok(());
            }
            for slot in 1..=commands_for_register.raw_len() {
                let entry: Table = commands_for_register.get(slot)?;
                if entry.get::<String>("name")? == name {
                    entry.set("description", description)?;
                    entry.set("handler", handler)?;
                    entry.set("owner", command_owner.borrow().clone())?;
                    log(&command_events, format!("command '{name}' replaced"));
                    return Ok(());
                }
            }
            let entry = lua.create_table()?;
            entry.set("name", name.clone())?;
            entry.set("description", description)?;
            entry.set("handler", handler)?;
            entry.set("owner", command_owner.borrow().clone())?;
            commands_for_register.set(commands_for_register.raw_len() + 1, entry)?;
            log(&command_events, format!("command '{name}' registered"));
            Ok(())
        },
    )?;

    // v1's one host verb (script-commands spec): push an outbound
    // [`HostEvent::SendText`] and return — fire-and-forget both
    // directions, the host thread never blocks on the UI. Bus-global
    // (assumption 2): every handler holds it, not only command
    // handlers; the frame's ctx tab names the pane the write lands
    // on, and a call with no ctx tab (load-time, a segment handler)
    // drops with one line.
    let send_text_events = events.clone();
    let send_text_frame = frame.clone();
    let send_text = lua.create_function(move |_lua, text: String| {
        match send_text_frame.ctx_tab.get() {
            Some(tab) => {
                let _ = send_text_events.send(HostEvent::SendText { tab, text });
            }
            None => {
                log(
                    &send_text_events,
                    "send_text dropped: no ctx tab on this dispatch",
                );
            }
        }
        Ok(())
    })?;

    // --- the three calls (link-hooks Task 5): fire-and-forget
    // requests, one outbound event each, the shell acting at its drain.
    // Each validates at the port — a bad shape costs one log line and
    // emits nothing — and `run` reads the frame's ctx tab the way
    // `send_text` does.
    let open_url_events = events.clone();
    let open_url = lua.create_function(move |_lua, (url, opts): (Value, Value)| {
        match link_call_string("address", &url) {
            Ok(address) => match open_url_options(opts) {
                Ok(hide) => {
                    let _ = open_url_events.send(HostEvent::OpenUrl { url: address, hide });
                }
                Err(reason) => log(&open_url_events, format!("open_url {reason}")),
            },
            Err(reason) => log(&open_url_events, format!("open_url {reason}")),
        }
        Ok(())
    })?;

    let hide_events = events.clone();
    let hide = lua.create_function(move |_, ()| {
        let _ = hide_events.send(HostEvent::Hide);
        Ok(())
    })?;

    let run_events = events.clone();
    let run_frame = frame.clone();
    let run = lua.create_function(move |_lua, name: Value| {
        match link_call_string("name", &name) {
            Ok(name) => match run_frame.ctx_tab.get() {
                Some(tab) => {
                    let _ = run_events.send(HostEvent::RunRow {
                        tab,
                        name,
                        args: Vec::new(),
                    });
                }
                None => log(&run_events, "run dropped: no ctx tab on this dispatch"),
            },
            Err(reason) => log(&run_events, format!("run {reason}")),
        }
        Ok(())
    })?;

    let dialog_events = events.clone();
    let dialog = lua.create_function(move |lua, spec: Value| {
        // Validate at the port (dialog-slot DS1): the whole table
        // crosses via mlua's serde path into the contract's parser;
        // a bad shape costs one log line and opens nothing.
        let mut drops = Vec::new();
        let parsed = match lua.from_value::<serde_json::Value>(spec) {
            Ok(json) => crate::core::slots::parse_dialog(&json, &mut drops),
            Err(err) => {
                log(&dialog_events, format!("dialog would not convert: {err}"));
                return Ok(());
            }
        };
        // The removed styling keys' one-line-each record (SE2): a
        // dialog opens once, so the parse-time lines print once.
        for line in &drops {
            log(&dialog_events, line.clone());
        }
        match parsed {
            Ok(spec) => {
                let _ = dialog_events.send(HostEvent::OpenDialog { spec });
            }
            Err(err) => {
                log(&dialog_events, format!("dialog rejected: {err}"));
            }
        }
        Ok(())
    })?;

    // The panel-view registry (panel-slot spec): one seat per view
    // id, replacements logged, the sync reporting id + title in
    // registration order at every load/reload.
    let panel_views = lua.create_table()?;
    let panel_events = events.clone();
    let panel_registry = panel_views.clone();
    let panel_frame = frame.clone();
    let panel_manifests = Rc::clone(manifests);
    let panel_view = lua.create_function(
        move |lua, (id, config, handler): (String, Table, Function)| {
            // The port's own validation: the id's shape, the container
            // (a rail's word, the strip's, or a band a scanned
            // manifest declares, read off the shared manifests the
            // load has already applied), the title, and the Panel it
            // joins — a bad shape costs one line and takes no seat.
            if id.is_empty() {
                log(&panel_events, "panel_view rejected: the view id is empty");
                return Ok(());
            }
            let container: String = match config.get("container") {
                Ok(word) => word,
                Err(err) => {
                    log(&panel_events, format!("panel_view '{id}' rejected: {err}"));
                    return Ok(());
                }
            };
            let declared_band = panel_manifests
                .borrow()
                .iter()
                .any(|plugin| plugin.bands.iter().any(|band| band.id == container));
            if PanelSeat::of(&container).is_none()
                && container != plugins_manifest::SHELL_BAND_ID
                && !declared_band
            {
                log(
                    &panel_events,
                    format!(
                        "panel_view '{id}' rejected: the container '{container}' is not \
                         'right-rail', 'left-rail', 'tab-strip', or a band a manifest declares"
                    ),
                );
                return Ok(());
            }
            let Ok(title) = config.get::<String>("title") else {
                log(
                    &panel_events,
                    format!("panel_view '{id}' rejected: the title key is missing"),
                );
                return Ok(());
            };
            if title.is_empty() {
                log(
                    &panel_events,
                    format!("panel_view '{id}' rejected: the title is empty"),
                );
                return Ok(());
            }
            // The Panel the view joins (panel-float spec). The value is
            // matched as a string itself: mlua's typed `String` read
            // coerces a number, and `7` would pass as the slug "7".
            let mut panel = match config.get::<Value>("panel") {
                Ok(Value::Nil) => None,
                Ok(Value::String(text)) => {
                    let Ok(text) = text.to_str() else {
                        log(
                            &panel_events,
                            format!("panel_view '{id}' rejected: the panel is not UTF-8 text"),
                        );
                        return Ok(());
                    };
                    let text: &str = &text;
                    if !valid_command_name(text) {
                        log(
                            &panel_events,
                            format!(
                                "panel_view '{id}' rejected: the panel '{text}' {}",
                                not_a_slug()
                            ),
                        );
                        return Ok(());
                    }
                    Some(text.to_owned())
                }
                Ok(_) => {
                    log(
                        &panel_events,
                        format!("panel_view '{id}' rejected: the panel key is not a string"),
                    );
                    return Ok(());
                }
                Err(err) => return Err(err),
            };
            // Membership is read on a rail view alone, on either rail
            // (the owner's ruling of 2026-11-30): a view seated in
            // the strip or a band joins no Panel whatever its `panel`
            // says. Said once, and the seat stands.
            if let Some(named) = panel
                .clone()
                .filter(|_| PanelSeat::of(&container).is_none())
            {
                log(
                    &panel_events,
                    format!(
                        "panel_view '{id}' carries the panel '{named}' but is seated in \
                         '{container}': that view joins no panel"
                    ),
                );
                panel = None;
            }
            // One seat per id: a replacement takes the seat, logged
            // (the array registry scans by name — the segments'
            // array shape, the sync's walk unchanged), and the line
            // says when the seat moved to another surface.
            let mut replaced = false;
            let mut moved_from: Option<String> = None;
            for slot in 1..=panel_registry.raw_len() {
                if let Ok(entry) = panel_registry.get::<Table>(slot)
                    && entry.get::<String>("name").is_ok_and(|name| name == id)
                {
                    moved_from = entry
                        .get::<String>("container")
                        .ok()
                        .filter(|was| *was != container)
                        .or(moved_from);
                    panel_registry.set(slot, lua.create_table()?)?;
                    replaced = true;
                }
            }
            if let Some(from) = moved_from {
                log(
                    &panel_events,
                    format!(
                        "panel_view '{id}' replaced (one live seat, \
                         moved from '{from}' to '{container}')"
                    ),
                );
            } else if replaced {
                log(
                    &panel_events,
                    format!("panel_view '{id}' replaced (one live seat)"),
                );
            }
            let entry = lua.create_table()?;
            entry.set("name", id.clone())?;
            entry.set("title", title.clone())?;
            entry.set("container", container.clone())?;
            entry.set("handler", handler)?;
            entry.set("panel", panel)?;
            // The owner is the frame's stamp, the `output` port's own
            // read: the load stamp while a script loads (the load
            // stamps the frame beside the cell), the dispatching plugin
            // inside a handler, where the load-stamp cell reads nothing.
            entry.set("owner", panel_frame.dispatching_plugin())?;
            // Two keys, one table: the array slot the sync's walk
            // reads, and the id key the ask reads (the array's
            // replacement hole above keeps the sync skipping the dead
            // seat; the id key here is the live one, overwritten on
            // every re-registration).
            panel_registry.push(entry.clone())?;
            panel_registry.set(id, entry)?;
            Ok(())
        },
    )?;

    // The runtime style sheet (style-engine SE3): one call replaces
    // the caller's whole sheet. Each rule object parses by the engine's shared
    // rule parse; the sheet flows shell-ward as one StylesSync
    // report. A raise inside the table's construction follows the
    // standing handler error path (the argument conversion).
    let styles_events = events.clone();
    let styles_owner = Rc::clone(current_plugin);
    let styles = lua.create_function(move |lua, rules: Value| {
        let plugin = styles_owner.borrow().clone().ok_or_else(|| {
            mlua::Error::RuntimeError(
                "dropterm.styles outside a plugin script has no owner".to_owned(),
            )
        })?;
        let value = lua.from_value::<serde_json::Value>(rules)?;
        let Some(array) = value.as_array() else {
            log(
                &styles_events,
                format!("styles: the rules are not an array (plugin '{plugin}')"),
            );
            return Ok(());
        };
        let mut sheet = Vec::new();
        for raw_rule in array {
            let mut rule_logs = Vec::new();
            let parsed = crate::core::style_engine::parse_rule_object(raw_rule, &mut rule_logs);
            for line in rule_logs {
                log(
                    &styles_events,
                    format!("styles (plugin '{plugin}'): {line}"),
                );
            }
            if let Some((selector, declarations)) = parsed {
                sheet.push(crate::core::style_engine::Rule {
                    origin: crate::core::style_engine::RuleOrigin::Runtime {
                        plugin: plugin.clone(),
                    },
                    selector,
                    declarations,
                });
            }
        }
        log(
            &styles_events,
            format!(
                "styles sheet for '{plugin}': {} rule{} applied",
                sheet.len(),
                if sheet.len() == 1 { "" } else { "s" }
            ),
        );
        let _ = styles_events.send(HostEvent::StylesSync {
            plugin,
            rules: sheet,
        });
        Ok(())
    })?;

    // The output channel factory (output-channels spec): the calling
    // plugin is read off the frame, so a handler's channel is the
    // handler's own and a nested emit's is the nested handler's. The
    // name is a command slug — it becomes the section's `#id` in the
    // style tree — so it validates here; a bad name, a call no plugin
    // owns, and a bad options table each cost one line and return nil.
    // The optional second argument `{ panel = '<id>' }` names the
    // Panel the channel joins (panel-float spec).
    //
    // The channels this generation opened (panel-verbs spec), each
    // written beside its event: the `panels` port's read of a Panel
    // a channel makes stand.
    let opened_channels: SharedChannels = Rc::new(RefCell::new(Vec::new()));
    let output_events = events.clone();
    let output_frame = frame.clone();
    let output_channels = Rc::clone(&opened_channels);
    let output = lua.create_function(move |lua, (name, options): (Value, Value)| {
        let kind = name.type_name();
        let text = match lua.coerce_string(name) {
            Ok(Some(text)) => text,
            Ok(None) => {
                log(
                    &output_events,
                    format!("output channel rejected: the name is a {kind}, not a string"),
                );
                return Ok(Value::Nil);
            }
            Err(err) => return Err(err),
        };
        let Ok(text) = text.to_str() else {
            log(
                &output_events,
                "output channel rejected: the name is not UTF-8 text",
            );
            return Ok(Value::Nil);
        };
        let name: &str = &text;
        if !valid_command_name(name) {
            log(
                &output_events,
                format!(
                    "output channel '{name}' rejected: channel names are lowercase slugs \
                     (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters"
                ),
            );
            return Ok(Value::Nil);
        }
        let panel = match output_panel(lua, options) {
            Ok(panel) => panel,
            Err(reason) => {
                log(&output_events, format!("output channel '{name}' {reason}"));
                return Ok(Value::Nil);
            }
        };
        let Some(plugin) = output_frame.dispatching_plugin() else {
            log(
                &output_events,
                format!("output channel '{name}' dropped: no plugin owns this call"),
            );
            return Ok(Value::Nil);
        };
        // The handle's two methods close over the channel's identity,
        // so every handle speaks for the channel it was opened for.
        let line_events = output_events.clone();
        let line_plugin = plugin.clone();
        let line_name = name.to_owned();
        let line = lua.create_function(move |lua, (_handle, text): (Value, Value)| {
            let kind = text.type_name();
            let text = match lua.coerce_string(text) {
                Ok(Some(text)) => text,
                Ok(None) => {
                    log(
                        &line_events,
                        format!(
                            "output channel '{line_name}' (plugin '{line_plugin}'): \
                             the line is a {kind}, not a string or a number"
                        ),
                    );
                    return Ok(());
                }
                Err(err) => return Err(err),
            };
            let Ok(text) = text.to_str() else {
                log(
                    &line_events,
                    format!(
                        "output channel '{line_name}' (plugin '{line_plugin}'): \
                         the line is not UTF-8 text"
                    ),
                );
                return Ok(());
            };
            let (kept, cut) = cut_line(&text);
            if cut {
                log(
                    &line_events,
                    format!(
                        "output channel '{line_name}' (plugin '{line_plugin}'): \
                         a line longer than {MAX_LINE_BYTES} bytes was cut there"
                    ),
                );
            }
            let _ = line_events.send(HostEvent::OutputLine {
                plugin: line_plugin.clone(),
                name: line_name.clone(),
                text: kept.to_owned(),
            });
            Ok(())
        })?;
        let clear_events = output_events.clone();
        let clear_plugin = plugin.clone();
        let clear_name = name.to_owned();
        let clear = lua.create_function(move |_lua, _handle: Value| {
            let _ = clear_events.send(HostEvent::OutputClear {
                plugin: clear_plugin.clone(),
                name: clear_name.clone(),
            });
            Ok(())
        })?;
        let handle = lua.create_table()?;
        handle.set("line", line)?;
        handle.set("clear", clear)?;
        output_channels
            .borrow_mut()
            .push((plugin.clone(), panel.clone()));
        let _ = output_events.send(HostEvent::OutputOpen {
            plugin,
            name: name.to_owned(),
            panel,
        });
        Ok(Value::Table(handle))
    })?;

    // The state store's reader (plugin-storage spec): the calling
    // plugin is read off the frame, the output channel's rule, so a
    // handler reads its own plugin's keys and never a sibling's.
    // `get(key)` hands the stored value back as a fresh Lua value — a
    // copy, never a handle into the store — or nil for a key the
    // plugin never set. A wrong-shaped key, or a call no plugin owns,
    // costs one line and reads nil.
    let read_log = events.clone();
    let read_cell = Rc::clone(state);
    let read_frame = frame.clone();
    let get = lua.create_function(move |lua, key: Value| {
        let key = match state_key(&key) {
            Ok(key) => key,
            Err(line) => {
                log(&read_log, line);
                return Ok(Value::Nil);
            }
        };
        let Some(plugin) = read_frame.dispatching_plugin() else {
            log(&read_log, "state get dropped: no plugin owns this call");
            return Ok(Value::Nil);
        };
        let stored = read_cell
            .borrow()
            .values
            .get(&plugin)
            .and_then(|keys| keys.get(&key))
            .cloned();
        let Some(stored) = stored else {
            return Ok(Value::Nil);
        };
        match lua.to_value(&stored) {
            Ok(value) => Ok(value),
            Err(err) => {
                log(
                    &read_log,
                    format!("state get for '{plugin}' ('{key}') would not convert: {err}"),
                );
                Ok(Value::Nil)
            }
        }
    })?;

    // The state store's writer (plugin-storage spec): `set(key, value)`
    // stores the calling plugin's value; `set(key, nil)`, or a call
    // with no value, deletes the key. A value outside the vocabulary
    // (state_value_json) or one past a cap costs one line and writes
    // nothing — the store only ever moves by whole, admitted values.
    let write_log = events.clone();
    let write_cell = Rc::clone(state);
    let write_frame = frame.clone();
    let set = lua.create_function(move |lua, (key, value): (Value, Value)| {
        let key = match state_key(&key) {
            Ok(key) => key,
            Err(line) => {
                log(&write_log, line);
                return Ok(());
            }
        };
        let Some(plugin) = write_frame.dispatching_plugin() else {
            log(&write_log, "state set dropped: no plugin owns this call");
            return Ok(());
        };
        if value.is_nil() {
            let mut state = write_cell.borrow_mut();
            let Some(keys) = state.values.get_mut(&plugin) else {
                return Ok(());
            };
            if keys.remove(&key).is_none() {
                return Ok(());
            }
            if keys.is_empty() {
                state.values.remove(&plugin);
            }
            state.dirty = true;
            return Ok(());
        }
        let json = match state_value_json(lua, &value) {
            Ok(json) => json,
            Err(reason) => {
                log(&write_log, set_refusal(&plugin, &key, reason));
                return Ok(());
            }
        };
        let keys_after = write_cell
            .borrow()
            .values
            .get(&plugin)
            .map_or(0, |keys| keys.len() + usize::from(!keys.contains_key(&key)));
        if let Some(cap) = plugins_manifest::state_cap_broken(&key, &json, keys_after) {
            log(&write_log, set_refusal(&plugin, &key, cap));
            return Ok(());
        }
        let mut state = write_cell.borrow_mut();
        state.values.entry(plugin).or_default().insert(key, json);
        state.dirty = true;
        Ok(())
    })?;

    let state_table = lua.create_table()?;
    state_table.set("get", get)?;
    state_table.set("set", set)?;

    let progress = install_progress(lua, events, progress)?;
    let tabs = install_tabs(lua, events, tabs)?;
    let clipboard = install_clipboard(lua, events, Rc::new(DataControl))?;
    let panels = install_panels(
        lua,
        events,
        manifests,
        &panel_views,
        &opened_channels,
        panels,
    )?;

    let module = lua.create_table()?;
    module.set("on", on)?;
    module.set("emit", emit)?;
    module.set("styles", styles)?;
    module.set("status_segment", status_segment)?;
    module.set("tab_title", tab_title)?;
    module.set("tab_chips", tab_chips)?;
    module.set("tab_rows", tab_rows)?;
    module.set("command", command)?;
    module.set("send_text", send_text)?;
    module.set("open_url", open_url)?;
    module.set("hide", hide)?;
    module.set("run", run)?;
    module.set("dialog", dialog)?;
    module.set("panel_view", panel_view)?;
    module.set("output", output)?;
    module.set("state", state_table)?;
    module.set("progress", progress)?;
    module.set("tabs", tabs)?;
    module.set("clipboard", clipboard)?;
    module.set("panels", panels)?;
    let package: Table = lua.globals().get("package")?;
    let loaded: Table = package.get("loaded")?;
    loaded.set("dropterm", module)?;

    install_print(lua, events)?;
    Ok((
        registry,
        tab_title_seat,
        tab_chips_seat,
        tab_rows_seat,
        command_table,
        panel_views,
    ))
}

/// Install the `dropterm.progress` table (progress-slot spec): three
/// verbs over one seat, `open(id, opts)`, `advance(id, by)`, and
/// `finish(id)`. Every shape is validated here, so the seat only ever
/// sees whole values. Each successful change reports the whole item
/// over [`HostEvent::Progress`]; each wrong shape costs one line and
/// reports nothing, never a raise, so the handler runs on past it.
fn install_progress(
    lua: &Lua,
    events: &Sender<HostEvent>,
    seat: &SharedProgress,
) -> mlua::Result<Table> {
    let open_events = events.clone();
    let open_seat = Rc::clone(seat);
    let open = lua.create_function(move |_lua, (id, opts): (Value, Value)| {
        let id = match progress_id(&id) {
            Ok(id) => id,
            Err(reason) => {
                log(&open_events, format!("progress open {reason}"));
                return Ok(());
            }
        };
        let opts = match progress_options(opts) {
            Ok(opts) => opts,
            Err(reason) => {
                log(&open_events, format!("progress open '{id}' {reason}"));
                return Ok(());
            }
        };
        let mut seat = open_seat.borrow_mut();
        match seat.open(id.clone(), opts) {
            Err(ItemStanding(_)) => {
                log(
                    &open_events,
                    format!("progress '{id}' dropped: that item is already open"),
                );
            }
            Ok(ProgressOpen::Fresh) => {
                log(&open_events, format!("progress '{id}' opened"));
                report_progress(&open_events, &seat);
            }
            Ok(ProgressOpen::Replaced(prior)) => {
                log(
                    &open_events,
                    format!("progress '{id}' replaced '{}' (one live item)", prior.id),
                );
                report_progress(&open_events, &seat);
            }
        }
        Ok(())
    })?;

    let advance_events = events.clone();
    let advance_seat = Rc::clone(seat);
    let advance = lua.create_function(move |_lua, (id, by): (Value, Value)| {
        let id = match progress_id(&id) {
            Ok(id) => id,
            Err(reason) => {
                log(&advance_events, format!("progress advance {reason}"));
                return Ok(());
            }
        };
        // `by` defaults to 1; given, it is a positive whole number.
        let by = if matches!(by, Value::Nil) {
            1
        } else {
            let Some(count) = progress_count(&by) else {
                log(
                    &advance_events,
                    format!("progress advance '{id}' rejected: by must be a positive whole number"),
                );
                return Ok(());
            };
            count
        };
        let mut seat = advance_seat.borrow_mut();
        match seat.advance(&id, by) {
            Err(ItemMissing(_)) => {
                log(
                    &advance_events,
                    format!("progress advance '{id}' dropped: no item of that id is open"),
                );
            }
            // An indeterminate item has nothing to advance: quiet,
            // neither a line nor an event.
            Ok(None) => {}
            Ok(Some(_)) => report_progress(&advance_events, &seat),
        }
        Ok(())
    })?;

    let finish_events = events.clone();
    let finish_seat = Rc::clone(seat);
    let finish = lua.create_function(move |_lua, id: Value| {
        let id = match progress_id(&id) {
            Ok(id) => id,
            Err(reason) => {
                log(&finish_events, format!("progress finish {reason}"));
                return Ok(());
            }
        };
        let mut seat = finish_seat.borrow_mut();
        match seat.finish(&id) {
            Err(ItemMissing(_)) => {
                log(
                    &finish_events,
                    format!("progress finish '{id}' dropped: no item of that id is open"),
                );
            }
            Ok(()) => report_progress(&finish_events, &seat),
        }
        Ok(())
    })?;

    let progress = lua.create_table()?;
    progress.set("open", open)?;
    progress.set("advance", advance)?;
    progress.set("finish", finish)?;
    Ok(progress)
}

/// Install the `dropterm.tabs` table (panel-bands decision 16): the
/// eight tab verbs, each argument checked at the port against the tab
/// mirror the shell pushed. A wrong-shaped argument, an id the mirror
/// does not hold, or a `move` index outside the row costs one line and
/// answers `false`, never a raise. A good call answers `true` and
/// rides one outbound [`HostEvent::TabVerb`]; the shell applies it
/// through the path the strip's own callback takes, and a refusal only
/// the shell can know is said there. None is gated. A `move` index is
/// counted from 1, as Lua counts, and crosses as the 0-based row.
fn install_tabs(lua: &Lua, events: &Sender<HostEvent>, mirror: &SharedTabs) -> mlua::Result<Table> {
    let new_events = events.clone();
    let new = lua.create_function(move |_, (profile,): (mlua::Value,)| {
        let checked = match profile {
            mlua::Value::Nil => Ok(TabVerb::New { profile: None }),
            mlua::Value::String(name) => name
                .to_str()
                .map(|name| TabVerb::New {
                    profile: Some(name.to_owned()),
                })
                .map_err(|err| format!("rejected: the profile is not UTF-8: {err}")),
            _ => Err("rejected: the profile must be a name or nil".to_owned()),
        };
        Ok(tab_verb(&new_events, "new", checked))
    })?;

    let select_events = events.clone();
    let select_mirror = Rc::clone(mirror);
    let select = lua.create_function(move |_, (id,): (mlua::Value,)| {
        let checked = tab_id(&id, &select_mirror.borrow()).map(|tab| TabVerb::Select { tab });
        Ok(tab_verb(&select_events, "select", checked))
    })?;

    let close_events = events.clone();
    let close_mirror = Rc::clone(mirror);
    let close = lua.create_function(move |_, (id,): (mlua::Value,)| {
        let checked = tab_id(&id, &close_mirror.borrow()).map(|tab| TabVerb::Close { tab });
        Ok(tab_verb(&close_events, "close", checked))
    })?;

    let rename_events = events.clone();
    let rename_mirror = Rc::clone(mirror);
    let rename = lua.create_function(move |_, (id, title): (mlua::Value, mlua::Value)| {
        let checked = tab_id(&id, &rename_mirror.borrow()).and_then(|tab| {
            let mlua::Value::String(title) = title else {
                return Err("rejected: the title must be a string".to_owned());
            };
            title
                .to_str()
                .map(|title| TabVerb::Rename {
                    tab,
                    title: title.to_owned(),
                })
                .map_err(|err| format!("rejected: the title is not UTF-8: {err}"))
        });
        Ok(tab_verb(&rename_events, "rename", checked))
    })?;

    let duplicate_events = events.clone();
    let duplicate_mirror = Rc::clone(mirror);
    let duplicate = lua.create_function(move |_, (id,): (mlua::Value,)| {
        let checked = tab_id(&id, &duplicate_mirror.borrow()).map(|tab| TabVerb::Duplicate { tab });
        Ok(tab_verb(&duplicate_events, "duplicate", checked))
    })?;

    let move_events = events.clone();
    let move_mirror = Rc::clone(mirror);
    let move_tab = lua.create_function(move |_, (id, index): (mlua::Value, mlua::Value)| {
        let mirror = move_mirror.borrow();
        let checked = tab_id(&id, &mirror).and_then(|tab| {
            let mlua::Value::Integer(index) = index else {
                return Err("rejected: the index must be a whole number".to_owned());
            };
            match usize::try_from(index)
                .ok()
                .filter(|index| (1..=mirror.len()).contains(index))
            {
                Some(index) => Ok(TabVerb::Move { tab, to: index - 1 }),
                None => Err(format!(
                    "dropped: tab {tab} cannot move to index {index} of {}",
                    mirror.len()
                )),
            }
        });
        Ok(tab_verb(&move_events, "move", checked))
    })?;

    let pin_events = events.clone();
    let pin_mirror = Rc::clone(mirror);
    let pin = lua.create_function(move |_, (id,): (mlua::Value,)| {
        let checked = tab_id(&id, &pin_mirror.borrow()).map(|tab| TabVerb::Pin { tab });
        Ok(tab_verb(&pin_events, "pin", checked))
    })?;

    let label_events = events.clone();
    let label_mirror = Rc::clone(mirror);
    let label = lua.create_function(
        move |_, (id, text, color): (mlua::Value, mlua::Value, mlua::Value)| {
            let checked = tab_id(&id, &label_mirror.borrow()).and_then(|tab| {
                let mlua::Value::String(text) = text else {
                    return Err("rejected: the text must be a string".to_owned());
                };
                let text = text
                    .to_str()
                    .map_err(|err| format!("rejected: the text is not UTF-8: {err}"))?;
                // A nil color is `accent`; every other non-string and
                // every word outside the palette is the one refusal.
                let color = match color {
                    mlua::Value::Nil => None,
                    mlua::Value::String(word) => Some(
                        word.to_str()
                            .map_err(|_| {
                                "rejected: the color must be a palette word or nil".to_owned()
                            })?
                            .to_owned(),
                    ),
                    _ => {
                        return Err("rejected: the color must be a palette word or nil".to_owned());
                    }
                };
                crate::core::tabs::check_label(&text, color.as_deref())
                    .map(|label| TabVerb::Label { tab, label })
            });
            Ok(tab_verb(&label_events, "label", checked))
        },
    )?;

    let table = lua.create_table()?;
    table.set("new", new)?;
    table.set("select", select)?;
    table.set("close", close)?;
    table.set("rename", rename)?;
    table.set("duplicate", duplicate)?;
    table.set("move", move_tab)?;
    table.set("pin", pin)?;
    table.set("label", label)?;
    Ok(table)
}

/// One tab id argument: a whole number the mirror holds. `Err` is the
/// refusal's line, after the verb's name.
fn tab_id(arg: &mlua::Value, mirror: &[u32]) -> Result<u32, String> {
    let mlua::Value::Integer(id) = arg else {
        return Err("rejected: the tab id must be a whole number".to_owned());
    };
    let Ok(id) = u32::try_from(*id) else {
        return Err(format!("dropped: no tab has the id {id}"));
    };
    if mirror.contains(&id) {
        Ok(id)
    } else {
        Err(format!("dropped: no tab has the id {id}"))
    }
}

/// One verb's answer: a good call rides its event and answers `true`;
/// a refusal costs one line, the verb's name first, and answers
/// `false`.
fn tab_verb(events: &Sender<HostEvent>, verb: &str, checked: Result<TabVerb, String>) -> bool {
    match checked {
        Ok(verb_out) => {
            let _ = events.send(HostEvent::TabVerb(verb_out));
            true
        }
        Err(reason) => {
            log(events, format!("dropterm.tabs.{verb} {reason}"));
            false
        }
    }
}

/// The reads a `dropterm.panels` call is judged by (panel-verbs
/// spec), cloned into the table's closures: the manifests'
/// declarations, the live view registry, this generation's channels,
/// and the shell's mirror, the four of [`panel_stands`].
#[derive(Clone)]
struct PanelReads {
    manifests: SharedManifests,
    views: Table,
    channels: SharedChannels,
    mirror: SharedPanels,
}

impl PanelReads {
    /// The call's id: a slug a Panel stands behind. `Err` is the
    /// refusal's line, after the call's name.
    fn standing(&self, arg: &Value) -> Result<String, String> {
        let id = panel_id(arg)?;
        match panel_stands(
            &id,
            &self.manifests,
            &self.views,
            &self.channels,
            &self.mirror,
        ) {
            Ok(true) => Ok(id),
            Ok(false) => Err(format!("dropped: no panel '{id}' stands")),
            Err(err) => Err(format!("dropped: the panel registry would not read: {err}")),
        }
    }
}

/// Install the `dropterm.panels` table (panel-verbs spec): `open`,
/// `float`, and `dock`, each naming one Panel by its id; `open` and
/// `float` take a `bounds` beside it, a suggestion for the Panel's
/// first open. The id is checked at the port, and so is whether a
/// Panel of that id stands, by [`panel_stands`]' reads: a bad id, or
/// an id nothing stands behind, costs one line and answers `false`,
/// never a raise. So does a `bounds` that is neither a table nor nil
/// ([`parse_panel_bounds`]); a malformed table costs one line and the
/// call goes on with no suggestion. A good call answers `true` and
/// rides one outbound [`HostEvent::PanelVerb`]; the shell applies it
/// through the path the user's own controls take, and a refusal only
/// it can know is said there. No `close`: close is dock back, the
/// owner's ruling. None is gated and no ctx tab is read, so every
/// handler can call.
fn install_panels(
    lua: &Lua,
    events: &Sender<HostEvent>,
    manifests: &SharedManifests,
    views: &Table,
    channels: &SharedChannels,
    mirror: &SharedPanels,
) -> mlua::Result<Table> {
    let reads = PanelReads {
        manifests: Rc::clone(manifests),
        views: views.clone(),
        channels: Rc::clone(channels),
        mirror: Rc::clone(mirror),
    };
    // `open` and `float`: an id, then the suggestion.
    let suggestible = |call: PanelCall| {
        let events = events.clone();
        let reads = reads.clone();
        lua.create_function(move |_lua, (id, bounds): (Value, Value)| {
            let checked = reads.standing(&id);
            let suggestion = match &checked {
                Err(_) => None,
                Ok(panel) => match parse_panel_bounds(&bounds) {
                    Ok(Bounds::None) => None,
                    Ok(Bounds::At(suggestion)) => Some(suggestion),
                    Ok(Bounds::Malformed(reason)) => {
                        log(
                            &events,
                            format!(
                                "dropterm.panels.{} '{panel}': the bounds are malformed \
                                 ({reason}); the Panel opens where the cascade puts it",
                                call.name()
                            ),
                        );
                        None
                    }
                    Err(reason) => {
                        log(&events, format!("dropterm.panels.{} {reason}", call.name()));
                        return Ok(false);
                    }
                },
            };
            Ok(panel_verb(&events, call, checked, suggestion))
        })
    };
    // `dock`: an id alone; anything after it is Lua's own extra
    // argument, ignored with no line.
    let plain = {
        let events = events.clone();
        let reads = reads.clone();
        lua.create_function(move |_lua, (id,): (Value,)| {
            Ok(panel_verb(
                &events,
                PanelCall::Dock,
                reads.standing(&id),
                None,
            ))
        })
    };
    let table = lua.create_table()?;
    table.set("open", suggestible(PanelCall::Open)?)?;
    table.set("float", suggestible(PanelCall::Float)?)?;
    table.set("dock", plain?)?;
    Ok(table)
}

/// How a call's `bounds` argument read (panel-verbs decision 8): no
/// suggestion; a suggestion, its four numbers as given; or a table
/// with something wrong, whose reason is said at one line while the
/// call goes on with no suggestion. A second argument that is neither
/// a table nor nil is none of these: the parse's `Err`, a refusal.
#[derive(Debug, PartialEq)]
enum Bounds {
    None,
    At(PanelSuggestion),
    Malformed(String),
}

/// Read a call's `bounds` argument (panel-verbs decision 8), pure over
/// the value: nil is no suggestion; anything but a table is the
/// refusal; a table is read field by field, `x`, `y`, `width`, and
/// `height`, each matched by hand as an integer or a number and each
/// required finite (mlua's typed number read coerces a numeric
/// string); a missing field, a non-number, and a negative size are
/// malformed. The clamp is the shell's, which alone knows the
/// drop-down's size, so zero and a size under the minimum parse.
#[expect(
    clippy::cast_precision_loss,
    reason = "a Lua integer of pixels: f32 is exact far past any drop-down"
)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "a bounds' fraction rounds at f32's precision, the screen's own"
)]
fn parse_panel_bounds(arg: &Value) -> Result<Bounds, String> {
    if matches!(arg, Value::Nil) {
        return Ok(Bounds::None);
    }
    let Value::Table(table) = arg else {
        return Err(format!(
            "rejected: the bounds are of type {}, not table",
            arg.type_name()
        ));
    };
    let field = |name: &'static str| -> Result<f32, String> {
        let value: Value = table
            .get(name)
            .map_err(|err| format!("{name} would not read: {err}"))?;
        let number = match &value {
            Value::Integer(number) => *number as f32,
            Value::Number(number) if number.is_finite() => *number as f32,
            Value::Number(_) => return Err(format!("{name} is not finite")),
            Value::Nil => return Err(format!("{name} is missing")),
            other => {
                return Err(format!(
                    "{name} is of type {}, not number",
                    other.type_name()
                ));
            }
        };
        match (name, number) {
            ("width" | "height", size) if size < 0. => Err(format!("{name} is negative")),
            _ => Ok(number),
        }
    };
    let read = || -> Result<PanelSuggestion, String> {
        let (x, y) = (field("x")?, field("y")?);
        let (w, h) = (field("width")?, field("height")?);
        Ok(PanelSuggestion { x, y, w, h })
    };
    Ok(match read() {
        Ok(suggestion) => Bounds::At(suggestion),
        Err(reason) => Bounds::Malformed(reason),
    })
}

/// One Panel id argument (panel-verbs spec): a slug, the rule a
/// command name and a channel name follow. `Err` is the refusal's
/// line, after the call's name.
fn panel_id(arg: &Value) -> Result<String, String> {
    let Value::String(text) = arg else {
        return Err(format!(
            "rejected: the panel id is of type {}, not string",
            arg.type_name()
        ));
    };
    let Ok(text) = text.to_str() else {
        return Err("rejected: the panel id is not UTF-8 text".to_owned());
    };
    let text: &str = &text;
    if !valid_command_name(text) {
        return Err(format!("rejected: the panel id '{text}' {}", not_a_slug()));
    }
    Ok(text.to_owned())
}

/// Whether a member makes the Panel `id` stand (panel-verbs spec): a
/// view's or a channel's `panel` is the id, or is absent and its
/// plugin is, which is the auto-Panel's rule. The registry and the
/// shell's derivation read the pair the same way.
fn names_panel(id: &str, plugin: &str, panel: Option<&str>) -> bool {
    panel == Some(id) || (panel.is_none() && plugin == id)
}

/// Whether a Panel of the id stands, by what the host itself knows
/// beside the shell's mirror (panel-verbs spec): the mirror; a
/// manifest's declaration, since a declared Panel stands from its
/// manifest alone; a live rail view, by [`names_panel`] over its
/// owner and its `panel`; and a channel this generation opened, the
/// same way. A view seated in a band or the strip makes nothing
/// stand. The host thread is serial and the drain reads in channel
/// order, so the event that makes a Panel stand is always drained
/// before a call that names it.
fn panel_stands(
    id: &str,
    manifests: &SharedManifests,
    views: &Table,
    channels: &SharedChannels,
    mirror: &SharedPanels,
) -> mlua::Result<bool> {
    let stands = mirror.borrow().iter().any(|panel| panel == id)
        || manifests
            .borrow()
            .iter()
            .any(|plugin| plugin.panels.iter().any(|panel| panel.id == id))
        || channels
            .borrow()
            .iter()
            .any(|(plugin, panel)| names_panel(id, plugin, panel.as_deref()))
        || view_names_panel(views, id)?;
    Ok(stands)
}

/// Whether a live view in the registry makes the Panel `id` stand: a
/// rail view, on either rail, whose owner and `panel` [`names_panel`]
/// accepts. The live entries are the string-keyed ones: a replaced
/// seat leaves an empty table in its array slot, and the id key is
/// overwritten at every re-registration.
fn view_names_panel(views: &Table, id: &str) -> mlua::Result<bool> {
    for pair in views.pairs::<Value, Value>() {
        let (Value::String(_), Value::Table(entry)) = pair? else {
            continue;
        };
        if PanelSeat::of(&entry.get::<String>("container")?).is_none() {
            continue;
        }
        let panel = entry.get::<Option<String>>("panel")?;
        let owner = entry.get::<Option<String>>("owner")?;
        if owner
            .as_deref()
            .is_some_and(|owner| names_panel(id, owner, panel.as_deref()))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// One Panel call's answer: a good call rides its event, its
/// suggestion beside it, and answers `true`; a refusal costs one line,
/// the call's name first, and answers `false`.
fn panel_verb(
    events: &Sender<HostEvent>,
    call: PanelCall,
    checked: Result<String, String>,
    bounds: Option<PanelSuggestion>,
) -> bool {
    match checked {
        Ok(panel) => {
            let _ = events.send(HostEvent::PanelVerb {
                call,
                panel,
                bounds,
            });
            true
        }
        Err(reason) => {
            log(events, format!("dropterm.panels.{} {reason}", call.name()));
            false
        }
    }
}

/// Install the `dropterm.clipboard` table (clipboard-verb spec):
/// `write(text, opts)` puts UTF-8 text on the clipboard, or on the
/// primary selection under `{ primary = true }`, and answers `true`
/// when it landed; `read(opts)` answers the clipboard's text, or
/// `nil` when it holds none. Every shape is validated here, and a
/// write over [`CLIPBOARD_CAP`] is refused before the transport is
/// asked, so the transport only ever sees whole, capped text. A wrong
/// shape, a refused call, and a failed one each cost one line and
/// answer `false` or `nil`, never a raise, so the handler runs on
/// past the call. No plugin owns the calls: they work at load time
/// and in any handler.
fn install_clipboard(
    lua: &Lua,
    events: &Sender<HostEvent>,
    io: Rc<dyn ClipboardTransport>,
) -> mlua::Result<Table> {
    let write_events = events.clone();
    let write_io = Rc::clone(&io);
    let write = lua.create_function(move |_lua, (text, opts): (Value, Value)| {
        let text = match clipboard_text(&text) {
            Ok(text) => text,
            Err(reason) => {
                log(&write_events, format!("clipboard write {reason}"));
                return Ok(Value::Boolean(false));
            }
        };
        let opts = match clipboard_options(opts) {
            Ok(opts) => opts,
            Err(reason) => {
                log(&write_events, format!("clipboard write {reason}"));
                return Ok(Value::Boolean(false));
            }
        };
        // The cap comes before the transport: a refused write opens
        // no socket.
        let landed = if text.len() > CLIPBOARD_CAP {
            Err(ClipboardRefusal::TextOverCap(text.len()))
        } else {
            write_io.write(&text, opts.primary)
        };
        match landed {
            Ok(()) => Ok(Value::Boolean(true)),
            Err(refusal) => {
                log(&write_events, format!("clipboard write {refusal}"));
                Ok(Value::Boolean(false))
            }
        }
    })?;

    let read_events = events.clone();
    let read = lua.create_function(move |lua, opts: Value| {
        let opts = match clipboard_options(opts) {
            Ok(opts) => opts,
            Err(reason) => {
                log(&read_events, format!("clipboard read {reason}"));
                return Ok(Value::Nil);
            }
        };
        match io.read(opts.primary) {
            Ok(Some(text)) => Ok(Value::String(lua.create_string(text)?)),
            Ok(None) => Ok(Value::Nil),
            Err(refusal) => {
                log(&read_events, format!("clipboard read {refusal}"));
                Ok(Value::Nil)
            }
        }
    })?;

    let clipboard = lua.create_table()?;
    clipboard.set("write", write)?;
    clipboard.set("read", read)?;
    Ok(clipboard)
}

/// `dropterm.clipboard.write`'s text argument (clipboard-verb spec): a
/// UTF-8 string passes; anything else is the rest of the one log line
/// the call costs.
fn clipboard_text(text: &Value) -> Result<String, String> {
    match text {
        Value::String(text) => text
            .to_str()
            .map(|text| text.to_owned())
            .map_err(|_| "rejected: the text is not UTF-8 text".to_owned()),
        other => Err(format!(
            "rejected: the text is of type {}, not string",
            other.type_name()
        )),
    }
}

/// The one string argument of a link call (link-hooks Task 5):
/// `open_url`'s address, `run`'s row id. A literal string, never
/// coerced — a number or nil there is a script bug the log names. The
/// error is the rest of the call's one log line, after `<call> `.
fn link_call_string(noun: &str, value: &Value) -> Result<String, String> {
    match value {
        Value::String(text) => text
            .to_str()
            .map(|text| text.to_owned())
            .map_err(|_| format!("rejected: the {noun} is not UTF-8 text")),
        other => Err(format!(
            "rejected: the {noun} is of type {}, not string",
            other.type_name()
        )),
    }
}

/// `dropterm.open_url`'s options (link-hooks Task 5): an absent
/// argument, nil, or an exact table whose one known key is a boolean
/// `hide`, `false` when the call gave none. The error is the rest of
/// the call's one log line, after `open_url `.
fn open_url_options(opts: Value) -> Result<bool, String> {
    if matches!(opts, Value::Nil) {
        return Ok(false);
    }
    let Value::Table(table) = opts else {
        return Err(format!(
            "rejected: the options are a {}, not a table",
            opts.type_name()
        ));
    };
    let entries: Vec<(Value, Value)> = table
        .pairs()
        .collect::<mlua::Result<_>>()
        .map_err(|err| format!("rejected: the options would not read: {err}"))?;
    let mut hide = false;
    for (key, value) in entries {
        let Value::String(key) = key else {
            return Err(format!(
                "rejected: an option key is of type {}, not string",
                key.type_name()
            ));
        };
        let Ok(key) = key.to_str() else {
            return Err("rejected: an option key is not UTF-8 text".to_owned());
        };
        let key: &str = &key;
        match key {
            "hide" => match value {
                Value::Boolean(set) => hide = set,
                other => {
                    return Err(format!(
                        "rejected: hide is of type {}, not boolean",
                        other.type_name()
                    ));
                }
            },
            other => return Err(format!("rejected: unknown option '{other}' (hide)")),
        }
    }
    Ok(hide)
}

/// The rest of a "not a slug" line, in the manifest's own words: the
/// rule a Panel id shares with command and channel names.
fn not_a_slug() -> String {
    format!(
        "is not a lowercase slug (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters"
    )
}

/// `dropterm.output`'s options (panel-float spec): the one-key table
/// `{ panel }`, the Panel the channel joins, read off the Lua table
/// itself as [`clipboard_options`] reads its own. An absent table is a
/// channel of the plugin's auto-Panel. The value is matched as a
/// string itself, since mlua's typed `String` read coerces a number.
/// The error is the rest of the call's one log line, after
/// `output channel '{name}' `.
fn output_panel(lua: &Lua, opts: Value) -> Result<Option<String>, String> {
    if matches!(opts, Value::Nil) {
        return Ok(None);
    }
    let Value::Table(table) = opts else {
        return Err(format!(
            "rejected: the options are a {}, not a table",
            opts.type_name()
        ));
    };
    let entries: Vec<(Value, Value)> = table
        .pairs()
        .collect::<mlua::Result<_>>()
        .map_err(|err| format!("rejected: the options would not read: {err}"))?;
    let mut panel = None;
    for (key, value) in entries {
        let Value::String(key) = key else {
            return Err(format!(
                "rejected: an option key is of type {}, not string",
                key.type_name()
            ));
        };
        let Ok(key) = key.to_str() else {
            return Err("rejected: an option key is not UTF-8 text".to_owned());
        };
        let key: &str = &key;
        match key {
            "panel" => {
                let slug = match &value {
                    Value::String(text) => match text.to_str() {
                        Ok(text) => {
                            let text: &str = &text;
                            valid_command_name(text).then(|| text.to_owned())
                        }
                        Err(_) => return Err("rejected: the panel is not UTF-8 text".to_owned()),
                    },
                    _ => None,
                };
                let Some(slug) = slug else {
                    return Err(format!(
                        "rejected: the panel '{}' {}",
                        display_value(lua, value.clone()),
                        not_a_slug()
                    ));
                };
                panel = Some(slug);
            }
            other => {
                return Err(format!("rejected: unknown option '{other}' (panel)"));
            }
        }
    }
    Ok(panel)
}

/// `dropterm.clipboard`'s options (clipboard-verb spec): the one-key
/// table `{ primary }`, read off the Lua table itself as
/// [`progress_options`] reads its own. An absent table is the regular
/// clipboard. The error is the rest of the call's one log line, after
/// `clipboard <verb> `.
fn clipboard_options(opts: Value) -> Result<ClipboardOptions, String> {
    if matches!(opts, Value::Nil) {
        return Ok(ClipboardOptions::default());
    }
    let Value::Table(table) = opts else {
        return Err(format!(
            "rejected: the options are a {}, not a table",
            opts.type_name()
        ));
    };
    let entries: Vec<(Value, Value)> = table
        .pairs()
        .collect::<mlua::Result<_>>()
        .map_err(|err| format!("rejected: the options would not read: {err}"))?;
    let mut options = ClipboardOptions::default();
    for (key, value) in entries {
        let Value::String(key) = key else {
            return Err(format!(
                "rejected: an option key is of type {}, not string",
                key.type_name()
            ));
        };
        let Ok(key) = key.to_str() else {
            return Err("rejected: an option key is not UTF-8 text".to_owned());
        };
        let key: &str = &key;
        match key {
            "primary" => {
                let Value::Boolean(flag) = value else {
                    return Err(format!(
                        "rejected: primary is of type {}, not boolean",
                        value.type_name()
                    ));
                };
                options.primary = flag;
            }
            other => {
                return Err(format!("rejected: unknown option '{other}' (primary)"));
            }
        }
    }
    Ok(options)
}

/// One whole-item report to the shell (progress-slot spec): the seat
/// as it stands, an empty one included.
fn report_progress(events: &Sender<HostEvent>, seat: &ProgressSeat) {
    let _ = events.send(HostEvent::Progress {
        item: seat.item().cloned(),
    });
}

/// A progress verb's id argument (progress-slot spec): a UTF-8 string
/// in the command slug's shape, the rule every script id follows. The
/// error is the rest of the call's one log line, after
/// `progress <verb> `.
fn progress_id(id: &Value) -> Result<String, String> {
    let Value::String(text) = id else {
        return Err(format!(
            "rejected: the id is of type {}, not string",
            id.type_name()
        ));
    };
    let Ok(text) = text.to_str() else {
        return Err("rejected: the id is not UTF-8 text".to_owned());
    };
    let id: &str = &text;
    if !valid_command_name(id) {
        return Err(format!(
            "'{id}' rejected: ids are lowercase slugs (letters, digits, hyphens) \
             up to {MAX_COMMAND_NAME_LEN} characters"
        ));
    }
    Ok(id.to_owned())
}

/// `dropterm.progress.open`'s options (progress-slot spec): the
/// closed keyset `title`, `total`, `cancellable`, read off the Lua
/// table itself. The serde bridge is not the reader here: it
/// flattens a mixed table and nulls a non-finite number where the
/// port must refuse both. An absent table is every default. The
/// error is the rest of the call's one log line, after
/// `progress open '<id>' `.
fn progress_options(opts: Value) -> Result<ProgressOptions, String> {
    if matches!(opts, Value::Nil) {
        return Ok(ProgressOptions::default());
    }
    let Value::Table(table) = opts else {
        return Err(format!(
            "rejected: the options are a {}, not a table",
            opts.type_name()
        ));
    };
    let entries: Vec<(Value, Value)> = table
        .pairs()
        .collect::<mlua::Result<_>>()
        .map_err(|err| format!("rejected: the options would not read: {err}"))?;
    let mut options = ProgressOptions::default();
    for (key, value) in entries {
        let Value::String(key) = key else {
            return Err(format!(
                "rejected: an option key is of type {}, not string",
                key.type_name()
            ));
        };
        let Ok(key) = key.to_str() else {
            return Err("rejected: an option key is not UTF-8 text".to_owned());
        };
        let key: &str = &key;
        match key {
            "title" => {
                let Value::String(title) = value else {
                    return Err(format!(
                        "rejected: the title is of type {}, not string",
                        value.type_name()
                    ));
                };
                let Ok(title) = title.to_str() else {
                    return Err("rejected: the title is not UTF-8 text".to_owned());
                };
                if title.is_empty() {
                    return Err("rejected: the title is empty".to_owned());
                }
                options.title = Some(title.to_string());
            }
            "total" => {
                options.total = match value {
                    Value::Nil => None,
                    other => Some(progress_count(&other).ok_or_else(|| {
                        "rejected: total must be a positive whole number".to_owned()
                    })?),
                };
            }
            "cancellable" => {
                let Value::Boolean(flag) = value else {
                    return Err(format!(
                        "rejected: cancellable is of type {}, not boolean",
                        value.type_name()
                    ));
                };
                options.cancellable = flag;
            }
            other => {
                return Err(format!(
                    "rejected: unknown option '{other}' (title, total, cancellable)"
                ));
            }
        }
    }
    Ok(options)
}

/// A Lua value as one of the item's positive whole counters: a Lua
/// integer, or a float with no fraction (the `10.0` a computed total
/// may arrive as) that fits `u32`. Anything else is `None`.
fn progress_count(value: &Value) -> Option<u32> {
    match value {
        Value::Integer(count) => u32::try_from(*count).ok().filter(|count| *count > 0),
        Value::Number(number) => {
            // The cast truncates nothing by the check it feeds: the
            // float is admitted only when it reads back as the cast's
            // own value, which makes it a whole number in range.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "admitted only when it reads back as the cast's own value"
            )]
            let count = *number as u32;
            #[expect(
                clippy::float_cmp,
                reason = "exactness is the test: a float passes only as the integer's own value"
            )]
            let exact = f64::from(count) == *number;
            (count > 0 && exact).then_some(count)
        }
        _ => None,
    }
}

/// A state verb's key argument (plugin-storage spec): a UTF-8 string
/// passes; anything else is the one log line the call costs — never a
/// raise, so the handler runs on past it.
fn state_key(key: &Value) -> Result<String, String> {
    match key {
        Value::String(text) => text
            .to_str()
            .map(|text| text.to_string())
            .map_err(|_| "state key rejected: the key is not UTF-8 text".to_owned()),
        other => Err(format!(
            "state key rejected: the key is of type {}, not string",
            other.type_name()
        )),
    }
}

/// The one line a refused `set` costs: the plugin, the key, the reason.
fn set_refusal(plugin: &str, key: &str, reason: impl fmt::Display) -> String {
    format!("state set rejected for '{plugin}' ('{key}'): {reason}")
}

/// The most tables one state value may nest (plugin-storage spec):
/// what the state file can hold and still read back. The file wraps
/// every value in two objects of its own — the store's and the
/// plugin's — and the JSON reader stops at its 128th nested
/// container, so a value may nest 125 tables. The bridge would carry
/// three more; one of those lands on disk and makes the next launch
/// read the whole file as malformed, every plugin's state with it. So
/// the walk refuses it first, and the walk itself, which recurses
/// once per table, stays well inside the host thread's stack. Pinned
/// by the round trip at the cap:
/// `a_value_at_the_nesting_cap_round_trips_through_the_file_and_one_deeper_is_refused`.
const MAX_STATE_DEPTH: usize = 125;

/// Why a Lua value sits outside the state vocabulary
/// (plugin-storage spec): each is the one line its `set` costs.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Unstorable {
    /// A function, a thread, or userdata.
    Unsupported(&'static str),
    /// A string that is not UTF-8 text.
    NotUtf8,
    /// NaN or an infinity.
    NonFinite,
    /// Neither an array (integer keys exactly `1..n`) nor an object
    /// (string keys only).
    NotArrayOrObject,
    /// A table among its own ancestors.
    Recursive,
    /// Nested past [`MAX_STATE_DEPTH`] tables.
    TooDeep,
    /// A table the interpreter would not let the host walk.
    Unreadable,
}

impl fmt::Display for Unstorable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(kind) => write!(f, "a value of type {kind} cannot be stored"),
            Self::NotUtf8 => f.write_str("a string must be UTF-8 text"),
            Self::NonFinite => f.write_str("a number must be finite"),
            Self::NotArrayOrObject => f.write_str(
                "a table must be an array (keys exactly 1..n) or an object (string keys only)",
            ),
            Self::Recursive => f.write_str("a table that contains itself cannot be stored"),
            Self::TooDeep => write!(f, "a value may nest at most {MAX_STATE_DEPTH} tables deep"),
            Self::Unreadable => f.write_str("a table could not be read"),
        }
    }
}

/// Check a Lua value against the state vocabulary (plugin-storage
/// spec) before the bridge converts it: a boolean, an integer, a
/// finite number, a UTF-8 string, an array, or an object of those.
/// The bridge alone is not enough — it encodes a mixed table as its
/// array part and reads a non-finite number as `null` (the bridge
/// pins) — so this walk is what makes those shapes cost their one
/// line instead. `ancestors` holds the tables enclosing `value` on
/// the way down: a table found among them contains itself. A nil
/// never reaches the walk — `set` deletes on it first.
fn check_storable(value: &Value, ancestors: &mut Vec<Table>) -> Result<(), Unstorable> {
    match value {
        Value::Nil | Value::Boolean(_) | Value::Integer(_) => Ok(()),
        Value::Number(number) if number.is_finite() => Ok(()),
        Value::Number(_) => Err(Unstorable::NonFinite),
        Value::String(text) => text.to_str().map(|_| ()).map_err(|_| Unstorable::NotUtf8),
        Value::Table(table) => {
            if ancestors.contains(table) {
                return Err(Unstorable::Recursive);
            }
            if ancestors.len() >= MAX_STATE_DEPTH {
                return Err(Unstorable::TooDeep);
            }
            ancestors.push(table.clone());
            let checked = check_table(table, ancestors);
            ancestors.pop();
            checked
        }
        other => Err(Unstorable::Unsupported(other.type_name())),
    }
}

/// One table's shape and its values: string keys only make an object,
/// integer keys exactly `1..n` an array, an empty table an object —
/// anything else is neither — and every value is checked in turn.
fn check_table(table: &Table, ancestors: &mut Vec<Table>) -> Result<(), Unstorable> {
    let mut integer_keys: Vec<i64> = Vec::new();
    let mut all_strings = true;
    let mut all_integers = true;
    for pair in table.pairs::<Value, Value>() {
        let (key, value) = pair.map_err(|_| Unstorable::Unreadable)?;
        match key {
            Value::String(_) => all_integers = false,
            Value::Integer(index) => {
                all_strings = false;
                integer_keys.push(index);
            }
            _ => {
                all_strings = false;
                all_integers = false;
            }
        }
        check_storable(&value, ancestors)?;
    }
    integer_keys.sort_unstable();
    let is_array = all_integers
        && integer_keys
            .iter()
            .zip(1..)
            .all(|(index, slot)| *index == slot);
    if is_array || all_strings {
        Ok(())
    } else {
        Err(Unstorable::NotArrayOrObject)
    }
}

/// One Lua value's JSON for the state store (plugin-storage spec), or
/// the reason its `set` is refused: the walk admits only the
/// vocabulary, then the bridge converts. The bridge's own refusal —
/// never expected on an admitted value — is the same one line.
fn state_value_json(lua: &Lua, value: &Value) -> Result<serde_json::Value, String> {
    check_storable(value, &mut Vec::new()).map_err(|why| why.to_string())?;
    lua.from_value::<serde_json::Value>(value.clone())
        .map_err(|err| format!("the value would not convert: {err}"))
}

/// Deliver one event to every handler registered under it, on this
/// thread, in registration order. An event nobody registered for
/// dispatches to nobody, silently (the bus contract). A raising
/// handler costs one log line and never stops its siblings — unless
/// the raise is the hard cap's abort, which the hook already logged
/// and which unwinds every nested dispatch: a scripted `emit` inside a
/// handler shares the enclosing dispatch's frame, so the bounds
/// measure the whole command's work, nested emits included. The
/// audience narrows who runs; it never reorders them.
/// Who one dispatch reaches (panel-controls spec). The bus-wide
/// callers pass [`Audience::Bus`]; a rail field's event passes the
/// view's owner, so it reaches that plugin's handlers alone. An entry
/// with no owner (a handler registered from inside a handler) is in
/// no plugin list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Audience<'a> {
    /// Every handler registered for the event.
    Bus,
    /// Only the handlers whose entry carries one of these plugins.
    Plugins(&'a BTreeSet<String>),
}

impl<'a> Audience<'a> {
    /// Who a dispatch under the frame's ctx tab reaches
    /// (plugin-audience): the tab's scope when the tab is scoped, the
    /// bus otherwise. The host-driven `Emit` and a scripted `emit`
    /// both resolve through here, which is what makes a nested emit
    /// inherit its enclosing dispatch's scope: it never begins a unit,
    /// so the ctx tab it reads is the enclosing dispatch's.
    fn under_ctx_tab(scopes: &'a TabScopes, frame: &TimeoutFrame) -> Self {
        match tab_audience(scopes, frame) {
            Some(allowed) => Self::Plugins(allowed),
            None => Self::Bus,
        }
    }
}

/// The scope `tab` is under (plugin-audience): the plugins allowed to
/// reach it, or `None` when the map does not list the tab and it stands
/// on the bus. The one lookup: no dispatch site reads the map itself,
/// so the rule cannot fork between them.
fn tab_scope(scopes: &TabScopes, tab: u32) -> Option<&BTreeSet<String>> {
    scopes.get(&tab)
}

/// The scope the dispatch on the frame is under: [`tab_scope`] for the
/// frame's ctx tab, `None` too when the dispatch carries no tab.
fn tab_audience<'a>(scopes: &'a TabScopes, frame: &TimeoutFrame) -> Option<&'a BTreeSet<String>> {
    frame.ctx_tab.get().and_then(|tab| tab_scope(scopes, tab))
}

/// Whether `tab`'s scope lets `owner` reach it, for a dispatch site
/// that holds a tab id and an owner instead of a frame (the run gate,
/// the asks). An unscoped tab admits everyone; a scoped tab admits a
/// listed owner alone, so an ownerless entry, in no set, is left out.
fn scope_admits(scopes: &TabScopes, tab: u32, owner: Option<&str>) -> bool {
    match tab_scope(scopes, tab) {
        None => true,
        Some(allowed) => owner.is_some_and(|owner| allowed.contains(owner)),
    }
}

/// Who a command run of `name` would answer under (plugin-audience):
/// the run gate's resolution, which has to tell three cases apart.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CommandOwner {
    /// A plugin: the registry entry's owner when an entry stands, else
    /// the lazy plugin whose manifest declares the name, the one the
    /// activation gate would wake. `None` for a registered entry no
    /// scan stamped: ownerless, in no scope.
    Plugin(Option<String>),
    /// No registry entry and no lazy declarer: nobody would answer, so
    /// there is no owner to hold to a scope, and the ungated run logs
    /// its own nobody line.
    Nobody,
}

/// The plugin a command run of `name` would run under (plugin-audience),
/// as [`CommandOwner`] spells the three cases.
fn command_owner(commands: &Table, state: &ActivationState, name: &str) -> CommandOwner {
    for slot in 1..=commands.raw_len() {
        let Ok(entry) = commands.get::<Table>(slot) else {
            continue;
        };
        let Ok(entry_name) = entry.get::<String>("name") else {
            continue;
        };
        if entry_name == name {
            return CommandOwner::Plugin(entry.get::<Option<String>>("owner").ok().flatten());
        }
    }
    state
        .lazy_plugin_declaring(name)
        .map_or(CommandOwner::Nobody, |plugin| {
            CommandOwner::Plugin(Some(plugin))
        })
}

#[expect(
    clippy::too_many_arguments,
    reason = "one argument per dispatch input: the payload, the frame, the ctx carry's two sources, and the audience"
)]
fn dispatch(
    lua: &Lua,
    events: &Sender<HostEvent>,
    registry: &Table,
    event: &str,
    payload: &Value,
    frame: &TimeoutFrame,
    settings: &SharedSettings,
    manifests: &SharedManifests,
    audience: Audience<'_>,
) {
    let handlers: Option<Table> = match registry.get(event) {
        Ok(handlers) => handlers,
        Err(err) => {
            log(
                events,
                format!("the registry read for '{event}' failed: {err}"),
            );
            return;
        }
    };
    let Some(handlers) = handlers else {
        return;
    };
    for slot in 1..=handlers.raw_len() {
        let Ok(entry) = handlers.get::<Table>(slot) else {
            log(events, format!("a handler for '{event}' would not read"));
            continue;
        };
        let Ok(handler) = entry.get::<Function>("handler") else {
            log(events, format!("a handler for '{event}' would not read"));
            continue;
        };
        let owner = entry.get::<Option<String>>("owner").ok().flatten();
        if let Audience::Plugins(plugins) = audience
            && !owner
                .as_deref()
                .is_some_and(|owner| plugins.contains(owner))
        {
            continue;
        }
        let settings_json = settings_object(owner.as_deref(), settings, manifests, events);
        let Ok(settings_value) = lua.to_value(&serde_json::json!({ "settings": settings_json }))
        else {
            // Unreachable for JSON payloads; honest if it ever fires:
            // the handler runs without the carry.
            log(
                events,
                format!("the settings carry for '{event}' would not convert"),
            );
            continue;
        };
        // The payload stays the handler's first argument exactly as
        // documented; the settings ctx rides the second — an existing
        // one-parameter handler ignores it, a settings-aware one
        // reads it (plugin-manifest PM4).
        let _stamp = frame.stamp_plugin(owner);
        if let Err(err) = handler.call::<()>((payload.clone(), settings_value)) {
            if frame.hard_tripped.get() {
                // The hook logged the reload line; this interpreter is
                // about to be torn down and the abort unwinds silently.
                return;
            }
            log(events, format!("a handler for '{event}' raised: {err}"));
        }
    }
}

/// Ask the `link-open` chain for one link (clickable-text spec,
/// link-hooks Task 3), the walk its own beside [`dispatch`] because it
/// needs the answers: the user handlers first in registration order,
/// then the `core-links`-owned ones — the embedded plugins register
/// before the user's, so the two passes restore the spec's order. The
/// first decided answer wins and the handlers behind it never run; a
/// chain nobody decides replies `Pass` at once. Only handlers whose
/// owner the tab's scope admits are asked ([`scope_admits`], the rule
/// every per-tab dispatch follows). A raising handler costs one line
/// and passes — the hard cap's abort unwinds with no reply, as every
/// ask's does — and exactly one [`HostEvent::LinkAnswer`] is sent, one
/// per ask, stale-marked past the soft bound.
fn ask_link_open(
    generation: &Generation,
    token: u64,
    tab: u32,
    link: &LinkAsk,
    scopes: &TabScopes,
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
) {
    let handlers: Option<Table> = match generation.registry.get(LINK_OPEN_EVENT) {
        Ok(handlers) => handlers,
        Err(err) => {
            log(
                events,
                format!("the registry read for '{LINK_OPEN_EVENT}' failed: {err}"),
            );
            return;
        }
    };
    // The payload builds once: the one shape every handler sees,
    // `LinkHit::payload`'s keys and nothing else (link-hooks Task 2).
    let payload = match generation.lua.to_value(&link.payload(tab)) {
        Ok(payload) => payload,
        Err(err) => {
            log(
                events,
                format!("the payload for '{LINK_OPEN_EVENT}' would not convert: {err}"),
            );
            return;
        }
    };
    let Some(handlers) = handlers else {
        // Nobody registered for the chain: the reply is immediate —
        // the shell's floor takes it (link-open's safety net).
        reply_link_answer(events, token, LinkAnswer::Pass, frame);
        return;
    };
    // The chain's entries, read once: a malformed entry costs one line
    // and stands out of the walk, as in `dispatch`.
    let mut entries = Vec::new();
    for slot in 1..=handlers.raw_len() {
        let Ok(entry) = handlers.get::<Table>(slot).and_then(|entry| {
            Ok((
                entry.get::<Function>("handler")?,
                entry.get::<Option<String>>("owner")?,
            ))
        }) else {
            log(
                events,
                format!("a handler for '{LINK_OPEN_EVENT}' would not read"),
            );
            continue;
        };
        entries.push(entry);
    }
    // The walk's unit begins here, the asks' shape: the soft bound
    // arms over the whole trip, the reply marks what outlived it. The
    // link's tab is the ctx tab from here on, so a handler's calls
    // act on the link's own pane.
    frame.begin(true, format_args!("the link-open ask"));
    frame.ctx_tab.set(Some(tab));
    // The walk: two passes over the same registration order, the user
    // handlers then `core-links`. A decision ends both.
    let mut answer = LinkAnswer::Pass;
    'passes: for core_pass in [false, true] {
        for (handler, owner) in &entries {
            let is_core = owner.as_deref() == Some(plugins_manifest::CORE_LINKS_ID);
            if is_core != core_pass {
                continue;
            }
            if !scope_admits(scopes, tab, owner.as_deref()) {
                continue;
            }
            let settings_json = settings_object(
                owner.as_deref(),
                &generation.settings,
                &generation.manifests,
                events,
            );
            let Ok(settings_value) = generation
                .lua
                .to_value(&serde_json::json!({ "settings": settings_json }))
            else {
                // Unreachable for JSON payloads; honest if it ever
                // fires: the handler runs without the carry.
                log(
                    events,
                    format!("the settings carry for '{LINK_OPEN_EVENT}' would not convert"),
                );
                continue;
            };
            // The dispatch carry rides as it does everywhere: the
            // handler's owner is the stamp; the link's tab is already
            // the ctx tab, so the handler's calls act on its pane.
            let _stamp = frame.stamp_plugin(owner.clone());
            match handler.call::<Value>((payload.clone(), settings_value)) {
                Ok(value) => match link_answer_of(&value) {
                    Ok(Some(decided)) => {
                        answer = decided;
                        break 'passes;
                    }
                    Ok(None) => {}
                    Err(reason) => log(
                        events,
                        format!(
                            "a handler for '{LINK_OPEN_EVENT}' answered a shape \
                             the chain cannot read: {reason}"
                        ),
                    ),
                },
                Err(err) => {
                    if frame.hard_tripped.get() {
                        // The hook logged the reload line; the abort
                        // unwinds — no reply, as every ask's hard cap.
                        return;
                    }
                    log(
                        events,
                        format!("a handler for '{LINK_OPEN_EVENT}' raised: {err}"),
                    );
                }
            }
        }
    }
    reply_link_answer(events, token, answer, frame);
}

/// Send the chain's one reply: the answer as the walk left it, stale
/// when the unit outlived the soft bound (link-hooks Task 3).
fn reply_link_answer(
    events: &Sender<HostEvent>,
    token: u64,
    answer: LinkAnswer,
    frame: &TimeoutFrame,
) {
    let stale = frame.started.get().elapsed() >= SOFT_BOUND;
    let _ = events.send(HostEvent::LinkAnswer {
        token,
        answer,
        stale,
    });
}

/// Read one handler's answer (link-hooks Task 3): `{ handled = true }`
/// claims, `{ warn = 'text' }` refuses with its text, and every
/// undecided shape — no return, nil, the empty table, `{ handled =
/// false }` — passes without a line. A non-table answer, a table
/// carrying a key the chain does not know, or a malformed
/// `handled`/`warn` value costs one log line (the `Err`) and passes.
/// Both keys present, the warn takes it: a refusal is the more
/// specific intent.
fn link_answer_of(value: &Value) -> Result<Option<LinkAnswer>, String> {
    // No return reads as nil: the undecided shapes' first member, a
    // silent pass like the empty table's.
    if matches!(value, Value::Nil) {
        return Ok(None);
    }
    let Value::Table(table) = value else {
        return Err(format!(
            "an answer of type {}, not a table",
            answer_type_name(value)
        ));
    };
    let mut handled: Option<bool> = None;
    let mut warn: Option<String> = None;
    for pair in table.pairs::<String, Value>() {
        let (key, value) = pair.map_err(|err| err.to_string())?;
        match key.as_str() {
            "handled" => {
                handled =
                    Some(value.as_boolean().ok_or_else(|| {
                        format!("'handled' is {key}-shaped where a boolean stands")
                    })?);
            }
            "warn" => {
                let Value::String(text) = value else {
                    return Err("'warn' is not a string".to_owned());
                };
                warn = Some(text.to_string_lossy());
            }
            other => return Err(format!("the key '{other}' is not the chain's")),
        }
    }
    if let Some(text) = warn {
        return Ok(Some(LinkAnswer::Warn(text)));
    }
    if handled == Some(true) {
        return Ok(Some(LinkAnswer::Claimed));
    }
    Ok(None)
}

/// The word a log line names an answer's Lua type by: the chain's
/// one-line verdict for a non-table answer.
fn answer_type_name(value: &Value) -> &'static str {
    match value {
        Value::Nil => "nil",
        Value::Boolean(_) => "a boolean",
        Value::Integer(_) | Value::Number(_) => "a number",
        Value::String(_) => "a string",
        _ => "a value",
    }
}

/// Forward scripts' `print` to the host's log — the only channel a
/// headless host has (spec OQ-4's ruling): one line per call,
/// arguments tab-joined like Lua's own `print`.
fn install_print(lua: &Lua, events: &Sender<HostEvent>) -> mlua::Result<()> {
    let print = lua.create_function({
        let events = events.clone();
        move |lua, args: MultiValue| {
            let mut parts = Vec::new();
            for value in args {
                parts.push(display_value(lua, value));
            }
            log(&events, parts.join("\t"));
            Ok(())
        }
    })?;
    lua.globals().set("print", print)
}

/// Render one `print` argument the way the log can carry it: Lua's
/// own coercions for strings and numbers, the literal for nil and
/// booleans, and a plain "value" for everything else (real `print`
/// shows an address there; the log settles for honesty).
fn display_value(lua: &Lua, value: Value) -> String {
    match value {
        Value::Nil => "nil".to_owned(),
        Value::Boolean(flag) => flag.to_string(),
        other => match lua.coerce_string(other) {
            Ok(Some(text)) => text.to_string_lossy(),
            _ => "value".to_owned(),
        },
    }
}

/// The most one channel line carries, in bytes (output-channels
/// spec): a longer line is cut there, on its character boundary.
/// With the shell's line count this bounds what the rail lays out.
const MAX_LINE_BYTES: usize = 4096;

/// Cap one channel line at [`MAX_LINE_BYTES`] on its character
/// boundary: the kept text, and whether anything was cut.
fn cut_line(text: &str) -> (&str, bool) {
    if text.len() <= MAX_LINE_BYTES {
        return (text, false);
    }
    // The cap may fall inside a multi-byte character; the boundary
    // before it is a few bytes back at most (0 is always one).
    let mut end = MAX_LINE_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], true)
}

/// Load the active set's scripts (plugin-manifest spec): the scan
/// folds into `state` — its log lines land verbatim, the fresh
/// `AtStartup` plugins join the previously-active survivors (a lazy
/// plugin that activated stays active for the session; a plugin the
/// fresh scan no longer sees drops) — and each active plugin's
/// `plugins/<id>/plugin.lua` loads into the interpreter in id order so
/// registration order is deterministic. The loader is read-only —
/// nothing under the dir is written, moved, or renamed — and a missing
/// dir is the silent first run. A plugin dir without its script loads
/// nothing silently (its manifest rows still advertise); a script that
/// fails to parse or raises at load costs one log line and never stops
/// its siblings. Each script's load runs under the hard cap (never the
/// soft bound — a load has no result to go stale); a tripped cap
/// aborts the remaining files, which load with the recreated
/// interpreter's deferred reload. Every completed pass, a reload into
/// an empty dir included, ends with the registries' reports, each
/// its asking surface's source of truth: the tab-title seat's, the
/// command registry's, and the panel registry's (their specs). The
/// binary's embedded
/// plugins (panel-bands spec) load through this same path, first: the
/// merge puts each in front of the dir's scan, and its script is the
/// binary's own text where a dir plugin's is its file. Nothing is
/// written to disk.
#[expect(
    clippy::too_many_arguments,
    reason = "one registry table per script surface; the panel registry and the embedded list join their peers"
)]
fn load_scripts(
    lua: &Lua,
    tab_title: &Table,
    tab_chips: &Table,
    tab_rows: &Table,
    commands: &Table,
    panel_views: &Table,
    dir: &Path,
    embedded: &[crate::core::plugins_manifest::EmbeddedPlugin],
    events: &Sender<HostEvent>,
    frame: &TimeoutFrame,
    state: &mut ActivationState,
    current_plugin: &Rc<std::cell::RefCell<Option<String>>>,
) {
    let mut scan = plugins_manifest::scan(dir);
    plugins_manifest::merge_embedded(&mut scan, embedded);
    for line in &scan.logs {
        log(events, line);
    }
    state.apply_scan(&scan);
    // The active set's loadable scripts, resolved against the fresh
    // scan up front — a plugin dir without its script loads nothing
    // silently (the manifest rows still advertise; the empty dir is a
    // scaffold, not a failure). The walk is the scan's order, so the
    // embedded plugins load before every dir plugin whatever the ids'
    // order, and a later registration of one of their view ids takes
    // the seat; the dir plugins keep their id order, the one the scan
    // sorts by.
    let loadable: Vec<String> = {
        let active = &state.active;
        scan.plugins
            .iter()
            .filter(|plugin| plugin.has_script && active.contains(&plugin.id))
            .map(|plugin| plugin.id.clone())
            .collect()
    };
    for id in &loadable {
        // An embedded plugin's script is the binary's own text; a
        // dir plugin's is read from its file.
        let is_embedded = scan
            .plugins
            .iter()
            .any(|plugin| &plugin.id == id && plugin.embedded);
        let text = if let Some(plugin) = embedded
            .iter()
            .find(|plugin| is_embedded && plugin.id == *id)
        {
            plugin.script.to_owned()
        } else {
            let path = dir.join(id).join(SCRIPT_FILE_NAME);
            match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(err) => {
                    log(events, format!("skipped {id}: unreadable: {err}"));
                    continue;
                }
            }
        };
        // The owner stamp: every registration inside this exec reads
        // the plugin id into its entry's owner field — the ctx carry's
        // routing (plugin-manifest PM4). The generation's cell, shared
        // with the port closures.
        *current_plugin.borrow_mut() = Some(id.clone());
        frame.begin(false, format_args!("loading {id}"));
        let _stamp = frame.stamp_plugin(Some(id.clone()));
        let result = lua.load(text).set_name(id.clone()).exec();
        *current_plugin.borrow_mut() = None;
        match result {
            Ok(()) => log(events, format!("loaded {id}")),
            Err(err) => {
                if frame.hard_tripped.get() {
                    // The hook logged the reload line already; this
                    // generation is dying — its successor's load
                    // carries the next sync.
                    return;
                }
                log(events, format!("skipped {id}: {err}"));
            }
        }
    }
    sync_tab_title_provider(tab_title, events);
    sync_tab_chips_provider(tab_chips, events);
    sync_tab_rows_provider(tab_rows, events);
    sync_commands(commands, events);
    sync_panel_views(panel_views, events);
}

/// Report the live panel-view registry — the id+title rows in
/// registration order — at every load/reload (panel-slot spec), the
/// rail's titled sections' source of truth, empty after a reload
/// into an empty dir. Each row carries the Panel the view joins and
/// the plugin that registered it (panel-float spec), so a membership
/// change is a changed report.
fn sync_panel_views(views: &Table, events: &Sender<HostEvent>) {
    let mut rows = Vec::new();
    for slot in 1..=views.raw_len() {
        match views.get::<Table>(slot).and_then(|entry| {
            Ok((
                entry.get::<String>("name")?,
                entry.get::<String>("title")?,
                entry.get::<String>("container")?,
                entry.get::<Option<String>>("panel")?,
                entry.get::<Option<String>>("owner")?,
            ))
        }) {
            Ok((id, title, container, panel, plugin)) => rows.push(PanelViewRow {
                id,
                title,
                container,
                panel,
                plugin,
            }),
            Err(err) => log(events, format!("the panel registry would not read: {err}")),
        }
    }
    let _ = events.send(HostEvent::PanelViewsSync { views: rows });
}

/// Read a provider seat's handler (the title provider's or the tab
/// rows source's): `None` when no registration stands, or when the
/// seat will not read, which costs one line naming `seat_name` and
/// reads the same (nobody to call).
fn read_provider(seat: &Table, seat_name: &str, events: &Sender<HostEvent>) -> Option<Function> {
    let entry: Option<Table> = match seat.get(1) {
        Ok(entry) => entry,
        Err(err) => {
            log(events, format!("{seat_name} would not read: {err}"));
            return None;
        }
    };
    let entry = entry?;
    match entry.get("handler") {
        Ok(provider) => provider,
        Err(err) => {
            log(events, format!("{seat_name} would not read: {err}"));
            None
        }
    }
}

/// Report the tab-title seat's truth at every load/reload
/// (tab-titles spec): present when a `dropterm.tab_title` handler
/// stands, absent after a reload into none — the asking side's gate.
fn sync_tab_title_provider(seat: &Table, events: &Sender<HostEvent>) {
    let present = read_provider(seat, "the tab title seat", events).is_some();
    let _ = events.send(HostEvent::TabTitleProvider { present });
}

/// Report the decoration seat's sources at every load/reload (panel-
/// bands decision 13, tab-chips-compose): their owners in registration
/// order, `sync_panel_views`' shape, and empty after a reload into none
/// — the asking side's gate, and the list a changed set of sources is
/// read against.
fn sync_tab_chips_provider(seat: &Table, events: &Sender<HostEvent>) {
    let sources = tab_chips_sources(seat, events)
        .into_iter()
        .map(|source| source.owner)
        .collect();
    let _ = events.send(HostEvent::TabChipsProvider { sources });
}

/// Report the tab rows seat's truth at every load/reload (tab-rows
/// spec): present when a `dropterm.tab_rows` handler stands, absent
/// after a reload into none: the asking side's gate.
fn sync_tab_rows_provider(seat: &Table, events: &Sender<HostEvent>) {
    let present = read_provider(seat, "the tab rows seat", events).is_some();
    let _ = events.send(HostEvent::TabRowsProvider { present });
}

/// Report the live command registry — name, description, and owning
/// plugin per entry, registration order — at every load/reload
/// (script-commands spec): the keybind editor's runtime rows read this
/// and nothing else, so rows exist only for live commands (a persisted
/// binding for a dead command stays in the file, inert). The handlers
/// stay host-side.
fn sync_commands(commands: &Table, events: &Sender<HostEvent>) {
    let mut rows = Vec::new();
    for slot in 1..=commands.raw_len() {
        let read = commands.get::<Table>(slot).and_then(|entry| {
            Ok((
                entry.get::<String>("name")?,
                entry.get::<String>("description")?,
                entry.get::<Option<String>>("owner")?,
            ))
        });
        match read {
            Ok((name, description, plugin)) => rows.push(CommandRow {
                name,
                description,
                plugin,
            }),
            Err(err) => log(
                events,
                format!("the command registry would not read: {err}"),
            ),
        }
    }
    let _ = events.send(HostEvent::CommandsSync { commands: rows });
}

/// Call the tab-title provider once per ask entry in one interpreter
/// trip (tab-titles spec), the soft/hard bounds over the trip whole.
/// A string answer lands verbatim — the empty string included (spec
/// OQ-1's pin) — a nil lands as the default-title fallback, and a
/// tab the provider raised on omits from the reply so the asking
/// side keeps its prior title; the first raise of a trip spends the
/// one line, the siblings stay quiet (one verdict per trip, not one
/// per tab). No provider registered sends no reply at all. Past the
/// soft bound the reply is flagged stale — the drain drops it whole;
/// a hard-cap abort sends no reply. A tab whose scope leaves the
/// seat's owner out is left out of the trip and of the reply
/// (plugin-audience), so it keeps its prior title.
fn query_tab_titles(
    generation: &Generation,
    token: u64,
    tabs: &[TabTitleAsk],
    scopes: &TabScopes,
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
) {
    let Some(provider) = read_provider(&generation.tab_title, "the tab title seat", events) else {
        return;
    };
    // The seat's owner resolves once: one provider, one settings carry
    // for the whole trip (plugin-manifest PM4).
    let owner = seat_owner(&generation.tab_title);
    let settings_json = settings_object(
        owner.as_deref(),
        &generation.settings,
        &generation.manifests,
        events,
    );
    // The scope gate (plugin-audience), ahead of the interpreter trip:
    // an excluded tab costs the provider no call. The provider is not
    // told how many tabs it was not shown; its ctx is the tabs it may
    // decorate.
    let asked: Vec<&TabTitleAsk> = tabs
        .iter()
        .filter(|ask| scope_admits(scopes, ask.tab, owner.as_deref()))
        .collect();
    frame.begin(true, format_args!("the tab title query"));
    let _stamp = frame.stamp_plugin(owner);
    let mut values = Vec::new();
    let mut raise_logged = false;
    for ask in asked {
        let mut ctx = serde_json::json!({
            "tab": ask.tab,
            "title": ask.title,
            "settings": settings_json,
        });
        // The folder and the profile name are keys only when the tab
        // has them, so a handler reads nil for a tab with neither.
        if let Some(object) = ctx.as_object_mut() {
            put_tab_facts(object, ask);
        }
        let Ok(value) = generation.lua.to_value(&ctx) else {
            // Unreachable for JSON payloads; honest if it ever fires:
            // the tab omits, its prior title keeps.
            continue;
        };
        match provider.call::<Option<String>>(value) {
            Ok(title) => values.push(TabTitleValue {
                tab: ask.tab,
                title,
            }),
            Err(err) => {
                if frame.hard_tripped.get() {
                    // The hook logged the reload line; the abort
                    // unwinds — no reply, the tabs keep their priors.
                    return;
                }
                if !raise_logged {
                    log(events, format!("the tab title provider raised: {err}"));
                    raise_logged = true;
                }
            }
        }
    }
    let stale = frame.started.get().elapsed() >= SOFT_BOUND;
    let _ = events.send(HostEvent::TabTitles {
        token,
        stale,
        values,
    });
}

/// The decoration's keys, in the order `merge_decoration` walks them;
/// a round's bookkeeping keeps this order beside the merged keys.
const DECORATION_KEYS: [&str; 3] = ["badge", "class", "tip"];

/// One asked tab's standing in a tab-chips round: whether any source's
/// list carried it (only then does the reply give the tab a value),
/// the keys merged so far, and, per key, the source that stood it last
/// — the earlier source a clash line names.
#[derive(Clone)]
struct TabChipsStanding {
    asked: bool,
    /// `None` until a source sets a key on the tab.
    decoration: Option<TabDecoration>,
    /// By [`DECORATION_KEYS`]' order: the walk's source that stood the
    /// key last.
    stood_by: [Option<usize>; DECORATION_KEYS.len()],
}

impl TabChipsStanding {
    fn new() -> Self {
        Self {
            asked: false,
            decoration: None,
            stood_by: [None; DECORATION_KEYS.len()],
        }
    }
}

/// One `dropterm.tab_chips` source as the seat stores it: the handler
/// and the plugin that registered it.
struct TabChipsSource {
    handler: Function,
    owner: Option<String>,
}

/// How a line names a `dropterm.tab_chips` source: the plugin that
/// registered it, or `script` when no loader stamped the entry.
fn source_name(owner: Option<&str>) -> &str {
    owner.unwrap_or("script")
}

/// The `dropterm.tab_chips` sources standing on the seat, in
/// registration order. An entry that will not read costs one line and
/// stands out of the walk: there is nobody there to call.
fn tab_chips_sources(seat: &Table, events: &Sender<HostEvent>) -> Vec<TabChipsSource> {
    let mut sources = Vec::new();
    for slot in 1..=seat.raw_len() {
        match seat.get::<Table>(slot).and_then(|entry| {
            Ok(TabChipsSource {
                handler: entry.get("handler")?,
                owner: entry.get("owner")?,
            })
        }) {
            Ok(source) => sources.push(source),
            Err(err) => log(
                events,
                format!("the tab chips seat's entry {slot} would not read: {err}"),
            ),
        }
    }
    sources
}

/// Ask every strip decoration source, once each, and merge their
/// answers into one reply (panel-bands decision 13, tab-chips-compose).
/// The sources walk in registration order, and each gets a trip of its
/// own over the tabs its owner's scope admits: the source receives
/// that list's state and answers, per tab id, a table of `badge`,
/// `class`, and `tip`. Every key a source sets overwrites what an
/// earlier source stood there, a clash costing one line naming both.
///
/// The reply gives a value to every tab some source was asked about —
/// the merged decoration, or `None` when no source set a key on it, so
/// it clears — and none to a tab no source may reach (it keeps its
/// prior decoration). No source registered sends no reply at all.
///
/// Fail to default, per source: a malformed entry costs one line and
/// that entry alone, and a raise or an answer that is not a table
/// costs one line and the source's whole contribution — never a
/// sibling's. Every line names the source, its plugin id leading, and
/// no script's answer raises past the host.
///
/// The bounds are each trip's own, and two carry a trap: `begin`
/// restarts the frame's clock per unit, so the reply's `stale` (any
/// trip past the soft bound, dropped whole at the drain) is carried
/// across the trips; and a hard-cap abort returns with no reply and
/// without beginning another unit, so the flag the host loop reads
/// stands.
fn query_tab_chips(
    generation: &Generation,
    token: u64,
    tabs: &[TabChipsAsk],
    scopes: &TabScopes,
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
) {
    let sources = tab_chips_sources(&generation.tab_chips, events);
    if sources.is_empty() {
        return;
    }
    let names: Vec<&str> = sources
        .iter()
        .map(|source| source_name(source.owner.as_deref()))
        .collect();
    let mut standing = vec![TabChipsStanding::new(); tabs.len()];
    let mut stale = false;
    for (index, source) in sources.iter().enumerate() {
        // The scope gate (plugin-audience), ahead of the interpreter
        // trip: the list the source reads is the tabs its owner may
        // decorate.
        let admitted: Vec<usize> = (0..tabs.len())
            .filter(|&position| scope_admits(scopes, tabs[position].tab, source.owner.as_deref()))
            .collect();
        for &position in &admitted {
            standing[position].asked = true;
        }
        let list: Vec<serde_json::Value> = admitted
            .iter()
            .map(|&position| {
                let ask = &tabs[position];
                let mut row = serde_json::json!({ "id": ask.tab, "title": ask.title });
                if let Some(object) = row.as_object_mut() {
                    put_tab_facts(object, ask);
                    put_tab_label(object, ask.label.as_ref());
                }
                row
            })
            .collect();
        frame.begin(true, format_args!("the tab chips query ({})", names[index]));
        let _stamp = frame.stamp_plugin(source.owner.clone());
        let Ok(ctx) = generation.lua.to_value(&list) else {
            // Unreachable for a JSON payload; honest if it ever fires:
            // no reply, every decoration keeps.
            return;
        };
        let answer = match source.handler.call::<mlua::Value>(ctx) {
            Ok(mlua::Value::Table(answer)) => Some(answer),
            // A nil answer is the empty one: the source sets nothing.
            Ok(mlua::Value::Nil) => None,
            Ok(_) => {
                log(
                    events,
                    format!(
                        "{}: the tab chips source answered without a table: nothing lands",
                        names[index]
                    ),
                );
                None
            }
            Err(err) => {
                if frame.hard_tripped.get() {
                    // The hook logged the reload line; the abort unwinds
                    // here: no reply and no further unit begun, so the
                    // flag the host loop reads stands and every
                    // decoration keeps.
                    return;
                }
                log(
                    events,
                    format!("{}: the tab chips source raised: {err}", names[index]),
                );
                None
            }
        };
        for &position in &admitted {
            let ask = &tabs[position];
            match tab_entry(&generation.lua, answer.as_ref(), ask.tab) {
                Ok(Some(from)) => {
                    let tab = &mut standing[position];
                    let set = [
                        from.badge.is_some(),
                        from.class.is_some(),
                        from.tip.is_some(),
                    ];
                    let (clashes, merged) = match tab.decoration.take() {
                        Some(mut into) => {
                            let clashes = merge_decoration(&mut into, &from);
                            (clashes, into)
                        }
                        None => (Vec::new(), from),
                    };
                    tab.decoration = Some(merged);
                    for key in &clashes {
                        // The merge names keys it walked, and a clash is
                        // a key a source stood.
                        let slot = DECORATION_KEYS
                            .iter()
                            .position(|known| known == key)
                            .expect("the merge names a decoration key");
                        let earlier = tab.stood_by[slot].expect("a clash is a key a source stood");
                        log(
                            events,
                            format!(
                                "{}: the tab chips source's '{key}' for tab {} stands over {}'s",
                                names[index], ask.tab, names[earlier]
                            ),
                        );
                    }
                    for (slot, set) in set.into_iter().enumerate() {
                        if set {
                            tab.stood_by[slot] = Some(index);
                        }
                    }
                }
                // The source left the tab out, or gave an empty entry:
                // it sets nothing there.
                Ok(None) => {}
                Err(verdict) => log(
                    events,
                    format!(
                        "{}: the tab chips source's entry for tab {} {verdict}",
                        names[index], ask.tab
                    ),
                ),
            }
        }
        // Read before the next source's `begin` restarts the clock: a
        // stale read once after the walk would be the last trip's alone.
        stale |= frame.started.get().elapsed() >= SOFT_BOUND;
    }
    let values: Vec<TabChipValue> = tabs
        .iter()
        .zip(standing)
        .filter(|(_, standing)| standing.asked)
        .map(|(ask, standing)| TabChipValue {
            tab: ask.tab,
            decoration: standing.decoration,
        })
        .collect();
    let _ = events.send(HostEvent::TabChips {
        token,
        stale,
        values,
    });
}

/// One asked tab's entry off a decoration source's answer (panel-bands
/// decision 13): `Ok(None)` is no decoration (the entry was absent,
/// nil, or empty), `Ok(Some)` the three keys, and `Err` the verdict
/// that completes the refusal's line, since the source sets nothing on
/// that tab.
fn tab_entry(lua: &Lua, answer: Option<&Table>, tab: u32) -> Result<Option<TabDecoration>, String> {
    let Some(answer) = answer else {
        return Ok(None);
    };
    match answer.get::<mlua::Value>(tab) {
        Ok(mlua::Value::Nil) => Ok(None),
        Ok(entry @ mlua::Value::Table(_)) => {
            let json = lua
                .from_value::<serde_json::Value>(entry)
                .map_err(|err| format!("would not convert: {err}"))?;
            crate::core::tabs::parse_tab_decoration(&json)
                .map_err(|refusal| format!("was refused: {refusal}"))
        }
        Ok(_) => Err("was refused: the entry is not a table".to_owned()),
        Err(err) => Err(format!("would not read: {err}")),
    }
}

/// Call the tab rows source over the whole tab list, one interpreter
/// trip (tab-rows spec), the soft/hard bounds over the trip whole.
/// The source receives every tab's row and answers, per tab id, a
/// table of `class`, `wrap`, and `rows`; a tab the answer leaves out,
/// or whose entry is nil or empty, is the app's own tab. A nil answer
/// is the empty one: every tab returns to the app's own. A malformed
/// entry (any other key, a value of the wrong type, a field row, an
/// entry that is not a table) costs one line and omits its tab from
/// the reply, so that tab keeps its prior content. The shared rows
/// parse's dropped-key notes are logged one line each, as a view's
/// are. A raising trip costs one line and answers nothing; an answer
/// that is neither a table nor nil lands nothing. No source registered
/// sends no reply at all. Past the soft bound the reply is flagged
/// stale, and a hard-cap abort sends no reply.
fn query_tab_rows(
    generation: &Generation,
    token: u64,
    tabs: &[TabRowsAsk],
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
) {
    let Some(source) = read_provider(&generation.tab_rows, "the tab rows seat", events) else {
        return;
    };
    let list: Vec<serde_json::Value> = tabs
        .iter()
        .map(|ask| {
            let mut row =
                serde_json::json!({ "id": ask.tab, "title": ask.title, "name": ask.name });
            if let Some(object) = row.as_object_mut() {
                put_tab_facts(object, ask);
                put_tab_label(object, ask.label.as_ref());
            }
            row
        })
        .collect();
    let reply = |values: Vec<TabRowValue>| {
        let stale = frame.started.get().elapsed() >= SOFT_BOUND;
        let _ = events.send(HostEvent::TabRows {
            token,
            stale,
            values,
        });
    };
    frame.begin(true, format_args!("the tab rows query"));
    let _stamp = frame.stamp_plugin(seat_owner(&generation.tab_rows));
    let Ok(ctx) = generation.lua.to_value(&list) else {
        // Unreachable for a JSON payload; honest if it ever fires: no
        // reply, every tab keeps its content.
        return;
    };
    let answer = match source.call::<mlua::Value>(ctx) {
        Ok(answer) => answer,
        Err(err) => {
            if frame.hard_tripped.get() {
                // The hook logged the reload line; the abort unwinds:
                // no reply, every tab keeps its content.
                return;
            }
            log(events, format!("the tab rows source raised: {err}"));
            reply(Vec::new());
            return;
        }
    };
    let answer = match answer {
        // A nil answer is the empty one: every tab is the app's own.
        mlua::Value::Nil => None,
        mlua::Value::Table(answer) => Some(answer),
        _ => {
            log(
                events,
                "the tab rows source answered without a table: nothing lands",
            );
            reply(Vec::new());
            return;
        }
    };
    let mut values = Vec::new();
    for ask in tabs {
        match tab_rows_entry(&generation.lua, answer.as_ref(), ask.tab) {
            Ok((content, drops)) => {
                for line in &drops {
                    log(events, line.clone());
                }
                values.push(TabRowValue {
                    tab: ask.tab,
                    content,
                });
            }
            Err(verdict) => {
                log(
                    events,
                    format!("the tab rows source's entry for tab {} {verdict}", ask.tab),
                );
            }
        }
    }
    reply(values);
}

/// One asked tab's entry off the tab rows source's answer (tab-rows
/// spec): `Ok(None)` is the app's own tab (the entry was absent, nil,
/// or empty), `Ok(Some)` the class, the wrap choice, and the rows, and
/// `Err` the verdict that completes the refusal's line, since the tab
/// omits from the reply and keeps its prior content. The shared rows
/// parse's dropped-key notes ride back beside the content.
fn tab_rows_entry(
    lua: &Lua,
    answer: Option<&Table>,
    tab: u32,
) -> Result<(Option<TabContent>, Vec<String>), String> {
    let Some(answer) = answer else {
        return Ok((None, Vec::new()));
    };
    match answer.get::<mlua::Value>(tab) {
        Ok(mlua::Value::Nil) => Ok((None, Vec::new())),
        Ok(entry @ mlua::Value::Table(_)) => {
            let json = lua
                .from_value::<serde_json::Value>(entry)
                .map_err(|err| format!("would not convert: {err}"))?;
            let mut drops = Vec::new();
            crate::core::tabs::parse_tab_content(&json, &mut drops)
                .map(|content| (content, drops))
                .map_err(|refusal| format!("was refused: {refusal}"))
        }
        Ok(_) => Err("was refused: the entry is not a table".to_owned()),
        Err(err) => Err(format!("would not read: {err}")),
    }
}

/// The owner a provider seat's handler registered under: the plugin
/// whose settings and stamp an ask over that seat runs with, read as
/// the registry entries store it. `None` when the seat will not read,
/// which the ask's own read of the handler has already logged.
fn seat_owner(seat: &Table) -> Option<String> {
    seat.get::<Option<Table>>(1)
        .ok()
        .flatten()
        .and_then(|entry| entry.get::<Option<String>>("owner").ok().flatten())
}

/// Put a tab's folder and profile name on a provider's row, each
/// only when the tab has it. An absent fact is an absent key
/// (`status_ctx`'s rule): a JSON null crosses into Lua as a sentinel
/// userdata, which a handler's `if ctx.cwd then` reads as true.
fn put_tab_facts(
    row: &mut serde_json::Map<String, serde_json::Value>,
    ask: &impl crate::core::tabs::TabAsk,
) {
    if let Some(cwd) = ask.cwd() {
        row.insert("cwd".to_owned(), serde_json::json!(cwd));
    }
    if let Some(profile) = ask.profile() {
        row.insert("profile".to_owned(), serde_json::json!(profile));
    }
}

/// Put a tab's label on an ask row, only when the tab has one — the
/// [`put_tab_facts`] rule: an absent fact is an absent key, never a
/// null userdata a handler reads as true.
fn put_tab_label(row: &mut serde_json::Map<String, serde_json::Value>, label: Option<&TabLabel>) {
    if let Some(label) = label {
        row.insert(
            "label".to_owned(),
            serde_json::json!({ "text": label.text, "color": label.color }),
        );
    }
}

/// Ask the registered panel views for their content, one
/// interpreter trip (panel-slot spec): each view's handler runs with
/// an empty ctx (v1's carry — the ask is the content's own trip),
/// the answer validating through the contract's parser before it
/// crosses. A raise or an unusable answer omits its id — the prior
/// content keeps; a nil is carried as `None`, the fresh hide.
fn query_panel_views(
    generation: &Generation,
    token: u64,
    views: &[String],
    mirror: &serde_json::Value,
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
) {
    frame.begin(true, format_args!("the panel ask"));
    let mut values = Vec::new();
    let mut raise_logged = false;
    for id in views {
        let Ok(entry) = generation.panel_views.get::<Table>(id.clone()) else {
            continue;
        };
        let Ok(handler) = entry.get::<Function>("handler") else {
            continue;
        };
        let owner = entry.get::<Option<String>>("owner").ok().flatten();
        // The ctx fork (panel-bands): a view seated in a band
        // receives the status mirror flattened beside `settings`, so
        // a handler reads `ctx.clock`; a rail view's ctx is
        // `{ settings }` alone, whichever rail it stands on.
        let in_a_band = entry
            .get::<String>("container")
            .is_ok_and(|container| PanelSeat::of(&container).is_none());
        let ctx = serde_json::json!({
            "settings": settings_object(
                owner.as_deref(),
                &generation.settings,
                &generation.manifests,
                events,
            ),
        });
        let ctx = if in_a_band {
            let mut ctx = ctx;
            if let (Some(ctx), Some(mirror)) = (ctx.as_object_mut(), mirror.as_object()) {
                for (key, value) in mirror {
                    // The mirror's facts stand beside the settings,
                    // never over them.
                    if key != "settings" {
                        ctx.insert(key.clone(), value.clone());
                    }
                }
            }
            ctx
        } else {
            ctx
        };
        let ctx = generation.lua.to_value(&ctx).unwrap_or(mlua::Value::Nil);
        let _stamp = frame.stamp_plugin(owner);
        let answer = match handler.call::<Option<Table>>(ctx) {
            Ok(answer) => answer,
            Err(err) => {
                if frame.hard_tripped.get() {
                    // The hook logged the reload line; the abort
                    // unwinds — no reply, the views keep their priors.
                    return;
                }
                if !raise_logged {
                    log(events, format!("a panel view raised: {err}"));
                    raise_logged = true;
                }
                continue;
            }
        };
        let Some(answer) = answer else {
            values.push(PanelAnswerRow {
                id: id.clone(),
                content: None,
            });
            continue;
        };
        match generation
            .lua
            .from_value::<serde_json::Value>(mlua::Value::Table(answer))
        {
            Ok(json) => {
                let mut drops = Vec::new();
                match crate::core::slots::parse_panel_content(&json, &mut drops) {
                    Ok(content) => {
                        for line in &drops {
                            log(events, line.clone());
                        }
                        values.push(PanelAnswerRow {
                            id: id.clone(),
                            content: Some(content),
                        });
                    }
                    Err(err) => {
                        log(
                            events,
                            format!("panel view '{id}' answered without a usable value: {err}"),
                        );
                    }
                }
            }
            Err(err) => {
                log(
                    events,
                    format!("panel view '{id}' would not convert: {err}"),
                );
            }
        }
    }
    let stale = frame.started.get().elapsed() >= SOFT_BOUND;
    let _ = events.send(HostEvent::PanelAnswer {
        token,
        stale,
        values,
    });
}

/// Run one registered command's handler (script-commands spec):
/// fire-and-forget — no reply arm, the sending side never waits. The
/// handler receives `{ tab, settings }` (the invoking pane's id and
/// the settings carry) under the soft/hard bounds; a menu run's
/// `site` adds `selection`, `word`, and `cwd` beside them
/// (context-menu-rows spec), each a string or nil. An unknown name
/// dispatches to nobody with one
/// line (registered then reloaded away, or never registered — both
/// read the same from the press); a raise costs one line and the
/// registry keeps its siblings.
fn run_command(
    generation: &Generation,
    name: &str,
    tab: u32,
    labels: &[(u32, TabLabel)],
    site: Option<&MenuSite>,
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
) {
    for slot in 1..=generation.commands.raw_len() {
        let Ok(entry) = generation.commands.get::<Table>(slot) else {
            continue;
        };
        let Ok(entry_name) = entry.get::<String>("name") else {
            continue;
        };
        if entry_name != name {
            continue;
        }
        let Ok(handler) = entry.get::<Function>("handler") else {
            continue;
        };
        let owner = entry.get::<Option<String>>("owner").ok().flatten();
        let settings = settings_object(
            owner.as_deref(),
            &generation.settings,
            &generation.manifests,
            events,
        );
        let ctx = match site {
            None => {
                let mut ctx = serde_json::json!({
                    "tab": tab,
                    "settings": settings,
                });
                // The ctx tab's label, when it has one (tab-labels):
                // an absent key, a real nil in the handler. It rides
                // every run kind.
                if let Some((_, label)) = labels.iter().find(|(id, _)| *id == tab)
                    && let Some(fields) = ctx.as_object_mut()
                {
                    fields.insert(
                        "label".to_owned(),
                        serde_json::json!({ "text": label.text, "color": label.color }),
                    );
                }
                ctx
            }
            Some(site) => {
                let mut fields = serde_json::Map::new();
                fields.insert("tab".to_owned(), tab.into());
                fields.insert("settings".to_owned(), settings);
                // A value the site lacks is an absent key, a real nil
                // in the handler: a JSON null would cross as the serde
                // bridge's null userdata, which is not nil.
                for (key, value) in [
                    ("selection", site.selection.as_deref()),
                    ("word", site.word.as_deref()),
                    ("cwd", site.cwd.as_deref()),
                ] {
                    if let Some(value) = value {
                        fields.insert(key.to_owned(), serde_json::Value::String(value.to_owned()));
                    }
                }
                // The label, the ctx tab's own, on a menu run too.
                if let Some((_, label)) = labels.iter().find(|(id, _)| *id == tab) {
                    fields.insert(
                        "label".to_owned(),
                        serde_json::json!({ "text": label.text, "color": label.color }),
                    );
                }
                serde_json::Value::Object(fields)
            }
        };
        let Ok(value) = generation.lua.to_value(&ctx) else {
            // Unreachable for JSON payloads; honest if it ever fires:
            // nobody runs, one line.
            log(events, format!("command '{name}' would not build its ctx"));
            return;
        };
        frame.begin(true, format_args!("command '{name}'"));
        frame.ctx_tab.set(Some(tab));
        let _stamp = frame.stamp_plugin(owner);
        if let Err(err) = handler.call::<()>(value) {
            if frame.hard_tripped.get() {
                // The hook logged the reload line; the abort unwinds.
                return;
            }
            log(events, format!("command '{name}' raised: {err}"));
        }
        return;
    }
    log(
        events,
        format!("command '{name}' dispatched to nobody (not registered)"),
    );
}

/// Build a panel ask's ctx payload: the [`StatusInputs`] mirror, every
/// band input the tick already gathers, and nothing more (no engine
/// read rides the ask). Absent inputs are absent keys; durations cross
/// as seconds
/// (Lua numbers); the engine's standing reports carry their
/// protocol's own words. The scheme's red pair does not cross: v1
/// segments are plain text (assumption 2) — render tokens stay
/// shell-side.
pub fn status_ctx(inputs: &StatusInputs) -> serde_json::Value {
    use crate::core::terminal::{ProgramState, ProgressState};
    use serde_json::json;

    let grid =
        |pair: Option<(u16, u16)>| pair.map(|(cols, rows)| json!({ "cols": cols, "rows": rows }));
    let mut ctx = serde_json::Map::new();
    let mut put = |key: &str, value: serde_json::Value| {
        ctx.insert(key.to_owned(), value);
    };
    if let Some(home) = inputs.home {
        put("home", json!(home.display().to_string()));
    }
    if let Some(cwd) = inputs.cwd {
        put("cwd", json!(cwd.display().to_string()));
    }
    if let Some(report) = inputs.reported_cwd.as_ref() {
        put(
            "reported_cwd",
            json!({ "host": report.host.clone(), "path": report.path.clone() }),
        );
    }
    if let Some(hostname) = inputs.hostname {
        put("hostname", json!(hostname));
    }
    put("shell", json!(inputs.shell));
    if let Some(profile) = inputs.profile_name {
        put("profile_name", json!(profile));
    }
    put("zoom_adj", json!(inputs.zoom_adj));
    put("zoom_step_mul_100", json!(inputs.zoom_step_mul_100));
    if let Some(foreground) = inputs.foreground {
        put("foreground", json!(foreground));
    }
    if let Some(branch) = inputs.branch {
        put("branch", json!(branch));
    }
    if let Some(grid) = grid(inputs.grid) {
        put("grid", grid);
    }
    if let Some(spawn_grid) = grid(inputs.spawn_grid) {
        put("spawn_grid", spawn_grid);
    }
    if let Some((index, total)) = inputs.tab_position {
        put("tab_position", json!({ "index": index, "total": total }));
    }
    if let Some(clock) = inputs.clock {
        put("clock", json!(clock));
    }
    if let Some(elapsed) = inputs.running_elapsed {
        put("running_elapsed", json!(elapsed.as_secs_f64()));
    }
    if let Some((name, duration)) = inputs.frozen {
        put(
            "frozen",
            json!({ "name": name, "duration_seconds": duration.as_secs_f64() }),
        );
    }
    if let Some(exit_status) = inputs.exit_status {
        put("exit_status", json!(exit_status));
    }
    if let Some(scrolled_back) = inputs.scrolled_back {
        put("scrolled_back", json!(scrolled_back));
    }
    if let Some(pasted) = inputs.pasted {
        put("pasted", json!(pasted));
    }
    if let Some(progress) = inputs.progress {
        let state = match progress.state {
            ProgressState::InProgress => "in_progress",
            ProgressState::Error => "error",
            ProgressState::Indeterminate => "indeterminate",
            ProgressState::Paused => "paused",
        };
        put(
            "progress",
            json!({ "state": state, "value": progress.value }),
        );
    }
    if let Some(program) = inputs.program_status {
        let state = match program.state {
            ProgramState::Idle => "idle",
            ProgramState::Working => "working",
            ProgramState::Done => "done",
            ProgramState::Blocked => "blocked",
            ProgramState::Error => "error",
        };
        put(
            "program_status",
            json!({ "state": state, "progress": program.progress }),
        );
    }
    if let Some(ssh_destination) = inputs.ssh_destination {
        put("ssh_destination", json!(ssh_destination));
    }
    // A bool fact the band always has — always present, like `shell`.
    put("missed_activity", json!(inputs.missed_activity));
    serde_json::Value::Object(ctx)
}

/// One `dropterm:` evidence line onto the outbound channel. A send
/// failure means the drain side is gone (shutdown); panicking a host
/// thread over a log line would be worse.
fn log(events: &Sender<HostEvent>, text: impl fmt::Display) {
    let _ = events.send(HostEvent::Log(format!("dropterm: plugins: {text}")));
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};

    use crate::core::clipboard::tests::{FakeStep, FakeWatch};
    use crate::core::links::{LinkHit, LinkKind, LinkVia};
    use crate::core::tabs::TabLabel;

    use super::*;

    /// A per-test scratch directory under the system temp dir with a
    /// process- and test-unique name, removed (best-effort) on drop
    /// even when an assertion fails. Std only — no dev-dependency.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let unique = format!(
                "dropterm-lua-host-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            );
            let path = std::env::temp_dir().join(unique);
            fs::create_dir_all(&path).expect("create scratch dir");
            Self(path)
        }

        fn join(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    /// The `require('dropterm')` line every fixture script opens
    /// with.
    const PORT: &str = "local d = require('dropterm')";

    /// The ceiling for waits that end on a specific line (a timeout
    /// firing, a watcher's reaction): generous next to the ~1s the
    /// hard cap takes, so scheduling slack never flakes the suite.
    const LONG_WAIT: Duration = Duration::from_secs(5);

    /// Write one fixture script as the dir-per-plugin layout: the
    /// `name.lua` argument names the plugin (`hello.lua` is the
    /// `hello` dir), the script lands at `plugins/<id>/plugin.lua` —
    /// every fixture is a manifest-less dir, so it scans eager exactly
    /// like the loose files did before the break.
    fn script(dir: &TempDir, name: &str, text: &str) {
        let id = name.strip_suffix(".lua").unwrap_or(name);
        let plugin_dir = dir.join(id);
        fs::create_dir_all(&plugin_dir).expect("create plugin dir");
        fs::write(plugin_dir.join("plugin.lua"), text).expect("write fixture script");
    }

    /// Collect the host's log lines until it goes quiet (200 ms with
    /// no event): the host thread works asynchronously off its
    /// command channel, so a test reads its whole reaction to a
    /// command by draining to the silence — a bounded wait on the
    /// channel, never a fixed sleep. Non-log events (the query
    /// surfaces' replies) pass through unread.
    fn logs_until_quiet(host: &LuaHost) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            match host.events.recv_timeout(Duration::from_millis(200)) {
                Ok(HostEvent::Log(line)) => lines.push(line),
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return lines,
            }
        }
    }

    /// Collect the host's log lines until one matches `wanted`
    /// (everything collected so far, the match included) or `timeout`
    /// passes. The quiet-window drain above cannot bridge the gap
    /// between the soft bound and the hard cap — 900 ms of expected
    /// silence — so the runaway tests wait for the line that ends the
    /// phase instead of waiting for silence.
    fn logs_until(host: &LuaHost, wanted: impl Fn(&str) -> bool, timeout: Duration) -> Vec<String> {
        let mut lines = Vec::new();
        let deadline = Instant::now() + timeout;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            match host.events.recv_timeout(remaining) {
                Ok(HostEvent::Log(line)) => {
                    if wanted(&line) {
                        lines.push(line);
                        return lines;
                    }
                    lines.push(line);
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return lines,
            }
        }
        lines
    }

    /// Collect the host's events until one matches `wanted` (the
    /// match included) or `timeout` passes — the query surfaces'
    /// companion to [`logs_until`]: a reply is read by waiting for
    /// the reply, never for silence.
    fn events_until(
        host: &LuaHost,
        wanted: impl Fn(&HostEvent) -> bool,
        timeout: Duration,
    ) -> Vec<HostEvent> {
        let mut events = Vec::new();
        let deadline = Instant::now() + timeout;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            match host.events.recv_timeout(remaining) {
                Ok(event) => {
                    if wanted(&event) {
                        events.push(event);
                        return events;
                    }
                    events.push(event);
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return events,
            }
        }
        events
    }

    /// Collect the host's events until it goes quiet (200 ms with no
    /// event) — the whole reaction, replies and lines together.
    fn events_until_quiet(host: &LuaHost) -> Vec<HostEvent> {
        let mut events = Vec::new();
        loop {
            match host.events.recv_timeout(Duration::from_millis(200)) {
                Ok(event) => events.push(event),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return events,
            }
        }
    }

    fn emit(host: &LuaHost, event: &str) {
        host.send(HostCommand::Emit {
            event: event.to_owned(),
            payload: serde_json::json!({}),
        });
    }

    // --- the lazy pin ---

    #[test]
    fn no_command_spawns_nothing() {
        let dir = TempDir::new("lazy");
        script(
            &dir,
            "hello.lua",
            &format!("{PORT}\nd.on('x', function() print('hi') end)"),
        );
        let host = LuaHost::new(&dir.0);
        assert!(!host.spawned());
        // No thread, no scan, no log: the only honest observation of
        // "nothing happened" is a channel that stays empty.
        assert!(matches!(
            host.events.recv_timeout(Duration::from_millis(50)),
            Err(RecvTimeoutError::Timeout)
        ));
    }

    #[test]
    fn a_missing_dir_costs_only_the_host_up_line() {
        let dir = TempDir::new("absent");
        let host = LuaHost::new(dir.join("plugins"));
        emit(&host, "x");
        assert_eq!(
            logs_until_quiet(&host),
            ["dropterm: plugins: host thread up".to_owned()]
        );
    }

    // --- the first command: spawn, scan, load, deliver ---

    #[test]
    fn the_first_command_spawns_scans_loads_and_delivers() {
        let dir = TempDir::new("hello");
        script(
            &dir,
            "hello.lua",
            &format!("{PORT}\nd.on('x', function() print('hi from lua') end)"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        assert!(host.spawned());
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.contains("loaded hello")),
            "the scan must load the fixture: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("hi from lua")),
            "the host-injected emit must reach the handler: {lines:?}"
        );
    }

    #[test]
    fn print_joins_arguments_with_tabs_and_coerces_numbers() {
        let dir = TempDir::new("print");
        script(&dir, "chatty.lua", &format!("{PORT}\nprint('n', 42)"));
        let host = LuaHost::new(&dir.0);
        emit(&host, "anything");
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.ends_with("n\t42")),
            "print must forward one tab-joined line: {lines:?}"
        );
    }

    // --- the bus ---

    #[test]
    fn a_scripts_emit_reaches_another_scripts_handler() {
        let dir = TempDir::new("bus");
        // Sorted file order runs the registration before the emit;
        // the pin holds the loader to that order.
        script(
            &dir,
            "a-registers.lua",
            &format!("{PORT}\nd.on('y', function() print('from-y') end)"),
        );
        script(&dir, "b-emits.lua", &format!("{PORT}\nd.emit('y', {{}})"));
        let host = LuaHost::new(&dir.0);
        emit(&host, "unrelated");
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.contains("from-y")),
            "scripted emit must cross scripts: {lines:?}"
        );
    }

    #[test]
    fn unregistered_events_reach_nobody() {
        let dir = TempDir::new("silent");
        script(
            &dir,
            "hello.lua",
            &format!("{PORT}\nd.on('x', function() print('hi') end)"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "other");
        let lines = logs_until_quiet(&host);
        assert!(lines.iter().any(|line| line.contains("loaded hello")));
        assert!(
            !lines.iter().any(|line| line.contains("hi")),
            "an unregistered event dispatches to nobody, silently: {lines:?}"
        );
    }

    // --- one log line per failure, survivors survive ---

    #[test]
    fn a_broken_script_costs_one_line_and_its_siblings_load() {
        let dir = TempDir::new("broken");
        script(&dir, "broken.lua", "this is not ( lua");
        script(
            &dir,
            "good.lua",
            &format!("{PORT}\nd.on('x', function() print('ok') end)"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("skipped broken"))
                .count(),
            1,
            "a load error costs exactly one line: {lines:?}"
        );
        assert!(lines.iter().any(|line| line.contains("loaded good")));
        assert!(
            lines.iter().any(|line| line.contains(" ok")),
            "the sibling script's handler still answers: {lines:?}"
        );
    }

    #[test]
    fn a_raising_handler_costs_one_line_and_the_host_survives() {
        let dir = TempDir::new("raising");
        script(
            &dir,
            "boom.lua",
            &format!(
                "{PORT}\nd.on('boom', function() error('kaboom') end)\n\
                 d.on('fine', function() print('still here') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "boom");
        let first = logs_until_quiet(&host);
        assert_eq!(
            first.iter().filter(|line| line.contains("kaboom")).count(),
            1,
            "a handler raise costs exactly one line: {first:?}"
        );
        emit(&host, "fine");
        let second = logs_until_quiet(&host);
        assert!(
            second.iter().any(|line| line.contains("still here")),
            "the host must survive the raise: {second:?}"
        );
    }

    // --- the lifecycle machine (task L2: soft stale, hard reload) ---

    /// A marker file the runaway fixtures check: absent, the fixture
    /// spins; present, it behaves. The interpreter cannot carry state
    /// across a reload (registrations lost by design, spec assumption
    /// 7), so the file is the only thing that survives to tell the
    /// re-run script the runaway was already paid for. Extension-less,
    /// so the scan never tries to load it.
    fn marker(dir: &TempDir) -> PathBuf {
        dir.join("marker")
    }

    #[test]
    fn a_runaway_handler_goes_stale_reloads_and_answers_again() {
        let dir = TempDir::new("runaway");
        let marker = marker(&dir);
        script(
            &dir,
            "runaway.lua",
            &format!(
                "{PORT}\n\
                 local recovered = io.open('{}', 'r')\n\
                 if recovered then recovered:close() end\n\
                 d.on('x', function()\n\
                   if not recovered then while true do end end\n\
                   print('recovered')\n\
                 end)",
                marker.display(),
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let first = logs_until(
            &host,
            |line| line.contains("ran past the hard cap"),
            Duration::from_secs(5),
        );
        assert_eq!(
            first
                .iter()
                .filter(|line| line.contains("ran past the soft bound"))
                .count(),
            1,
            "the soft bound costs exactly one stale line: {first:?}"
        );
        assert_eq!(
            first
                .iter()
                .filter(|line| line.contains("ran past the hard cap"))
                .count(),
            1,
            "the hard cap costs exactly one reload line: {first:?}"
        );
        let soft = first
            .iter()
            .position(|line| line.contains("ran past the soft bound"))
            .expect("counted above");
        let hard = first
            .iter()
            .position(|line| line.contains("ran past the hard cap"))
            .expect("counted above");
        assert!(
            soft < hard,
            "the stale line lands before the reload line: {first:?}"
        );
        assert!(
            !first.iter().any(|line| line.contains("raised")),
            "the hard cap's abort must not double as a raise line: {first:?}"
        );
        assert!(
            !first.iter().any(|line| line.contains("recovered")),
            "the runaway handler must never finish: {first:?}"
        );
        // The escape hatch: with the runaway paid for, the next
        // dispatch re-runs the registration scripts and succeeds.
        fs::write(&marker, "").expect("write recovery marker");
        emit(&host, "x");
        let second = logs_until_quiet(&host);
        assert!(
            second.iter().any(|line| line.contains("loaded runaway")),
            "the reload re-runs the registration scripts: {second:?}"
        );
        assert!(
            second.iter().any(|line| line.contains("recovered")),
            "the recovered handler answers on the next dispatch: {second:?}"
        );
    }

    #[test]
    fn a_handler_under_the_soft_bound_costs_no_line() {
        let dir = TempDir::new("swift");
        script(
            &dir,
            "swift.lua",
            &format!(
                "{PORT}\n\
                 d.on('x', function()\n\
                   local deadline = os.clock() + 0.03\n\
                   while os.clock() < deadline do end\n\
                   print('swift done')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.contains("swift done")),
            "the sub-bound handler still runs to completion: {lines:?}"
        );
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("soft bound") || line.contains("hard cap")),
            "a sub-bound handler costs no timeout line: {lines:?}"
        );
    }

    #[test]
    fn a_runaway_load_hits_the_hard_cap_and_the_host_answers_again() {
        let dir = TempDir::new("loopload");
        let marker = marker(&dir);
        script(
            &dir,
            "loopload.lua",
            &format!(
                "if not io.open('{}', 'r') then while true do end end\n\
                 {PORT}\n\
                 d.on('x', function() print('load recovered') end)",
                marker.display(),
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let first = logs_until(
            &host,
            |line| line.contains("ran past the hard cap"),
            Duration::from_secs(5),
        );
        assert!(
            first
                .iter()
                .any(|line| line.contains("ran past the hard cap") && line.contains("loopload")),
            "a runaway load must hit the hard cap by name: {first:?}"
        );
        assert!(
            !first
                .iter()
                .any(|line| line.contains("ran past the soft bound")),
            "loads carry no stale concept (no result to discard): {first:?}"
        );
        assert!(
            !first.iter().any(|line| line.contains("loaded loopload")),
            "the runaway load never completes: {first:?}"
        );
        fs::write(&marker, "").expect("write recovery marker");
        emit(&host, "x");
        let second = logs_until_quiet(&host);
        assert!(
            second.iter().any(|line| line.contains("loaded loopload")),
            "the reload loads the recovered script: {second:?}"
        );
        assert!(
            second.iter().any(|line| line.contains("load recovered")),
            "the recovered script's handler answers: {second:?}"
        );
    }

    // --- hot reload (task L3: the watcher feed) ---

    #[test]
    fn a_reload_recreates_the_interpreter_and_the_new_handler_answers() {
        let dir = TempDir::new("reload");
        script(
            &dir,
            "gen.lua",
            &format!("{PORT}\nd.on('x', function() print('v1') end)"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let first = logs_until(&host, |line| line.contains("v1"), LONG_WAIT);
        assert!(
            first.iter().any(|line| line.contains("v1")),
            "the original handler answers before the edit: {first:?}"
        );
        script(
            &dir,
            "gen.lua",
            &format!("{PORT}\nd.on('x', function() print('v2') end)"),
        );
        host.send(HostCommand::Reload);
        let second = logs_until(&host, |line| line.contains("loaded gen"), LONG_WAIT);
        assert_eq!(
            second
                .iter()
                .filter(|line| line.contains("loaded gen"))
                .count(),
            1,
            "the reload rescans the edited script: {second:?}"
        );
        assert!(
            !second.iter().any(|line| line.contains("host thread up")),
            "the thread persists; only the interpreter changed: {second:?}"
        );
        emit(&host, "x");
        let third = logs_until(&host, |line| line.contains("v2"), LONG_WAIT);
        assert!(
            third.iter().any(|line| line.contains("v2")),
            "the new handler answers after the reload: {third:?}"
        );
        assert!(
            !third.iter().any(|line| line.contains("v1")),
            "the old registration is gone with the old interpreter: {third:?}"
        );
    }

    #[test]
    fn the_watcher_feeds_a_reload_on_dir_changes() {
        let dir = TempDir::new("watch");
        script(&dir, "one.lua", &format!("{PORT}\nprint('one loaded')"));
        let host = LuaHost::new(&dir.0);
        let (wake_tx, _wake_rx) = std::sync::mpsc::channel::<()>();
        let _watcher = host
            .watch_plugins_dir(wake_tx)
            .expect("arm the plugins watcher");
        emit(&host, "boot");
        let _ = logs_until(&host, |line| line.contains("one loaded"), LONG_WAIT);
        // A script dropped into the running host's dir: the watcher
        // must queue the Reload and the rescan must load it — its
        // top-level print makes the reload observable without needing
        // a dispatch first.
        script(
            &dir,
            "two.lua",
            &format!("{PORT}\nprint('two loaded')\nd.on('x', function() print('from two') end)"),
        );
        let reloaded = logs_until(&host, |line| line.contains("two loaded"), LONG_WAIT);
        assert!(
            reloaded.iter().any(|line| line.contains("two loaded")),
            "a dropped script lands without restart: {reloaded:?}"
        );
        emit(&host, "x");
        let third = logs_until(&host, |line| line.contains("from two"), LONG_WAIT);
        assert!(
            third.iter().any(|line| line.contains("from two")),
            "the dropped script's handler answers: {third:?}"
        );
    }

    #[test]
    fn a_watcher_wake_spawns_the_host_and_loads_once() {
        let dir = TempDir::new("wake");
        script(
            &dir,
            "hello.lua",
            &format!("{PORT}\nprint('awake')\nd.on('x', function() print('answered') end)"),
        );
        let host = LuaHost::new(&dir.0);
        let (wake_tx, _wake_rx) = std::sync::mpsc::channel::<()>();
        let _watcher = host
            .watch_plugins_dir(wake_tx)
            .expect("arm the plugins watcher");
        assert!(
            !host.spawned(),
            "arming the watcher alone spawns nothing — the lazy pin holds"
        );
        // The wake: a dir event is the first work item (spec
        // assumption 4 — "first event to deliver, first query, first
        // watcher wake"), so the touch spawns the host, scans, and
        // loads. Rewriting the file with identical content is still
        // an event; the pin demands the load happens EXACTLY once
        // (the spawning wake is the scan, not a duplicate beside it).
        script(
            &dir,
            "hello.lua",
            &format!("{PORT}\nprint('awake')\nd.on('x', function() print('answered') end)"),
        );
        // Wait for the load line (a script's own print lands before
        // it), then drain the quiet tail so a duplicate rescan — if
        // one existed — would be collected rather than cut off.
        let mut lines = logs_until(&host, |line| line.contains("loaded hello"), LONG_WAIT);
        lines.extend(logs_until_quiet(&host));
        assert!(host.spawned(), "the wake must spawn the host: {lines:?}");
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("loaded hello"))
                .count(),
            1,
            "the spawning wake is the one scan — no duplicate reload beside it: {lines:?}"
        );
        assert_eq!(
            lines.iter().filter(|line| line.contains("awake")).count(),
            1,
            "the script's print lands once: {lines:?}"
        );
        emit(&host, "x");
        let second = logs_until(&host, |line| line.contains("answered"), LONG_WAIT);
        assert!(
            second.iter().any(|line| line.contains("answered")),
            "the woken host serves later dispatches: {second:?}"
        );
    }

    #[test]
    fn a_removed_dir_leaves_the_host_idle_quiet_and_alive() {
        let dir = TempDir::new("gone");
        script(
            &dir,
            "hello.lua",
            &format!("{PORT}\nd.on('x', function() print('hi') end)"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        // Wait out the dispatch too ("hi"), not just the load line —
        // a stray in-flight print would otherwise pollute the
        // quiet-after-removal assertion below.
        let _ = logs_until(&host, |line| line.contains("hi"), LONG_WAIT);
        fs::remove_dir_all(&dir.0).expect("remove the plugins dir");
        host.send(HostCommand::Reload);
        let after = logs_until_quiet(&host);
        assert!(
            after.is_empty(),
            "a missing dir is the silent first run — no crash, no spam: {after:?}"
        );
        // Alive: a script back in the dir loads and answers on the
        // next reload.
        fs::create_dir_all(&dir.0).expect("recreate the plugins dir");
        script(
            &dir,
            "back.lua",
            &format!("{PORT}\nd.on('x', function() print('back') end)"),
        );
        host.send(HostCommand::Reload);
        let second = logs_until(&host, |line| line.contains("loaded back"), LONG_WAIT);
        assert!(
            second.iter().any(|line| line.contains("loaded back")),
            "the host survives the removed-dir reload: {second:?}"
        );
        emit(&host, "x");
        let third = logs_until(&host, |line| line.contains("back"), LONG_WAIT);
        assert!(
            third.iter().any(|line| line.contains("back")),
            "the recovered script's handler answers: {third:?}"
        );
    }

    // --- the retired `status_segment` port, and the reserved emit (panel-bands) ---

    /// `dropterm.status_segment` is retired (panel-bands spec, success
    /// criterion 8): a call costs one line naming the retirement and
    /// takes no seat, whatever it is handed, and the script goes on
    /// loading, its later registrations standing.
    #[test]
    fn a_retired_status_segment_call_costs_one_line_and_raises_nothing() {
        let dir = TempDir::new("retired-segment");
        script(
            &dir,
            "old.lua",
            &format!(
                "{PORT}\n\
                 d.status_segment('net', function() return {{ text = 'x', side = 'right' }} end)\n\
                 d.status_segment('odd', 'not a function')\n\
                 d.status_segment()\n\
                 print('after the calls')\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'V' }}, function()\n\
                   return {{ rows = {{ {{ text = 'stands' }} }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let all = events_until_quiet(&host);
        let lines: Vec<&str> = bare_lines(all.iter().filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        }));
        let calls: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|line| line.contains("status_segment"))
            .collect();
        assert_eq!(
            calls.len(),
            3,
            "one line per call, whatever it was handed: {lines:?}"
        );
        assert!(
            calls.iter().all(|line| line.contains("retired")),
            "each line names the retirement: {calls:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("after the calls")),
            "nothing raised: the script printed after its calls: {lines:?}"
        );
        assert!(
            all.iter().any(|event| matches!(
                event,
                HostEvent::PanelViewsSync { views } if views.len() == 1 && views[0].id == "v"
            )),
            "the view took its seat and the calls took none: {all:?}"
        );
    }

    /// A panel view's answer is a table. A plain string is refused
    /// with one `a panel view raised` line and its view is omitted
    /// from the reply, exactly as a raising handler is: the stub and
    /// the docs may say so because the host does.
    #[test]
    fn a_flat_string_panel_answer_is_refused_and_its_view_omitted() {
        let dir = TempDir::new("flat-answer");
        script(
            &dir,
            "flat-answer.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('fine', {{ container = 'right-rail', title = 'F' }}, function()\n\
                   return {{ rows = {{ {{ text = 'fine' }} }} }}\n\
                 end)\n\
                 d.panel_view('flat', {{ container = 'right-rail', title = 'S' }}, function()\n\
                   return 'a flat answer'\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        let events = ask(&host, 1, &["fine", "flat"], serde_json::Value::Null);
        let Some(HostEvent::PanelAnswer {
            token: 1, values, ..
        }) = events.last()
        else {
            panic!("the reply lands: {events:?}");
        };
        let carried: Vec<(&str, bool)> = values
            .iter()
            .map(|row| (row.id.as_str(), row.content.is_some()))
            .collect();
        assert_eq!(
            carried,
            [("fine", true)],
            "the string answer omits its view: {events:?}"
        );
        let lines = log_lines(&events);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("a panel view raised"))
                .count(),
            1,
            "the string answer costs exactly one line: {lines:?}"
        );
    }

    /// A nil answer is carried as the hide-this-round decision. A
    /// raising handler is omitted from the reply, and a raising trip
    /// costs one line (the panel ask's own rule). An unusable answer is
    /// omitted and costs one line by name. The host answers again.
    #[test]
    fn a_nil_answer_is_carried_a_raise_omits_and_each_failure_costs_one_line() {
        let dir = TempDir::new("answers");
        script(
            &dir,
            "answers.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('good', {{ container = 'right-rail', title = 'G' }}, function()\n\
                   return {{ rows = {{ {{ text = 'fine' }} }} }}\n\
                 end)\n\
                 d.panel_view('mute', {{ container = 'right-rail', title = 'M' }}, function() return nil end)\n\
                 d.panel_view('boom', {{ container = 'right-rail', title = 'B' }}, function() error('kaboom') end)\n\
                 d.panel_view('odd', {{ container = 'right-rail', title = 'O' }}, function()\n\
                   return {{ rows = {{ {{ bogus = 1 }} }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        let events = ask(
            &host,
            1,
            &["good", "mute", "boom", "odd"],
            serde_json::Value::Null,
        );
        let Some(HostEvent::PanelAnswer {
            token: 1, values, ..
        }) = events.last()
        else {
            panic!("the reply lands: {events:?}");
        };
        let carried: Vec<(&str, bool)> = values
            .iter()
            .map(|row| (row.id.as_str(), row.content.is_some()))
            .collect();
        assert_eq!(
            carried,
            [("good", true), ("mute", false)],
            "a nil answer is carried (a fresh hide); a raise or an unusable answer omits the view: {events:?}"
        );
        let lines = log_lines(&events);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("a panel view raised"))
                .count(),
            1,
            "the raising trip costs exactly one line: {lines:?}"
        );
        assert_eq!(
            lines.iter().filter(|line| line.contains("odd")).count(),
            1,
            "the unusable answer costs exactly one line, by name: {lines:?}"
        );
        let second = ask(
            &host,
            2,
            &["good", "mute", "boom", "odd"],
            serde_json::Value::Null,
        );
        assert!(
            second.iter().any(|event| matches!(
                event,
                HostEvent::PanelAnswer { token: 2, values, .. }
                    if values.iter().any(|row| row.id == "good" && row.content.is_some())
            )),
            "the host still answers after the failures: {second:?}"
        );
    }

    /// The panel registry's sync reports again after a reload: the
    /// new set alone, never a doubled registration, and the reloaded
    /// registry answers with the new view alone.
    #[test]
    fn the_panel_registry_sync_rereports_after_a_reload() {
        let dir = TempDir::new("resync");
        let view = |id: &str, text: &str| {
            format!(
                "{PORT}\n\
                 d.panel_view('{id}', {{ container = 'right-rail', title = '{text}' }}, function()\n\
                   return {{ rows = {{ {{ text = '{text}' }} }} }}\n\
                 end)"
            )
        };
        script(&dir, "views.lua", &view("net", "v1"));
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let first = events_until_quiet(&host);
        assert!(
            first.iter().any(|event| matches!(
                event,
                HostEvent::PanelViewsSync { views } if views.len() == 1 && views[0].id == "net"
            )),
            "the first load reports the one view: {first:?}"
        );
        script(&dir, "views.lua", &view("git", "v2"));
        host.send(HostCommand::Reload);
        let reloaded = events_until(
            &host,
            |event| {
                matches!(
                    event,
                    HostEvent::PanelViewsSync { views } if views.len() == 1 && views[0].id == "git"
                )
            },
            LONG_WAIT,
        );
        assert!(
            reloaded
                .iter()
                .filter(|event| matches!(event, HostEvent::PanelViewsSync { .. }))
                .all(|event| matches!(
                    event,
                    HostEvent::PanelViewsSync { views } if views.len() == 1 && views[0].id == "git"
                )),
            "no sync ever reports a doubled registration: {reloaded:?}"
        );
        assert_eq!(
            asked_texts(&host, 2, &["net", "git"], serde_json::Value::Null),
            [("git".to_owned(), "v2".to_owned())],
            "only the new registration answers, exactly once"
        );
    }

    /// The reserved emit is the rail's own refresh pull (panel-bands:
    /// its segment half is gone): a scripted `emit('status-refresh')`
    /// never dispatches and lands as exactly one dirty request, beside
    /// an ordinary emit.
    #[test]
    fn a_scripted_status_refresh_emit_lands_as_a_segments_dirty_request() {
        let dir = TempDir::new("dirty");
        script(
            &dir,
            "pull.lua",
            &format!(
                "{PORT}\n\
                 d.emit('status-refresh', {{}})\n\
                 d.emit('unrelated', {{}})"
            ),
        );
        let host = LuaHost::new(&dir.0);
        // The emits fire at load, and the load needs a first command
        // under the lazy pin; the drain to quiet collects the whole
        // reaction so a second dirty (if one existed) would be
        // collected, not cut off.
        emit(&host, "boot");
        let all = events_until_quiet(&host);
        assert_eq!(
            all.iter()
                .filter(|event| matches!(event, HostEvent::SegmentsDirty))
                .count(),
            1,
            "the reserved emit translates into exactly one dirty request: {all:?}"
        );
    }

    /// An ask past the soft bound replies stale, matched by token. The
    /// reply still carries its values (the drain side decides to drop
    /// them), and the trip costs exactly one line.
    #[test]
    fn an_ask_past_the_soft_bound_replies_stale() {
        let dir = TempDir::new("stale-ask");
        // The slow handler sleeps wall-clock time (os.clock spins
        // count the whole process's CPU, which other threads of the
        // parallel suite advance), then spins a few instructions so
        // the debug hook gets its look past the bound.
        script(
            &dir,
            "slow.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('slow', {{ container = 'right-rail', title = 'S' }}, function()\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{ rows = {{ {{ text = 'late' }} }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        let events = ask(&host, 1, &["slow"], serde_json::Value::Null);
        let Some(HostEvent::PanelAnswer {
            token: 1, stale, ..
        }) = events.last()
        else {
            panic!("the stale reply still lands: {events:?}");
        };
        assert!(
            *stale,
            "a trip past the soft bound replies stale: {events:?}"
        );
        // `answer_texts` takes the events, so the line count is read
        // first.
        let soft_bound_lines = log_lines(&events)
            .iter()
            .filter(|line| line.contains("ran past the soft bound"))
            .count();
        assert_eq!(
            answer_texts(events),
            vec![("slow".to_owned(), "late".to_owned())],
            "the stale reply carries its values; the drain side decides to drop them"
        );
        assert_eq!(soft_bound_lines, 1, "the stale trip costs exactly one line");
    }

    #[test]
    fn the_dialog_port_opens_one_dialog_with_its_parsed_spec() {
        use crate::core::slots::{DialogSpec, SlotColor};
        let dir = TempDir::new("dialog");
        script(
            &dir,
            "dialog.lua",
            &format!(
                "{PORT}\n\
                 d.dialog {{ title = 'Build finished', body = {{ {{ text = 'done', style = {{ color = 'green' }} }} }}, buttons = {{ {{ id = 'restart', label = 'Restart', class = 'accent' }}, {{ id = 'dismiss', label = 'Dismiss' }} }} }}\n\
                 d.dialog {{ title = 'Minimal', buttons = {{ {{ id = 'ok', label = 'OK' }} }} }}"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let specs: Vec<DialogSpec> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::OpenDialog { spec } => Some(spec.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            specs.len(),
            2,
            "each good call opens one dialog, nothing else on the channel: {events:?}"
        );
        assert_eq!(specs[0].title, "Build finished");
        let crate::core::slots::DialogKind::Buttons(buttons) = &specs[0].kind else {
            panic!("a table with no kind word is the button dialog");
        };
        assert_eq!(buttons.len(), 2);
        assert_eq!(
            buttons[0].class,
            Some("accent".to_owned()),
            "the accent class parses"
        );
        assert_eq!(
            specs[0].body[0].style,
            vec![crate::core::style_engine::Declaration::Color(
                SlotColor::Token("green".to_owned())
            )],
            "the body's span parses whole"
        );
        assert!(specs[1].body.is_empty(), "an absent body parses empty");
    }

    #[test]
    fn each_bad_dialog_shape_costs_one_line_and_opens_nothing() {
        let dir = TempDir::new("dialog-bad");
        script(
            &dir,
            "dialog-bad.lua",
            &format!(
                "{PORT}\n\
                 d.dialog {{ title = 'zero', buttons = {{}} }}\n\
                 d.dialog {{ title = 'unknown', bogus = 1, buttons = {{ {{ id = 'a', label = 'A' }} }} }}\n\
                 d.dialog {{ title = 'label', buttons = {{ {{ id = 'a', label = 3 }} }} }}\n\
                 d.dialog {{ title = 'dup', buttons = {{ {{ id = 'a', label = 'A' }}, {{ id = 'a', label = 'B' }} }} }}\n\
                 d.dialog {{}}\n\
                 d.dialog {{ title = 'good', buttons = {{ {{ id = 'ok', label = 'OK' }} }} }}"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let opened = events
            .iter()
            .filter(|event| matches!(event, HostEvent::OpenDialog { .. }))
            .count();
        assert_eq!(opened, 1, "only the good shape opens: {events:?}");
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        let expected = [
            "0 buttons",
            "unknown key 'bogus'",
            "the 'label' key",
            "share the id 'a'",
            "the 'title' key",
        ];
        for shape in expected {
            assert_eq!(
                lines.iter().filter(|line| line.contains(shape)).count(),
                1,
                "'{shape}' costs exactly one line: {lines:?}"
            );
        }
    }

    #[test]
    fn the_dialog_port_opens_the_input_and_pick_kinds() {
        use crate::core::slots::{DialogItem, DialogKind, DialogSpec};
        let dir = TempDir::new("dialog-kinds");
        script(
            &dir,
            "dialog-kinds.lua",
            &format!(
                "{PORT}\n\
                 d.dialog {{ kind = 'input', title = 'New branch', placeholder = 'feature/…', request_id = 'new-branch' }}\n\
                 d.dialog {{ kind = 'pick', title = 'Deploy where?', items = {{ {{ id = 'staging', label = 'Staging' }}, {{ id = 'prod', label = 'Production', class = 'danger' }} }}, request_id = 'pick-target' }}"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let specs: Vec<DialogSpec> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::OpenDialog { spec } => Some(spec.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            specs.len(),
            2,
            "each kind opens one dialog, nothing else on the channel: {events:?}"
        );
        assert_eq!(specs[0].request_id.as_deref(), Some("new-branch"));
        assert_eq!(
            specs[0].kind,
            DialogKind::Input {
                placeholder: Some("feature/…".to_owned()),
                value: None,
            }
        );
        assert_eq!(specs[1].request_id.as_deref(), Some("pick-target"));
        assert_eq!(
            specs[1].kind,
            DialogKind::Pick {
                items: vec![
                    DialogItem {
                        id: "staging".to_owned(),
                        label: "Staging".to_owned(),
                        class: None,
                        style: Vec::new(),
                    },
                    DialogItem {
                        id: "prod".to_owned(),
                        label: "Production".to_owned(),
                        class: Some("danger".to_owned()),
                        style: Vec::new(),
                    },
                ],
            }
        );
    }

    #[test]
    fn each_bad_input_or_pick_shape_costs_one_line_and_opens_nothing() {
        let dir = TempDir::new("dialog-kinds-bad");
        script(
            &dir,
            "dialog-kinds-bad.lua",
            &format!(
                "{PORT}\n\
                 d.dialog {{ kind = 'text', title = 'Not a kind' }}\n\
                 d.dialog {{ kind = 'input', title = 'Buttons on an input', buttons = {{ {{ id = 'ok', label = 'OK' }} }} }}\n\
                 d.dialog {{ kind = 'pick', title = 'No items', items = {{}} }}\n\
                 d.dialog {{ kind = 'pick', title = 'Dup', items = {{ {{ id = 'a', label = 'A' }}, {{ id = 'a', label = 'B' }} }} }}\n\
                 d.dialog {{ kind = 'input', title = 'Good' }}"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let opened = events
            .iter()
            .filter(|event| matches!(event, HostEvent::OpenDialog { .. }))
            .count();
        assert_eq!(opened, 1, "only the good shape opens: {events:?}");
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        let expected = [
            "is neither 'input' nor 'pick'",
            "unknown key 'buttons'",
            "0 items",
            "share the id 'a'",
        ];
        for shape in expected {
            assert_eq!(
                lines.iter().filter(|line| line.contains(shape)).count(),
                1,
                "'{shape}' costs exactly one line: {lines:?}"
            );
        }
    }

    #[test]
    fn panel_view_registration_syncs_and_replaces_one_seat() {
        let dir = TempDir::new("panels");
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function(ctx)\n\
                   return {{ kind = 'panel', rows = {{ {{ icon = '◯', text = 'ship the review' }} }} }}\n\
                 end)\n\
                 d.panel_view('git', {{ container = 'right-rail', title = 'Git' }}, function()\n\
                   return {{ rows = {{}} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let rows = events.iter().find_map(|event| match event {
            HostEvent::PanelViewsSync { views } => Some(views.clone()),
            _ => None,
        });
        assert_eq!(
            rows,
            Some(vec![
                PanelViewRow {
                    id: "tasks".to_owned(),
                    title: "Tasks".to_owned(),
                    container: RIGHT_RAIL.to_owned(),
                    panel: None,
                    plugin: Some("views".to_owned()),
                },
                PanelViewRow {
                    id: "git".to_owned(),
                    title: "Git".to_owned(),
                    container: RIGHT_RAIL.to_owned(),
                    panel: None,
                    plugin: Some("views".to_owned()),
                },
            ]),
            "the load reports the views in registration order, titled: {events:?}"
        );
        // The reload clears the seats (the interpreter is the seat's
        // life) — a fresh dir without the script reports empty.
    }

    /// The author's container word decides the rail (left-rail spec):
    /// one view on each rail seats, the rows come in registration
    /// order, and each row's rail reads off its word.
    #[test]
    fn a_view_on_each_rail_seats_and_the_row_names_its_rail() {
        let dir = TempDir::new("panel-two-rails");
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function() end)\n\
                 d.panel_view('notes', {{ container = 'left-rail', title = 'Notes' }}, function() end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let rows = the_rows(&events).expect("the registry reports");
        assert_eq!(
            rows,
            vec![
                seated("tasks", "Tasks", RIGHT_RAIL, "views"),
                seated("notes", "Notes", LEFT_RAIL, "views"),
            ],
            "one seat per view, each on its own rail: {events:?}"
        );
        assert_eq!(
            rows.iter().map(PanelViewRow::seat).collect::<Vec<_>>(),
            vec![Some(PanelSeat::RightRail), Some(PanelSeat::LeftRail)],
            "each row names its rail"
        );
        assert!(
            panel_view_lines(&events).is_empty(),
            "a good shape costs no line: {events:?}"
        );
    }

    /// The seat reads its rail off the word and nothing else: the two
    /// rails' words name their rails; the strip's word, a band's id,
    /// and an empty word name none. `word` gives each rail its
    /// spelling back.
    #[test]
    fn a_seat_reads_its_rail_off_the_word_and_nothing_else() {
        assert_eq!(PanelSeat::of(RIGHT_RAIL), Some(PanelSeat::RightRail));
        assert_eq!(PanelSeat::of(LEFT_RAIL), Some(PanelSeat::LeftRail));
        for other in ["tab-strip", "build", "top-rail", ""] {
            assert_eq!(PanelSeat::of(other), None, "'{other}' names no rail");
        }
        assert_eq!(PanelSeat::RightRail.word(), RIGHT_RAIL);
        assert_eq!(PanelSeat::LeftRail.word(), LEFT_RAIL);
    }

    /// One seat per id across both rails (left-rail spec): the same id
    /// registered again on the other rail moves with its seat, and the
    /// one replacement line says from where.
    #[test]
    fn a_view_registered_again_on_the_other_rail_moves_with_its_seat() {
        let dir = TempDir::new("panel-rail-move");
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function() return {{ rows = {{}} }} end)\n\
                 d.panel_view('tasks', {{ container = 'left-rail', title = 'Notes' }}, function() return {{ rows = {{}} }} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let rows = the_rows(&events).expect("the registry reports");
        assert_eq!(
            rows,
            vec![seated("tasks", "Notes", LEFT_RAIL, "views")],
            "one seat, on the rail it was last registered on: {events:?}"
        );
        assert_eq!(rows[0].seat(), Some(PanelSeat::LeftRail), "the seat moved");
        let lines = the_lines(&events);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("replaced"))
                .count(),
            1,
            "the move costs exactly one line: {lines:?}"
        );
        assert!(
            lines.contains(
                &"panel_view 'tasks' replaced (one live seat, moved from 'right-rail' \
                 to 'left-rail')"
                    .to_owned()
            ),
            "the line says the move: {lines:?}"
        );
    }

    #[test]
    fn a_panel_view_replacement_is_logged_and_takes_the_seat() {
        let dir = TempDir::new("panel-replace");
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function() return {{ rows = {{}} }} end)\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks v2' }}, function() return {{ rows = {{}} }} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let rows = events.iter().find_map(|event| match event {
            HostEvent::PanelViewsSync { views } => Some(views.clone()),
            _ => None,
        });
        assert_eq!(
            rows,
            Some(vec![PanelViewRow {
                id: "tasks".to_owned(),
                title: "Tasks v2".to_owned(),
                container: RIGHT_RAIL.to_owned(),
                panel: None,
                plugin: Some("views".to_owned()),
            }]),
            "the replacement takes the seat: {events:?}"
        );
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("replaced"))
                .count(),
            1,
            "the replacement costs exactly one line: {lines:?}"
        );
    }

    #[test]
    fn each_bad_panel_view_costs_one_line_and_takes_no_seat() {
        let dir = TempDir::new("panel-bad");
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('', {{ container = 'right-rail', title = 't' }}, function() end)\n\
                 d.panel_view('x', {{ container = 'top-rail', title = 't' }}, function() end)\n\
                 d.panel_view('y', {{ container = 'right-rail' }}, function() end)\n\
                 d.panel_view('ok', {{ container = 'right-rail', title = 'Fine' }}, function() end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let rows = events.iter().find_map(|event| match event {
            HostEvent::PanelViewsSync { views } => Some(views.clone()),
            _ => None,
        });
        assert_eq!(
            rows,
            Some(vec![PanelViewRow {
                id: "ok".to_owned(),
                title: "Fine".to_owned(),
                container: RIGHT_RAIL.to_owned(),
                panel: None,
                plugin: Some("views".to_owned()),
            }]),
            "only the good shape takes a seat: {events:?}"
        );
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        for shape in [
            "the view id is empty",
            "is not 'right-rail', 'left-rail'",
            "the title key is missing",
        ] {
            assert_eq!(
                lines.iter().filter(|line| line.contains(shape)).count(),
                1,
                "'{shape}' costs exactly one line: {lines:?}"
            );
        }
    }

    // --- a view seats into a band (panel-bands, PB4) ---

    /// One plugin declaring the band `build`, its script seating `w`
    /// in the band and `s` in the strip.
    fn banded_views(dir: &TempDir) {
        manifest(
            dir,
            "bands",
            r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
        );
        script(
            dir,
            "bands.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('w', {{ container = 'build', title = 'Build' }}, function() end)\n\
                 d.panel_view('s', {{ container = 'tab-strip', title = 'Strip' }}, function() end)"
            ),
        );
    }

    /// A sync row as the pins compare one.
    fn seated(id: &str, title: &str, container: &str, plugin: &str) -> PanelViewRow {
        PanelViewRow {
            id: id.to_owned(),
            title: title.to_owned(),
            container: container.to_owned(),
            panel: None,
            plugin: Some(plugin.to_owned()),
        }
    }

    /// The sync rows in one wake's events, the first report.
    fn the_rows(events: &[HostEvent]) -> Option<Vec<PanelViewRow>> {
        events.iter().find_map(|event| match event {
            HostEvent::PanelViewsSync { views } => Some(views.clone()),
            _ => None,
        })
    }

    /// The log lines in one wake's events, in order, without the
    /// `dropterm: plugins:` prefix.
    fn the_lines(events: &[HostEvent]) -> Vec<String> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(
                    line.strip_prefix("dropterm: plugins: ")
                        .unwrap_or(line)
                        .to_owned(),
                ),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_declared_band_and_the_strip_take_seats_and_the_sync_row_names_the_container() {
        let dir = TempDir::new("panel-band-seat");
        banded_views(&dir);
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            the_rows(&events),
            Some(vec![
                seated("w", "Build", "build", "bands"),
                seated("s", "Strip", "tab-strip", "bands"),
            ]),
            "each takes its seat, and the row says where: {events:?}"
        );
    }

    #[test]
    fn a_container_no_rail_no_strip_and_no_declared_band_costs_one_line() {
        let dir = TempDir::new("panel-band-none");
        script(
            &dir,
            "nowhere.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('x', {{ container = 'nowhere', title = 't' }}, function() end)\n\
                 d.panel_view('ok', {{ container = 'right-rail', title = 'Fine' }}, function() end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            the_rows(&events),
            Some(vec![seated("ok", "Fine", RIGHT_RAIL, "nowhere")]),
            "the word takes no seat: {events:?}"
        );
        let line = "panel_view 'x' rejected: the container 'nowhere' is not 'right-rail', \
                    'left-rail', 'tab-strip', or a band a manifest declares";
        assert_eq!(
            the_lines(&events)
                .iter()
                .filter(|kept| *kept == line)
                .count(),
            1,
            "one line naming the rule: {events:?}"
        );
    }

    #[test]
    fn a_view_registered_again_on_another_surface_moves_and_the_line_says_so() {
        let dir = TempDir::new("panel-band-move");
        manifest(
            &dir,
            "bands",
            r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
        );
        script(
            &dir,
            "bands.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('w', {{ container = 'build', title = 'Build' }}, function() end)\n\
                 d.panel_view('w', {{ container = 'right-rail', title = 'W' }}, function() end)\n\
                 d.panel_view('r', {{ container = 'right-rail', title = 'R' }}, function() end)\n\
                 d.panel_view('r', {{ container = 'right-rail', title = 'R2' }}, function() end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            the_rows(&events),
            Some(vec![
                seated("w", "W", RIGHT_RAIL, "bands"),
                seated("r", "R2", RIGHT_RAIL, "bands")
            ]),
            "one seat per id, on its last surface: {events:?}"
        );
        let lines = the_lines(&events);
        assert!(
            lines.contains(
                &"panel_view 'w' replaced (one live seat, moved from 'build' to 'right-rail')"
                    .to_owned()
            ),
            "the move is said: {lines:?}"
        );
        assert!(
            lines.contains(&"panel_view 'r' replaced (one live seat)".to_owned()),
            "a replacement on the same surface keeps its line: {lines:?}"
        );
    }

    #[test]
    fn a_rail_views_ask_ctx_is_exactly_its_settings() {
        // The rail's contract, byte for byte: the mirror a band view
        // receives is a later task's, and it must not reach a rail view.
        let dir = TempDir::new("panel-ctx-keys");
        script(
            &dir,
            "keys.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'T' }}, function(ctx)\n\
                   local keys = {{}}\n\
                   for key in pairs(ctx) do keys[#keys + 1] = key end\n\
                   table.sort(keys)\n\
                   return {{ rows = {{ {{ text = table.concat(keys, ',') }} }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        host.send(HostCommand::PanelAsk {
            token: 7,
            views: vec!["v".to_owned()],
            mirror: serde_json::Value::Null,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::PanelAnswer { token: 7, .. }),
            LONG_WAIT,
        );
        let text = events.iter().find_map(|event| match event {
            HostEvent::PanelAnswer { values, .. } => match &values[0].content {
                Some(crate::core::slots::PanelContent::Rows { rows }) => match &rows[0] {
                    crate::core::slots::PanelItem::Row(row) => Some(row.spans[0].text.clone()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        });
        assert_eq!(
            text.as_deref(),
            Some("settings"),
            "a rail view's ctx is exactly its settings: {events:?}"
        );
    }

    /// Ask `views` carrying `mirror`; the events up to the answer.
    fn ask(
        host: &LuaHost,
        token: u64,
        views: &[&str],
        mirror: serde_json::Value,
    ) -> Vec<HostEvent> {
        host.send(HostCommand::PanelAsk {
            token,
            views: views.iter().map(|view| (*view).to_owned()).collect(),
            mirror,
        });
        events_until(
            host,
            |event| matches!(event, HostEvent::PanelAnswer { token: asked, .. } if *asked == token),
            LONG_WAIT,
        )
    }

    /// Each answer's first row's text in `events`, by view id.
    fn answer_texts(events: Vec<HostEvent>) -> Vec<(String, String)> {
        events
            .into_iter()
            .filter_map(|event| match event {
                HostEvent::PanelAnswer { values, .. } => Some(values),
                _ => None,
            })
            .flatten()
            .map(|row| {
                let text = match row.content {
                    Some(crate::core::slots::PanelContent::Rows { rows }) => {
                        match rows.as_slice() {
                            [crate::core::slots::PanelItem::Row(row), ..] => {
                                row.spans[0].text.clone()
                            }
                            _ => String::new(),
                        }
                    }
                    _ => String::new(),
                };
                (row.id, text)
            })
            .collect()
    }

    /// Ask `views` carrying `mirror`; each answer's first row's text,
    /// by view id.
    fn asked_texts(
        host: &LuaHost,
        token: u64,
        views: &[&str],
        mirror: serde_json::Value,
    ) -> Vec<(String, String)> {
        answer_texts(ask(host, token, views, mirror))
    }

    /// One registry, one ask (left-rail spec): a single trip over the
    /// views of both rails is answered by every view, so the shell's
    /// one `due_views()` list still names them all.
    #[test]
    fn one_ask_names_the_views_of_both_rails() {
        let dir = TempDir::new("panel-two-rails-ask");
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function()\n\
                   return {{ rows = {{ {{ text = 'right' }} }} }}\n\
                 end)\n\
                 d.panel_view('notes', {{ container = 'left-rail', title = 'Notes' }}, function()\n\
                   return {{ rows = {{ {{ text = 'left' }} }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        assert_eq!(
            asked_texts(&host, 7, &["tasks", "notes"], serde_json::Value::Null),
            vec![
                ("tasks".to_owned(), "right".to_owned()),
                ("notes".to_owned(), "left".to_owned()),
            ],
            "one trip asks both rails' views"
        );
    }

    /// A left rail view's ctx is the rail's contract too (left-rail
    /// spec): `{ settings }` alone. The mirror a band view receives
    /// must not reach it, whichever rail it stands on.
    #[test]
    fn a_left_rail_views_ask_ctx_is_exactly_its_settings() {
        let dir = TempDir::new("panel-ctx-left");
        script(
            &dir,
            "keys.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('v', {{ container = 'left-rail', title = 'T' }}, function(ctx)\n\
                   local keys = {{}}\n\
                   for key in pairs(ctx) do keys[#keys + 1] = key end\n\
                   table.sort(keys)\n\
                   return {{ rows = {{ {{ text = table.concat(keys, ',') }} }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        assert_eq!(
            asked_texts(&host, 7, &["v"], serde_json::json!({ "clock": "10:09" })),
            vec![("v".to_owned(), "settings".to_owned())],
            "a left rail view's ctx is exactly its settings"
        );
    }

    /// The channels `events` saw opened, as `(plugin, name)`.
    fn opened_channels(events: &[HostEvent]) -> Vec<(String, String)> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::OutputOpen { plugin, name, .. } => Some((plugin.clone(), name.clone())),
                _ => None,
            })
            .collect()
    }

    // --- a view's and a channel's `panel` (panel-float, PF2) ---

    /// A sync row as the membership pins compare one: seated in the
    /// rail, under `plugin`, a member of `panel` when it names one.
    fn member(id: &str, title: &str, plugin: &str, panel: Option<&str>) -> PanelViewRow {
        PanelViewRow {
            id: id.to_owned(),
            title: title.to_owned(),
            container: RIGHT_RAIL.to_owned(),
            panel: panel.map(str::to_owned),
            plugin: Some(plugin.to_owned()),
        }
    }

    /// The lines `events` carry that mention `panel_view`, in order:
    /// every line the port says about a view, rejections and quiet
    /// notes alike.
    fn panel_view_lines(events: &[HostEvent]) -> Vec<String> {
        the_lines(events)
            .into_iter()
            .filter(|line| line.starts_with("panel_view "))
            .collect()
    }

    #[test]
    fn a_view_with_a_panel_syncs_a_row_carrying_it_and_its_plugin() {
        // A view with no `panel` key, and one with an explicit `nil`,
        // both register as before: the row's two new fields are `None`.
        let dir = TempDir::new("panel-member");
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks', panel = 'review' }}, function() end)\n\
                 d.panel_view('loose', {{ container = 'right-rail', title = 'Loose' }}, function() end)\n\
                 d.panel_view('blank', {{ container = 'right-rail', title = 'Blank', panel = nil }}, function() end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            the_rows(&events),
            Some(vec![
                member("tasks", "Tasks", "views", Some("review")),
                member("loose", "Loose", "views", None),
                member("blank", "Blank", "views", None),
            ]),
            "the row carries the Panel a view names, and its plugin: {events:?}"
        );
        assert!(
            panel_view_lines(&events).is_empty(),
            "a good shape costs no line: {events:?}"
        );
    }

    #[test]
    fn a_panel_that_is_not_a_string_and_one_that_is_not_a_slug_each_cost_one_line_and_take_no_seat()
    {
        let dir = TempDir::new("panel-bad-value");
        let long = "x".repeat(65);
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('num', {{ container = 'right-rail', title = 'Number', panel = 7 }}, function() end)\n\
                 d.panel_view('spaced', {{ container = 'right-rail', title = 'Spaced', panel = 'Web Prod' }}, function() end)\n\
                 d.panel_view('long', {{ container = 'right-rail', title = 'Long', panel = '{long}' }}, function() end)\n\
                 d.panel_view('bin', {{ container = 'right-rail', title = 'Binary', panel = string.char(255) }}, function() end)\n\
                 d.panel_view('ok', {{ container = 'right-rail', title = 'Fine', panel = 'build' }}, function() end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            the_rows(&events),
            Some(vec![member("ok", "Fine", "views", Some("build"))]),
            "a bad panel takes no seat, and its siblings stand: {events:?}"
        );
        let slug = "is not a lowercase slug (letters, digits, hyphens) up to 64 characters";
        assert_eq!(
            panel_view_lines(&events),
            vec![
                "panel_view 'num' rejected: the panel key is not a string".to_owned(),
                format!("panel_view 'spaced' rejected: the panel 'Web Prod' {slug}"),
                format!("panel_view 'long' rejected: the panel '{long}' {slug}"),
                "panel_view 'bin' rejected: the panel is not UTF-8 text".to_owned(),
            ],
            "one line per bad value, in registration order: {events:?}"
        );
    }

    #[test]
    fn a_view_registered_inside_a_handler_syncs_its_plugin() {
        // `a-late` registers its view from a handler that `b-emits`'s
        // load calls into (scripts load in id order, so the handler
        // stands first). The view's plugin is the handler's owner,
        // read off the frame, never the load under way.
        let dir = TempDir::new("panel-in-handler");
        script(
            &dir,
            "a-late.lua",
            &format!(
                "{PORT}\n\
                 d.on('cross', function()\n\
                   d.panel_view('late-view', {{ container = 'right-rail', title = 'Late', panel = 'review' }}, function() end)\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b-emits.lua",
            &format!("{PORT}\nd.emit('cross', {{}})"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            the_rows(&events),
            Some(vec![member("late-view", "Late", "a-late", Some("review"))]),
            "the view belongs to the plugin whose handler registered it: {events:?}"
        );
    }

    #[test]
    fn a_panel_on_a_view_seated_outside_the_rail_costs_one_line_and_the_seat_stands_without_it() {
        // A band-seated view and a strip-seated view join no Panel
        // whatever their `panel` says (the owner's ruling of
        // 2026-11-30): the note is said once, and the seat stands.
        let dir = TempDir::new("panel-seated-elsewhere");
        manifest(
            &dir,
            "bands",
            r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
        );
        script(
            &dir,
            "bands.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('w', {{ container = 'build', title = 'Build', panel = 'review' }}, function() end)\n\
                 d.panel_view('s', {{ container = 'tab-strip', title = 'Strip', panel = 'review' }}, function() end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let seated_under = |id: &str, title: &str, container: &str| PanelViewRow {
            id: id.to_owned(),
            title: title.to_owned(),
            container: container.to_owned(),
            panel: None,
            plugin: Some("bands".to_owned()),
        };
        assert_eq!(
            the_rows(&events),
            Some(vec![
                seated_under("w", "Build", "build"),
                seated_under("s", "Strip", "tab-strip"),
            ]),
            "each keeps its seat, and joins no Panel: {events:?}"
        );
        assert_eq!(
            panel_view_lines(&events),
            vec![
                "panel_view 'w' carries the panel 'review' but is seated in 'build': \
                 that view joins no panel"
                    .to_owned(),
                "panel_view 's' carries the panel 'review' but is seated in 'tab-strip': \
                 that view joins no panel"
                    .to_owned(),
            ],
            "one quiet line each: {events:?}"
        );
    }

    /// Membership is read on a rail view, on either rail (left-rail
    /// spec): a left-rail view naming a Panel keeps it, at no line.
    #[test]
    fn a_view_on_either_rail_joins_the_panel_it_names() {
        let dir = TempDir::new("panel-left-member");
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('notes', {{ container = 'left-rail', title = 'Notes', panel = 'review' }}, function() end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            the_rows(&events),
            Some(vec![PanelViewRow {
                container: "left-rail".to_owned(),
                ..member("notes", "Notes", "views", Some("review"))
            }]),
            "the view keeps the Panel it names: {events:?}"
        );
        assert!(
            panel_view_lines(&events).is_empty(),
            "a rail view costs no line, on either rail: {events:?}"
        );
    }

    /// The channel opens the events carry, with their Panel: the
    /// `(plugin, name, panel)` triple off every `OutputOpen`.
    fn output_opens_with_panel(events: &[HostEvent]) -> Vec<(String, String, Option<String>)> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::OutputOpen {
                    plugin,
                    name,
                    panel,
                } => Some((plugin.clone(), name.clone(), panel.clone())),
                _ => None,
            })
            .collect()
    }

    /// The log lines `events` carry about an output channel, without
    /// the `dropterm: plugins:` prefix.
    fn output_lines(events: &[HostEvent]) -> Vec<String> {
        the_lines(events)
            .into_iter()
            .filter(|line| line.contains("output channel '"))
            .collect()
    }

    #[test]
    fn an_output_call_naming_a_panel_opens_the_channel_and_the_event_carries_it() {
        let dir = TempDir::new("output-panel");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 assert(d.output('review-log', {{ panel = 'review' }}) ~= nil, 'a handle comes back')\n\
                 assert(d.output('loose-log') ~= nil, 'the one-argument call stands')"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            output_opens_with_panel(&events),
            vec![
                (
                    "toolkit".to_owned(),
                    "review-log".to_owned(),
                    Some("review".to_owned()),
                ),
                ("toolkit".to_owned(), "loose-log".to_owned(), None),
            ],
            "each call opens its channel, and the event carries the Panel: {events:?}"
        );
        assert!(
            output_lines(&events).is_empty(),
            "a good shape costs no line: {events:?}"
        );
    }

    #[test]
    fn the_latest_output_call_for_a_channel_sets_its_panel() {
        let dir = TempDir::new("output-panel-latest");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.output('log')\n\
                 d.output('log', {{ panel = 'review' }})"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            output_opens_with_panel(&events),
            vec![
                ("toolkit".to_owned(), "log".to_owned(), None),
                (
                    "toolkit".to_owned(),
                    "log".to_owned(),
                    Some("review".to_owned()),
                ),
            ],
            "every successful call sends its event, so the last one stands: {events:?}"
        );
    }

    #[test]
    fn a_bad_panel_on_an_output_call_costs_one_line_and_returns_nil() {
        let dir = TempDir::new("output-panel-bad");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 assert(d.output('spaced', {{ panel = 'Web Prod' }}) == nil, 'a bad panel answers nil')\n\
                 assert(d.output('numbered', {{ panel = 7 }}) == nil, 'a number is no slug')\n\
                 assert(d.output('binary', {{ panel = string.char(255) }}) == nil, 'a panel is UTF-8 text')\n\
                 assert(d.output('keyed', {{ [7] = 'review' }}) == nil, 'an option key is a string')\n\
                 assert(d.output('plain-opts', 'review') == nil, 'the options are a table')"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert!(
            output_opens_with_panel(&events).is_empty(),
            "nothing opens: {events:?}"
        );
        let slug = "is not a lowercase slug (letters, digits, hyphens) up to 64 characters";
        assert_eq!(
            output_lines(&events),
            vec![
                format!("output channel 'spaced' rejected: the panel 'Web Prod' {slug}"),
                format!("output channel 'numbered' rejected: the panel '7' {slug}"),
                "output channel 'binary' rejected: the panel is not UTF-8 text".to_owned(),
                "output channel 'keyed' rejected: an option key is of type integer, not string"
                    .to_owned(),
                "output channel 'plain-opts' rejected: the options are a string, not a table"
                    .to_owned(),
            ],
            "one line per bad call, and no raise into the script: {events:?}"
        );
    }

    #[test]
    fn an_unknown_output_option_costs_one_line_and_returns_nil() {
        let dir = TempDir::new("output-panel-unknown");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 assert(d.output('log', {{ panel = 'review', window = true }}) == nil, 'an unknown option answers nil')"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert!(
            output_opens_with_panel(&events).is_empty(),
            "nothing opens: {events:?}"
        );
        assert_eq!(
            output_lines(&events),
            vec!["output channel 'log' rejected: unknown option 'window' (panel)".to_owned()],
            "one line, the clipboard options' rule: {events:?}"
        );
    }
    // --- the chip press (panel-bands, PB6) ---

    /// Two plugins: `owner`, declaring the band `chips` and seating
    /// in it a view that answers what its `slot-event` handler has
    /// seen, and `neighbor`, which opens a channel for every
    /// `slot-event` it hears.
    fn chip_press_plugins(dir: &TempDir) {
        manifest(
            dir,
            "owner",
            r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
        );
        script(
            dir,
            "owner.lua",
            &format!(
                "{PORT}\n{}",
                r"local seen = {}
d.on('slot-event', function(p)
  local keys = {}
  for key in pairs(p) do keys[#keys + 1] = key end
  table.sort(keys)
  seen[#seen + 1] = table.concat(keys, ',') .. '|' .. p.kind .. '|' .. p.element_id
end)
d.panel_view('w', { container = 'chips', title = 'W' }, function()
  return { rows = { { text = table.concat(seen, ';') } } }
end)"
            ),
        );
        script(
            dir,
            "neighbor.lua",
            &format!(
                "{PORT}\n{}",
                r"d.on('slot-event', function(p)
  d.output('neighbor-saw-' .. string.gsub(p.kind, ':', '-'))
end)"
            ),
        );
    }

    const CHIP_PRESS_KEYS: &str = "element_id,kind,slot,surface|chip:press|clock";

    #[test]
    fn a_chip_press_reaches_the_owning_plugin_alone_with_exactly_four_keys() {
        let dir = TempDir::new("chip-press");
        chip_press_plugins(&dir);
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        host.panel_chip("w", "clock");
        let events = ask(&host, 3, &["w"], serde_json::Value::Null);
        assert!(
            opened_channels(&events)
                .iter()
                .all(|(_, name)| !name.starts_with("neighbor-saw")),
            "the neighbor heard nothing of the chip press: {events:?}"
        );
        assert_eq!(
            answer_texts(events),
            [("w".to_owned(), CHIP_PRESS_KEYS.to_owned())],
            "the owner's handler saw exactly the four keys"
        );
        // A row press of the same view is bus-wide, as it always was.
        host.send(HostCommand::Emit {
            event: "slot-event".to_owned(),
            payload: serde_json::json!({
                "surface": "panel", "slot": "w", "element_id": "1", "kind": "press"
            }),
        });
        let events = ask(&host, 4, &["w"], serde_json::Value::Null);
        assert!(
            opened_channels(&events)
                .contains(&("neighbor".to_owned(), "neighbor-saw-press".to_owned())),
            "the neighbor hears the row press: {events:?}"
        );
        assert_eq!(
            answer_texts(events),
            [(
                "w".to_owned(),
                format!("{CHIP_PRESS_KEYS};element_id,kind,slot,surface|press|1")
            )],
            "the owner saw both"
        );
    }

    #[test]
    fn a_chip_press_on_a_view_nobody_registered_costs_one_line() {
        let dir = TempDir::new("chip-press-gone");
        script(&dir, "quiet.lua", &format!("{PORT}\n"));
        let host = LuaHost::new(&dir.0);
        host.panel_chip("nope", "clock");
        emit(&host, "wake");
        let lines = the_lines(&events_until_quiet(&host));
        assert_eq!(
            lines
                .iter()
                .filter(|line| *line
                    == "panel chip press on view 'nope' reached nobody: the view is not registered")
                .count(),
            1,
            "{lines:?}"
        );
    }

    #[test]
    fn a_chip_press_held_across_a_reload_is_served_on_the_reloaded_generation() {
        let dir = TempDir::new("chip-press-reload");
        chip_press_plugins(&dir);
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        host.send(HostCommand::Reload);
        host.panel_chip("w", "clock");
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        let events = ask(&host, 5, &["w"], serde_json::Value::Null);
        let seen = format!("{events:?}");
        assert_eq!(
            answer_texts(events),
            [("w".to_owned(), CHIP_PRESS_KEYS.to_owned())],
            "the press queued behind the reload reached the owner once, on the new generation: {seen}"
        );
    }

    // --- the embedded core plugin (panel-bands, PB7) ---

    /// A host built the way `boot` builds it: over `dir`, carrying
    /// the binary's embedded plugins.
    fn booted_host(dir: &TempDir) -> LuaHost {
        LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins())
    }

    /// One wake's events, drained to silence.
    fn woken(host: &LuaHost) -> Vec<HostEvent> {
        emit(host, "wake");
        events_until_quiet(host)
    }

    /// The core chips' eight views, in the script's order.
    fn core_views() -> Vec<PanelViewRow> {
        [
            seated("process", "Process", "chips", "core-chips"),
            seated("cwd", "Directory", "chips", "core-chips"),
            seated("branch", "Branch", "chips", "core-chips"),
            seated("command", "Command", "chips", "core-chips"),
            seated("scrolled", "Scrolled", "chips", "core-chips"),
            seated("clock", "Clock", "chips", "core-chips"),
            seated("activity", "Activity", "chips", "core-chips"),
            seated("pasted", "Pasted images", "chips", "core-chips"),
        ]
        .to_vec()
    }

    #[test]
    fn the_embedded_core_plugin_loads_first_and_seats_its_eight_views() {
        let dir = TempDir::new("embedded-load");
        // Two user plugins, one whose id sorts before the core plugin's
        // and one after: each loads after it.
        for (id, view) in [("aaa", "user-a"), ("zzz", "user-z")] {
            script(
                &dir,
                &format!("{id}.lua"),
                &format!(
                    "{PORT}\nd.panel_view('{view}', {{ container = 'right-rail', title = 'U' }}, function() end)"
                ),
            );
        }
        let events = woken(&booted_host(&dir));
        let mut rows = core_views();
        rows.extend([
            seated("user-a", "U", RIGHT_RAIL, "aaa"),
            seated("user-z", "U", RIGHT_RAIL, "zzz"),
        ]);
        assert_eq!(the_rows(&events), Some(rows), "the core chips lead");
        let loads: Vec<String> = the_lines(&events)
            .into_iter()
            .filter(|line| line.starts_with("loaded "))
            .collect();
        assert_eq!(
            loads,
            [
                "loaded core-chips",
                "loaded core-labels",
                "loaded core-links",
                "loaded aaa",
                "loaded zzz"
            ],
            "through the one load path, the embedded three first"
        );
    }

    /// The pasted chip's answer (py-6 revival): the ledger count off
    /// the mirror, pluralized, the click the panel's door, and zero
    /// or an absent key no chip at all — the visibility is the
    /// conditionality.
    #[test]
    fn the_pasted_chip_answers_the_count_and_hides_at_zero() {
        let dir = TempDir::new("embedded-pasted-chip");
        let host = booted_host(&dir);
        let _ = woken(&host);
        let chip = |events: Vec<HostEvent>| {
            events.iter().find_map(|event| match event {
                HostEvent::PanelAnswer { values, .. } => match &values[0].content {
                    Some(crate::core::slots::PanelContent::Rows { rows }) => match rows.first() {
                        Some(crate::core::slots::PanelItem::Chip(chip)) => Some(chip.clone()),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            })
        };
        let two = chip(ask(
            &host,
            9,
            &["pasted"],
            serde_json::json!({ "pasted": 2 }),
        ));
        assert_eq!(
            two.as_ref().and_then(|chip| chip.text.as_deref()),
            Some("▦ 2 images"),
            "the count, pluralized"
        );
        assert_eq!(
            two.as_ref().and_then(|chip| chip.tip.as_deref()),
            Some("2 pasted images. Click to open the images panel."),
            "the tip names the count and the click"
        );
        assert_eq!(
            two.and_then(|chip| chip.action),
            Some(crate::core::slots::ChipAction::OpenImagesPanel),
            "the click is the panel's door"
        );
        assert_eq!(
            chip(ask(
                &host,
                10,
                &["pasted"],
                serde_json::json!({ "pasted": 1 })
            ))
            .and_then(|chip| chip.text)
            .as_deref(),
            Some("▦ 1 image"),
            "singular at one"
        );
        assert!(
            chip(ask(
                &host,
                11,
                &["pasted"],
                serde_json::json!({ "pasted": 0 })
            ))
            .is_none(),
            "zero pastes reads as absent"
        );
        assert!(
            chip(ask(&host, 12, &["pasted"], serde_json::Value::Null)).is_none(),
            "the key absent reads as absent"
        );
    }

    #[test]
    fn a_user_plugin_registering_a_core_chip_s_id_takes_the_seat_whatever_its_id() {
        let dir = TempDir::new("embedded-seat");
        // `aaa` sorts before `core-chips`: the order alone could not
        // let it take the seat; loading first is what does.
        script(
            &dir,
            "aaa.lua",
            &format!(
                "{PORT}\nd.panel_view('clock', {{ container = 'right-rail', title = 'Mine' }}, function() end)"
            ),
        );
        let events = woken(&booted_host(&dir));
        // A replacement takes the seat at the end of the registration
        // order, today's rule: the old slot is emptied and the new
        // entry pushed. So the user's clock lays last in the band,
        // not where the core's did.
        let mut rows = core_views();
        rows.remove(5);
        rows.push(seated("clock", "Mine", RIGHT_RAIL, "aaa"));
        assert_eq!(
            the_rows(&events),
            Some(rows),
            "the user's clock holds the core's seat, at the end"
        );
        assert!(
            the_lines(&events).contains(
                &"panel_view 'clock' replaced (one live seat, moved from 'chips' to 'right-rail')"
                    .to_owned()
            ),
            "logged: {:?}",
            the_lines(&events)
        );
    }

    #[test]
    fn the_embedded_plugin_writes_nothing_to_the_user_s_disk() {
        let dir = TempDir::new("embedded-disk");
        let before = fs::read_dir(&dir.0).expect("the dir lists").count();
        let _ = woken(&booted_host(&dir));
        let after: Vec<String> = fs::read_dir(&dir.0)
            .expect("the dir lists")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(before, 0);
        assert!(
            after.is_empty(),
            "the embedded source never lands in the plugins dir: {after:?}"
        );
    }

    #[test]
    fn a_user_dir_with_the_core_plugin_s_id_shadows_it_whole() {
        let dir = TempDir::new("embedded-shadow");
        // No manifest, so the user's script loads eager, as the
        // embedded one does; it opens a channel and seats no view.
        script(
            &dir,
            "core-chips.lua",
            &format!("{PORT}\nd.output('the-user-s-core-ran')"),
        );
        let events = woken(&booted_host(&dir));
        assert!(
            the_rows(&events).is_none_or(|rows| rows.is_empty()),
            "the embedded script never ran: no core chip stands: {:?}",
            the_rows(&events)
        );
        assert!(
            opened_channels(&events)
                .contains(&("core-chips".to_owned(), "the-user-s-core-ran".to_owned())),
            "the user's script ran in its place"
        );
        assert_eq!(
            the_lines(&events)
                .iter()
                .filter(|line| *line
                    == "core-chips: shadowed whole by the user's plugin dir with its id")
                .count(),
            1,
            "one line: {:?}",
            the_lines(&events)
        );
    }

    #[test]
    fn a_host_built_without_the_embedded_list_never_loads_it() {
        // Every other host pin's baseline: `new` carries no embedded
        // plugin, over any dir.
        let dir = TempDir::new("embedded-baseline");
        let events = woken(&LuaHost::new(&dir.0));
        assert!(the_rows(&events).is_none_or(|rows| rows.is_empty()));
        assert!(
            the_lines(&events)
                .iter()
                .all(|line| !line.contains("core-chips")),
            "{:?}",
            the_lines(&events)
        );
    }

    #[test]
    fn a_band_views_ctx_carries_the_mirror_beside_its_settings() {
        // The fork (panel-bands): a view seated in a band receives
        // the mirror's keys flattened beside `settings`; a rail view's
        // ctx stays `{ settings }`, asked in the same trip.
        let dir = TempDir::new("panel-mirror");
        manifest(
            &dir,
            "bands",
            r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
        );
        let echo = "function(ctx)
          local keys = {}
          for key in pairs(ctx) do keys[#keys + 1] = key end
          table.sort(keys)
          return { rows = { { text = table.concat(keys, ',') .. '|' .. tostring(ctx.scrolled_back) } } }
        end";
        script(
            &dir,
            "bands.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('w', {{ container = 'build', title = 'W' }}, {echo})\n\
                 d.panel_view('r', {{ container = 'right-rail', title = 'R' }}, {echo})"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        assert_eq!(
            asked_texts(
                &host,
                5,
                &["w", "r"],
                serde_json::json!({ "scrolled_back": 12, "cwd": "/x" })
            ),
            [
                ("w".to_owned(), "cwd,scrolled_back,settings|12".to_owned()),
                ("r".to_owned(), "settings|nil".to_owned()),
            ]
        );
    }

    #[test]
    fn a_reload_clears_the_panel_seats() {
        let dir = TempDir::new("panel-reload");
        script(
            &dir,
            "views.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function() return {{ rows = {{}} }} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        // The script unlinks first (the reload rescans current disk),
        // then the tests' reload lever (the resync test's own): the
        // host command, not the watcher's inotify timing.
        std::fs::remove_file(dir.0.join("views").join("plugin.lua")).expect("the script unlinks");
        host.send(HostCommand::Reload);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::PanelViewsSync { views } if views.is_empty()),
            LONG_WAIT,
        );
        assert!(
            events.iter().any(
                |event| matches!(event, HostEvent::PanelViewsSync { views } if views.is_empty())
            ),
            "the reload reports the cleared seats: {events:?}"
        );
    }

    /// A styled answer crosses the port typed through a panel ask:
    /// every declaration survives to the reply's spans.
    #[test]
    fn a_styled_panel_answer_round_trips_host_side_as_typed_content() {
        use crate::core::slots::{PanelContent, SlotColor, SlotContent, Span};
        let dir = TempDir::new("styled");
        script(
            &dir,
            "styled.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('net', {{ container = 'right-rail', title = 'N' }}, function()\n\
                   return {{ kind = 'styled', spans = {{\n\
                     {{ text = '▼', style = {{ icon = 'arrow-down', color = 'accent' }} }},\n\
                     {{ text = ' 1.2 MB/s' }},\n\
                   }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        let events = ask(&host, 5, &["net"], serde_json::Value::Null);
        let Some(HostEvent::PanelAnswer { values, .. }) = events.last() else {
            panic!("the reply lands: {events:?}");
        };
        let [row] = values.as_slice() else {
            panic!("one view answers: {values:?}");
        };
        let Some(PanelContent::Slot(SlotContent::Styled { spans })) = row.content.as_ref() else {
            panic!("a styled answer crosses typed: {row:?}");
        };
        // The declarations' order is not observable (mlua's table
        // crossing is not order-stable across runs): each property
        // stands alone in the cascade, so both sides sort before the
        // compare.
        let mut spans = spans.clone();
        let mut expected = vec![
            Span {
                text: "▼".to_owned(),
                class: None,
                id: None,
                style: vec![
                    crate::core::style_engine::Declaration::Icon("arrow-down".to_owned()),
                    crate::core::style_engine::Declaration::Color(SlotColor::Token(
                        "accent".to_owned(),
                    )),
                ],
            },
            Span {
                text: " 1.2 MB/s".to_owned(),
                class: None,
                id: None,
                style: Vec::new(),
            },
        ];
        for span in spans.iter_mut().chain(expected.iter_mut()) {
            span.style
                .sort_by(|a, b| std::format!("{a:?}").cmp(&std::format!("{b:?}")));
        }
        assert_eq!(spans, expected, "the styled answer crosses typed");
    }

    /// Every invalid styled shape costs one line by name and omits its
    /// view; a well-formed answer stands beside them.
    #[test]
    fn each_invalid_styled_shape_costs_one_line_and_omits_the_view() {
        let dir = TempDir::new("styled-bad");
        script(
            &dir,
            "styled-bad.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('badkey', {{ container = 'right-rail', title = 'K' }}, function()\n\
                   return {{ kind = 'styled', spans = {{ {{ text = 'x', bogus = 1 }} }} }}\n\
                 end)\n\
                 d.panel_view('badtext', {{ container = 'right-rail', title = 'T' }}, function()\n\
                   return {{ kind = 'styled', spans = {{ {{ text = 3 }} }} }}\n\
                 end)\n\
                 d.panel_view('badkind', {{ container = 'right-rail', title = 'F' }}, function()\n\
                   return {{ kind = 'fancy', spans = {{ {{ text = 'x' }} }} }}\n\
                 end)\n\
                 d.panel_view('empty', {{ container = 'right-rail', title = 'E' }}, function()\n\
                   return {{ kind = 'styled', spans = {{}} }}\n\
                 end)\n\
                 d.panel_view('notarray', {{ container = 'right-rail', title = 'Y' }}, function()\n\
                   return {{ kind = 'styled', spans = 'x' }}\n\
                 end)\n\
                 d.panel_view('good', {{ container = 'right-rail', title = 'G' }}, function()\n\
                   return {{ rows = {{ {{ text = 'fine' }} }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        let events = ask(
            &host,
            6,
            &["badkey", "badtext", "badkind", "empty", "notarray", "good"],
            serde_json::Value::Null,
        );
        let lines: Vec<String> = log_lines(&events)
            .iter()
            .map(|line| (*line).clone())
            .collect();
        assert_eq!(
            answer_texts(events),
            vec![("good".to_owned(), "fine".to_owned())],
            "every broken styled shape omits its view; the well-formed answer stands"
        );
        for name in ["badkey", "badtext", "badkind", "empty", "notarray"] {
            assert_eq!(
                lines.iter().filter(|line| line.contains(name)).count(),
                1,
                "'{name}' costs exactly one line: {lines:?}"
            );
        }
    }

    #[test]
    fn status_ctx_mirrors_the_pinned_status_inputs_fields() {
        use crate::core::status::{ProgressItem, StatusInputs};
        use crate::core::terminal::{
            ProgramState, ProgramStatus, ProgressState, ReportedCwd, ReportedProgress,
        };
        let full = StatusInputs {
            home: Some(Path::new("/home/u")),
            cwd: Some(Path::new("/home/u/src")),
            reported_cwd: Some(ReportedCwd {
                host: Some("other".to_owned()),
                path: "/srv".to_owned(),
            }),
            hostname: Some("here"),
            shell: "/usr/bin/fish",
            profile_name: Some("dev"),
            zoom_adj: 2,
            zoom_step_mul_100: 125,
            foreground: Some("cargo"),
            branch: Some("main"),
            grid: Some((100, 24)),
            spawn_grid: Some((80, 24)),
            tab_position: Some((2, 5)),
            clock: Some("14:32"),
            running_elapsed: Some(Duration::from_millis(41_500)),
            frozen: Some(("cargo", Duration::from_secs(161))),
            exit_status: Some(3),
            scrolled_back: Some(12),
            pasted: Some(2),
            progress: Some(ReportedProgress {
                state: ProgressState::InProgress,
                value: Some(40),
                refreshed_at: Instant::now(),
            }),
            program_status: Some(ProgramStatus {
                state: ProgramState::Blocked,
                progress: Some(55),
            }),
            ssh_destination: Some("web-prod"),
            missed_activity: true,
            attention_red: None,
            attention_bright_red: None,
            // An item stands and does not cross: the ctx mirrors the
            // band's inputs, and the chip is the item's own seat.
            script_progress: Some(&ProgressItem {
                id: "deploy".to_owned(),
                title: "Deploying".to_owned(),
                total: Some(10),
                done: 3,
                cancellable: true,
            }),
        };
        assert_eq!(
            status_ctx(&full),
            serde_json::json!({
                "home": "/home/u",
                "cwd": "/home/u/src",
                "reported_cwd": { "host": "other", "path": "/srv" },
                "hostname": "here",
                "shell": "/usr/bin/fish",
                "profile_name": "dev",
                "zoom_adj": 2,
                "zoom_step_mul_100": 125,
                "foreground": "cargo",
                "branch": "main",
                "grid": { "cols": 100, "rows": 24 },
                "spawn_grid": { "cols": 80, "rows": 24 },
                "tab_position": { "index": 2, "total": 5 },
                "clock": "14:32",
                "running_elapsed": 41.5,
                "frozen": { "name": "cargo", "duration_seconds": 161.0 },
                "exit_status": 3,
                "scrolled_back": 12,
                "pasted": 2,
                "progress": { "state": "in_progress", "value": 40 },
                "program_status": { "state": "blocked", "progress": 55 },
                "ssh_destination": "web-prod",
                "missed_activity": true,
            }),
            "the ctx is the StatusInputs mirror — the pinned field list"
        );
        // Absent inputs mirror as absent keys: the minimal-payload
        // rule (nothing stands in for a fact the band does not have).
        let bare = StatusInputs {
            home: None,
            cwd: None,
            reported_cwd: None,
            hostname: None,
            shell: "",
            profile_name: None,
            zoom_adj: 0,
            zoom_step_mul_100: 0,
            foreground: None,
            branch: None,
            grid: None,
            spawn_grid: None,
            tab_position: None,
            clock: None,
            running_elapsed: None,
            frozen: None,
            exit_status: None,
            scrolled_back: None,
            pasted: None,
            progress: None,
            program_status: None,
            ssh_destination: None,
            missed_activity: false,
            attention_red: None,
            attention_bright_red: None,
            script_progress: None,
        };
        assert_eq!(
            status_ctx(&bare),
            serde_json::json!({
                "shell": "",
                "zoom_adj": 0,
                "zoom_step_mul_100": 0,
                "missed_activity": false,
            })
        );
    }

    // --- script tab titles (tab-titles spec, task TT2) ---

    /// Send one tab-title ask under `token`.
    fn ask_titles(host: &LuaHost, token: u64, tabs: &[(u32, &str)]) {
        host.send(HostCommand::QueryTabTitles {
            token,
            tabs: tabs
                .iter()
                .map(|&(tab, title)| TabTitleAsk {
                    tab,
                    title: title.to_owned(),
                    cwd: None,
                    profile: None,
                })
                .collect(),
        });
    }

    #[test]
    fn a_tab_title_provider_registers_syncs_and_answers_a_batch() {
        let dir = TempDir::new("tabtitle");
        script(
            &dir,
            "titles.lua",
            &format!(
                "{PORT}\n\
                 d.tab_title(function(p)\n\
                   return 'tab ' .. p.tab .. ': ' .. p.title\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_titles(&host, 3, &[(0, "vim"), (1, "")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 3, .. }),
            LONG_WAIT,
        );
        // The load reports the provider seat — SG1's registry-sync
        // shape instantiated for one provider.
        assert!(
            events
                .iter()
                .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
            "the load must report a present provider: {events:?}"
        );
        let values = events
            .iter()
            .find_map(|event| match event {
                HostEvent::TabTitles {
                    token: 3,
                    stale,
                    values,
                } => Some((*stale, values.clone())),
                _ => None,
            })
            .expect("the reply lands");
        assert!(!values.0, "a swift trip replies fresh: {events:?}");
        assert_eq!(
            values.1,
            vec![
                TabTitleValue {
                    tab: 0,
                    title: Some("tab 0: vim".to_owned()),
                },
                TabTitleValue {
                    tab: 1,
                    title: Some("tab 1: ".to_owned()),
                },
            ],
            "one trip answers every entry, matched by tab, the ctx crossed: {events:?}"
        );
    }

    #[test]
    fn nil_answers_default_empty_strings_honor_verbatim_and_raises_omit() {
        let dir = TempDir::new("tabtitle-answers");
        script(
            &dir,
            "answers.lua",
            &format!(
                "{PORT}\n\
                 d.tab_title(function(p)\n\
                   if p.tab == 0 then return nil end\n\
                   if p.tab == 1 then return '' end\n\
                   if p.tab == 2 then return 'named' end\n\
                   error('kaboom')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_titles(&host, 1, &[(0, "a"), (1, "b"), (2, "c"), (3, "d")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
            LONG_WAIT,
        );
        let values = events
            .iter()
            .find_map(|event| match event {
                HostEvent::TabTitles {
                    token: 1, values, ..
                } => Some(values.clone()),
                _ => None,
            })
            .expect("the reply lands");
        assert_eq!(
            values,
            vec![
                TabTitleValue {
                    tab: 0,
                    title: None,
                },
                TabTitleValue {
                    tab: 1,
                    title: Some(String::new()),
                },
                TabTitleValue {
                    tab: 2,
                    title: Some("named".to_owned()),
                },
            ],
            "nil maps to None, the empty string honors verbatim, the raising tab omits: {events:?}"
        );
        // The raise costs exactly one line for the whole trip — not
        // one per tab.
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("raised") && line.contains("tab title"))
                .count(),
            1,
            "the raising provider costs exactly one line per trip: {lines:?}"
        );
        // The host answers again after the raise.
        ask_titles(&host, 2, &[(2, "c")]);
        let second = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 2, .. }),
            LONG_WAIT,
        );
        assert!(
            second.iter().any(|event| matches!(
                event,
                HostEvent::TabTitles { values, .. }
                    if values == &[TabTitleValue {
                        tab: 2,
                        title: Some("named".to_owned()),
                    }]
            )),
            "the host still answers after the raise: {second:?}"
        );
    }

    #[test]
    fn a_later_tab_title_registration_replaces_with_one_line() {
        let dir = TempDir::new("tabtitle-replace");
        script(
            &dir,
            "seat.lua",
            &format!(
                "{PORT}\n\
                 d.tab_title(function() return 'first' end)\n\
                 d.tab_title(function() return 'second' end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_titles(&host, 1, &[(0, "x")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
            LONG_WAIT,
        );
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("tab title provider"))
                .count(),
            2,
            "the first registration and the replacement each spend one line: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("replaced"))
                .count(),
            1,
            "the replacement is named as such: {lines:?}"
        );
        let values = events
            .iter()
            .find_map(|event| match event {
                HostEvent::TabTitles {
                    token: 1, values, ..
                } => Some(values.clone()),
                _ => None,
            })
            .expect("the reply lands");
        assert_eq!(
            values,
            vec![TabTitleValue {
                tab: 0,
                title: Some("second".to_owned()),
            }],
            "the last registration wins: {events:?}"
        );
    }

    #[test]
    fn a_reload_clears_the_provider_seat_and_reregistration_resumes() {
        let dir = TempDir::new("tabtitle-reload");
        script(
            &dir,
            "titles.lua",
            &format!(
                "{PORT}\n\
                 d.tab_title(function() return 'v1' end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_titles(&host, 1, &[(0, "x")]);
        let first = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
            LONG_WAIT,
        );
        assert!(
            first
                .iter()
                .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
            "the first load reports the provider: {first:?}"
        );
        // The edit drops the registration whole: a reload into a
        // script with no provider clears the seat — the empty
        // report included, exactly the registry-sync rule.
        script(&dir, "titles.lua", &format!("{PORT}\nprint('no provider')"));
        host.send(HostCommand::Reload);
        let reloaded = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitleProvider { present: false }),
            LONG_WAIT,
        );
        assert!(
            reloaded
                .iter()
                .any(|event| matches!(event, HostEvent::TabTitleProvider { present: false })),
            "the reload reports the cleared seat: {reloaded:?}"
        );
        // Re-registration (the script's next run) resumes service.
        script(
            &dir,
            "titles.lua",
            &format!(
                "{PORT}\n\
                 d.tab_title(function() return 'v2' end)"
            ),
        );
        host.send(HostCommand::Reload);
        let second = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitleProvider { present: true }),
            LONG_WAIT,
        );
        assert!(
            second
                .iter()
                .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
            "the re-registered provider reports present: {second:?}"
        );
        ask_titles(&host, 2, &[(0, "x")]);
        let third = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 2, .. }),
            LONG_WAIT,
        );
        assert!(
            third.iter().any(|event| matches!(
                event,
                HostEvent::TabTitles { values, .. }
                    if values == &[TabTitleValue {
                        tab: 0,
                        title: Some("v2".to_owned()),
                    }]
            )),
            "the re-registered provider answers: {third:?}"
        );
    }

    #[test]
    fn a_query_without_a_provider_sends_no_reply() {
        let dir = TempDir::new("tabtitle-absent");
        script(
            &dir,
            "plain.lua",
            &format!("{PORT}\nprint('no provider here')"),
        );
        let host = LuaHost::new(&dir.0);
        ask_titles(&host, 1, &[(0, "x")]);
        let all = events_until_quiet(&host);
        assert!(
            !all.iter()
                .any(|event| matches!(event, HostEvent::TabTitles { .. })),
            "no provider, no reply — the asking side keeps its priors: {all:?}"
        );
        assert!(
            !all.iter()
                .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
            "the sync reports the seat honestly absent: {all:?}"
        );
    }

    // --- script commands (script-commands spec, task SC1) ---

    /// The sync report a command's registration must produce, or
    /// `None` when no report landed.
    fn command_sync(events: &[HostEvent]) -> Option<Vec<CommandRow>> {
        events.iter().find_map(|event| match event {
            HostEvent::CommandsSync { commands } => Some(commands.clone()),
            _ => None,
        })
    }

    #[test]
    fn command_registrations_sync_the_live_set_in_registration_order() {
        let dir = TempDir::new("commands");
        script(
            &dir,
            "cmds.lua",
            &format!(
                "{PORT}\n\
                 d.command('paste-uptime', 'Paste system uptime', function(p) end)\n\
                 d.command('git-status', 'Show git status', function(p) end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::CommandsSync { .. }),
            LONG_WAIT,
        );
        let commands = command_sync(&events).expect("the load must report the live command set");
        assert_eq!(
            commands,
            vec![
                CommandRow {
                    name: "paste-uptime".to_owned(),
                    description: "Paste system uptime".to_owned(),
                    plugin: Some("cmds".to_owned()),
                },
                CommandRow {
                    name: "git-status".to_owned(),
                    description: "Show git status".to_owned(),
                    plugin: Some("cmds".to_owned()),
                },
            ],
            "the sync carries name + description in registration order: {events:?}"
        );
        assert_eq!(commands[0].id(), "script/paste-uptime");
        let lines: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("command 'paste-uptime' registered"))
                .count(),
            1,
            "each registration costs exactly one line: {lines:?}"
        );
    }

    /// The sync names the plugin behind each row (plugin-audience): a
    /// load-time registration reports its script's id, and an entry no
    /// scan stamped reports `None` — the ownerless shape stays
    /// representable, never a read error.
    #[test]
    fn the_commands_sync_reports_each_owner() {
        let dir = TempDir::new("command-owner");
        script(
            &dir,
            "owned.lua",
            &format!("{PORT}\nd.command('greet', 'Greet', function(p) end)"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::CommandsSync { .. }),
            LONG_WAIT,
        );
        let commands = command_sync(&events).expect("the load must report the live command set");
        assert_eq!(
            commands,
            vec![CommandRow {
                name: "greet".to_owned(),
                description: "Greet".to_owned(),
                plugin: Some("owned".to_owned()),
            }],
            "a load-time registration carries its script's id: {events:?}"
        );
        // An entry with no owner field (the registry's shape for a
        // handler registered from inside a handler) syncs as `None`.
        let lua = Lua::new();
        let registry = lua.create_table().expect("the registry table");
        let entry = lua.create_table().expect("the entry");
        entry.set("name", "ghost").expect("the name");
        entry
            .set("description", "Ownerless")
            .expect("the description");
        let handler = lua.create_function(|_, ()| Ok(())).expect("the handler");
        entry.set("handler", handler).expect("the handler seat");
        registry.set(1, entry).expect("the seat");
        let (events_tx, events_rx) = mpsc::channel();
        sync_commands(&registry, &events_tx);
        let report = events_rx.recv_timeout(LONG_WAIT).expect("the report lands");
        let HostEvent::CommandsSync { commands } = report else {
            panic!("the sync sends one CommandsSync and nothing else: {report:?}");
        };
        assert_eq!(
            commands,
            vec![CommandRow {
                name: "ghost".to_owned(),
                description: "Ownerless".to_owned(),
                plugin: None,
            }],
            "an ownerless entry reports None, never an error"
        );
    }

    // --- the runtime sheet (style-engine SE3) ---

    /// Every event until the host goes quiet (200 ms with no event):
    /// the styles verb's whole reaction to one load, sync reports
    /// included.
    fn all_events_until_quiet(host: &LuaHost) -> Vec<HostEvent> {
        let mut events = Vec::new();
        loop {
            match host.events.recv_timeout(Duration::from_millis(200)) {
                Ok(event) => events.push(event),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return events,
            }
        }
    }

    /// The `StylesSync` reports from a drained event list, in arrival
    /// order.
    fn styles_syncs(events: &[HostEvent]) -> Vec<(String, Vec<crate::core::style_engine::Rule>)> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::StylesSync { plugin, rules } => Some((plugin.clone(), rules.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_styles_verb_reports_the_whole_sheet_per_call_and_drops_shapes() {
        let dir = TempDir::new("stylesverb");
        script(
            &dir,
            "styler.lua",
            &format!(
                "{PORT}\n\
                 d.styles({{\n\
                   {{ selector = 'band.right', declarations = {{ color = 'red' }} }},\n\
                 }})\n\
                 d.styles({{\n\
                   {{ selector = '.warn', declarations = {{ color = 'red', frob = 'x' }} }},\n\
                   {{ selector = 'tab.active', declarations = {{ color = 'accent' }} }},\n\
                 }})\n\
                 d.styles({{\n\
                   {{ selector = '', declarations = {{ color = 'red' }} }},\n\
                 }})\n\
                 d.styles('not an array')"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let events = all_events_until_quiet(&host);
        let syncs = styles_syncs(&events);
        // Three usable calls, one report each; the fourth raised (the
        // string argument crosses no table) — the standing error path.
        assert_eq!(syncs.len(), 3, "{events:?}");
        let (plugin, first) = &syncs[0];
        assert_eq!(plugin, "styler");
        assert_eq!(first.len(), 1);
        // The second call's sheet replaces the caller's: the report
        // carries the second call's rules, not the first's.
        let (_, second) = &syncs[1];
        assert_eq!(second.len(), 2);
        // The bad rule dropped with its line; the good rule stands.
        let lines: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect();
        assert!(
            lines
                .iter()
                .any(|line| line.contains("the selector '' does not parse")),
            "the junk selector's drop line: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("ignoring unknown style property 'frob'")),
            "the declaration drop line rides the report's logs: {lines:?}"
        );
    }

    #[test]
    fn the_runtime_sheet_dies_with_its_interpreter() {
        let dir = TempDir::new("sheetlife");
        script(
            &dir,
            "styler.lua",
            &format!(
                "{PORT}\n\
                 d.styles({{ {{ selector = '.live', declarations = {{ color = 'red' }} }} }})"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::StylesSync { .. }),
            LONG_WAIT,
        );
        assert_eq!(styles_syncs(&events).len(), 1, "{events:?}");
        // The reload: the interpreter dies, one StylesReset marker,
        // and the reload's own re-run of the script re-reports the
        // sheet (the script calls styles again from its top).
        host.send(HostCommand::Reload);
        let events = all_events_until_quiet(&host);
        let reset = events
            .iter()
            .filter(|event| matches!(event, HostEvent::StylesReset))
            .count();
        assert!(reset >= 1, "the birth marker rides the reload: {events:?}");
        // The fresh generation re-ran the script: a fresh report.
        let syncs = styles_syncs(&events);
        assert!(
            !syncs.is_empty(),
            "the re-run's own styles call re-reports: {events:?}"
        );
    }

    #[test]
    fn a_duplicate_command_registration_replaces_with_one_line() {
        let dir = TempDir::new("replaced");
        script(
            &dir,
            "twice.lua",
            &format!(
                "{PORT}\n\
                 d.command('greet', 'first description', function(p) end)\n\
                 d.command('greet', 'second description', function(p) end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::CommandsSync { .. }),
            LONG_WAIT,
        );
        let commands = command_sync(&events).expect("the load must report");
        assert_eq!(
            commands,
            vec![CommandRow {
                name: "greet".to_owned(),
                description: "second description".to_owned(),
                plugin: Some("twice".to_owned()),
            }],
            "one live seat per name, the last registration's description: {events:?}"
        );
        let lines: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("command 'greet' replaced"))
                .count(),
            1,
            "the replacement costs exactly one line: {lines:?}"
        );
    }

    #[test]
    fn invalid_command_names_reject_at_the_port_with_one_line() {
        let dir = TempDir::new("badname");
        let overlong = "x".repeat(65);
        script(
            &dir,
            "bad.lua",
            &format!(
                "{PORT}\n\
                 d.command('Bad Name', 'uppercase and space', function(p) end)\n\
                 d.command('', 'empty name', function(p) end)\n\
                 d.command('{overlong}', 'overlong name', function(p) end)\n\
                 d.command('good-name', 'the one that lands', function(p) end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::CommandsSync { .. }),
            LONG_WAIT,
        );
        let commands = command_sync(&events).expect("the load must report");
        assert_eq!(
            commands,
            vec![CommandRow {
                name: "good-name".to_owned(),
                description: "the one that lands".to_owned(),
                plugin: Some("bad".to_owned()),
            }],
            "only the valid name registers: {events:?}"
        );
        let lines: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect();
        for rejected in ["Bad Name", overlong.as_str()] {
            assert_eq!(
                lines.iter().filter(|line| line.contains(rejected)).count(),
                1,
                "the invalid name {rejected:?} costs exactly one line: {lines:?}"
            );
        }
        // The empty name's line is the empty-shaped one; its own count
        // rides the shared "would not register" wording.
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("would not register"))
                .count(),
            3,
            "three invalid registrations, one line each: {lines:?}"
        );
    }

    #[test]
    fn a_reload_clears_the_command_registry_until_reregistration() {
        let dir = TempDir::new("cmdreload");
        let registering =
            |desc: &str| format!("{PORT}\nd.command('greet', '{desc}', function(p) end)");
        script(&dir, "cmd.lua", &registering("v1"));
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let first = events_until(
            &host,
            |event| matches!(event, HostEvent::CommandsSync { .. }),
            LONG_WAIT,
        );
        assert!(
            command_sync(&first).is_some_and(|commands| commands.len() == 1),
            "the first load reports the command: {first:?}"
        );
        // The script stops registering: the reload clears the registry
        // (the empty report included), and the row set follows.
        script(
            &dir,
            "cmd.lua",
            &format!("{PORT}\nprint('no commands now')"),
        );
        host.send(HostCommand::Reload);
        let second = events_until(
            &host,
            |event| matches!(event, HostEvent::CommandsSync { commands } if commands.is_empty()),
            LONG_WAIT,
        );
        assert!(
            command_sync(&second).is_some_and(|commands| commands.is_empty()),
            "a reload into no registrations clears the registry: {second:?}"
        );
        // Re-registration resumes on the next reload.
        script(&dir, "cmd.lua", &registering("v2"));
        host.send(HostCommand::Reload);
        let third = events_until(
            &host,
            |event| {
                matches!(
                    event,
                    HostEvent::CommandsSync { commands }
                        if commands.len() == 1
                            && commands[0].description == "v2"
                )
            },
            LONG_WAIT,
        );
        assert!(
            command_sync(&third).is_some_and(|commands| commands.len() == 1),
            "the re-registered command reports again: {third:?}"
        );
    }

    // --- command dispatch (script-commands spec, task SC2) ---

    #[test]
    fn a_command_dispatch_runs_the_handler_with_the_ctx_tab() {
        let dir = TempDir::new("runcmd");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\n\
                 d.command('greet', 'Greet the tab', function(p)\n\
                   print('greet tab ' .. tostring(p.tab))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "greet".to_owned(),
            tab: 7,
        });
        // The dispatch wakes the host (the lazy pin), the load
        // reports, and the handler answers — drain to the match, then
        // to quiet so the no-reply assertion sees the whole reaction.
        let mut events = events_until(&host, |event| matches!(event, HostEvent::Log(_)), LONG_WAIT);
        events.extend(events_until_quiet(&host));
        let lines: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("greet tab 7"))
                .count(),
            1,
            "the handler runs with the ctx tab: {lines:?}"
        );
        // No reply arm exists to wait on: everything beside the logs
        // is a sync report from the load (every registry and provider
        // seat reports on every load), never a dispatch answer.
        for event in &events {
            assert!(
                matches!(
                    event,
                    HostEvent::Log(_)
                        | HostEvent::CommandsSync { .. }
                        | HostEvent::TabTitleProvider { .. }
                        | HostEvent::TabChipsProvider { .. }
                        | HostEvent::TabRowsProvider { .. }
                        | HostEvent::PanelViewsSync { .. }
                        | HostEvent::PanelAnswer { .. }
                        // The generation births send one marker
                        // each (SE3): a sync report, never a
                        // dispatch answer.
                        | HostEvent::StylesReset
                        // The same births report the progress seat
                        // empty (progress-slot spec), beside the
                        // marker: a report, never a dispatch answer.
                        | HostEvent::Progress { item: None }
                ),
                "a command dispatch has no reply arm: {event:?}"
            );
        }
    }

    #[test]
    fn an_unknown_command_dispatches_to_nobody_with_one_line() {
        let dir = TempDir::new("ghost");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\n\
                 d.command('real', 'The live one', function(p) print('real ran') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "ghost".to_owned(),
            tab: 1,
        });
        let lines = logs_until(&host, |line| line.contains("ghost"), LONG_WAIT);
        assert_eq!(
            lines.iter().filter(|line| line.contains("ghost")).count(),
            1,
            "the unknown id costs exactly one line: {lines:?}"
        );
        // The host and the live command are unaffected.
        host.send(HostCommand::RunCommand {
            name: "real".to_owned(),
            tab: 2,
        });
        let second = logs_until(&host, |line| line.contains("real ran"), LONG_WAIT);
        assert!(
            second.iter().any(|line| line.contains("real ran")),
            "the live command still answers: {second:?}"
        );
    }

    #[test]
    fn a_raising_command_handler_costs_one_line_and_siblings_survive() {
        let dir = TempDir::new("boomcmd");
        script(
            &dir,
            "cmds.lua",
            &format!(
                "{PORT}\n\
                 d.command('boom', 'Raises', function(p) error('kaboom') end)\n\
                 d.command('fine', 'Behaves', function(p) print('fine ran') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "boom".to_owned(),
            tab: 3,
        });
        let first = logs_until(&host, |line| line.contains("kaboom"), LONG_WAIT);
        assert_eq!(
            first.iter().filter(|line| line.contains("kaboom")).count(),
            1,
            "the handler's raise costs exactly one line: {first:?}"
        );
        host.send(HostCommand::RunCommand {
            name: "fine".to_owned(),
            tab: 4,
        });
        let second = logs_until(&host, |line| line.contains("fine ran"), LONG_WAIT);
        assert!(
            second.iter().any(|line| line.contains("fine ran")),
            "the sibling command answers after the raise: {second:?}"
        );
    }

    // --- the per-tab plugin scope (plugin-audience) ---

    /// Scope `tab` to `plugins` alone: one whole-map push.
    fn scope(host: &LuaHost, tab: u32, plugins: &[&str]) {
        host.send(HostCommand::SetTabScopes {
            scopes: TabScopes::from([(
                tab,
                plugins.iter().map(|plugin| (*plugin).to_owned()).collect(),
            )]),
        });
    }

    /// Emit `event` for `tab`, the engine events' payload shape.
    fn emit_tab(host: &LuaHost, event: &str, tab: u32) {
        host.send(HostCommand::Emit {
            event: event.to_owned(),
            payload: serde_json::json!({ "tab": tab }),
        });
    }

    /// Two plugins, `a` and `b`, each printing when it hears `evt`.
    fn two_listeners(dir: &TempDir) {
        script(
            dir,
            "a.lua",
            &format!("{PORT}\nd.on('evt', function() print('a', 'saw') end)"),
        );
        script(
            dir,
            "b.lua",
            &format!("{PORT}\nd.on('evt', function() print('b', 'saw') end)"),
        );
    }

    #[test]
    fn an_emit_for_a_scoped_tab_reaches_only_the_allowed_plugins() {
        let dir = TempDir::new("scope-emit");
        two_listeners(&dir);
        let host = LuaHost::new(&dir.0);
        scope(&host, 7, &["a"]);
        emit_tab(&host, "evt", 7);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned()],
            "tab 7 is scoped to a, so b's handler is left out"
        );
        emit_tab(&host, "evt", 8);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
            "tab 8 is absent from the map: the bus, in registration order"
        );
    }

    #[test]
    fn an_emit_with_no_tab_or_no_scope_is_the_bus() {
        let dir = TempDir::new("scope-bus");
        two_listeners(&dir);
        let host = LuaHost::new(&dir.0);
        scope(&host, 8, &["a"]);
        emit(&host, "evt");
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
            "an emit whose payload carries no tab is never scoped"
        );
        host.send(HostCommand::Emit {
            event: "evt".to_owned(),
            payload: serde_json::json!({ "tab": "seven" }),
        });
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
            "a tab the payload does not spell as a number names no scope"
        );
        emit_tab(&host, "evt", 7);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
            "a tab the map does not list is the bus"
        );
        emit_tab(&host, "evt", 8);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned()],
            "the control: the map was in force, and scoped tab 8 alone"
        );
    }

    #[test]
    fn a_nested_scripted_emit_inherits_the_tab_scope() {
        let dir = TempDir::new("scope-nested");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('outer', function() d.emit('inner', {{}}) end)\n\
                 d.on('inner', function() print('a', 'inner') end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!("{PORT}\nd.on('inner', function() print('b', 'inner') end)"),
        );
        let host = LuaHost::new(&dir.0);
        scope(&host, 7, &["a"]);
        emit_tab(&host, "outer", 7);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tinner".to_owned()],
            "the nested emit reads the enclosing dispatch's ctx tab, so it inherits tab 7's scope"
        );
        emit_tab(&host, "outer", 8);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tinner".to_owned(), "b\tinner".to_owned()],
            "an unscoped tab's nested emit is the bus"
        );
    }

    #[test]
    fn an_ownerless_handler_is_skipped_under_a_scoped_tab_and_runs_under_an_unscoped_one() {
        let dir = TempDir::new("scope-ownerless");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('arm', function()\n\
                 d.on('evt', function() print('ownerless', 'saw') end)\n\
                 end)\n\
                 d.on('evt', function() print('a', 'saw') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        // A handler registered from inside a handler carries no owner.
        emit(&host, "arm");
        let _ = logs_until_quiet(&host);
        scope(&host, 7, &["a"]);
        emit_tab(&host, "evt", 7);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned()],
            "the ownerless handler is in no scope, so a scoped tab leaves it out"
        );
        emit_tab(&host, "evt", 8);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned(), "ownerless\tsaw".to_owned()],
            "on the bus both run, in registration order"
        );
    }

    #[test]
    fn set_tab_scopes_replaces_the_whole_map() {
        let dir = TempDir::new("scope-replace");
        two_listeners(&dir);
        let host = LuaHost::new(&dir.0);
        scope(&host, 7, &["a"]);
        emit_tab(&host, "evt", 7);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned()],
            "tab 7 starts scoped to a"
        );
        // The next push is the whole truth, never a merge: tab 7
        // leaves the map, and tab 8 enters it.
        scope(&host, 8, &["a"]);
        emit_tab(&host, "evt", 7);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
            "a tab the push no longer lists is back on the bus"
        );
        emit_tab(&host, "evt", 8);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned()],
            "a tab the push newly lists is scoped"
        );
    }

    #[test]
    fn the_tab_scopes_survive_a_reload() {
        let dir = TempDir::new("scope-reload");
        two_listeners(&dir);
        let host = LuaHost::new(&dir.0);
        scope(&host, 7, &["a"]);
        emit_tab(&host, "evt", 7);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned()],
            "tab 7 is scoped before the reload"
        );
        // The reload recreates the interpreter whole. The map is
        // host-thread state, so it stays in force.
        host.send(HostCommand::Reload);
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.contains("loaded a")),
            "the reload rebuilt the generation: {lines:?}"
        );
        emit_tab(&host, "evt", 7);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tsaw".to_owned()],
            "the scope outlives the interpreter that stood when it was pushed"
        );
    }

    /// Run `name` from `tab`, a chord press's shape.
    fn press_tab(host: &LuaHost, name: &str, tab: u32) {
        host.send(HostCommand::RunCommand {
            name: name.to_owned(),
            tab,
        });
    }

    #[test]
    fn a_command_run_outside_the_tab_scope_is_dropped_with_one_line() {
        let dir = TempDir::new("scope-run");
        script(
            &dir,
            "a.lua",
            &format!("{PORT}\nd.command('a-run', 'A', function() print('a', 'ran') end)"),
        );
        script(
            &dir,
            "b.lua",
            &format!("{PORT}\nd.command('b-run', 'B', function() print('b', 'ran') end)"),
        );
        let host = LuaHost::new(&dir.0);
        scope(&host, 7, &["a"]);
        press_tab(&host, "b-run", 7);
        let lines = logs_until_quiet(&host);
        assert!(
            prints(&lines).is_empty(),
            "b's command never runs on a tab scoped to a: {lines:?}"
        );
        assert_eq!(
            lines.iter().filter(|line| line.contains("dropped")).count(),
            1,
            "the drop costs exactly one line: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| bare(line)
                    == "command 'b-run' dropped: b is outside tab 7's plugin scope"),
            "the line names the command, its plugin, and the tab: {lines:?}"
        );
        press_tab(&host, "a-run", 7);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tran".to_owned()],
            "the allowed plugin's command runs on the scoped tab"
        );
        press_tab(&host, "b-run", 8);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["b\tran".to_owned()],
            "an unscoped tab runs b's command as before"
        );
    }

    #[test]
    fn an_excluded_command_never_activates_its_lazy_plugin() {
        let dir = TempDir::new("scope-lazy");
        manifest(
            &dir,
            "lazy",
            r#"{ "commands": [ { "id": "go", "description": "Go" } ] }"#,
        );
        script(
            &dir,
            "lazy.lua",
            &format!("{PORT}\nd.command('go', 'Go', function() print('lazy', 'ran') end)"),
        );
        let host = LuaHost::new(&dir.0);
        scope(&host, 1, &["someone-else"]);
        press_tab(&host, "go", 1);
        let lines = logs_until_quiet(&host);
        assert!(prints(&lines).is_empty(), "nothing runs: {lines:?}");
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("activating for command")),
            "the drop comes ahead of the activation gate, so no activation line: {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("loaded lazy")),
            "the lazy plugin's script never loads for a dropped run: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| bare(line)
                    == "command 'go' dropped: lazy is outside tab 1's plugin scope"),
            "the line names the lazy declarer as the owner: {lines:?}"
        );
        // The control: the same press on an unscoped tab pays the
        // activation, so the fixture would have activated.
        host.send(HostCommand::SetTabScopes {
            scopes: TabScopes::new(),
        });
        press_tab(&host, "go", 1);
        let lines = logs_until_quiet(&host);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("lazy: activating for command 'go'")),
            "unscoped, the press activates the declarer: {lines:?}"
        );
        assert_eq!(
            prints(&lines),
            ["lazy\tran".to_owned()],
            "and the press dispatches on the fresh generation"
        );
    }

    #[test]
    fn a_scoped_tab_is_left_out_of_the_title_ask_and_the_chips_ask() {
        // What a seat printed after a marker, per ask: the tabs it was
        // shown, without the host's log prefix.
        let shown = |events: &[HostEvent], marker: &str| -> Vec<String> {
            log_lines(events)
                .iter()
                .filter_map(|line| bare(line).strip_prefix(marker))
                .map(str::to_owned)
                .collect()
        };
        let titles_of = |events: &[HostEvent], token: u64| {
            events
                .iter()
                .find_map(|event| match event {
                    HostEvent::TabTitles {
                        token: at, values, ..
                    } if *at == token => Some(values.clone()),
                    _ => None,
                })
                .expect("the reply lands")
        };
        let chips_of = |events: &[HostEvent], token: u64| {
            events
                .iter()
                .find_map(|event| match event {
                    HostEvent::TabChips {
                        token: at, values, ..
                    } if *at == token => Some(values.clone()),
                    _ => None,
                })
                .expect("the reply lands")
        };
        let dir = TempDir::new("scope-asks");
        // The title seat belongs to `b` alone. The chips seat holds a
        // source from each plugin (tab-chips-compose: a scope per
        // source), and each prints the tabs it is shown: the title
        // provider one ctx per call, a chips source the whole list in
        // one call. `a`'s source decorates every tab it is shown.
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                 local seen = {{}}\n\
                 local out = {{}}\n\
                 for _, tab in ipairs(tabs) do\n\
                 seen[#seen + 1] = tostring(tab.id)\n\
                 out[tab.id] = {{ badge = 'a' .. tostring(tab.id) }}\n\
                 end\n\
                 print('achips', table.concat(seen, ','))\n\
                 return out\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.tab_title(function(p)\n\
                 print('title', tostring(p.tab))\n\
                 return 't' .. p.tab\n\
                 end)\n\
                 d.tab_chips(function(tabs)\n\
                 local seen = {{}}\n\
                 for _, tab in ipairs(tabs) do seen[#seen + 1] = tostring(tab.id) end\n\
                 print('chips', table.concat(seen, ','))\n\
                 return {{}}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        // Tab 7 admits `a` alone, so `b`'s seats are left out of it;
        // tab 9 admits `c` alone, a plugin with no seat, so nobody is
        // admitted to it.
        host.send(HostCommand::SetTabScopes {
            scopes: TabScopes::from([
                (7, ["a"].into_iter().map(str::to_owned).collect()),
                (9, ["c"].into_iter().map(str::to_owned).collect()),
            ]),
        });
        ask_titles(&host, 1, &[(7, "seven"), (8, "eight"), (9, "nine")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
            LONG_WAIT,
        );
        assert_eq!(
            shown(&events, "title\t"),
            ["8".to_owned()],
            "the title provider is shown tab 8 alone: {events:?}"
        );
        assert_eq!(
            titles_of(&events, 1),
            vec![TabTitleValue {
                tab: 8,
                title: Some("t8".to_owned()),
            }],
            "the reply omits the scoped tabs: {events:?}"
        );
        ask_chips(
            &host,
            2,
            &[
                chips_row(7, "seven"),
                chips_row(8, "eight"),
                chips_row(9, "nine"),
            ],
        );
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 2, .. }),
            LONG_WAIT,
        );
        assert_eq!(
            shown(&events, "chips\t"),
            ["8".to_owned()],
            "`b`'s source is shown tab 8 alone, its owner's list: {events:?}"
        );
        assert_eq!(
            shown(&events, "achips\t"),
            ["7,8".to_owned()],
            "`a`'s source is shown tab 7 beside it, its own owner's list: {events:?}"
        );
        let values = chips_of(&events, 2);
        let asked: Vec<u32> = values.iter().map(|value| value.tab).collect();
        assert_eq!(
            asked,
            [7, 8],
            "the reply covers every tab some source was asked about, and omits the tab no source may reach: {events:?}"
        );
        assert_eq!(
            values,
            vec![
                TabChipValue {
                    tab: 7,
                    decoration: Some(TabDecoration {
                        badge: Some("a7".to_owned()),
                        class: None,
                        tip: None,
                    }),
                },
                TabChipValue {
                    tab: 8,
                    decoration: Some(TabDecoration {
                        badge: Some("a8".to_owned()),
                        class: None,
                        tip: None,
                    }),
                },
            ],
            "a tab `b` is left out of wears `a`'s answer alone: {events:?}"
        );
        // The control: with every tab unscoped, each source is shown
        // the whole list.
        host.send(HostCommand::SetTabScopes {
            scopes: TabScopes::new(),
        });
        ask_titles(&host, 3, &[(7, "seven"), (8, "eight"), (9, "nine")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 3, .. }),
            LONG_WAIT,
        );
        assert_eq!(
            shown(&events, "title\t"),
            ["7".to_owned(), "8".to_owned(), "9".to_owned()],
            "an unscoped tab's entry is asked as before: {events:?}"
        );
        ask_chips(
            &host,
            4,
            &[
                chips_row(7, "seven"),
                chips_row(8, "eight"),
                chips_row(9, "nine"),
            ],
        );
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 4, .. }),
            LONG_WAIT,
        );
        assert_eq!(
            shown(&events, "chips\t"),
            ["7,8,9".to_owned()],
            "the chips list carries every tab again: {events:?}"
        );
        assert_eq!(
            shown(&events, "achips\t"),
            ["7,8,9".to_owned()],
            "and so does the other source's: {events:?}"
        );
    }

    // --- the menu run's ctx (context-menu-rows, CM3) ---

    /// A plugin whose one command prints the ctx keys it saw, sorted,
    /// and the site's three values beside the tab.
    fn ctx_script() -> String {
        format!(
            "{PORT}\n\
             local function show(p)\n\
               local names = {{}}\n\
               for key in pairs(p) do names[#names + 1] = key end\n\
               table.sort(names)\n\
               print('ctx ' .. table.concat(names, ','))\n\
             print('site ' .. tostring(p.tab) .. '|' .. tostring(p.selection) .. '|' .. tostring(p.word) .. '|' .. tostring(p.cwd))\n\
             end\n\
             d.command('show', 'Show the ctx', show)"
        )
    }

    /// A site with all three values set.
    fn full_site() -> MenuSite {
        MenuSite {
            selection: Some("git status".to_owned()),
            word: Some("status".to_owned()),
            cwd: Some("/home/jpt/src".to_owned()),
        }
    }

    /// A menu row's pick of `name`, run in `tab` over `site`.
    fn menu_press(host: &LuaHost, name: &str, tab: u32, site: MenuSite) {
        host.send(HostCommand::RunMenuCommand {
            name: name.to_owned(),
            tab,
            site,
        });
    }

    #[test]
    fn a_menu_run_gives_the_handler_exactly_five_ctx_keys() {
        // The handler sorts the keys it sees, so the pin never depends
        // on a table's iteration order.
        let dir = TempDir::new("menu-run-ctx");
        script(&dir, "ctx.lua", &ctx_script());
        let host = LuaHost::new(&dir.0);
        menu_press(&host, "show", 4, full_site());
        let lines = logs_until(&host, |line| line.contains("site 4|"), LONG_WAIT);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("ctx cwd,selection,settings,tab,word")),
            "exactly the five keys: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("site 4|git status|status|/home/jpt/src")),
            "each with the site's value: {lines:?}"
        );
        // A site with nothing set reads as nil in the handler: the
        // key is absent, never a null userdata (the ruling's "or nil").
        menu_press(&host, "show", 2, MenuSite::default());
        let lines = logs_until(&host, |line| line.contains("site 2|"), LONG_WAIT);
        assert!(
            lines.iter().any(|line| line.contains("site 2|nil|nil|nil")),
            "an empty site: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("ctx settings,tab")),
            "the three keys are absent, not null: {lines:?}"
        );
    }

    /// The label mirror rides no load and every command run's ctx
    /// carries the ctx tab's label when it has one — a chord/palette
    /// run and a menu run alike — and no key when it has none.
    #[test]
    fn the_label_mirror_carries_a_context_label_on_every_run() {
        let dir = TempDir::new("label-ctx");
        script(
            &dir,
            "ctx.lua",
            &format!(
                "{PORT}\n\
                 local function show(p)\n\
                   local names = {{}}\n\
                   for key in pairs(p) do names[#names + 1] = key end\n\
                   table.sort(names)\n\
                   print('ctx ' .. table.concat(names, ','))\n\
                   print('label ' .. tostring(p.label and p.label.text) .. '|' .. tostring(p.label and p.label.color))\n\
                 end\n\
                 d.command('show', 'Show the ctx', show)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        // A run before any label is pushed: two keys, and no label.
        host.send(HostCommand::RunCommand {
            name: "show".to_owned(),
            tab: 8,
        });
        let lines = logs_until(&host, |line| line.contains("label nil|nil"), LONG_WAIT);
        assert!(
            lines.iter().any(|line| line.contains("ctx settings,tab")),
            "no label on a tab with none: {lines:?}"
        );
        // The push is passive: no load rides it.
        host.send(HostCommand::TabLabelsSync {
            labels: vec![(
                7,
                TabLabel {
                    text: "prod".to_owned(),
                    color: "red".to_owned(),
                },
            )],
        });
        let passive = events_until_quiet(&host);
        assert!(
            !log_lines(&passive)
                .into_iter()
                .any(|line| line.contains("loaded ctx")),
            "the label push rides no load: {passive:?}"
        );
        // A palette run on the labelled tab sees the label.
        host.send(HostCommand::RunCommand {
            name: "show".to_owned(),
            tab: 7,
        });
        let lines = logs_until(&host, |line| line.contains("label prod|red"), LONG_WAIT);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("ctx label,settings,tab")),
            "the label is the third key: {lines:?}"
        );
        // A menu run sees it beside the site's keys.
        menu_press(&host, "show", 7, full_site());
        let lines = logs_until(&host, |line| line.contains("site 7|git status|"), LONG_WAIT);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("ctx cwd,label,selection,settings,tab,word")),
            "the label rides beside the site's keys: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("label prod|red")),
            "the label rides a menu run too: {lines:?}"
        );
    }

    #[test]
    fn a_palette_run_keeps_its_two_key_ctx() {
        // The same handler, run from the palette: `settings` and `tab`
        // alone, and the three site keys nil.
        let dir = TempDir::new("palette-run-ctx");
        script(&dir, "ctx.lua", &ctx_script());
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "show".to_owned(),
            tab: 7,
        });
        let lines = logs_until(&host, |line| line.contains("site 7|"), LONG_WAIT);
        assert!(
            lines.iter().any(|line| line.contains("ctx settings,tab")),
            "exactly the two keys: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("site 7|nil|nil|nil")),
            "no site on a palette run: {lines:?}"
        );
    }

    #[test]
    fn a_menu_run_activates_a_lazy_plugin_like_a_palette_run() {
        let dir = TempDir::new("menu-run-lazy");
        manifest(
            &dir,
            "lazy",
            r#"{ "commands": [ { "id": "go", "description": "Go" } ] }"#,
        );
        script(
            &dir,
            "lazy.lua",
            &format!(
                "{PORT}\n\
                 d.command('go', 'Go', function(p)\n\
                   print('go ' .. tostring(p.tab) .. '|' .. tostring(p.selection) .. '|' .. tostring(p.word) .. '|' .. tostring(p.cwd))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let lines = logs_until_quiet(&host);
        assert!(
            !lines.iter().any(|line| line.contains("loaded lazy")),
            "a lazy plugin loads nothing at the mark: {lines:?}"
        );
        // The menu run pays the load with the palette's own line, then
        // runs with the five keys.
        menu_press(
            &host,
            "go",
            1,
            MenuSite {
                selection: Some("x".to_owned()),
                ..MenuSite::default()
            },
        );
        let lines = logs_until_quiet(&host);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("lazy: activating for command 'go'")),
            "the gate names the activation: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("loaded lazy")),
            "the recreation loads the activated plugin: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("go 1|x|nil|nil")),
            "the run reaches the handler with its site: {lines:?}"
        );
    }

    // --- the wake: a summon wakes a sleeping plugin (panel-float, PF8) ---

    /// A lazy plugin `id` declaring the Panel `panel`, its script
    /// seating one view in it (and, with `command`, declaring that
    /// command too).
    fn lazy_declarer(dir: &TempDir, id: &str, panel: &str, command: Option<&str>) {
        let commands = command.map_or(String::new(), |command| {
            format!(r#", "commands": [{{ "id": "{command}", "description": "Go" }}]"#)
        });
        manifest(
            dir,
            id,
            &format!(r#"{{ "panels": [{{ "id": "{panel}", "title": "P" }}]{commands} }}"#),
        );
        script(
            dir,
            &format!("{id}.lua"),
            &format!(
                "{PORT}\n\
                 d.panel_view('mail-{id}', {{ container = 'right-rail', title = 'Mail', panel = '{panel}' }}, function()\n\
                   return {{ rows = {{}} }}\n\
                 end)\n\
                 d.command('go-{id}', 'Go', function() print('went {id}') end)"
            ),
        );
    }

    /// The wake's lines in `events`, in order, without their prefix.
    fn wake_lines(events: &[HostEvent]) -> Vec<String> {
        the_lines(events)
            .into_iter()
            .filter(|line| line.contains("activating for panel"))
            .collect()
    }

    #[test]
    fn summoning_a_declared_memberless_panel_wakes_an_inactive_lazy_declarer() {
        let dir = TempDir::new("panel-wake");
        lazy_declarer(&dir, "inbox", "inbox", None);
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let lines = logs_until_quiet(&host);
        assert!(
            !lines.iter().any(|line| line.contains("loaded inbox")),
            "a lazy plugin loads nothing at the mark: {lines:?}"
        );
        host.send(HostCommand::WakePanel {
            id: "inbox".to_owned(),
        });
        let events = events_until_quiet(&host);
        assert_eq!(
            wake_lines(&events),
            vec!["inbox: activating for panel 'inbox'".to_owned()],
            "the wake's line, once"
        );
        let lines = the_lines(&events);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("loaded inbox"))
                .count(),
            1,
            "the reload loads the declarer, once: {lines:?}"
        );
        let rows = the_rows(&events).unwrap_or_default();
        assert!(
            rows.iter()
                .any(|row| row.id == "mail-inbox" && row.panel.as_deref() == Some("inbox")),
            "and the report that follows carries its view in the Panel: {events:?}"
        );
        // An awake declarer costs no line, and the bare report follows.
        host.send(HostCommand::WakePanel {
            id: "inbox".to_owned(),
        });
        let events = events_until_quiet(&host);
        assert!(
            the_lines(&events).is_empty(),
            "an active declarer costs no line: {:?}",
            the_lines(&events)
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, HostEvent::PanelViewsSync { .. }))
                .count(),
            1,
            "one views report, so a parked summon always has the report it waits for"
        );
    }

    #[test]
    fn two_plugins_declaring_one_panel_both_wake_in_id_order() {
        let dir = TempDir::new("panel-wake-two");
        lazy_declarer(&dir, "zed", "review", None);
        lazy_declarer(&dir, "alpha", "review", None);
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        host.send(HostCommand::WakePanel {
            id: "review".to_owned(),
        });
        let events = events_until_quiet(&host);
        assert_eq!(
            wake_lines(&events),
            vec![
                "alpha: activating for panel 'review'".to_owned(),
                "zed: activating for panel 'review'".to_owned(),
            ],
            "one line each, in id order"
        );
        let lines = the_lines(&events);
        for id in ["alpha", "zed"] {
            assert_eq!(
                lines
                    .iter()
                    .filter(|line| line.contains(&format!("loaded {id}")))
                    .count(),
                1,
                "{id} loads once: {lines:?}"
            );
        }
        let rows = the_rows(&events).unwrap_or_default();
        assert_eq!(rows.len(), 2, "one report carries both views: {rows:?}");
    }

    #[test]
    fn a_command_press_behind_the_wake_is_served_on_the_reloaded_generation() {
        let dir = TempDir::new("panel-wake-press");
        lazy_declarer(&dir, "inbox", "inbox", Some("go-inbox"));
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        host.send(HostCommand::WakePanel {
            id: "inbox".to_owned(),
        });
        press(&host, "go-inbox");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("activating for panel 'inbox'"))
                .count(),
            1,
            "the wake: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("went inbox"))
                .count(),
            1,
            "the press served once, on the reloaded generation: {lines:?}"
        );
    }

    #[test]
    fn a_wake_panel_riding_a_reload_burst_is_held_and_served_after_it() {
        let dir = TempDir::new("panel-wake-ride");
        lazy_declarer(&dir, "inbox", "inbox", None);
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        host.send(HostCommand::Reload);
        host.send(HostCommand::WakePanel {
            id: "inbox".to_owned(),
        });
        let events = events_until_quiet(&host);
        assert_eq!(
            wake_lines(&events),
            vec!["inbox: activating for panel 'inbox'".to_owned()],
            "held through the reload, then served once: {events:?}"
        );
        let lines = the_lines(&events);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("loaded inbox"))
                .count(),
            1,
            "and the declarer loads once: {lines:?}"
        );
    }

    #[test]
    fn a_menu_run_riding_a_reload_burst_is_served_on_the_reloaded_generation() {
        let dir = TempDir::new("menu-run-reload");
        script(&dir, "ctx.lua", &ctx_script());
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        // The press lands right behind a reload: held through it, and
        // served once on the generation it builds.
        host.send(HostCommand::Reload);
        menu_press(&host, "show", 3, full_site());
        emit(&host, "wake");
        let lines = logs_until_quiet(&host);
        let served = lines
            .iter()
            .filter(|line| line.contains("site 3|git status|status|/home/jpt/src"))
            .count();
        assert_eq!(served, 1, "served once, site intact: {lines:?}");
    }

    #[test]
    fn a_menu_run_of_an_unknown_command_dispatches_to_nobody_with_one_line() {
        let dir = TempDir::new("menu-run-ghost");
        script(&dir, "ctx.lua", &ctx_script());
        let host = LuaHost::new(&dir.0);
        menu_press(&host, "ghost", 1, full_site());
        let lines = logs_until(&host, |line| line.contains("ghost"), LONG_WAIT);
        assert_eq!(
            lines.iter().filter(|line| line.contains("ghost")).count(),
            1,
            "the unknown id costs exactly one line: {lines:?}"
        );
        // The host and the live command are unaffected.
        menu_press(&host, "show", 2, MenuSite::default());
        let second = logs_until(&host, |line| line.contains("site 2|"), LONG_WAIT);
        assert!(
            second
                .iter()
                .any(|line| line.contains("site 2|nil|nil|nil")),
            "the live command still answers: {second:?}"
        );
    }

    #[test]
    fn a_raising_menu_run_handler_costs_one_line() {
        let dir = TempDir::new("menu-run-boom");
        script(
            &dir,
            "cmds.lua",
            &format!(
                "{PORT}\n\
                 d.command('boom', 'Raises', function(p) error('kaboom') end)\n\
                 d.command('fine', 'Behaves', function(p) print('fine ran') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        menu_press(&host, "boom", 3, full_site());
        let first = logs_until(&host, |line| line.contains("kaboom"), LONG_WAIT);
        assert_eq!(
            first.iter().filter(|line| line.contains("kaboom")).count(),
            1,
            "the handler's raise costs exactly one line: {first:?}"
        );
        menu_press(&host, "fine", 4, full_site());
        let second = logs_until(&host, |line| line.contains("fine ran"), LONG_WAIT);
        assert!(
            second.iter().any(|line| line.contains("fine ran")),
            "the sibling command answers after the raise: {second:?}"
        );
    }

    // --- send_text (script-commands spec, task SC3) ---

    #[test]
    fn send_text_carries_the_ctx_tab_and_returns_immediately() {
        let dir = TempDir::new("sendtext");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\n\
                 d.command('paste-uptime', 'Paste uptime', function(p)\n\
                   d.send_text('uptime output\\n')\n\
                   print('returned from send_text')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "paste-uptime".to_owned(),
            tab: 5,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::SendText { .. }),
            LONG_WAIT,
        );
        // The request carries the ctx tab and the exact bytes,
        // verbatim — raw input, no wrapping, the newline the script
        // asked for included.
        let sent = events
            .iter()
            .find_map(|event| match event {
                HostEvent::SendText { tab, text } => Some((*tab, text.clone())),
                _ => None,
            })
            .expect("the outbound request lands");
        assert_eq!(sent, (5, "uptime output\n".to_owned()));
        // Immediate return: the line after the call runs, so the call
        // came back without waiting on the UI — waited for by name,
        // the reply surfaces' own rule.
        let tail = logs_until(
            &host,
            |line| line.contains("returned from send_text"),
            LONG_WAIT,
        );
        assert!(
            tail.iter()
                .any(|line| line.contains("returned from send_text")),
            "send_text returns before the handler continues: {tail:?}"
        );
    }

    #[test]
    fn send_text_from_an_event_handler_uses_the_events_tab() {
        let dir = TempDir::new("sendbell");
        script(
            &dir,
            "ev.lua",
            &format!(
                "{PORT}\n\
                 d.on('bell', function(p) d.send_text('ring') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::Emit {
            event: "bell".to_owned(),
            payload: serde_json::json!({ "tab": 3 }),
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::SendText { .. }),
            LONG_WAIT,
        );
        // The verb is bus-global (spec assumption 2): an event
        // handler holds it too, and the payload's tab — the engine
        // events' own shape — is the ctx tab.
        let sent = events
            .iter()
            .find_map(|event| match event {
                HostEvent::SendText { tab, text } => Some((*tab, text.clone())),
                _ => None,
            })
            .expect("the outbound request lands");
        assert_eq!(sent, (3, "ring".to_owned()));
    }

    #[test]
    fn send_text_without_a_ctx_tab_drops_with_one_line() {
        let dir = TempDir::new("orphan");
        // A load-time call — no dispatch, no ctx tab — drops with one
        // line and never reaches the channel.
        script(
            &dir,
            "orphan.lua",
            &format!("{PORT}\nd.send_text('orphan')"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let events = events_until_quiet(&host);
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, HostEvent::SendText { .. })),
            "no ctx tab, no request: {events:?}"
        );
        let lines: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("send_text dropped: no ctx tab"))
                .count(),
            1,
            "the contextless call costs exactly one line: {lines:?}"
        );
    }

    // --- the three calls (clickable-text spec, link-hooks Task 5) ---

    /// Every `HostEvent::OpenUrl` in the events, `(url, hide)` in
    /// arrival order.
    fn open_urls(events: &[HostEvent]) -> Vec<(String, bool)> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::OpenUrl { url, hide } => Some((url.clone(), *hide)),
                _ => None,
            })
            .collect()
    }

    /// Every `HostEvent::RunRow` in the events, `(tab, name, args)` in
    /// arrival order.
    #[expect(clippy::type_complexity)]
    fn row_runs(events: &[HostEvent]) -> Vec<(u32, String, Vec<(String, String)>)> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::RunRow { tab, name, args } => Some((*tab, name.clone(), args.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn open_url_emits_its_host_event() {
        let dir = TempDir::new("open-url");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\n\
                 d.command('open-it', 'Open it', function()\n\
                   d.open_url('https://example.org/a', {{ hide = true }})\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "open-it".to_owned(),
            tab: 4,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::OpenUrl { .. }),
            LONG_WAIT,
        );
        // The address verbatim and the option as written: one request,
        // fire-and-forget, `send_text`'s shape.
        assert_eq!(
            open_urls(&events),
            [("https://example.org/a".to_owned(), true)],
            "the outbound request lands once, with the address and the flag: {events:?}"
        );
    }

    #[test]
    fn open_url_without_opts_hides_nothing() {
        let dir = TempDir::new("open-url-quiet");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\n\
                 d.command('open-them', 'Open them', function()\n\
                   d.open_url('https://example.org/absent')\n\
                   d.open_url('https://example.org/nil', nil)\n\
                   d.open_url('https://example.org/empty', {{}})\n\
                   d.open_url('https://example.org/false', {{ hide = false }})\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "open-them".to_owned(),
            tab: 1,
        });
        let events = events_until_quiet(&host);
        // The four ways to say nothing about hiding — absent, nil, an
        // empty table, an explicit false — each land with `hide` false.
        assert_eq!(
            open_urls(&events),
            [
                ("https://example.org/absent".to_owned(), false),
                ("https://example.org/nil".to_owned(), false),
                ("https://example.org/empty".to_owned(), false),
                ("https://example.org/false".to_owned(), false),
            ],
            "hide is false whenever the call did not set it: {events:?}"
        );
    }

    #[test]
    fn a_bad_open_url_shape_costs_one_line_and_emits_nothing() {
        let dir = TempDir::new("open-url-bad");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\n\
                 d.command('open-bad', 'Open bad', function()\n\
                   d.open_url(42)\n\
                   d.open_url()\n\
                   d.open_url('https://example.org', 'yes')\n\
                   d.open_url('https://example.org', {{ other = true }})\n\
                   d.open_url('https://example.org', {{ hide = 'yes' }})\n\
                   print('after the bad calls')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "open-bad".to_owned(),
            tab: 1,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("after the bad calls")),
            LONG_WAIT,
        );
        let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        let refused: Vec<&str> = lines
            .iter()
            .filter(|line| line.contains("open_url rejected"))
            .map(String::as_str)
            .collect();
        assert_eq!(
            refused,
            [
                "dropterm: plugins: open_url rejected: the address is of type integer, not string",
                "dropterm: plugins: open_url rejected: the address is of type nil, not string",
                "dropterm: plugins: open_url rejected: the options are a string, not a table",
                "dropterm: plugins: open_url rejected: unknown option 'other' (hide)",
                "dropterm: plugins: open_url rejected: hide is of type string, not boolean",
            ],
            "each bad shape costs exactly one line, naming it: {lines:?}"
        );
        assert!(
            open_urls(&events).is_empty(),
            "no bad call reaches the channel: {events:?}"
        );
        // The wait ended on the line after the calls, so no raise
        // reached the handler: it ran on past every bad one.
    }

    #[test]
    fn hide_emits_its_host_event() {
        let dir = TempDir::new("hide");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\n\
                 d.command('go-away', 'Go away', function() d.hide() end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "go-away".to_owned(),
            tab: 1,
        });
        let events = events_until_quiet(&host);
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, HostEvent::Hide))
                .count(),
            1,
            "one hide request lands: {events:?}"
        );
    }

    #[test]
    fn run_emits_a_row_run_for_the_ctx_tab() {
        let dir = TempDir::new("run-row");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\n\
                 d.command('open-tab', 'Open tab', function() d.run('new-tab') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "open-tab".to_owned(),
            tab: 7,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::RunRow { .. }),
            LONG_WAIT,
        );
        // The row's id verbatim, the handler's ctx tab, and no
        // arguments until dropterm-scheme gives the call its second one.
        assert_eq!(
            row_runs(&events),
            [(7, "new-tab".to_owned(), Vec::new())],
            "the outbound request lands once, on the ctx tab: {events:?}"
        );
    }

    #[test]
    fn run_with_no_ctx_tab_drops_with_one_line() {
        let dir = TempDir::new("run-orphan");
        // A load-time call — no dispatch, no ctx tab — drops with one
        // line, `send_text`'s rule, and never reaches the channel.
        script(&dir, "orphan.lua", &format!("{PORT}\nd.run('orphan')"));
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let events = events_until_quiet(&host);
        assert!(
            row_runs(&events).is_empty(),
            "no ctx tab, no request: {events:?}"
        );
        assert_eq!(
            log_lines(&events)
                .iter()
                .filter(|line| line.contains("run dropped: no ctx tab"))
                .count(),
            1,
            "the contextless call costs exactly one line: {events:?}"
        );
    }

    #[test]
    fn a_bad_run_shape_costs_one_line_and_emits_nothing() {
        let dir = TempDir::new("run-bad");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\n\
                 d.command('run-bad', 'Run bad', function()\n\
                   d.run(42)\n\
                   d.run()\n\
                   print('after the bad calls')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "run-bad".to_owned(),
            tab: 1,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("after the bad calls")),
            LONG_WAIT,
        );
        let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        let refused: Vec<&str> = lines
            .iter()
            .filter(|line| line.contains("run rejected"))
            .map(String::as_str)
            .collect();
        assert_eq!(
            refused,
            [
                "dropterm: plugins: run rejected: the name is of type integer, not string",
                "dropterm: plugins: run rejected: the name is of type nil, not string",
            ],
            "each bad shape costs exactly one line, naming it: {lines:?}"
        );
        assert!(
            row_runs(&events).is_empty(),
            "no bad call reaches the channel: {events:?}"
        );
    }

    // --- the activation machine (plugin-manifest PM2) ---

    /// Write one fixture manifest: `plugin.json` in the plugin dir the
    /// same id the `script` helper builds.
    fn manifest(dir: &TempDir, id: &str, json: &str) {
        let plugin_dir = dir.join(id);
        fs::create_dir_all(&plugin_dir).expect("create plugin dir");
        fs::write(plugin_dir.join("plugin.json"), json).expect("write fixture manifest");
    }

    fn press(host: &LuaHost, name: &str) {
        host.send(HostCommand::RunCommand {
            name: name.to_owned(),
            tab: 1,
        });
    }

    fn mark(host: &LuaHost, elapsed_ms: u64) {
        host.send(HostCommand::StartupMark { elapsed_ms });
    }

    #[test]
    fn a_lazy_manifest_plugin_costs_zero_interpreter_work_until_its_dispatch() {
        let dir = TempDir::new("lazy-manifest");
        manifest(
            &dir,
            "lazy",
            r#"{ "commands": [ { "id": "go", "description": "Go" } ] }"#,
        );
        script(
            &dir,
            "lazy.lua",
            &format!("{PORT}\nd.command('go', 'Go', function() print('go ran') end)"),
        );
        let host = LuaHost::new(&dir.0);
        // The mark is a work item: it spawns the host and scans, but
        // the lazy plugin joins nothing.
        mark(&host, 10);
        let lines = logs_until_quiet(&host);
        assert!(host.spawned(), "the mark materialized the host");
        assert!(
            !lines.iter().any(|line| line.contains("loaded lazy")),
            "a lazy plugin loads nothing at the mark: {lines:?}"
        );
        // The first press pays the load, then dispatches.
        press(&host, "go");
        let lines = logs_until_quiet(&host);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("lazy: activating for command 'go'")),
            "the gate names the activation: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("loaded lazy")),
            "the recreation loads the activated plugin: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("go ran")),
            "the press dispatches on the fresh generation: {lines:?}"
        );
    }

    #[test]
    fn on_startup_loads_at_the_first_work_item() {
        let dir = TempDir::new("on-startup");
        manifest(&dir, "eager", r#"{ "activation": ["on_startup"] }"#);
        script(&dir, "eager.lua", &format!("{PORT}\nprint('eager up')"));
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.contains("loaded eager")),
            "on_startup loads at the mark with no dispatch: {lines:?}"
        );
    }

    #[test]
    fn on_startup_finished_under_the_window_activates_at_the_mark() {
        let dir = TempDir::new("under-window");
        manifest(
            &dir,
            "defer",
            r#"{ "activation": ["on_startup_finished"] }"#,
        );
        script(&dir, "defer.lua", &format!("{PORT}\nprint('defer up')"));
        let host = LuaHost::new(&dir.0);
        // The mark loads at itself; the later press's own line lands
        // after the load's — the ordering is the pin.
        mark(&host, 10);
        press(&host, "ghost");
        let lines = logs_until_quiet(&host);
        let loaded = lines
            .iter()
            .position(|line| line.contains("loaded defer"))
            .expect("the mark loaded the AfterStartup plugin");
        let nobody = lines
            .iter()
            .position(|line| line.contains("dispatched to nobody"))
            .expect("the press dispatched");
        assert!(
            loaded < nobody,
            "under the window the load lands before the later press: {lines:?}"
        );
    }

    #[test]
    fn on_startup_finished_over_the_window_defers_to_the_idle_window() {
        let dir = TempDir::new("over-window");
        manifest(
            &dir,
            "defer",
            r#"{ "activation": ["on_startup_finished"] }"#,
        );
        script(&dir, "defer.lua", &format!("{PORT}\nprint('defer up')"));
        let host = LuaHost::new(&dir.0);
        // Past the window the mark defers: the queued press serves
        // first, the activation waits for the queue to drain.
        mark(&host, 100);
        press(&host, "ghost");
        let lines = logs_until_quiet(&host);
        let loaded = lines
            .iter()
            .position(|line| line.contains("loaded defer"))
            .expect("the idle window loaded the AfterStartup plugin");
        let nobody = lines
            .iter()
            .position(|line| line.contains("dispatched to nobody"))
            .expect("the press dispatched before the idle activation");
        assert!(
            nobody < loaded,
            "over the window the activation waits for the idle: {lines:?}"
        );
    }

    #[test]
    fn the_active_set_survives_a_forced_teardown_recreation() {
        let dir = TempDir::new("survive-teardown");
        manifest(
            &dir,
            "lazy",
            r#"{
                "commands": [
                    { "id": "spin", "description": "Runaway" },
                    { "id": "hello", "description": "Prints" }
                ]
            }"#,
        );
        script(
            &dir,
            "lazy.lua",
            &format!(
                "{PORT}\n\
                 d.command('spin', 'Runaway', function() while true do end end)\n\
                 d.command('hello', 'Prints', function() print('hello from active') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        // The spin trips the hard cap: teardown, recreation.
        press(&host, "spin");
        let _ = logs_until(&host, |line| line.contains("hard cap"), LONG_WAIT);
        // The successor generation loads the same active set: the
        // press dispatches with no new activation.
        press(&host, "hello");
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.contains("hello from active")),
            "the activated plugin survived the teardown: {lines:?}"
        );
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("activating for command 'hello'")),
            "an active plugin's press never re-activates: {lines:?}"
        );
    }

    #[test]
    fn a_declared_but_never_registered_slug_dispatches_to_nobody_with_one_line() {
        let dir = TempDir::new("ghost");
        manifest(
            &dir,
            "lazy",
            r#"{ "commands": [ { "id": "ghost", "description": "Nobody" } ] }"#,
        );
        script(
            &dir,
            "lazy.lua",
            &format!("{PORT}\nprint('registered nothing')"),
        );
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        press(&host, "ghost");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("dispatched to nobody"))
                .count(),
            1,
            "exactly one nobody line: {lines:?}"
        );
    }

    #[test]
    fn skip_shapes_flow_through_the_log_arm_exactly_once_each() {
        let dir = TempDir::new("skips");
        // The loose file is the break's subject: a raw top-level .lua,
        // not a plugin dir.
        fs::write(dir.0.join("stray.lua"), "print('never loads')")
            .expect("write the loose fixture");
        script(&dir, "Bad_Dir.lua", "print('never loads')");
        script(&dir, "ok.lua", &format!("{PORT}\nprint('fine')"));
        let host = LuaHost::new(&dir.0);
        emit(&host, "x");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("skipped loose stray.lua"))
                .count(),
            1,
            "exactly one loose-skip line: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("skipped Bad_Dir:"))
                .count(),
            1,
            "exactly one non-slug skip line: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("loaded ok")),
            "the slug dir still loads: {lines:?}"
        );
    }

    #[test]
    fn a_reloaded_active_lazy_plugin_stays_active_for_the_session() {
        let dir = TempDir::new("reload-active");
        manifest(
            &dir,
            "lazy",
            r#"{ "commands": [ { "id": "go", "description": "Go" } ] }"#,
        );
        script(
            &dir,
            "lazy.lua",
            &format!("{PORT}\nd.command('go', 'Go', function() print('go ran') end)"),
        );
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        press(&host, "go");
        let _ = logs_until_quiet(&host);
        // The watcher's wake rides the same command channel in tests:
        // the reload re-runs the scan and re-gates — the activated
        // plugin stays in the active set and loads with the recreation.
        host.send(HostCommand::Reload);
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.contains("loaded lazy")),
            "the reload carries the active set: {lines:?}"
        );
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("activating for command")),
            "staying active is not a re-activation: {lines:?}"
        );
    }
    // --- the settings carry (plugin-manifest PM4) ---

    /// Write one fixture manifest with two rows (a string and a
    /// boolean), the ctx-carry tests' common shape.
    fn settings_manifest(dir: &TempDir, extra_activation: &str) {
        manifest(
            dir,
            "p",
            &format!(
                r#"{{ "commands": [ {{ "id": "show", "description": "Show" }} ],
                    "settings": [
                        {{ "key": "prefix", "type": "string", "label": "P", "default": "" }},
                        {{ "key": "enabled", "type": "boolean", "label": "E", "default": false }}
                    ]{extra_activation} }}"#
            ),
        );
    }

    fn sync(host: &LuaHost, prefix: &str) {
        let mut values = StoreValues::new();
        values.insert(
            "p".to_owned(),
            std::collections::BTreeMap::from([("prefix".to_owned(), serde_json::json!(prefix))]),
        );
        host.send(HostCommand::SettingsSync { values });
    }

    #[test]
    fn settings_ride_the_command_ctx_with_defaults_for_unset_keys() {
        let dir = TempDir::new("carry-command");
        settings_manifest(&dir, "");
        script(
            &dir,
            "p.lua",
            &format!(
                "{PORT}\n\
                 d.command('show', 'Show', function(p)\n\
                   print('prefix=' .. tostring(p.settings.prefix) .. ' enabled=' .. tostring(p.settings.enabled))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        sync(&host, "hello");
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        press(&host, "show");
        let lines = logs_until_quiet(&host);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("prefix=hello enabled=false")),
            "the stored value rides and the unset key takes its default: {lines:?}"
        );
    }

    #[test]
    fn a_plugin_without_declared_settings_carries_an_empty_table() {
        let dir = TempDir::new("carry-empty");
        // A manifest-less eager plugin: no rows at all.
        script(
            &dir,
            "p.lua",
            &format!(
                "{PORT}\n\
                 d.command('show', 'Show', function(p)\n\
                   local n = 0\n\
                   for _ in pairs(p.settings or {{}}) do n = n + 1 end\n\
                   print('settings=' .. n)\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        press(&host, "show");
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.contains("settings=0")),
            "an empty table, never a missing key: {lines:?}"
        );
    }

    #[test]
    fn a_wrong_typed_store_value_falls_to_the_default_with_one_line() {
        let dir = TempDir::new("carry-wrong");
        settings_manifest(&dir, "");
        script(
            &dir,
            "p.lua",
            &format!(
                "{PORT}\n\
                 d.command('show', 'Show', function(p)\n\
                   print('enabled=' .. tostring(p.settings.enabled))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        // The store's boolean row holds a string: fail-to-default at
        // the merge, one line.
        let mut values = StoreValues::new();
        values.insert(
            "p".to_owned(),
            std::collections::BTreeMap::from([("enabled".to_owned(), serde_json::json!("yes"))]),
        );
        host.send(HostCommand::SettingsSync { values });
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        press(&host, "show");
        let lines = logs_until_quiet(&host);
        assert!(
            lines.iter().any(|line| line.contains("enabled=false")),
            "the wrong-typed value fell to the declared default: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("is the wrong type; using the declared default"))
                .count(),
            1,
            "exactly one wrong-type line: {lines:?}"
        );
    }

    #[test]
    fn settings_ride_the_event_ctx_beside_an_untouched_payload() {
        let dir = TempDir::new("carry-event");
        settings_manifest(&dir, r#", "activation": ["on_startup"]"#);
        script(
            &dir,
            "p.lua",
            &format!(
                "{PORT}\n\
                 d.on('x', function(payload, ctx)\n\
                   print('evset=' .. tostring(ctx.settings.prefix) .. ' payload=' .. tostring(payload.mark))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        sync(&host, "ev");
        mark(&host, 10);
        let _ = logs_until_quiet(&host);
        host.send(HostCommand::Emit {
            event: "x".to_owned(),
            payload: serde_json::json!({ "mark": "kept" }),
        });
        let lines = logs_until_quiet(&host);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("evset=ev payload=kept")),
            "the carry rides the second argument, the payload verbatim: {lines:?}"
        );
    }

    #[test]
    fn settings_ride_the_tab_title_ctx() {
        let dir = TempDir::new("carry-titles");
        settings_manifest(&dir, r#", "activation": ["on_startup"]"#);
        script(
            &dir,
            "p.lua",
            &format!(
                "{PORT}\n\
                 d.tab_title(function(p)\n\
                   return 'title:' .. tostring(p.settings.prefix)\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        sync(&host, "tt");
        host.send(HostCommand::QueryTabTitles {
            token: 3,
            tabs: vec![TabTitleAsk {
                tab: 1,
                title: "osc".to_owned(),
                cwd: None,
                profile: None,
            }],
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 3, .. }),
            LONG_WAIT,
        );
        let answered = events.iter().any(|event| {
            matches!(
                event,
                HostEvent::TabTitles { token: 3, values, .. }
                    if values.len() == 1 && values[0].title == Some("title:tt".to_owned())
            )
        });
        assert!(
            answered,
            "the provider ctx carries the seat owner's settings: {events:?}"
        );
    }

    /// The provider's ctx carries the folder and the profile name
    /// beside `{ tab, title, settings }` (panel-bands decision 14):
    /// each is the value the shell latched, and nil when the tab has
    /// neither.
    #[test]
    fn the_tab_title_ctx_carries_the_cwd_and_the_profile_name() {
        let dir = TempDir::new("title-ctx");
        script(
            &dir,
            "p.lua",
            &format!(
                "{PORT}\n\
                 d.tab_title(function(p)\n\
                   return tostring(p.cwd) .. '|' .. tostring(p.profile)\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::QueryTabTitles {
            token: 1,
            tabs: vec![
                TabTitleAsk {
                    tab: 0,
                    title: String::new(),
                    cwd: Some("/home/me/src".to_owned()),
                    profile: Some("work".to_owned()),
                },
                TabTitleAsk {
                    tab: 1,
                    title: String::new(),
                    cwd: None,
                    profile: None,
                },
            ],
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
            LONG_WAIT,
        );
        let values = events
            .iter()
            .find_map(|event| match event {
                HostEvent::TabTitles {
                    token: 1, values, ..
                } => Some(values.clone()),
                _ => None,
            })
            .expect("the reply lands");
        assert_eq!(
            values,
            vec![
                TabTitleValue {
                    tab: 0,
                    title: Some("/home/me/src|work".to_owned()),
                },
                TabTitleValue {
                    tab: 1,
                    title: Some("nil|nil".to_owned()),
                },
            ],
            "the ctx carries the cwd and the profile, nil when the tab has neither: {events:?}"
        );
    }

    // --- the strip's decoration source (panel-bands decision 13) ---

    /// Send one tab-chips ask under `token`.
    fn ask_chips(host: &LuaHost, token: u64, tabs: &[TabChipsAsk]) {
        host.send(HostCommand::QueryTabChips {
            token,
            tabs: tabs.to_vec(),
        });
    }

    /// One ask row by hand: the tab and its raw report, with neither
    /// a folder nor a profile name nor a label.
    fn chips_row(tab: u32, title: &str) -> TabChipsAsk {
        TabChipsAsk {
            tab,
            title: title.to_owned(),
            cwd: None,
            profile: None,
            label: None,
        }
    }

    /// The chips and rows asks carry the tab's label when it has one
    /// (tab-labels), and no `label` key when it has none — an absent
    /// fact is an absent key, the `put_tab_facts` rule.
    #[test]
    fn the_chip_and_row_asks_carry_a_label_when_the_tab_has_one() {
        let dir = TempDir::new("asks-label");
        script(
            &dir,
            "asks.lua",
            &format!(
                "{PORT}\n\
                 local function note(seat, tabs)\n\
                   for _, tab in ipairs(tabs) do\n\
                     local l = tab.label\n\
                     print(seat .. ' ' .. tab.id .. ' '\n\
                       .. (l and (l.text .. '|' .. l.color) or 'none'))\n\
                   end\n\
                 end\n\
                 d.tab_chips(function(tabs) note('chip', tabs) return {{}} end)\n\
                 d.tab_rows(function(tabs) note('row', tabs) return {{}} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        let label = TabLabel {
            text: "prod".to_owned(),
            color: "red".to_owned(),
        };
        ask_chips(
            &host,
            1,
            &[
                TabChipsAsk {
                    tab: 0,
                    title: String::new(),
                    cwd: None,
                    profile: None,
                    label: Some(label.clone()),
                },
                chips_row(1, ""),
            ],
        );
        let lines = logs_until(&host, |line| line.contains("chip 1 none"), LONG_WAIT);
        assert!(
            lines.iter().any(|line| line.contains("chip 0 prod|red")),
            "the labelled tab's row carries the pair: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("chip 1 none")),
            "a tab with no label has no key: {lines:?}"
        );
        ask_rows(
            &host,
            2,
            &[
                TabRowsAsk {
                    tab: 0,
                    title: String::new(),
                    name: "Terminal 1".to_owned(),
                    cwd: None,
                    profile: None,
                    label: Some(label),
                },
                rows_row(1, ""),
            ],
        );
        let lines = logs_until(&host, |line| line.contains("row 1 none"), LONG_WAIT);
        assert!(
            lines.iter().any(|line| line.contains("row 0 prod|red")),
            "the rows ask carries the pair too: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("row 1 none")),
            "and an absent label stays absent: {lines:?}"
        );
    }

    /// A plugin registering the decoration seat again replaces its own
    /// entry in place (tab-chips-compose), each registration spending
    /// its line with the plugin's id leading, and the source answers per
    /// tab (panel-bands decision 13): the tab list crosses as the source
    /// reads it (`id`, `title`, the folder, and the profile name, nil
    /// when a tab has neither), the three keys cross whole, and a tab
    /// the answer leaves out, or gives an empty entry, has no decoration.
    #[test]
    fn a_plugin_registering_tab_chips_again_replaces_its_entry_in_place() {
        let dir = TempDir::new("tabchips");
        script(
            &dir,
            "chips.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function() return 'replaced' end)\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ badge = 'remote', class = 'ssh', tip = 'A remote shell' }}\n\
                     elseif tab.title == 'part' then\n\
                       out[tab.id] = {{ tip = 'only a tip' }}\n\
                     elseif tab.title == 'seen' then\n\
                       out[tab.id] = {{ badge = tostring(tab.id) .. '|' .. tab.title\n\
                         .. '|' .. tostring(tab.cwd) .. '|' .. tostring(tab.profile) }}\n\
                     elseif tab.title == 'empty' then\n\
                       out[tab.id] = {{}}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(
            &host,
            3,
            &[
                chips_row(0, "ssh"),
                chips_row(1, "part"),
                TabChipsAsk {
                    tab: 2,
                    title: "seen".to_owned(),
                    cwd: Some("/srv/app".to_owned()),
                    profile: Some("ops".to_owned()),
                    label: None,
                },
                chips_row(3, "empty"),
                chips_row(4, "vim"),
            ],
        );
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 3, .. }),
            LONG_WAIT,
        );
        let lines = log_lines(&events);
        assert!(
            lines
                .iter()
                .any(|line| bare(line) == "chips: a tab chips source registered"),
            "the first registration spends its line: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| bare(line) == "chips: the tab chips source was replaced"),
            "the replacement spends its: {lines:?}"
        );
        assert_eq!(
            chips_reports(&events),
            vec![vec![Some("chips".to_owned())]],
            "the load reports the plugin once, its entry replaced in place: {events:?}"
        );
        let Some(HostEvent::TabChips {
            token: 3,
            stale,
            values,
        }) = events.last()
        else {
            panic!("the reply lands: {events:?}")
        };
        assert!(!*stale, "a swift trip replies fresh: {events:?}");
        assert_eq!(
            values,
            &vec![
                TabChipValue {
                    tab: 0,
                    decoration: Some(TabDecoration {
                        badge: Some("remote".to_owned()),
                        class: Some("ssh".to_owned()),
                        tip: Some("A remote shell".to_owned()),
                    }),
                },
                TabChipValue {
                    tab: 1,
                    decoration: Some(TabDecoration {
                        badge: None,
                        class: None,
                        tip: Some("only a tip".to_owned()),
                    }),
                },
                TabChipValue {
                    tab: 2,
                    decoration: Some(TabDecoration {
                        badge: Some("2|seen|/srv/app|ops".to_owned()),
                        class: None,
                        tip: None,
                    }),
                },
                TabChipValue {
                    tab: 3,
                    decoration: None,
                },
                TabChipValue {
                    tab: 4,
                    decoration: None,
                },
            ],
            "each asked tab answers in order: {events:?}"
        );
    }

    /// A malformed entry costs one line, the source's plugin id
    /// leading, and that source sets nothing on the tab (tab-chips-
    /// compose): with no other source setting a key there, the tab's
    /// value is `None`, so it clears. Its siblings land. A `text` key is
    /// refused as any other key is: a tab's label is never the source's.
    #[test]
    fn a_malformed_tab_chips_entry_costs_one_line_and_clears_its_tab() {
        let dir = TempDir::new("tabchips-refusal");
        script(
            &dir,
            "chips.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'text' then\n\
                       out[tab.id] = {{ text = 'HACKED', badge = 'x' }}\n\
                     elseif tab.title == 'number' then\n\
                       out[tab.id] = {{ badge = 3 }}\n\
                     elseif tab.title == 'string' then\n\
                       out[tab.id] = 'remote'\n\
                     else\n\
                       out[tab.id] = {{ badge = 'ok' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(
            &host,
            1,
            &[
                chips_row(0, "text"),
                chips_row(1, "number"),
                chips_row(2, "string"),
                chips_row(3, "vim"),
            ],
        );
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let lines = log_lines(&events);
        let refusals: Vec<String> = lines
            .iter()
            .filter(|line| line.contains("was refused"))
            .map(|line| bare(line).to_owned())
            .collect();
        assert_eq!(
            refusals,
            vec![
                "chips: the tab chips source's entry for tab 0 was refused: unknown key 'text'; the keys are 'badge', 'class', and 'tip'".to_owned(),
                "chips: the tab chips source's entry for tab 1 was refused: the 'badge' key is not a string".to_owned(),
                "chips: the tab chips source's entry for tab 2 was refused: the entry is not a table".to_owned(),
            ],
            "one line per malformed entry, naming the source and its tab: {lines:?}"
        );
        let Some(HostEvent::TabChips { values, .. }) = events.last() else {
            panic!("the reply lands: {events:?}")
        };
        assert_eq!(
            values,
            &vec![
                TabChipValue {
                    tab: 0,
                    decoration: None,
                },
                TabChipValue {
                    tab: 1,
                    decoration: None,
                },
                TabChipValue {
                    tab: 2,
                    decoration: None,
                },
                TabChipValue {
                    tab: 3,
                    decoration: Some(TabDecoration {
                        badge: Some("ok".to_owned()),
                        class: None,
                        tip: None,
                    }),
                },
            ],
            "the malformed tabs clear, having no other source, and their sibling lands: {events:?}"
        );
    }

    /// A raising source costs one line, the source's plugin id leading,
    /// and contributes nothing to the round (tab-chips-compose): with
    /// no other source setting a key, the asked tabs clear, until the
    /// source answers again.
    #[test]
    fn a_raising_tab_chips_source_costs_one_line_and_contributes_nothing() {
        let dir = TempDir::new("tabchips-raise");
        script(
            &dir,
            "chips.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function()\n\
                   error('the source broke')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(&host, 1, &[chips_row(0, "ssh"), chips_row(1, "vim")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let raises = log_lines(&events)
            .iter()
            .filter(|line| line.contains("the tab chips source raised"))
            .map(|line| bare(line).to_owned())
            .collect::<Vec<_>>();
        assert_eq!(raises.len(), 1, "one line names the raise: {events:?}");
        assert!(
            raises[0].starts_with("chips: the tab chips source raised: "),
            "the source's plugin id leads the line: {raises:?}"
        );
        let Some(HostEvent::TabChips {
            token: 1,
            stale,
            values,
        }) = events.last()
        else {
            panic!("the reply lands: {events:?}")
        };
        assert!(!*stale, "a raise is not a slow trip: {events:?}");
        assert_eq!(
            values,
            &vec![
                TabChipValue {
                    tab: 0,
                    decoration: None,
                },
                TabChipValue {
                    tab: 1,
                    decoration: None,
                },
            ],
            "the source sets nothing, so the asked tabs clear: {events:?}"
        );
    }

    /// A decoration trip past the soft bound replies stale, matched by
    /// token, still carries its values (the drain side decides to drop
    /// them), and costs exactly one line. The slow source registers
    /// first and a swift one after it (tab-chips-compose): the swift
    /// trip restarts the frame's clock, so a stale read once after the
    /// walk would call the round fresh — the slow trip's stale is
    /// carried across the trips instead.
    #[test]
    fn a_slow_tab_chips_trip_replies_stale_beside_a_swift_source() {
        let dir = TempDir::new("tabchips-stale");
        // The slow source sleeps wall-clock time (os.clock would spin
        // the CPU the parallel suite shares), then spins a few
        // instructions so the debug hook gets its look past the bound.
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function()\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{}}\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'swift' }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(&host, 1, &[chips_row(0, "ssh")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let soft_bound_lines: Vec<&str> = log_lines(&events)
            .iter()
            .filter(|line| line.contains("ran past the soft bound"))
            .map(|line| bare(line))
            .collect();
        assert_eq!(
            soft_bound_lines,
            ["the tab chips query (a) ran past the soft bound (100ms), going stale"],
            "the slow trip alone costs the stale line: {events:?}"
        );
        let Some(HostEvent::TabChips {
            token: 1,
            stale,
            values,
        }) = events.last()
        else {
            panic!("the stale reply still lands: {events:?}")
        };
        assert!(
            *stale,
            "a trip past the soft bound replies stale, the swift trip after it notwithstanding: {events:?}"
        );
        assert_eq!(
            values,
            &vec![TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("swift".to_owned()),
                    class: None,
                    tip: None,
                }),
            }],
            "the stale reply carries the merged values: {events:?}"
        );
    }

    /// Two plugins register the decoration seat, and one round's reply
    /// carries both answers (tab-chips-compose, SC 1): the keys each set
    /// land where it set them, a tab only one decorated wears that one's,
    /// and a tab neither set a key on takes `None`.
    #[test]
    fn two_tab_chips_sources_both_land_in_one_reply() {
        let dir = TempDir::new("tabchips-two");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ badge = 'remote', tip = 'A remote shell' }}\n\
                     elseif tab.title == 'part' then\n\
                       out[tab.id] = {{ tip = 'only a tip' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ class = 'ssh' }}\n\
                     elseif tab.title == 'vim' then\n\
                       out[tab.id] = {{ badge = 'edit' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(
            &host,
            1,
            &[
                chips_row(0, "ssh"),
                chips_row(1, "vim"),
                chips_row(2, "part"),
                chips_row(3, "plain"),
            ],
        );
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let lines = log_lines(&events);
        let registered: Vec<&str> = lines
            .iter()
            .filter(|line| bare(line).ends_with("a tab chips source registered"))
            .map(|line| bare(line))
            .collect();
        assert_eq!(
            registered,
            [
                "a: a tab chips source registered",
                "b: a tab chips source registered"
            ],
            "each registration spends its line, the plugin's id leading, in registration order: {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("stands over")),
            "no key is set twice, so no clash line: {lines:?}"
        );
        let Some(HostEvent::TabChips {
            token: 1,
            stale,
            values,
        }) = events.last()
        else {
            panic!("the reply lands: {events:?}")
        };
        assert!(!*stale, "two swift trips reply fresh: {events:?}");
        assert_eq!(
            values,
            &vec![
                TabChipValue {
                    tab: 0,
                    decoration: Some(TabDecoration {
                        badge: Some("remote".to_owned()),
                        class: Some("ssh".to_owned()),
                        tip: Some("A remote shell".to_owned()),
                    }),
                },
                TabChipValue {
                    tab: 1,
                    decoration: Some(TabDecoration {
                        badge: Some("edit".to_owned()),
                        class: None,
                        tip: None,
                    }),
                },
                TabChipValue {
                    tab: 2,
                    decoration: Some(TabDecoration {
                        badge: None,
                        class: None,
                        tip: Some("only a tip".to_owned()),
                    }),
                },
                TabChipValue {
                    tab: 3,
                    decoration: None,
                },
            ],
            "both sources land, merged per tab, in the ask's order: {events:?}"
        );
    }

    /// On a key two sources both set, the later registration's value
    /// stands and exactly one line names both sources (tab-chips-compose,
    /// SC 2); a key the later source leaves alone keeps the earlier's.
    #[test]
    fn a_later_tab_chips_source_wins_a_clashed_key_at_one_line() {
        let dir = TempDir::new("tabchips-clash");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'one', class = 'first', tip = 'a tip' }} }}\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'two', tip = 'b tip' }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(&host, 1, &[chips_row(0, "ssh")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let clashes: Vec<&str> = log_lines(&events)
            .iter()
            .filter(|line| line.contains("stands over"))
            .map(|line| bare(line))
            .collect();
        assert_eq!(
            clashes,
            [
                "b: the tab chips source's 'badge' for tab 0 stands over a's",
                "b: the tab chips source's 'tip' for tab 0 stands over a's",
            ],
            "one line per clashed key, naming both sources, and none for the key b left alone: {events:?}"
        );
        let Some(HostEvent::TabChips { values, .. }) = events.last() else {
            panic!("the reply lands: {events:?}")
        };
        assert_eq!(
            values,
            &vec![TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("two".to_owned()),
                    class: Some("first".to_owned()),
                    tip: Some("b tip".to_owned()),
                }),
            }],
            "the later source's values stand on the clashed keys: {events:?}"
        );
    }

    /// A plugin registering again keeps its precedence (tab-chips-compose,
    /// SC 4): its entry is replaced where it stands, between the plugin
    /// before it and the one after, so the later one still stands over
    /// its key and it still stands over the earlier one's.
    #[test]
    fn a_plugin_registering_tab_chips_again_keeps_its_precedence() {
        let dir = TempDir::new("tabchips-in-place");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'a' }} }} end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b-old' }} }} end)\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b' }} }} end)"
            ),
        );
        script(
            &dir,
            "c.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'c' }} }} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(&host, 1, &[chips_row(0, "ssh")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let lines = log_lines(&events);
        let replaced: Vec<&str> = lines
            .iter()
            .filter(|line| bare(line).contains("was replaced"))
            .map(|line| bare(line))
            .collect();
        assert_eq!(
            replaced,
            ["b: the tab chips source was replaced"],
            "the second registration spends its line, once: {lines:?}"
        );
        let clashes: Vec<&str> = lines
            .iter()
            .filter(|line| line.contains("stands over"))
            .map(|line| bare(line))
            .collect();
        assert_eq!(
            clashes,
            [
                "b: the tab chips source's 'badge' for tab 0 stands over a's",
                "c: the tab chips source's 'badge' for tab 0 stands over b's",
            ],
            "b stands where it registered, after a and before c: {lines:?}"
        );
        let Some(HostEvent::TabChips { values, .. }) = events.last() else {
            panic!("the reply lands: {events:?}")
        };
        assert_eq!(
            values,
            &vec![TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("c".to_owned()),
                    class: None,
                    tip: None,
                }),
            }],
            "the last registration's value stands: {events:?}"
        );
    }

    /// A malformed entry from one source costs one line naming the
    /// source and drops that entry alone (tab-chips-compose, SC 5): the
    /// other sources' entries for that tab land, and the source's own
    /// good entries on other tabs land with them.
    #[test]
    fn a_malformed_entry_from_one_tab_chips_source_costs_that_entry_alone() {
        let dir = TempDir::new("tabchips-refusal-two");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'a' }}, [1] = {{ badge = 'a' }} }}\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ text = 'HACKED' }}, [1] = {{ tip = 'b' }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(&host, 1, &[chips_row(0, "ssh"), chips_row(1, "vim")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let lines = log_lines(&events);
        let refusals: Vec<&str> = lines
            .iter()
            .filter(|line| line.contains("was refused"))
            .map(|line| bare(line))
            .collect();
        assert_eq!(
            refusals,
            [
                "b: the tab chips source's entry for tab 0 was refused: unknown key 'text'; the keys are 'badge', 'class', and 'tip'"
            ],
            "one line names the source and the entry it refused: {lines:?}"
        );
        let Some(HostEvent::TabChips { values, .. }) = events.last() else {
            panic!("the reply lands: {events:?}")
        };
        assert_eq!(
            values,
            &vec![
                TabChipValue {
                    tab: 0,
                    decoration: Some(TabDecoration {
                        badge: Some("a".to_owned()),
                        class: None,
                        tip: None,
                    }),
                },
                TabChipValue {
                    tab: 1,
                    decoration: Some(TabDecoration {
                        badge: Some("a".to_owned()),
                        class: None,
                        tip: Some("b".to_owned()),
                    }),
                },
            ],
            "the refused entry alone is dropped; its sibling entry and the other source's land: {events:?}"
        );
    }

    /// A raising source costs one line and contributes nothing while
    /// the other source lands (tab-chips-compose, SC 6): one plugin's
    /// raise never costs a sibling its paint.
    #[test]
    fn a_raising_tab_chips_source_costs_one_line_beside_a_landing_one() {
        let dir = TempDir::new("tabchips-raise-two");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function() error('the source broke') end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b' }} }} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(&host, 1, &[chips_row(0, "ssh"), chips_row(1, "vim")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let raises: Vec<&str> = log_lines(&events)
            .iter()
            .filter(|line| line.contains("the tab chips source raised"))
            .map(|line| bare(line))
            .collect();
        assert_eq!(raises.len(), 1, "one line names the raise: {events:?}");
        assert!(
            raises[0].starts_with("a: the tab chips source raised: "),
            "the raising source's plugin id leads the line: {raises:?}"
        );
        let Some(HostEvent::TabChips { stale, values, .. }) = events.last() else {
            panic!("the reply lands: {events:?}")
        };
        assert!(
            !*stale,
            "a raise beside a swift trip is not stale: {events:?}"
        );
        assert_eq!(
            values,
            &vec![
                TabChipValue {
                    tab: 0,
                    decoration: Some(TabDecoration {
                        badge: Some("b".to_owned()),
                        class: None,
                        tip: None,
                    }),
                },
                TabChipValue {
                    tab: 1,
                    decoration: None,
                },
            ],
            "the raising source sets nothing and its sibling lands: {events:?}"
        );
    }

    /// A source answering without a table costs one line naming the
    /// source and sets nothing (tab-chips-compose): the other source
    /// lands, as it does beside a raise.
    #[test]
    fn a_tab_chips_source_answering_without_a_table_costs_one_line_and_sets_nothing() {
        let dir = TempDir::new("tabchips-no-table");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function() return 'remote' end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b' }} }} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(&host, 1, &[chips_row(0, "ssh")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let refusals: Vec<&str> = log_lines(&events)
            .iter()
            .filter(|line| line.contains("answered without a table"))
            .map(|line| bare(line))
            .collect();
        assert_eq!(
            refusals,
            ["a: the tab chips source answered without a table: nothing lands"],
            "one line names the source: {events:?}"
        );
        let Some(HostEvent::TabChips { values, .. }) = events.last() else {
            panic!("the reply lands: {events:?}")
        };
        assert_eq!(
            values,
            &vec![TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("b".to_owned()),
                    class: None,
                    tip: None,
                }),
            }],
            "the source sets nothing and its sibling lands: {events:?}"
        );
    }

    /// A hard-cap abort on any trip sends no reply and begins no
    /// further unit (tab-chips-compose, SC 7): the sources behind the
    /// runaway one are never asked, the flag the host loop reads stands
    /// (the interpreter is recreated), and once the source answers
    /// again the round lands.
    #[test]
    fn a_hard_cap_abort_on_a_tab_chips_trip_sends_no_reply_and_asks_no_further_source() {
        let dir = TempDir::new("tabchips-hard-cap");
        let marker = marker(&dir);
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 local recovered = io.open('{}', 'r')\n\
                 d.tab_chips(function()\n\
                   if not recovered then while true do end end\n\
                   return {{ [0] = {{ badge = 'a' }} }}\n\
                 end)",
                marker.display(),
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.tab_chips(function()\n\
                   print('b', 'asked')\n\
                   return {{ [0] = {{ tip = 'b' }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_chips(&host, 1, &[chips_row(0, "ssh")]);
        // The phase's last line ends the wait: the quiet-window drain
        // cannot bridge the silence between the two bounds.
        let first = events_until(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("ran past the hard cap")),
            LONG_WAIT,
        );
        let mut events = first;
        events.extend(events_until_quiet(&host));
        assert!(
            events.iter().any(|event| matches!(event, HostEvent::Log(line)
                if bare(line) == "the tab chips query (a) ran past the hard cap (1s), reloading the interpreter")),
            "the runaway trip is named by its source: {events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, HostEvent::TabChips { token: 1, .. })),
            "a hard-cap abort sends no reply: {events:?}"
        );
        assert!(
            !log_lines(&events)
                .iter()
                .any(|line| bare(line).starts_with("b\t")),
            "the source behind the runaway one is never asked: {events:?}"
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event, HostEvent::StylesReset)),
            "the host loop read the flag and recreated the interpreter: {events:?}"
        );
        // The escape hatch: with the runaway paid for, the next ask
        // loads the scripts again, and the recovered source answers.
        fs::write(&marker, "").expect("write recovery marker");
        ask_chips(&host, 2, &[chips_row(0, "ssh")]);
        let after = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 2, .. }),
            LONG_WAIT,
        );
        let Some(HostEvent::TabChips { values, .. }) = after.last() else {
            panic!("the recovered round's reply lands: {after:?}")
        };
        assert_eq!(
            values,
            &vec![TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("a".to_owned()),
                    class: None,
                    tip: Some("b".to_owned()),
                }),
            }],
            "both sources answer on the rebuilt interpreter: {after:?}"
        );
    }

    /// The decoration seat's reports among `events` (tab-chips-compose):
    /// each report's owners, in registration order, as the seat named
    /// them.
    fn chips_reports(events: &[HostEvent]) -> Vec<Vec<Option<String>>> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::TabChipsProvider { sources } => Some(sources.clone()),
                _ => None,
            })
            .collect()
    }

    /// The decoration seat reports its owners at every load/reload
    /// (tab-chips-compose): the sources in registration order, the same
    /// list again after a reload into the same set, and empty after a
    /// reload into none — and with no source standing, a round sends no
    /// reply.
    #[test]
    fn the_decoration_seat_reports_its_owners_across_a_reload() {
        let dir = TempDir::new("tabchips-reload");
        let source = |id: &str| {
            script(
                &dir,
                id,
                &format!("{PORT}\nd.tab_chips(function() return {{}} end)"),
            );
        };
        source("a.lua");
        source("b.lua");
        let host = LuaHost::new(&dir.0);
        ask_chips(&host, 1, &[chips_row(0, "vim")]);
        let first = events_until(
            &host,
            |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
            LONG_WAIT,
        );
        let owners = vec![Some("a".to_owned()), Some("b".to_owned())];
        assert_eq!(
            chips_reports(&first),
            vec![owners.clone()],
            "the load reports the owners in registration order: {first:?}"
        );
        // The same set again: the reload registers both sources afresh,
        // and the report names the same owners.
        host.send(HostCommand::Reload);
        let same = events_until_quiet(&host);
        assert_eq!(
            chips_reports(&same),
            vec![owners],
            "a reload into the same set reports the same list: {same:?}"
        );
        // The edits drop the registrations whole: a reload into scripts
        // with no source clears the seat, the empty report included.
        let gone = |id: &str| script(&dir, id, &format!("{PORT}\nprint('no source')"));
        gone("a.lua");
        gone("b.lua");
        host.send(HostCommand::Reload);
        let reloaded = events_until_quiet(&host);
        assert_eq!(
            chips_reports(&reloaded),
            vec![Vec::new()],
            "the reload reports the cleared seat: {reloaded:?}"
        );
        ask_chips(&host, 2, &[chips_row(0, "vim")]);
        let after = events_until_quiet(&host);
        assert!(
            !after
                .iter()
                .any(|event| matches!(event, HostEvent::TabChips { token: 2, .. })),
            "no source, no reply: {after:?}"
        );
    }

    // --- the tab rows source (tab-rows spec; TR3, R1) ---

    /// The tab rows source takes one seat, each registration spending
    /// its line, and the load reports the seat present: the naming and
    /// badge seats' rule.
    #[test]
    fn a_tab_rows_source_takes_one_seat_and_reports_present() {
        let dir = TempDir::new("tabrows");
        script(
            &dir,
            "rows.lua",
            &format!(
                "{PORT}\n\
                 d.tab_rows(function() return {{}} end)\n\
                 d.tab_rows(function() return nil end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        // The spawning wake is the generation's first load.
        host.send(HostCommand::Reload);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabRowsProvider { present: true }),
            LONG_WAIT,
        );
        let lines = log_lines(&events);
        assert!(
            lines
                .iter()
                .any(|line| bare(line) == "a tab rows source registered"),
            "the first registration spends its line: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| bare(line) == "the tab rows source was replaced"),
            "the replacement spends its: {lines:?}"
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event, HostEvent::TabRowsProvider { present: true })),
            "the load reports the seat present: {events:?}"
        );
    }

    /// The tab rows seat reports at every load/reload (the decoration
    /// seat's rule): present while a `dropterm.tab_rows` handler
    /// stands, empty after a reload into none.
    #[test]
    fn the_tab_rows_seat_reports_empty_after_a_reload_into_none() {
        let dir = TempDir::new("tabrows-reload");
        script(
            &dir,
            "rows.lua",
            &format!(
                "{PORT}\n\
                 d.tab_rows(function() return {{}} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::Reload);
        let first = events_until(
            &host,
            |event| matches!(event, HostEvent::TabRowsProvider { present: true }),
            LONG_WAIT,
        );
        assert!(
            first
                .iter()
                .any(|event| matches!(event, HostEvent::TabRowsProvider { present: true })),
            "the load reports the seat present: {first:?}"
        );
        // The edit drops the registration whole: a reload into a
        // script with no source clears the seat, the empty report
        // included.
        script(&dir, "rows.lua", &format!("{PORT}\nprint('no source')"));
        host.send(HostCommand::Reload);
        let reloaded = events_until(
            &host,
            |event| matches!(event, HostEvent::TabRowsProvider { present: false }),
            LONG_WAIT,
        );
        assert!(
            reloaded
                .iter()
                .any(|event| matches!(event, HostEvent::TabRowsProvider { present: false })),
            "the reload reports the cleared seat: {reloaded:?}"
        );
    }

    // --- the tab rows query (tab-rows spec; R2, R3, R4, R11) ---

    /// Send one tab rows ask under `token`.
    fn ask_rows(host: &LuaHost, token: u64, tabs: &[TabRowsAsk]) {
        host.send(HostCommand::QueryTabRows {
            token,
            tabs: tabs.to_vec(),
        });
    }

    /// One ask row by hand: the tab, its raw report, and the name the
    /// strip shows (its default title), with neither a folder nor a
    /// profile name.
    fn rows_row(tab: u32, title: &str) -> TabRowsAsk {
        TabRowsAsk {
            tab,
            title: title.to_owned(),
            name: format!("Terminal {}", tab + 1),
            cwd: None,
            profile: None,
            label: None,
        }
    }

    /// The tab rows source answers per tab (tab-rows spec): the tab
    /// list crosses as the source reads it (`id`, `title`, `name`, the
    /// folder, and the profile name, nil when a tab has neither), the
    /// three keys cross whole, and a tab the answer leaves out, or
    /// gives an empty `rows`, is the app's own tab.
    #[test]
    fn a_tab_rows_source_answers_per_tab_with_the_tab_s_name() {
        use crate::core::slots::{PanelChip, PanelItem, PanelRow, Span};

        let dir = TempDir::new("tabrows-ask");
        script(
            &dir,
            "rows.lua",
            &format!(
                "{PORT}\n\
                 d.tab_rows(function() return 'replaced' end)\n\
                 d.tab_rows(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ class = 'remote', wrap = true, rows = {{\n\
                         {{ chip = 'host', text = tostring(tab.name) }},\n\
                         {{ text = 'the name' }},\n\
                       }} }}\n\
                     elseif tab.title == 'wrap' then\n\
                       out[tab.id] = {{ wrap = true }}\n\
                     elseif tab.title == 'seen' then\n\
                       out[tab.id] = {{ class = tostring(tab.id) .. '|' .. tab.title .. '|' .. tab.name\n\
                         .. '|' .. tostring(tab.cwd) .. '|' .. tostring(tab.profile) }}\n\
                     elseif tab.title == 'bare' then\n\
                       out[tab.id] = {{ class = tostring(tab.id) .. '|' .. tostring(tab.cwd) .. '|' .. tostring(tab.profile) }}\n\
                     elseif tab.title == 'empty' then\n\
                       out[tab.id] = {{ rows = {{}} }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_rows(
            &host,
            3,
            &[
                rows_row(0, "ssh"),
                rows_row(1, "wrap"),
                TabRowsAsk {
                    tab: 2,
                    title: "seen".to_owned(),
                    name: "Terminal 3".to_owned(),
                    cwd: Some("/srv/app".to_owned()),
                    profile: Some("ops".to_owned()),
                    label: None,
                },
                rows_row(3, "bare"),
                rows_row(4, "empty"),
                rows_row(5, "vim"),
            ],
        );
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabRows { token: 3, .. }),
            LONG_WAIT,
        );
        let Some(HostEvent::TabRows {
            token: 3,
            stale,
            values,
        }) = events.last()
        else {
            panic!("the reply lands: {events:?}")
        };
        assert!(!*stale, "a swift trip replies fresh: {events:?}");
        assert_eq!(
            values,
            &vec![
                TabRowValue {
                    tab: 0,
                    content: Some(TabContent {
                        class: Some("remote".to_owned()),
                        wrap: true,
                        rows: Some(vec![
                            PanelItem::Chip(PanelChip {
                                chip: "host".to_owned(),
                                text: Some("Terminal 1".to_owned()),
                                spans: None,
                                badge: None,
                                tip: None,
                                class: None,
                                copy: None,
                                action: None,
                            }),
                            PanelItem::Row(PanelRow {
                                spans: vec![Span {
                                    text: "the name".to_owned(),
                                    class: None,
                                    id: None,
                                    style: Vec::new(),
                                }],
                                id: None,
                                class: None,
                                style: Vec::new(),
                            }),
                        ]),
                    }),
                },
                TabRowValue {
                    tab: 1,
                    content: Some(TabContent {
                        class: None,
                        wrap: true,
                        rows: None,
                    }),
                },
                TabRowValue {
                    tab: 2,
                    content: Some(TabContent {
                        class: Some("2|seen|Terminal 3|/srv/app|ops".to_owned()),
                        wrap: false,
                        rows: None,
                    }),
                },
                TabRowValue {
                    tab: 3,
                    content: Some(TabContent {
                        class: Some("3|nil|nil".to_owned()),
                        wrap: false,
                        rows: None,
                    }),
                },
                TabRowValue {
                    tab: 4,
                    content: None,
                },
                TabRowValue {
                    tab: 5,
                    content: None,
                },
            ],
            "each asked tab answers in order, the name among the ask's facts: {events:?}"
        );
    }

    /// A malformed entry costs one line and omits its tab from the
    /// reply, so that tab keeps its prior content; its siblings land.
    /// A field row is the one row a view takes and a tab refuses.
    #[test]
    fn a_malformed_tab_rows_entry_costs_one_line_and_omits_its_tab() {
        let dir = TempDir::new("tabrows-refusal");
        script(
            &dir,
            "rows.lua",
            &format!(
                "{PORT}\n\
                 d.tab_rows(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'field' then\n\
                       out[tab.id] = {{ rows = {{ {{ field = 'search' }} }} }}\n\
                     elseif tab.title == 'wrap' then\n\
                       out[tab.id] = {{ wrap = 'yes' }}\n\
                     elseif tab.title == 'string' then\n\
                       out[tab.id] = 'remote'\n\
                     else\n\
                       out[tab.id] = {{ class = 'ok' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_rows(
            &host,
            1,
            &[
                rows_row(0, "field"),
                rows_row(1, "wrap"),
                rows_row(2, "string"),
                rows_row(3, "vim"),
            ],
        );
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabRows { token: 1, .. }),
            LONG_WAIT,
        );
        let lines = log_lines(&events);
        let refusals: Vec<String> = lines
            .iter()
            .filter(|line| line.contains("was refused"))
            .map(|line| bare(line).to_owned())
            .collect();
        assert_eq!(
            refusals,
            vec![
                "the tab rows source's entry for tab 0 was refused: a row is a field; no text input goes inside a tab".to_owned(),
                "the tab rows source's entry for tab 1 was refused: the 'wrap' key is not a boolean".to_owned(),
                "the tab rows source's entry for tab 2 was refused: the entry is not a table".to_owned(),
            ],
            "one line per malformed entry, naming its tab: {lines:?}"
        );
        let Some(HostEvent::TabRows { values, .. }) = events.last() else {
            panic!("the reply lands: {events:?}")
        };
        assert_eq!(
            values,
            &vec![TabRowValue {
                tab: 3,
                content: Some(TabContent {
                    class: Some("ok".to_owned()),
                    wrap: false,
                    rows: None,
                }),
            }],
            "the malformed tabs are left out and their sibling lands: {events:?}"
        );
    }

    /// A raising source costs one line and answers nothing, so every
    /// tab keeps its prior content.
    #[test]
    fn a_raising_tab_rows_source_costs_one_line_and_lands_nothing() {
        let dir = TempDir::new("tabrows-raise");
        script(
            &dir,
            "rows.lua",
            &format!(
                "{PORT}\n\
                 d.tab_rows(function()\n\
                   error('the source broke')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_rows(&host, 1, &[rows_row(0, "ssh"), rows_row(1, "vim")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabRows { token: 1, .. }),
            LONG_WAIT,
        );
        let raises = log_lines(&events)
            .iter()
            .filter(|line| line.contains("the tab rows source raised"))
            .count();
        assert_eq!(raises, 1, "one line names the raise: {events:?}");
        let Some(HostEvent::TabRows {
            token: 1,
            stale,
            values,
        }) = events.last()
        else {
            panic!("the reply lands: {events:?}")
        };
        assert!(!*stale, "a raise is not a slow trip: {events:?}");
        assert!(
            values.is_empty(),
            "no tab is answered, so every tab keeps its content: {events:?}"
        );
    }

    /// A `nil` answer returns every tab to the app's own (R11): after
    /// a first answer that fills two tabs, the next ask's `nil` leaves
    /// every asked tab with no content.
    #[test]
    fn a_nil_tab_rows_answer_clears_every_tab() {
        let dir = TempDir::new("tabrows-nil");
        script(
            &dir,
            "rows.lua",
            &format!(
                "{PORT}\n\
                 local round = 0\n\
                 d.tab_rows(function(tabs)\n\
                   round = round + 1\n\
                   if round > 1 then return nil end\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     out[tab.id] = {{ rows = {{ {{ text = 'filled' }} }} }}\n\
                   end\n\
                   return out\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        let filled = |tab| TabRowValue {
            tab,
            content: Some(TabContent {
                class: None,
                wrap: false,
                rows: Some(vec![crate::core::slots::PanelItem::Row(
                    crate::core::slots::PanelRow {
                        spans: vec![crate::core::slots::Span {
                            text: "filled".to_owned(),
                            class: None,
                            id: None,
                            style: Vec::new(),
                        }],
                        id: None,
                        class: None,
                        style: Vec::new(),
                    },
                )]),
            }),
        };
        ask_rows(&host, 1, &[rows_row(0, "ssh"), rows_row(1, "vim")]);
        let first = events_until(
            &host,
            |event| matches!(event, HostEvent::TabRows { token: 1, .. }),
            LONG_WAIT,
        );
        let Some(HostEvent::TabRows { values, .. }) = first.last() else {
            panic!("the first reply lands: {first:?}")
        };
        assert_eq!(
            values,
            &vec![filled(0), filled(1)],
            "the first answer fills both tabs: {first:?}"
        );
        ask_rows(&host, 2, &[rows_row(0, "ssh"), rows_row(1, "vim")]);
        let second = events_until(
            &host,
            |event| matches!(event, HostEvent::TabRows { token: 2, .. }),
            LONG_WAIT,
        );
        let Some(HostEvent::TabRows { values, .. }) = second.last() else {
            panic!("the second reply lands: {second:?}")
        };
        assert_eq!(
            values,
            &vec![
                TabRowValue {
                    tab: 0,
                    content: None
                },
                TabRowValue {
                    tab: 1,
                    content: None
                },
            ],
            "a nil answer leaves every asked tab with no content: {second:?}"
        );
    }

    /// A tab rows trip past the soft bound replies stale, matched by
    /// token, still carries its values (the drain side decides to drop
    /// them), and costs exactly one line.
    #[test]
    fn a_tab_rows_trip_past_the_soft_bound_replies_stale() {
        let dir = TempDir::new("tabrows-stale");
        // The slow source sleeps wall-clock time (os.clock would spin
        // the CPU the parallel suite shares), then spins a few
        // instructions so the debug hook gets its look past the bound.
        script(
            &dir,
            "rows.lua",
            &format!(
                "{PORT}\n\
                 d.tab_rows(function()\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{}}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_rows(&host, 1, &[rows_row(0, "ssh")]);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabRows { token: 1, .. }),
            LONG_WAIT,
        );
        let soft_bound_lines = log_lines(&events)
            .iter()
            .filter(|line| line.contains("ran past the soft bound"))
            .count();
        let Some(HostEvent::TabRows {
            token: 1,
            stale,
            values,
        }) = events.last()
        else {
            panic!("the stale reply still lands: {events:?}")
        };
        assert!(
            *stale,
            "a trip past the soft bound replies stale: {events:?}"
        );
        assert_eq!(
            values,
            &vec![TabRowValue {
                tab: 0,
                content: None,
            }],
            "the stale reply carries its values: {events:?}"
        );
        assert_eq!(soft_bound_lines, 1, "the stale trip costs exactly one line");
    }

    /// A script that calls a name this binary does not install is
    /// skipped with one line, at the call, and a sound plugin beside
    /// it still loads and answers: the raise stops that one script,
    /// never the load. This is TR8's ground: a binary without
    /// `dropterm.tab_rows` skips whole a plugin that calls it at its
    /// top level, so the name lives in a call of its own.
    #[test]
    fn a_script_calling_an_unknown_name_is_skipped_with_one_line() {
        let dir = TempDir::new("unknown-name");
        script(
            &dir,
            "broken.lua",
            &format!(
                "{PORT}\n\
                 d.on('slot-event', function() print('broken', 'saw it') end)\n\
                 d.no_such_name(1)"
            ),
        );
        script(
            &dir,
            "sound.lua",
            &format!(
                "{PORT}\n\
                 d.on('wake', function() print('sound', 'ran') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        let skips: Vec<&str> = lines
            .iter()
            .filter(|line| line.contains("skipped broken: "))
            .map(|line| bare(line))
            .collect();
        assert_eq!(
            skips.len(),
            1,
            "one line skips the script that called an unknown name: {lines:?}"
        );
        assert!(
            skips[0].contains("attempt to call a nil value"),
            "the line names the call: {skips:?}"
        );
        assert!(
            lines.iter().any(|line| bare(line) == "loaded sound"),
            "the sound neighbor loads: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| bare(line) == "sound\tran"),
            "the neighbor's handler answers the bus event: {lines:?}"
        );
    }

    // --- a tab chip's press (tab-rows spec; R6) ---

    /// A chip's press inside a tab reaches the plugin holding the
    /// `tab_rows` seat alone: `chip:press` with `surface = 'tab'`, the
    /// tab's id as the slot, a number, and the chip's id. A neighbor's
    /// handler hears nothing.
    #[test]
    fn a_tab_chip_press_reaches_its_owner_alone_with_the_tab_id() {
        let dir = TempDir::new("tab-chip-press");
        script(
            &dir,
            "owner.lua",
            &format!(
                "{PORT}\n{}",
                r"d.on('slot-event', function(p)
  local keys = {}
  for key in pairs(p) do keys[#keys + 1] = key end
  table.sort(keys)
  d.output('saw'):line(table.concat(keys, ',') .. '|' .. p.element_id .. '|' .. p.kind
    .. '|' .. tostring(p.slot) .. '|' .. p.surface)
end)
d.tab_rows(function() return {} end)"
            ),
        );
        script(
            &dir,
            "neighbor.lua",
            &format!(
                "{PORT}\n{}",
                r"d.on('slot-event', function(p)
  d.output('neighbor-saw-' .. string.gsub(p.kind, ':', '-'))
end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        host.tab_chip(3, "run");
        let events = events_until_quiet(&host);
        let owner_lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::OutputLine { plugin, text, .. } if plugin == "owner" => {
                    Some(text.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            owner_lines,
            ["element_id,kind,slot,surface|run|chip:press|3|tab".to_owned()],
            "the owner's handler saw the press, its four keys and the slot a number: {events:?}"
        );
        assert!(
            opened_channels(&events)
                .iter()
                .all(|(plugin, _)| plugin != "neighbor"),
            "the neighbor heard nothing: {events:?}"
        );
    }

    // --- the tab verbs (panel-bands decision 16) ---

    /// The `TabVerb` events of a collected run, in arrival order.
    fn tab_verbs_of(events: &[HostEvent]) -> Vec<TabVerb> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::TabVerb(verb) => Some(verb.clone()),
                _ => None,
            })
            .collect()
    }

    /// One line of a collected run containing `text`, without the
    /// host's prefix.
    fn line_with<'a>(events: &'a [HostEvent], text: &str) -> Option<&'a str> {
        log_lines(events)
            .into_iter()
            .find_map(|line| bare(line).contains(text).then_some(bare(line)))
    }

    /// The seven verbs answer `true` for a good call and each rides
    /// its event, in call order. The mirror's push is passive: the
    /// first work item loads nothing.
    #[test]
    fn the_seven_tabs_verbs_answer_true_and_ride_their_events() {
        let dir = TempDir::new("tabs-verbs");
        script(
            &dir,
            "tabs.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function()\n\
                   print('seven', d.tabs.new(), d.tabs.select(1), d.tabs.close(2),\n\
                     d.tabs.rename(0, 'work'), d.tabs.duplicate(1), d.tabs.move(0, 3), d.tabs.pin(1))\n\
                   print('profile', d.tabs.new('work'))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::TabsSync {
            tabs: vec![0, 1, 2],
        });
        let passive = events_until_quiet(&host);
        assert!(
            line_with(&passive, "host thread up").is_some(),
            "the first work item spawns the host: {passive:?}"
        );
        assert!(
            line_with(&passive, "loaded tabs").is_none(),
            "no load rides the push: {passive:?}"
        );
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "seven"),
            Some("seven\ttrue\ttrue\ttrue\ttrue\ttrue\ttrue\ttrue"),
            "each good call answers true: {events:?}"
        );
        assert_eq!(
            line_with(&events, "profile"),
            Some("profile\ttrue"),
            "a named profile is a good call: {events:?}"
        );
        assert_eq!(
            tab_verbs_of(&events),
            vec![
                TabVerb::New { profile: None },
                TabVerb::Select { tab: 1 },
                TabVerb::Close { tab: 2 },
                TabVerb::Rename {
                    tab: 0,
                    title: "work".to_owned(),
                },
                TabVerb::Duplicate { tab: 1 },
                TabVerb::Move { tab: 0, to: 2 },
                TabVerb::Pin { tab: 1 },
                TabVerb::New {
                    profile: Some("work".to_owned())
                },
            ],
            "each good call rides its event, in call order: {events:?}"
        );
    }

    /// A bad call answers `false` with one line naming the verb and
    /// the reason, and nothing raises: the handler runs on to its
    /// print. No event rides a refusal.
    #[test]
    fn a_bad_tabs_call_answers_false_with_one_line_and_nothing_raises() {
        let dir = TempDir::new("tabs-bad");
        script(
            &dir,
            "tabs.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function()\n\
                   print('bad', d.tabs.select(9), d.tabs.move(0, 4), d.tabs.move(0, 0),\n\
                     d.tabs.rename('x', 't'), d.tabs.rename(0, 7), d.tabs.pin(),\n\
                     d.tabs.close({{}}, nil), d.tabs.move(0, 'two'), d.tabs.new(7))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::TabsSync {
            tabs: vec![0, 1, 2],
        });
        let _ = events_until_quiet(&host);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "bad"),
            Some("bad\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse"),
            "each bad call answers false, and the handler runs on: {events:?}"
        );
        let refusals: Vec<&str> = log_lines(&events)
            .into_iter()
            .map(|line| bare(line))
            .filter(|line| line.starts_with("dropterm.tabs."))
            .collect();
        assert_eq!(
            refusals,
            vec![
                "dropterm.tabs.select dropped: no tab has the id 9",
                "dropterm.tabs.move dropped: tab 0 cannot move to index 4 of 3",
                "dropterm.tabs.move dropped: tab 0 cannot move to index 0 of 3",
                "dropterm.tabs.rename rejected: the tab id must be a whole number",
                "dropterm.tabs.rename rejected: the title must be a string",
                "dropterm.tabs.pin rejected: the tab id must be a whole number",
                "dropterm.tabs.close rejected: the tab id must be a whole number",
                "dropterm.tabs.move rejected: the index must be a whole number",
                "dropterm.tabs.new rejected: the profile must be a name or nil",
            ],
            "one line per refusal, naming the verb and the reason: {events:?}"
        );
        assert!(
            tab_verbs_of(&events).is_empty(),
            "no event rides a refusal: {events:?}"
        );
    }

    /// The eighth verb: `tabs.label` answers `true` and rides one
    /// `TabVerb::Label`, a nil color is `accent`, and an empty text
    /// clears. The other seven keep their own pins beside it.
    #[test]
    fn the_label_verb_answers_true_and_rides_its_event() {
        let dir = TempDir::new("tabs-label");
        script(
            &dir,
            "label.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function()\n\
                   print('label', d.tabs.label(0, 'prod', 'red'),\n\
                     d.tabs.label(1, 'solo'), d.tabs.label(2, ''))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::TabsSync {
            tabs: vec![0, 1, 2],
        });
        let _ = events_until_quiet(&host);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "label\t"),
            Some("label\ttrue\ttrue\ttrue"),
            "each good call answers true: {events:?}"
        );
        assert_eq!(
            tab_verbs_of(&events),
            vec![
                TabVerb::Label {
                    tab: 0,
                    label: Some(TabLabel {
                        text: "prod".to_owned(),
                        color: "red".to_owned(),
                    }),
                },
                TabVerb::Label {
                    tab: 1,
                    label: Some(TabLabel {
                        text: "solo".to_owned(),
                        color: "accent".to_owned(),
                    }),
                },
                TabVerb::Label {
                    tab: 2,
                    label: None,
                },
            ],
            "each call rides one event, nil as accent and empty as a clear: {events:?}"
        );
    }

    /// Every documented `tabs.label` refusal answers `false` at
    /// exactly one line, after the verb's name, and rides no event.
    #[test]
    fn a_bad_label_call_answers_false_with_one_line_and_nothing_raises() {
        let dir = TempDir::new("tabs-label-bad");
        script(
            &dir,
            "label.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function()\n\
                   print('bad', d.tabs.label(9, 'x'), d.tabs.label('a', 'x'),\n\
                     d.tabs.label(0, 5), d.tabs.label(0, string.rep('x', 33)),\n\
                     d.tabs.label(0, 'a\\nb'), d.tabs.label(0, 'x', 'orange'),\n\
                     d.tabs.label(0, 'x', 5))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::TabsSync {
            tabs: vec![0, 1, 2],
        });
        let _ = events_until_quiet(&host);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "bad"),
            Some("bad\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse"),
            "each bad call answers false, and the handler runs on: {events:?}"
        );
        let refusals: Vec<&str> = log_lines(&events)
            .into_iter()
            .map(|line| bare(line))
            .filter(|line| line.starts_with("dropterm.tabs.label "))
            .collect();
        assert_eq!(
            refusals,
            vec![
                "dropterm.tabs.label dropped: no tab has the id 9",
                "dropterm.tabs.label rejected: the tab id must be a whole number",
                "dropterm.tabs.label rejected: the text must be a string",
                "dropterm.tabs.label rejected: the text is longer than 32 characters",
                "dropterm.tabs.label rejected: the text must be one line",
                "dropterm.tabs.label rejected: the color must be a palette word or nil",
                "dropterm.tabs.label rejected: the color must be a palette word or nil",
            ],
            "one line per refusal, naming the verb and the reason: {events:?}"
        );
        assert!(
            tab_verbs_of(&events).is_empty(),
            "no event rides a refusal: {events:?}"
        );
    }

    /// The mirror is the pushed list, in order, and each push
    /// replaces it: an id it holds answers however the ids run, a
    /// `move` index counts from 1 over the pushed row, and an id the
    /// last push left out is refused.
    #[test]
    fn the_tabs_mirror_is_the_pushed_list_in_order() {
        let dir = TempDir::new("tabs-mirror");
        script(
            &dir,
            "tabs.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function()\n\
                   print('mirror', d.tabs.select(7), d.tabs.select(0), d.tabs.move(2, 3), d.tabs.move(2, 4))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::TabsSync {
            tabs: vec![4, 2, 7],
        });
        let _ = events_until_quiet(&host);
        emit(&host, "go");
        let first = events_until_quiet(&host);
        assert_eq!(
            line_with(&first, "mirror"),
            Some("mirror\ttrue\tfalse\ttrue\tfalse"),
            "the pushed ids, as they run: {first:?}"
        );
        assert_eq!(
            tab_verbs_of(&first),
            vec![TabVerb::Select { tab: 7 }, TabVerb::Move { tab: 2, to: 2 }],
            "the third row of the pushed list is index 3, the 0-based row 2: {first:?}"
        );
        host.send(HostCommand::TabsSync { tabs: vec![4] });
        let _ = events_until_quiet(&host);
        emit(&host, "go");
        let second = events_until_quiet(&host);
        assert_eq!(
            line_with(&second, "mirror"),
            Some("mirror\tfalse\tfalse\tfalse\tfalse"),
            "the carry replaces: the ids the last push left out are refused: {second:?}"
        );
    }

    /// A push riding a reload burst is held, as the settings push is,
    /// and served on the reloaded generation: the mirror is the
    /// pushed list once the burst is over.
    #[test]
    fn a_tabs_push_riding_a_reload_burst_is_held() {
        let dir = TempDir::new("tabs-reload");
        script(
            &dir,
            "tabs.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function() print('five', d.tabs.select(5)) end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::TabsSync { tabs: vec![0] });
        emit(&host, "go");
        let first = events_until_quiet(&host);
        assert_eq!(
            line_with(&first, "five"),
            Some("five\tfalse"),
            "the mirror holds one tab, and the generation is live: {first:?}"
        );
        // The burst: the reload, then the push right behind it.
        host.send(HostCommand::Reload);
        host.send(HostCommand::TabsSync { tabs: vec![0, 5] });
        let _ = events_until_quiet(&host);
        emit(&host, "go");
        let after = events_until_quiet(&host);
        assert_eq!(
            line_with(&after, "five"),
            Some("five\ttrue"),
            "the push behind the reload lands on the reloaded generation: {after:?}"
        );
    }

    // --- the Panel calls (panel-verbs spec) ---

    /// The `PanelVerb` events of a collected run, as `(call, panel,
    /// suggestion)`, in arrival order.
    fn panel_verbs_of(events: &[HostEvent]) -> Vec<(PanelCall, String, Option<PanelSuggestion>)> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::PanelVerb {
                    call,
                    panel,
                    bounds,
                } => Some((*call, panel.clone(), *bounds)),
                _ => None,
            })
            .collect()
    }

    /// The `dropterm.panels.` lines of a collected run, bare.
    fn panel_call_lines(events: &[HostEvent]) -> Vec<&str> {
        log_lines(events)
            .into_iter()
            .map(|line| bare(line))
            .filter(|line| line.starts_with("dropterm.panels."))
            .collect()
    }

    /// The eager plugin `caller`, whose `go` handler runs `body`.
    fn caller(dir: &TempDir, body: &str) {
        script(
            dir,
            "caller.lua",
            &format!("{PORT}\nd.on('go', function()\n{body}\nend)"),
        );
    }

    /// The lazy plugin `dev`, declaring the Panel `dev` and seating
    /// nothing in it: the Panel stands from its manifest, and the
    /// plugin stays asleep.
    fn declared_dev(dir: &TempDir) {
        manifest(
            dir,
            "dev",
            r#"{ "panels": [{ "id": "dev", "title": "Dev" }] }"#,
        );
    }

    /// A declared Panel with no member answers `true` to each of the
    /// three calls, each riding one event in call order, and costs no
    /// line. The table holds three keys: `close` is not among them,
    /// since close is dock back.
    #[test]
    fn the_three_panel_calls_answer_true_for_a_declared_panel_and_ride_their_events() {
        let dir = TempDir::new("panel-calls");
        declared_dev(&dir);
        caller(
            &dir,
            "print('three', d.panels.open('dev'), d.panels.float('dev'), d.panels.dock('dev'))\n\
             print('close', tostring(d.panels.close))\n\
             local n = 0\n\
             for _ in pairs(d.panels) do n = n + 1 end\n\
             print('keys', n)",
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "three\t"),
            Some("three\ttrue\ttrue\ttrue"),
            "each call answers true: {events:?}"
        );
        assert_eq!(
            line_with(&events, "close\t"),
            Some("close\tnil"),
            "no close call: {events:?}"
        );
        assert_eq!(
            line_with(&events, "keys\t"),
            Some("keys\t3"),
            "the table holds three keys and no fourth: {events:?}"
        );
        assert_eq!(
            panel_verbs_of(&events),
            vec![
                (PanelCall::Open, "dev".to_owned(), None),
                (PanelCall::Float, "dev".to_owned(), None),
                (PanelCall::Dock, "dev".to_owned(), None),
            ],
            "each call rides its event, in call order: {events:?}"
        );
        assert!(
            panel_call_lines(&events).is_empty(),
            "a standing Panel costs no line: {events:?}"
        );
    }

    /// What the host itself knows makes a Panel stand, with no push
    /// behind it: a view's auto-Panel, a bare Panel a view names, and
    /// a Panel a channel names, from the load or from the handler the
    /// call is made in. A view seated in the strip joins no Panel, so
    /// the Panel it names stands not.
    #[test]
    fn panel_calls_stand_on_what_the_host_itself_knows() {
        let dir = TempDir::new("panel-stands");
        script(
            &dir,
            "logs.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function()\n\
                 d.output('build')\n\
                 print('channel', d.panels.float('logs'))\n\
                 end)"
            ),
        );
        script(
            &dir,
            "tools.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'V' }}, function() end)\n\
                 d.panel_view('w', {{ container = 'right-rail', title = 'W', panel = 'review' }}, function() end)\n\
                 d.panel_view('t', {{ container = 'tab-strip', title = 'T', panel = 'x' }}, function() end)\n\
                 d.output('review-log', {{ panel = 'review2' }})\n\
                 d.on('go', function()\n\
                 print('known', d.panels.open('tools'), d.panels.open('review'), d.panels.open('review2'))\n\
                 print('strip', d.panels.open('x'))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "channel\t"),
            Some("channel\ttrue"),
            "a channel the handler opened makes its plugin's auto-Panel stand: {events:?}"
        );
        assert_eq!(
            line_with(&events, "known\t"),
            Some("known\ttrue\ttrue\ttrue"),
            "a view's auto-Panel, a bare Panel a view names, and a Panel a channel names: {events:?}"
        );
        assert_eq!(
            line_with(&events, "strip\t"),
            Some("strip\tfalse"),
            "a view seated in the strip makes no Panel stand: {events:?}"
        );
        assert_eq!(
            panel_verbs_of(&events),
            vec![
                (PanelCall::Float, "logs".to_owned(), None),
                (PanelCall::Open, "tools".to_owned(), None),
                (PanelCall::Open, "review".to_owned(), None),
                (PanelCall::Open, "review2".to_owned(), None),
            ],
            "each standing Panel rides its event: {events:?}"
        );
        assert_eq!(
            panel_call_lines(&events),
            vec!["dropterm.panels.open dropped: no panel 'x' stands"],
            "the one call nothing stands behind costs one line: {events:?}"
        );
    }

    /// What the host itself knows makes a Panel stand on either rail
    /// (left-rail spec): a left-rail view's auto-Panel, and a bare
    /// Panel a left-rail view names, both stand.
    #[test]
    fn panel_calls_stand_on_a_left_rail_view() {
        let dir = TempDir::new("panel-stands-left");
        script(
            &dir,
            "tools.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('v', {{ container = 'left-rail', title = 'V' }}, function() end)\n\
                 d.panel_view('w', {{ container = 'left-rail', title = 'W', panel = 'review' }}, function() end)\n\
                 d.on('go', function()\n\
                 print('left', d.panels.open('tools'), d.panels.open('review'))\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "left\t"),
            Some("left\ttrue\ttrue"),
            "a left-rail view's auto-Panel, and a bare Panel it names, stand: {events:?}"
        );
        assert!(
            panel_call_lines(&events).is_empty(),
            "a standing Panel costs no line: {events:?}"
        );
    }

    /// The mirror is the pushed list and each push replaces it: a
    /// pushed id stands until a push leaves it out. The push is
    /// passive: the first work item loads nothing.
    #[test]
    fn a_panel_call_judges_the_mirror_that_each_push_replaces() {
        let dir = TempDir::new("panels-mirror");
        caller(
            &dir,
            "print('mirror', d.panels.open('ghost'), d.panels.open('wisp'))",
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::PanelsSync {
            panels: vec!["ghost".to_owned(), "wisp".to_owned()],
        });
        let passive = events_until_quiet(&host);
        assert!(
            line_with(&passive, "host thread up").is_some(),
            "the first work item spawns the host: {passive:?}"
        );
        assert!(
            line_with(&passive, "loaded caller").is_none(),
            "no load rides the push: {passive:?}"
        );
        emit(&host, "go");
        let first = events_until_quiet(&host);
        assert_eq!(
            line_with(&first, "mirror\t"),
            Some("mirror\ttrue\ttrue"),
            "the pushed ids stand: {first:?}"
        );
        assert_eq!(
            panel_verbs_of(&first),
            vec![
                (PanelCall::Open, "ghost".to_owned(), None),
                (PanelCall::Open, "wisp".to_owned(), None),
            ],
            "each good call rides its event: {first:?}"
        );
        host.send(HostCommand::PanelsSync {
            panels: vec!["wisp".to_owned()],
        });
        let _ = events_until_quiet(&host);
        emit(&host, "go");
        let second = events_until_quiet(&host);
        assert_eq!(
            line_with(&second, "mirror\t"),
            Some("mirror\tfalse\ttrue"),
            "the carry replaces: the ids the last push left out are refused: {second:?}"
        );
    }

    /// A push riding a reload burst is held, as the tab mirror's is,
    /// and served on the reloaded generation: the mirror is the
    /// pushed list once the burst is over.
    #[test]
    fn a_panel_call_mirror_push_riding_a_reload_burst_is_held() {
        let dir = TempDir::new("panels-reload");
        caller(&dir, "print('late', d.panels.open('late'))");
        let host = LuaHost::new(&dir.0);
        emit(&host, "go");
        let first = events_until_quiet(&host);
        assert_eq!(
            line_with(&first, "late\t"),
            Some("late\tfalse"),
            "nothing stands for 'late', and the generation is live: {first:?}"
        );
        // The burst: the reload, then the push right behind it.
        host.send(HostCommand::Reload);
        host.send(HostCommand::PanelsSync {
            panels: vec!["late".to_owned()],
        });
        let _ = events_until_quiet(&host);
        emit(&host, "go");
        let after = events_until_quiet(&host);
        assert_eq!(
            line_with(&after, "late\t"),
            Some("late\ttrue"),
            "the push behind the reload lands on the reloaded generation: {after:?}"
        );
    }

    /// A bad call answers `false` with one line naming the call and
    /// the reason, and nothing raises: the handler runs on to its
    /// print. No event rides a refusal.
    #[test]
    fn a_bad_panel_call_answers_false_with_one_line_and_nothing_raises() {
        let dir = TempDir::new("panels-bad");
        caller(
            &dir,
            "print('bad', d.panels.open('nope'), d.panels.open(7), d.panels.float('Dev'),\n\
             d.panels.dock(), d.panels.open({{}}), d.panels.float('\\xff'))",
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "bad\t"),
            Some("bad\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse"),
            "each bad call answers false, and the handler runs on: {events:?}"
        );
        assert_eq!(
            panel_call_lines(&events),
            vec![
                "dropterm.panels.open dropped: no panel 'nope' stands",
                "dropterm.panels.open rejected: the panel id is of type integer, not string",
                "dropterm.panels.float rejected: the panel id 'Dev' is not a lowercase slug \
                 (letters, digits, hyphens) up to 64 characters",
                "dropterm.panels.dock rejected: the panel id is of type nil, not string",
                "dropterm.panels.open rejected: the panel id is of type table, not string",
                "dropterm.panels.float rejected: the panel id is not UTF-8 text",
            ],
            "one line per refusal, naming the call and the reason: {events:?}"
        );
        assert!(
            panel_verbs_of(&events).is_empty(),
            "no event rides a refusal: {events:?}"
        );
    }

    /// The port reads no ctx tab: a call inside a `slot-event`
    /// handler and inside a panel view's handler rides its event,
    /// where a `send_text` in the same handler drops with its
    /// standing line.
    #[test]
    fn a_panel_call_inside_a_slot_event_handler_and_inside_a_view_s_handler_rides_its_event() {
        let dir = TempDir::new("panels-handlers");
        declared_dev(&dir);
        script(
            &dir,
            "tools.lua",
            &format!(
                "{PORT}\n\
                 d.on('slot-event', function()\n\
                 d.send_text('nope')\n\
                 print('press', d.panels.float('dev'))\n\
                 end)\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'V' }}, function()\n\
                 d.send_text('nope')\n\
                 print('ask', d.panels.dock('dev'))\n\
                 return {{ rows = {{ {{ text = 'row' }} }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "slot-event");
        host.send(HostCommand::PanelAsk {
            token: 7,
            views: vec!["v".to_owned()],
            mirror: serde_json::Value::Null,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::PanelAnswer { token: 7, .. }),
            LONG_WAIT,
        );
        assert_eq!(
            line_with(&events, "press\t"),
            Some("press\ttrue"),
            "the slot-event handler's call answers true: {events:?}"
        );
        assert_eq!(
            line_with(&events, "ask\t"),
            Some("ask\ttrue"),
            "the view handler's call answers true: {events:?}"
        );
        assert_eq!(
            panel_verbs_of(&events),
            vec![
                (PanelCall::Float, "dev".to_owned(), None),
                (PanelCall::Dock, "dev".to_owned(), None),
            ],
            "each call rides its event: {events:?}"
        );
        assert_eq!(
            log_lines(&events)
                .into_iter()
                .filter(|line| bare(line).contains("send_text dropped: no ctx tab"))
                .count(),
            2,
            "the send_text beside each call drops with its standing line: {events:?}"
        );
    }

    // --- the suggestion (panel-verbs, PV3) ---

    /// One Lua value, evaluated on `lua`: the parse's pure pins build
    /// their tables this way, on an interpreter each pin keeps alive
    /// for the value's life.
    fn lua_value(lua: &Lua, text: &str) -> Value {
        lua.load(text).eval().expect("the value evaluates")
    }

    /// The parsed suggestion, or the panic naming what parsed instead.
    fn suggestion_of(parsed: Result<Bounds, String>) -> PanelSuggestion {
        match parsed.expect("a table parses") {
            Bounds::At(suggestion) => suggestion,
            other => panic!("a suggestion, not {other:?}"),
        }
    }

    /// Four numbers parse, integers and fractions alike, whichever
    /// order the script wrote them in.
    #[test]
    fn panel_call_bounds_parse_four_numbers_integers_and_fractions_alike() {
        let lua = Lua::new();
        assert_eq!(
            suggestion_of(parse_panel_bounds(&lua_value(
                &lua,
                "{ x = 40, y = 48, width = 560, height = 320 }"
            ))),
            PanelSuggestion {
                x: 40.,
                y: 48.,
                w: 560.,
                h: 320.
            }
        );
        assert_eq!(
            suggestion_of(parse_panel_bounds(&lua_value(
                &lua,
                "{ x = 40.5, y = 48, width = 560, height = 320.25 }"
            ))),
            PanelSuggestion {
                x: 40.5,
                y: 48.,
                w: 560.,
                h: 320.25
            }
        );
        assert_eq!(
            suggestion_of(parse_panel_bounds(&lua_value(
                &lua,
                "{ height = 2, width = 3, y = 1, x = 0 }"
            ))),
            PanelSuggestion {
                x: 0.,
                y: 1.,
                w: 3.,
                h: 2.
            },
            "matched by name, not by position"
        );
    }

    /// Zero and a size under the minimum parse, and so does a place
    /// past the drop-down's edge: the clamp is the shell's, at paint.
    #[test]
    fn panel_call_bounds_parse_zero_and_a_size_under_the_minimum() {
        let lua = Lua::new();
        assert_eq!(
            suggestion_of(parse_panel_bounds(&lua_value(
                &lua,
                "{ x = -50, y = 0, width = 0, height = 100 }"
            ))),
            PanelSuggestion {
                x: -50.,
                y: 0.,
                w: 0.,
                h: 100.
            }
        );
    }

    /// A table with a missing field, a non-number, a negative size, or
    /// a non-finite number is malformed, and the reason names the
    /// field.
    #[test]
    fn panel_call_bounds_parse_a_malformed_table_names_its_field() {
        let lua = Lua::new();
        for (text, reason) in [
            ("{ x = 40 }", "y is missing"),
            (
                "{ x = 40, y = 48, width = 560, height = nil }",
                "height is missing",
            ),
            (
                "{ x = '40', y = 48, width = 560, height = 320 }",
                "x is of type string, not number",
            ),
            (
                "{ x = true, y = 48, width = 560, height = 320 }",
                "x is of type boolean, not number",
            ),
            (
                "{ x = {}, y = 48, width = 560, height = 320 }",
                "x is of type table, not number",
            ),
            (
                "{ x = 40, y = 48, width = -560, height = 320 }",
                "width is negative",
            ),
            (
                "{ x = 40, y = 48, width = 560, height = -0.5 }",
                "height is negative",
            ),
            (
                "{ x = 0/0, y = 48, width = 560, height = 320 }",
                "x is not finite",
            ),
            (
                "{ x = 40, y = 1/0, width = 560, height = 320 }",
                "y is not finite",
            ),
            (
                "{ x = 40, y = 48, width = -1/0, height = 320 }",
                "width is not finite",
            ),
        ] {
            assert_eq!(
                parse_panel_bounds(&lua_value(&lua, text)),
                Ok(Bounds::Malformed(reason.to_owned())),
                "{text}"
            );
        }
    }

    /// Nil is no suggestion; anything else that is not a table is the
    /// refusal, whose line names the type.
    #[test]
    fn panel_call_bounds_parse_nil_is_no_suggestion_and_a_non_table_is_the_refusal() {
        let lua = Lua::new();
        assert_eq!(parse_panel_bounds(&Value::Nil), Ok(Bounds::None));
        for (text, kind) in [
            ("7", "integer"),
            ("7.5", "number"),
            ("'x'", "string"),
            ("true", "boolean"),
            ("print", "function"),
        ] {
            assert_eq!(
                parse_panel_bounds(&lua_value(&lua, text)),
                Err(format!(
                    "rejected: the bounds are of type {kind}, not table"
                )),
                "{text}"
            );
        }
    }

    /// A good suggestion rides the event with its four numbers; a
    /// second argument that is no table refuses the call at one line
    /// and no event; a malformed table costs one line and the call
    /// goes on `true`, its event carrying no suggestion.
    #[test]
    fn a_panel_call_suggestion_rides_its_event_and_a_bad_one_costs_one_line() {
        let dir = TempDir::new("panel-suggestion");
        declared_dev(&dir);
        caller(
            &dir,
            "print('ride', d.panels.float('dev', { x = 40, y = 48, width = 560, height = 320 }))\n\
             print('refused', d.panels.float('dev', 7), d.panels.open('dev', 'wide'))\n\
             print('malformed', d.panels.open('dev', { x = 40 }), d.panels.dock('dev', { x = 40 }))",
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "ride\t"),
            Some("ride\ttrue"),
            "a good suggestion answers true: {events:?}"
        );
        assert_eq!(
            line_with(&events, "refused\t"),
            Some("refused\tfalse\tfalse"),
            "a second argument that is no table answers false, and the handler runs on: {events:?}"
        );
        assert_eq!(
            line_with(&events, "malformed\t"),
            Some("malformed\ttrue\ttrue"),
            "a malformed table answers true, and `dock` reads one argument: {events:?}"
        );
        assert_eq!(
            panel_verbs_of(&events),
            vec![
                (
                    PanelCall::Float,
                    "dev".to_owned(),
                    Some(PanelSuggestion {
                        x: 40.,
                        y: 48.,
                        w: 560.,
                        h: 320.,
                    }),
                ),
                (PanelCall::Open, "dev".to_owned(), None),
                (PanelCall::Dock, "dev".to_owned(), None),
            ],
            "the refused calls ride no event, the malformed one rides with no suggestion: {events:?}"
        );
        assert_eq!(
            panel_call_lines(&events),
            vec![
                "dropterm.panels.float rejected: the bounds are of type integer, not table",
                "dropterm.panels.open rejected: the bounds are of type string, not table",
                "dropterm.panels.open 'dev': the bounds are malformed (y is missing); the Panel \
                 opens where the cascade puts it",
            ],
            "one line per bad bounds, and none for the good one or for dock's extra argument: {events:?}"
        );
    }

    /// The refusal and the malformed line come after the id's own
    /// refusals: a Panel nothing stands behind is dropped at one line
    /// whatever its bounds say.
    #[test]
    fn a_panel_call_suggestion_never_outspeaks_a_panel_that_does_not_stand() {
        let dir = TempDir::new("panel-suggestion-order");
        caller(
            &dir,
            "print('order', d.panels.float('nope', 7), d.panels.open('nope', { x = 40 }))",
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            line_with(&events, "order\t"),
            Some("order\tfalse\tfalse"),
            "both answer false: {events:?}"
        );
        assert_eq!(
            panel_call_lines(&events),
            vec![
                "dropterm.panels.float dropped: no panel 'nope' stands",
                "dropterm.panels.open dropped: no panel 'nope' stands",
            ],
            "the id's line alone, for either bad bounds: {events:?}"
        );
        assert!(panel_verbs_of(&events).is_empty(), "no event: {events:?}");
    }

    #[test]
    fn settings_ride_the_panel_ask_ctx() {
        let dir = TempDir::new("carry-panel");
        settings_manifest(&dir, r#", "activation": ["on_startup"]"#);
        script(
            &dir,
            "p.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'T' }}, function(ctx)\n\
                   return {{ rows = {{ {{ text = 'panel:' .. tostring(ctx.settings.prefix) }} }} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        sync(&host, "pv");
        host.send(HostCommand::PanelAsk {
            token: 4,
            views: vec!["v".to_owned()],
            mirror: serde_json::Value::Null,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::PanelAnswer { token: 4, .. }),
            LONG_WAIT,
        );
        let answered = events.iter().any(|event| {
            matches!(
                event,
                HostEvent::PanelAnswer { token: 4, values, .. }
                    if values.len() == 1
                        && matches!(
                            &values[0].content,
                            Some(crate::core::slots::PanelContent::Rows { rows })
                                if rows.len() == 1
                                    && matches!(
                                        &rows[0],
                                        crate::core::slots::PanelItem::Row(row)
                                            if row.spans.len() == 1
                                                && row.spans[0].text == "panel:pv"
                                    )
                        )
            )
        });
        assert!(
            answered,
            "the panel ctx carries the view owner's settings: {events:?}"
        );
    }

    // --- the panel field events (panel-controls, CTL3) ---

    /// A log line without the host's `dropterm: plugins: ` prefix.
    fn bare(line: &str) -> &str {
        line.strip_prefix("dropterm: plugins: ").unwrap_or(line)
    }

    /// A plugin registering the `search` view with one field, `q`,
    /// followed by `extra`.
    fn field_view(dir: &TempDir, id: &str, extra: &str) {
        script(
            dir,
            &format!("{id}.lua"),
            &format!(
                "{PORT}\n\
                 d.panel_view('search', {{ container = 'right-rail', title = 'Search' }}, function()\n\
                 return {{ rows = {{ {{ field = 'q', placeholder = 'Filter…' }} }} }}\n\
                 end)\n\
                 {extra}"
            ),
        );
    }

    /// A `slot-event` handler printing one line per event under
    /// `tag`: the payload's sorted keys, then the kind, the element,
    /// the slot, the surface, and the value.
    fn saw_handler(tag: &str) -> String {
        format!(
            "d.on('slot-event', function(p)\n\
             local keys = {{}}\n\
             for key in pairs(p) do keys[#keys + 1] = key end\n\
             table.sort(keys)\n\
             print('{tag}', table.concat(keys, ' '), p.kind, p.element_id, p.slot, p.surface, p.value)\n\
             end)"
        )
    }

    /// The lines one `saw_handler` printed, without the tag.
    fn saw<'a>(lines: &'a [String], tag: &str) -> Vec<&'a str> {
        let tag = format!("{tag}\t");
        lines
            .iter()
            .filter_map(|line| bare(line).strip_prefix(tag.as_str()))
            .collect()
    }

    /// The host over the `owner` plugin, loaded and quiet.
    fn field_host(dir: &TempDir) -> LuaHost {
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        host
    }

    #[test]
    fn a_panel_answer_carries_a_field_row_whole() {
        use crate::core::slots::{PanelContent, PanelField, PanelItem};
        let dir = TempDir::new("panel-field-ask");
        field_view(&dir, "owner", "");
        let host = field_host(&dir);
        host.send(HostCommand::PanelAsk {
            token: 1,
            views: vec!["search".to_owned()],
            mirror: serde_json::Value::Null,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::PanelAnswer { token: 1, .. }),
            LONG_WAIT,
        );
        let Some(HostEvent::PanelAnswer { values, stale, .. }) = events.last() else {
            panic!("the reply lands: {events:?}");
        };
        assert!(!stale);
        assert_eq!(values.len(), 1, "one view asked, one answered");
        assert_eq!(values[0].id, "search");
        assert_eq!(
            values[0].content,
            Some(PanelContent::Rows {
                rows: vec![PanelItem::Field(PanelField {
                    field: "q".to_owned(),
                    placeholder: Some("Filter…".to_owned()),
                    value: None,
                    set: None,
                })]
            }),
            "the field row crosses whole"
        );
    }

    #[test]
    fn a_panel_input_change_reaches_the_owner_with_exactly_five_keys() {
        let dir = TempDir::new("panel-input-keys");
        field_view(&dir, "owner", &saw_handler("owner"));
        let host = field_host(&dir);
        host.panel_input("search", "q", "bra", false);
        let lines = logs_until_quiet(&host);
        assert_eq!(
            saw(&lines, "owner"),
            ["element_id kind slot surface value\tinput:change\tq\tsearch\tpanel\tbra"],
            "a change carries five keys: no request_id, and the text as value: {lines:?}"
        );
    }

    #[test]
    fn a_panel_input_reaches_the_view_owner_alone_and_a_row_press_stays_on_the_bus() {
        let dir = TempDir::new("panel-input-owner");
        field_view(&dir, "owner", &saw_handler("owner"));
        script(
            &dir,
            "quiet.lua",
            &format!("{}\n{}", PORT, saw_handler("quiet")),
        );
        let host = field_host(&dir);

        host.panel_input("search", "q", "bra", false);
        host.panel_input("search", "q", "bra", true);
        let lines = logs_until_quiet(&host);
        assert_eq!(
            saw(&lines, "owner"),
            [
                "element_id kind slot surface value\tinput:change\tq\tsearch\tpanel\tbra",
                "element_id kind slot surface value\tinput:submit\tq\tsearch\tpanel\tbra",
            ],
            "the owner hears the change and the submit"
        );
        assert!(
            saw(&lines, "quiet").is_empty(),
            "the neighbor hears neither: {lines:?}"
        );

        // A row press of the same view is bus-wide: the shell's emit,
        // and both plugins' handlers run.
        host.send(HostCommand::Emit {
            event: slots::SLOT_EVENT.to_owned(),
            payload: serde_json::json!({
                "surface": "panel", "slot": "search", "element_id": "1", "kind": "press",
            }),
        });
        let lines = logs_until_quiet(&host);
        assert_eq!(
            saw(&lines, "owner"),
            ["element_id kind slot surface\tpress\t1\tsearch\tpanel\tnil"],
            "the owner hears the press"
        );
        assert_eq!(
            saw(&lines, "quiet"),
            ["element_id kind slot surface\tpress\t1\tsearch\tpanel\tnil"],
            "and so does the neighbor"
        );
    }

    #[test]
    fn send_text_in_a_panel_input_handler_drops_with_its_line() {
        let dir = TempDir::new("panel-input-send-text");
        field_view(
            &dir,
            "owner",
            "d.on('slot-event', function(p)\n\
             if p.kind == 'input:change' or p.kind == 'input:submit' then d.send_text('typed by a plugin') end\n\
             end)",
        );
        let host = field_host(&dir);
        host.panel_input("search", "q", "ab", false);
        host.panel_input("search", "q", "ab", true);
        let events = events_until_quiet(&host);
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, HostEvent::SendText { .. }))
                .count(),
            0,
            "nothing reaches a pane: {events:?}"
        );
        let drops = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(bare(line)),
                _ => None,
            })
            .filter(|line| *line == "send_text dropped: no ctx tab on this dispatch")
            .count();
        assert_eq!(
            drops, 2,
            "each field dispatch drops its send_text with the standing line: {events:?}"
        );
    }

    #[test]
    fn two_panel_submits_are_two_events_each_with_its_own_text() {
        let dir = TempDir::new("panel-input-submits");
        field_view(&dir, "owner", &saw_handler("owner"));
        let host = field_host(&dir);
        host.panel_input("search", "q", "ab", true);
        host.panel_input("search", "q", "cd", true);
        let lines = logs_until_quiet(&host);
        assert_eq!(
            saw(&lines, "owner"),
            [
                "element_id kind slot surface value\tinput:submit\tq\tsearch\tpanel\tab",
                "element_id kind slot surface value\tinput:submit\tq\tsearch\tpanel\tcd",
            ],
            "two Enters are two submits, never coalesced, each with its own text"
        );
    }

    /// A handler held busy (a wall-clock sleep in a C call, well
    /// under the hard cap) while five changes arrive: it sees the
    /// first text once and the newest once, never the three between;
    /// a submit sent meanwhile carries its own text.
    #[test]
    fn a_burst_of_changes_behind_a_busy_handler_delivers_the_newest_once() {
        let dir = TempDir::new("panel-input-burst");
        field_view(
            &dir,
            "owner",
            "local changes = 0\n\
             d.on('slot-event', function(p)\n\
             if p.kind == 'input:submit' then print('submit ' .. p.value) return end\n\
             if p.kind ~= 'input:change' then return end\n\
             changes = changes + 1\n\
             print('change ' .. p.value)\n\
             if changes == 1 then io.popen('sleep 0.3'):close() end\n\
             end)",
        );
        let host = field_host(&dir);
        host.panel_input("search", "q", "one", false);
        let mut lines = logs_until(&host, |line| bare(line) == "change one", LONG_WAIT);
        assert!(
            lines.iter().any(|line| bare(line) == "change one"),
            "the first change's handler began: {lines:?}"
        );
        for text in ["two", "three", "four"] {
            host.panel_input("search", "q", text, false);
        }
        host.panel_input("search", "q", "submitted", true);
        host.panel_input("search", "q", "five", false);
        // The quiet window (200 ms) is shorter than the handler's
        // sleep, so the drain waits for the burst's last delivery
        // first: the submit queued behind the pending change.
        lines.extend(logs_until(
            &host,
            |line| bare(line) == "submit submitted",
            LONG_WAIT,
        ));
        lines.extend(logs_until_quiet(&host));
        let delivered: Vec<&str> = lines
            .iter()
            .filter_map(|line| bare(line).strip_prefix("change "))
            .collect();
        assert_eq!(
            delivered,
            ["one", "five"],
            "the first once and the newest once, never the three between: {lines:?}"
        );
        let submits: Vec<&str> = lines
            .iter()
            .filter_map(|line| bare(line).strip_prefix("submit "))
            .collect();
        assert_eq!(
            submits,
            ["submitted"],
            "the submit carries its own text, not the change queued around it"
        );
        assert!(
            !lines
                .iter()
                .any(|line| bare(line).contains("had no change queued")),
            "one wake per field stood queued, so no wake found the slot empty: {lines:?}"
        );
    }

    #[test]
    fn a_panel_input_on_a_gone_view_costs_one_line() {
        let dir = TempDir::new("panel-input-gone");
        field_view(&dir, "owner", &saw_handler("owner"));
        let host = field_host(&dir);
        host.panel_input("gone", "q", "x", true);
        host.panel_input("gone", "q", "y", false);
        let lines = logs_until_quiet(&host);
        assert_eq!(
            lines,
            [
                "dropterm: plugins: panel input on view 'gone' reached nobody: the view is not registered".to_owned(),
                "dropterm: plugins: panel input on view 'gone' reached nobody: the view is not registered".to_owned(),
            ],
            "one line each, and no handler runs"
        );
    }

    #[test]
    fn a_panel_input_in_a_reload_burst_is_served_on_the_reloaded_generation() {
        let dir = TempDir::new("panel-input-reload");
        field_view(
            &dir,
            "owner",
            "d.on('slot-event', function() print('generation one') end)",
        );
        let host = field_host(&dir);
        field_view(
            &dir,
            "owner",
            "d.on('slot-event', function() print('generation two') end)",
        );
        host.send(HostCommand::Reload);
        host.panel_input("search", "q", "x", true);
        let mut lines = logs_until(&host, |line| bare(line) == "generation two", LONG_WAIT);
        lines.extend(logs_until_quiet(&host));
        let generations: Vec<&str> = lines
            .iter()
            .filter_map(|line| bare(line).strip_prefix("generation "))
            .collect();
        assert_eq!(
            generations,
            ["two"],
            "held across the reload, served once on the reloaded generation: {lines:?}"
        );
    }

    #[test]
    fn a_panel_input_as_the_first_command_spawns_the_host() {
        let dir = TempDir::new("panel-input-first");
        field_view(&dir, "owner", &saw_handler("owner"));
        let host = LuaHost::new(&dir.0);
        assert!(!host.spawned(), "nothing spawned before a command");
        host.panel_input("search", "q", "x", true);
        assert!(host.spawned(), "the first command materialized the host");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            saw(&lines, "owner"),
            ["element_id kind slot surface value\tinput:submit\tq\tsearch\tpanel\tx"],
            "the lazy load ran, and the submit reached the owner"
        );
    }
    // --- the panel-controls walk fixture (the chunk's Checkpoint CTL-C) ---

    /// The walk fixture's manifest, as its two files are handed to
    /// the owner.
    const WALK_MANIFEST: &str =
        "{\n  \"name\": \"Fields walk\",\n  \"activation\": [\"on_startup\"]\n}\n";

    /// The walk fixture's script, as it is handed to the owner.
    const WALK_SCRIPT: &str = r"local d = require('dropterm')

local items = { 'alpha', 'bravo', 'charlie', 'delta' }
local query, set = '', 0

d.panel_view('search', { container = 'right-rail', title = 'Search' },
  function()
    local rows = {
      { field = 'q', placeholder = 'Filter…', value = query, set = set },
      { field = 'go', placeholder = 'Jump to a number' },
    }
    for i, item in ipairs(items) do
      if item:sub(1, #query) == query then
        rows[#rows + 1] = { text = item, id = i }
      end
    end
    return { rows = rows }
  end)

d.on('slot-event', function(p)
  if p.slot ~= 'search' then return end
  if p.kind == 'input:change' and p.element_id == 'q' then
    query = p.value
    print('change', p.value)
    d.emit('status-refresh')
  elseif p.kind == 'input:submit' then
    print('submit', p.element_id, p.value)
  elseif p.kind == 'press' then
    print('pick', items[tonumber(p.element_id)])
  end
end)
";

    /// What the walk fixture's view answered to ask `token`, one
    /// line per entry: `field <id> value=<v> set=<s>` or
    /// `row <text> id=<n>`.
    fn walk_rows(host: &LuaHost, token: u64) -> Vec<String> {
        use crate::core::slots::{PanelContent, PanelItem};
        let answer = events_until(
            host,
            |event| matches!(event, HostEvent::PanelAnswer { token: asked, .. } if *asked == token),
            LONG_WAIT,
        );
        let Some(HostEvent::PanelAnswer { values, .. }) = answer.last() else {
            panic!("ask {token} answers: {answer:?}");
        };
        let Some(content) = &values[0].content else {
            panic!("the view answers: {values:?}");
        };
        let PanelContent::Rows { rows } = content else {
            panic!("a rows answer: {content:?}");
        };
        rows.iter()
            .map(|item| match item {
                PanelItem::Field(field) => format!(
                    "field {} value={:?} set={:?}",
                    field.field, field.value, field.set
                ),
                PanelItem::Row(row) => format!("row {} id={:?}", row.spans[0].text, row.id),
                PanelItem::Chip(chip) => format!("chip {}", chip.chip),
            })
            .collect()
    }

    /// What the fixture printed, in order: the lines starting with
    /// `prefix`, the host's prefix stripped.
    fn walk_prints<'a>(lines: impl IntoIterator<Item = &'a str>, prefix: &str) -> Vec<&'a str> {
        lines
            .into_iter()
            .filter(|line| line.starts_with(prefix))
            .collect()
    }

    /// Log lines without the host's prefix.
    fn bare_lines<'a>(lines: impl IntoIterator<Item = &'a String>) -> Vec<&'a str> {
        lines.into_iter().map(|line| bare(line)).collect()
    }

    /// Write the walk fixture under `fields-walk`, `script` being the
    /// script or its CTL-w3 edit.
    fn write_walk_fixture(dir: &TempDir, script: &str) {
        let plugin = dir.join("fields-walk");
        fs::create_dir_all(&plugin).expect("the plugin dir");
        fs::write(plugin.join("plugin.json"), WALK_MANIFEST).expect("the manifest writes");
        fs::write(plugin.join("plugin.lua"), script).expect("the script writes");
    }

    /// The walk fixture, driven as the shell drives it: what
    /// docs/docs/testing.md's rows CTL-w1 and CTL-w3 expect of the script
    /// side, and the row press that must stay bus-wide.
    #[test]
    fn the_walk_fixture_filters_submits_and_still_presses() {
        let dir = TempDir::new("fields-walk");
        write_walk_fixture(&dir, WALK_SCRIPT);
        // A neighbor on the bus: the row press must reach it too.
        script(
            &dir,
            "quiet.lua",
            &format!("{PORT}\n{}", saw_handler("quiet")),
        );
        let host = field_host(&dir);
        let ask = |host: &LuaHost, token: u64| {
            host.send(HostCommand::PanelAsk {
                token,
                views: vec!["search".to_owned()],
                mirror: serde_json::Value::Null,
            });
        };

        // CTL-w1: the first ask answers two field rows and the four
        // item rows.
        ask(&host, 1);
        assert_eq!(
            walk_rows(&host, 1),
            [
                "field q value=Some(\"\") set=Some(0)".to_owned(),
                "field go value=None set=None".to_owned(),
                "row alpha id=Some(1)".to_owned(),
                "row bravo id=Some(2)".to_owned(),
                "row charlie id=Some(3)".to_owned(),
                "row delta id=Some(4)".to_owned(),
            ],
        );

        // CTL-w1: a change reaches the owner once and pulls a refresh;
        // the next ask answers bravo alone, with its id.
        host.panel_input("search", "q", "br", false);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::SegmentsDirty),
            LONG_WAIT,
        );
        assert_eq!(
            walk_prints(bare_lines(log_lines(&events)), "change\t"),
            ["change\tbr"],
            "once, and the refresh follows: {events:?}"
        );
        ask(&host, 2);
        assert_eq!(
            walk_rows(&host, 2),
            [
                "field q value=Some(\"br\") set=Some(0)".to_owned(),
                "field go value=None set=None".to_owned(),
                "row bravo id=Some(2)".to_owned(),
            ],
        );

        // CTL-w1: a submit carries the field's text; the second field
        // submits on its own.
        host.panel_input("search", "q", "bra", true);
        host.panel_input("search", "go", "7", true);
        let lines = logs_until_quiet(&host);
        assert_eq!(
            walk_prints(bare_lines(&lines), "submit\t"),
            ["submit\tq\tbra", "submit\tgo\t7"],
            "{lines:?}"
        );

        // Rows stay the buttons: a row press still crosses the bus to
        // every plugin.
        host.send(HostCommand::Emit {
            event: slots::SLOT_EVENT.to_owned(),
            payload: serde_json::json!({
                "surface": "panel", "slot": "search", "element_id": "2", "kind": "press",
            }),
        });
        let lines = logs_until_quiet(&host);
        assert_eq!(
            walk_prints(bare_lines(&lines), "pick\t"),
            ["pick\tbravo"],
            "{lines:?}"
        );
        assert_eq!(
            saw(&lines, "quiet"),
            ["element_id kind slot surface\tpress\t2\tsearch\tpanel\tnil"],
            "the neighbor hears the press too"
        );

        // CTL-w3: the edit its row names, `local query, set = 'cha',
        // 1`, saved: the reloaded script answers the set text under a
        // changed set, and charlie alone.
        let edited =
            WALK_SCRIPT.replacen("local query, set = '', 0", "local query, set = 'cha', 1", 1);
        assert_ne!(edited, WALK_SCRIPT, "the row's edit lands in the fixture");
        write_walk_fixture(&dir, &edited);
        host.send(HostCommand::Reload);
        let _ = events_until(
            &host,
            |event| matches!(event, HostEvent::PanelViewsSync { .. }),
            LONG_WAIT,
        );
        ask(&host, 3);
        assert_eq!(
            walk_rows(&host, 3),
            [
                "field q value=Some(\"cha\") set=Some(1)".to_owned(),
                "field go value=None set=None".to_owned(),
                "row charlie id=Some(3)".to_owned(),
            ],
        );

        // CTL-w3: typing `r` reaches the owner, which keeps `char` as
        // the query: charlie still lists, under the same set.
        host.panel_input("search", "q", "char", false);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::SegmentsDirty),
            LONG_WAIT,
        );
        assert_eq!(
            walk_prints(bare_lines(log_lines(&events)), "change\t"),
            ["change\tchar"],
            "{events:?}"
        );
        ask(&host, 4);
        assert_eq!(
            walk_rows(&host, 4),
            [
                "field q value=Some(\"char\") set=Some(1)".to_owned(),
                "field go value=None set=None".to_owned(),
                "row charlie id=Some(3)".to_owned(),
            ],
            "the handler keeps the typed text as the query, and the set stands"
        );
    }

    // --- output channels (output-channels spec, OC1) ---

    /// The channel opens the events carry, in arrival order: the
    /// (plugin, name) pair off every `OutputOpen`.
    fn output_opens(events: &[HostEvent]) -> Vec<(String, String)> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::OutputOpen { plugin, name, .. } => Some((plugin.clone(), name.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_load_time_output_opens_one_channel_under_the_loading_plugin() {
        let dir = TempDir::new("output-load");
        script(
            &dir,
            "toolkit.lua",
            &format!("{PORT}\nassert(d.output('build') ~= nil, 'a handle comes back')"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            output_opens(&events),
            vec![("toolkit".to_owned(), "build".to_owned())],
            "one call, one open, under the script's own plugin id: {events:?}"
        );
    }

    #[test]
    fn an_output_inside_a_command_handler_opens_under_that_plugin() {
        let dir = TempDir::new("output-command");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('deploy', 'Deploy', function() d.output('deploy-log') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "deploy".to_owned(),
            tab: 1,
        });
        let events = events_until_quiet(&host);
        assert_eq!(
            output_opens(&events),
            vec![("toolkit".to_owned(), "deploy-log".to_owned())],
            "the command's handler opens under the plugin that registered it: {events:?}"
        );
    }

    #[test]
    fn an_output_inside_an_event_handler_opens_under_that_plugin() {
        let dir = TempDir::new("output-event");
        script(
            &dir,
            "toolkit.lua",
            &format!("{PORT}\nd.on('ping', function() d.output('event-log') end)"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "ping");
        let events = events_until_quiet(&host);
        assert_eq!(
            output_opens(&events),
            vec![("toolkit".to_owned(), "event-log".to_owned())],
            "the event's handler opens under the plugin that registered it: {events:?}"
        );
    }

    #[test]
    fn an_output_inside_the_tab_title_provider_opens_under_that_plugin() {
        let dir = TempDir::new("output-titles");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.tab_title(function()\n\
                   d.output('title-log')\n\
                   return 'a title'\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::QueryTabTitles {
            token: 1,
            tabs: vec![TabTitleAsk {
                tab: 1,
                title: String::new(),
                cwd: None,
                profile: None,
            }],
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
            LONG_WAIT,
        );
        assert_eq!(
            output_opens(&events),
            vec![("toolkit".to_owned(), "title-log".to_owned())],
            "the provider opens under the plugin that took the seat: {events:?}"
        );
    }

    #[test]
    fn an_output_inside_a_panel_view_opens_under_that_plugin() {
        let dir = TempDir::new("output-view");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function()\n\
                   d.output('view-log')\n\
                   return {{ rows = {{}} }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::PanelAsk {
            token: 1,
            views: vec!["tasks".to_owned()],
            mirror: serde_json::Value::Null,
        });
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::PanelAnswer { token: 1, .. }),
            LONG_WAIT,
        );
        assert_eq!(
            output_opens(&events),
            vec![("toolkit".to_owned(), "view-log".to_owned())],
            "the view's handler opens under the plugin that registered it: {events:?}"
        );
    }

    /// The nested-emit pin (output-channels spec): the owner follows
    /// the handler, never the dispatch. `a`'s command handler emits to
    /// `b`; `b` opens its channel, then `a` opens its own — each
    /// under its own plugin id, in call order.
    #[test]
    fn a_nested_emit_leaves_the_enclosing_plugins_owner_on_the_frame() {
        let dir = TempDir::new("output-nested");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.command('go', 'Go', function()\n\
                   d.emit('cross', {{}})\n\
                   d.output('a-log')\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!("{PORT}\nd.on('cross', function() d.output('b-log') end)"),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "go".to_owned(),
            tab: 1,
        });
        let events = events_until_quiet(&host);
        assert_eq!(
            output_opens(&events),
            vec![
                ("b".to_owned(), "b-log".to_owned()),
                ("a".to_owned(), "a-log".to_owned())
            ],
            "b's handler opens under b, and a's later call finds a again: {events:?}"
        );
    }

    /// The restore holds on the raising path too: a nested handler
    /// that raises must not leave its owner on the frame.
    #[test]
    fn a_raising_nested_handler_still_restores_the_enclosing_owner() {
        let dir = TempDir::new("output-nested-raise");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.command('go', 'Go', function()\n\
                   d.emit('cross', {{}})\n\
                   d.output('a-log')\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!("{PORT}\nd.on('cross', function() error('boom') end)"),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "go".to_owned(),
            tab: 1,
        });
        let events = events_until_quiet(&host);
        assert_eq!(
            output_opens(&events),
            vec![("a".to_owned(), "a-log".to_owned())],
            "the raise path restores too — a's call still opens under a: {events:?}"
        );
    }

    #[test]
    fn bad_channel_names_cost_one_line_each_and_open_nothing() {
        let dir = TempDir::new("output-bad-name");
        let overlong = "x".repeat(MAX_COMMAND_NAME_LEN + 1);
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 assert(d.output('Build') == nil, 'an uppercase name is not a slug')\n\
                 assert(d.output('') == nil, 'the empty name is not a slug')\n\
                 assert(d.output({{}}) == nil, 'a table is not a name')\n\
                 assert(d.output('\\xff') == nil, 'a byte string is not text')\n\
                 assert(d.output('{overlong}') == nil, 'an overlong name is not a slug')\n\
                 d.output('good')"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            output_opens(&events),
            vec![("toolkit".to_owned(), "good".to_owned())],
            "only the slug opens: {events:?}"
        );
        let lines: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect();
        for shape in [
            "output channel 'Build' rejected".to_owned(),
            "output channel '' rejected".to_owned(),
            "output channel rejected: the name is a table".to_owned(),
            "output channel rejected: the name is not UTF-8 text".to_owned(),
            format!("output channel '{overlong}' rejected"),
        ] {
            assert_eq!(
                lines.iter().filter(|line| line.contains(&shape)).count(),
                1,
                "'{shape}' costs exactly one line: {lines:?}"
            );
        }
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("output channel"))
                .count(),
            5,
            "five bad names, five lines, nothing else: {lines:?}"
        );
    }

    /// A call with no plugin on the frame — a handler whose entry no
    /// scan stamped — costs one line and opens nothing.
    #[test]
    fn an_output_with_no_owner_on_the_frame_drops_with_one_line() {
        let (events_tx, events_rx) = mpsc::channel();
        let frame = Rc::new(TimeoutFrame::new());
        let current_plugin = Rc::new(std::cell::RefCell::new(None));
        let settings: SharedSettings = Rc::new(std::cell::RefCell::new(StoreValues::new()));
        let manifests: SharedManifests = Rc::new(std::cell::RefCell::new(Vec::new()));
        let state: SharedState = Rc::new(std::cell::RefCell::new(ResidentState::default()));
        let tabs: SharedTabs = Rc::new(std::cell::RefCell::new(Vec::new()));
        let panels: SharedPanels = Rc::new(std::cell::RefCell::new(Vec::new()));
        let tab_scopes: SharedTabScopes = Rc::new(std::cell::RefCell::new(TabScopes::new()));
        let Some(generation) = Generation::build(
            &events_tx,
            &frame,
            &current_plugin,
            &settings,
            &manifests,
            &state,
            &tabs,
            &panels,
            &tab_scopes,
        ) else {
            panic!("the port installs");
        };
        frame.begin(true, format_args!("a bare unit"));
        generation
            .lua
            .load("local d = require('dropterm')\nassert(d.output('build') == nil)")
            .set_name("bare")
            .exec()
            .expect("the ownerless call returns nil instead of raising");
        drop(generation);
        drop(events_tx);
        let events: Vec<HostEvent> = events_rx.try_iter().collect();
        assert!(
            output_opens(&events).is_empty(),
            "no owner on the frame, no open: {events:?}"
        );
        let lines: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("output channel 'build' dropped: no plugin owns"))
                .count(),
            1,
            "the ownerless call costs exactly one line: {lines:?}"
        );
    }

    // --- the channel handle: line and clear (output-channels spec, OC2) ---

    /// The channel traffic the events carry, in arrival order: one
    /// `line <name>: <text>` or `clear <name>` per event.
    fn output_trace(events: &[HostEvent]) -> Vec<String> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::OutputLine { name, text, .. } => Some(format!("line {name}: {text}")),
                HostEvent::OutputClear { name, .. } => Some(format!("clear {name}")),
                _ => None,
            })
            .collect()
    }

    /// The (plugin, name) identity of every line and clear event, in
    /// arrival order.
    fn output_identities(events: &[HostEvent]) -> Vec<(String, String)> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::OutputLine { plugin, name, .. }
                | HostEvent::OutputClear { plugin, name } => Some((plugin.clone(), name.clone())),
                _ => None,
            })
            .collect()
    }

    /// The log lines the events carry.
    fn log_lines(events: &[HostEvent]) -> Vec<&String> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn line_takes_a_string_verbatim_and_a_number_as_tostring_does() {
        let dir = TempDir::new("output-line");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line('x')\n\
                 build:line(42)\n\
                 build:line(12.0)\n\
                 build:line(1 / 3)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            output_trace(&events),
            vec![
                "line build: x".to_owned(),
                "line build: 42".to_owned(),
                "line build: 12.0".to_owned(),
                "line build: 0.33333333333333".to_owned(),
            ],
            "a string verbatim, a number as Lua's own tostring renders it, in call order: {events:?}"
        );
    }

    /// The byte cap: a line is cut at [`MAX_LINE_BYTES`] on its
    /// character boundary, and each cut costs one line naming the
    /// channel. A line at the cap passes whole and costs nothing.
    #[test]
    fn a_line_past_the_byte_cap_is_cut_on_its_character_boundary_with_one_line() {
        let dir = TempDir::new("output-line-cap");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line(string.rep('a', 5000))\n\
                 build:line(string.rep('b', 4096))\n\
                 build:line(string.rep('c', 4095) .. 'é' .. 'd')\n\
                 build:line(string.rep('e', 4094) .. 'é' .. 'f')\n\
                 build:line(string.rep('g', 4093) .. '\\u{{1F600}}')"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let trace = output_trace(&events);
        assert_eq!(
            trace,
            vec![
                format!("line build: {}", "a".repeat(MAX_LINE_BYTES)),
                format!("line build: {}", "b".repeat(MAX_LINE_BYTES)),
                format!("line build: {}", "c".repeat(MAX_LINE_BYTES - 1)),
                format!("line build: {}é", "e".repeat(MAX_LINE_BYTES - 2)),
                format!("line build: {}", "g".repeat(MAX_LINE_BYTES - 3)),
            ],
            "cut at the cap, never inside a character: a straddling character leaves whole: {events:?}"
        );
        let lines = log_lines(&events);
        let cuts: Vec<&&String> = lines
            .iter()
            .filter(|line| line.contains("was cut"))
            .collect();
        assert_eq!(
            cuts.len(),
            4,
            "each cut costs exactly one line; the line exactly at the cap costs none: {lines:?}"
        );
        assert!(
            cuts.iter()
                .all(|line| line.contains("output channel 'build'")),
            "every cut line names the channel: {lines:?}"
        );
    }

    #[test]
    fn a_line_that_is_neither_a_string_nor_a_number_costs_one_line_and_no_event() {
        let dir = TempDir::new("output-line-bad");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line({{}})\n\
                 build:line(nil)\n\
                 build:line(true)\n\
                 build:line(function() end)\n\
                 build:line('\\xff')\n\
                 build:line('after')"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            output_trace(&events),
            vec!["line build: after".to_owned()],
            "only the string lands, and the handler runs on past every drop: {events:?}"
        );
        let lines = log_lines(&events);
        for shape in [
            "the line is a table",
            "the line is a nil",
            "the line is a boolean",
            "the line is a function",
            "the line is not UTF-8 text",
        ] {
            assert_eq!(
                lines.iter().filter(|line| line.contains(shape)).count(),
                1,
                "'{shape}' costs exactly one line: {lines:?}"
            );
        }
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("output channel 'build'"))
                .count(),
            5,
            "five dropped lines, five lines in the log, nothing else: {lines:?}"
        );
    }

    #[test]
    fn clear_yields_one_clear_event_and_the_channel_takes_lines_after_it() {
        let dir = TempDir::new("output-clear");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line('one')\n\
                 build:clear()\n\
                 build:line('two')\n\
                 local deploy = d.output('deploy')\n\
                 deploy:line('three')\n\
                 deploy:clear()"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            output_trace(&events),
            vec![
                "line build: one".to_owned(),
                "clear build".to_owned(),
                "line build: two".to_owned(),
                "line deploy: three".to_owned(),
                "clear deploy".to_owned(),
            ],
            "one clear per call, for its own channel only, in call order: {events:?}"
        );
    }

    /// The handle's identity is fixed at the open: a second handle to
    /// the same channel sends to the same (plugin, name), and another
    /// plugin's same-named channel is another identity.
    #[test]
    fn two_handles_to_one_channel_and_two_plugins_to_one_name_keep_their_identities() {
        let dir = TempDir::new("output-handles");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line('first')\n\
                 d.output('build'):line('second')\n\
                 d.output('build'):clear()"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!("{PORT}\nd.output('build'):line('b wrote this')"),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        assert_eq!(
            output_identities(&events),
            vec![
                ("a".to_owned(), "build".to_owned()),
                ("a".to_owned(), "build".to_owned()),
                ("a".to_owned(), "build".to_owned()),
                ("b".to_owned(), "build".to_owned()),
            ],
            "every handle the factory returns speaks for the channel it was opened for: {events:?}"
        );
    }

    // --- state: the resident store and `get` (plugin-storage spec, STO2) ---

    /// A scratch root's `plugins/` as the host's plugins dir, so the
    /// state file the host derives — the plugins dir's parent's
    /// `plugins-state.json` — lands inside the scratch and goes with
    /// it. The flat fixtures elsewhere put the plugins dir at the
    /// scratch root, whose parent is the shared temp dir; they never
    /// call `set`, so nothing ever lands there.
    fn state_plugins(root: &TempDir) -> PathBuf {
        let plugins = root.join("plugins");
        fs::create_dir_all(&plugins).expect("create the plugins dir");
        plugins
    }

    /// The state file a host over [`state_plugins`] reads and writes.
    fn state_file(root: &TempDir) -> PathBuf {
        root.join(plugins_manifest::STATE_FILE_NAME)
    }

    /// Write one fixture script into a plugins dir the caller built
    /// ([`state_plugins`]), the dir-per-plugin layout.
    fn script_in(plugins: &Path, name: &str, text: &str) {
        let id = name.strip_suffix(".lua").unwrap_or(name);
        let plugin_dir = plugins.join(id);
        fs::create_dir_all(&plugin_dir).expect("create plugin dir");
        fs::write(plugin_dir.join(SCRIPT_FILE_NAME), text).expect("write fixture script");
    }

    /// What the scripts printed, in order: the log lines carrying a
    /// tab (`print` joins its arguments with tabs; the host's own
    /// lines never carry one), without the `dropterm: plugins:` prefix.
    fn prints(lines: &[String]) -> Vec<String> {
        lines
            .iter()
            .filter(|line| line.contains('\t'))
            .map(|line| {
                line.strip_prefix("dropterm: plugins: ")
                    .unwrap_or(line)
                    .to_owned()
            })
            .collect()
    }

    /// Run one registered script command.
    fn run(host: &LuaHost, name: &str) {
        host.send(HostCommand::RunCommand {
            name: name.to_owned(),
            tab: 1,
        });
    }

    /// Seed a fixture's state file with one plugin's keys.
    fn seed_state(root: &TempDir, plugin: &str, rows: &[(&str, serde_json::Value)]) {
        plugins_manifest::write_state(&state_file(root), &state_of(plugin, rows))
            .expect("seed the state file");
    }

    #[test]
    fn state_get_hands_back_what_the_file_holds_at_launch() {
        let root = TempDir::new("state-get");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "counter.lua",
            &format!(
                "{PORT}\n\
                 d.command('show', 'Show the stored values', function()\n\
                   local s = d.state\n\
                   print('runs', s.get('runs'))\n\
                   print('ratio', s.get('ratio'))\n\
                   print('whole', s.get('whole'))\n\
                   print('ok', s.get('ok'))\n\
                   print('name', s.get('name'))\n\
                   local tags = s.get('tags')\n\
                   print('tags', #tags, tags[1], tags[2])\n\
                   local last = s.get('last-run')\n\
                   print('last-run', last.at, last.ok)\n\
                   print('nothing', next(s.get('nothing')))\n\
                   print('empty list', #s.get('empty-list'))\n\
                   print('never set', s.get('never-set'))\n\
                 end)"
            ),
        );
        seed_state(
            &root,
            "counter",
            &[
                ("runs", serde_json::json!(4)),
                ("ratio", serde_json::json!(2.5)),
                ("whole", serde_json::json!(3.0)),
                ("ok", serde_json::json!(true)),
                ("name", serde_json::json!("x")),
                ("tags", serde_json::json!(["a", 1])),
                (
                    "last-run",
                    serde_json::json!({ "at": 1_735_000_000_i64, "ok": true }),
                ),
                ("nothing", serde_json::json!({})),
                ("empty-list", serde_json::json!([])),
            ],
        );

        let host = LuaHost::new(&plugins);
        run(&host, "show");
        let lines = prints(&logs_until_quiet(&host));
        assert_eq!(
            lines,
            [
                "runs\t4",
                "ratio\t2.5",
                "whole\t3.0",
                "ok\ttrue",
                "name\tx",
                "tags\t2\ta\t1",
                "last-run\t1735000000\ttrue",
                "nothing\tnil",
                "empty list\t0",
                "never set\tnil",
            ]
            .map(str::to_owned),
            "every storable type comes back as itself; an integer stays an integer and a whole float stays a float: {lines:?}"
        );
    }

    #[test]
    fn a_malformed_state_file_costs_its_lines_once_per_host_thread() {
        let root = TempDir::new("state-malformed");
        let plugins = state_plugins(&root);
        script_in(&plugins, "quiet.lua", &format!("{PORT}\nprint('loaded')"));
        fs::write(state_file(&root), "{").expect("a malformed state file");

        let host = LuaHost::new(&plugins);
        emit(&host, "wake");
        // A reload rebuilds the interpreter; the resident store is
        // loaded once, before the first generation.
        host.send(HostCommand::Reload);
        let lines = logs_until_quiet(&host);
        let state_lines: Vec<&String> = lines
            .iter()
            .filter(|line| line.contains("plugins-state.json"))
            .collect();
        assert_eq!(
            state_lines.len(),
            1,
            "the load's line is sent out once, not once per generation: {lines:?}"
        );
        assert!(
            state_lines[0].starts_with("dropterm: plugins: plugins-state.json is not valid JSON: "),
            "the line names the file: {state_lines:?}"
        );
    }

    #[test]
    fn a_table_handed_back_by_state_get_is_a_copy() {
        let root = TempDir::new("state-copy");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('show', 'Show the tags', function()\n\
                   local s = d.state\n\
                   local first = s.get('tags')\n\
                   first[1] = 'changed'\n\
                   print('after the change', s.get('tags')[1])\n\
                   print('a fresh table each call', first ~= s.get('tags'))\n\
                 end)"
            ),
        );
        seed_state(&root, "toolkit", &[("tags", serde_json::json!(["a", 1]))]);

        let host = LuaHost::new(&plugins);
        run(&host, "show");
        let lines = prints(&logs_until_quiet(&host));
        assert_eq!(
            lines,
            ["after the change\ta", "a fresh table each call\ttrue"].map(str::to_owned),
            "a got table is the plugin's own copy: the store only moves through set: {lines:?}"
        );
    }

    /// A call with no plugin on the frame — a handler whose entry no
    /// scan stamped — costs one line and reads nil.
    #[test]
    fn state_calls_with_no_owner_on_the_frame_drop_with_one_line() {
        let (events_tx, events_rx) = mpsc::channel();
        let frame = Rc::new(TimeoutFrame::new());
        let current_plugin = Rc::new(std::cell::RefCell::new(None));
        let settings: SharedSettings = Rc::new(std::cell::RefCell::new(StoreValues::new()));
        let manifests: SharedManifests = Rc::new(std::cell::RefCell::new(Vec::new()));
        let state: SharedState = Rc::new(std::cell::RefCell::new(ResidentState::default()));
        let tabs: SharedTabs = Rc::new(std::cell::RefCell::new(Vec::new()));
        let panels: SharedPanels = Rc::new(std::cell::RefCell::new(Vec::new()));
        let tab_scopes: SharedTabScopes = Rc::new(std::cell::RefCell::new(TabScopes::new()));
        let Some(generation) = Generation::build(
            &events_tx,
            &frame,
            &current_plugin,
            &settings,
            &manifests,
            &state,
            &tabs,
            &panels,
            &tab_scopes,
        ) else {
            panic!("the port installs");
        };
        frame.begin(true, format_args!("a bare unit"));
        generation
            .lua
            .load(
                "local d = require('dropterm')\n\
                 assert(d.state.get('k') == nil)\n\
                 d.state.set('k', 1)\n\
                 d.state.set('k', nil)",
            )
            .set_name("bare")
            .exec()
            .expect("the ownerless calls return instead of raising");
        drop(generation);
        drop(events_tx);
        let events: Vec<HostEvent> = events_rx.try_iter().collect();
        let lines: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(line),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("state get dropped: no plugin owns this call"))
                .count(),
            1,
            "the ownerless read costs exactly one line: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("state set dropped: no plugin owns this call"))
                .count(),
            2,
            "each ownerless write costs exactly one line: {lines:?}"
        );
        assert!(
            state.borrow().values.is_empty(),
            "no owner on the frame, nothing written"
        );
    }

    // --- the serde bridge's own rules (plugin-storage spec, STO2) ---

    /// What the serde bridge makes of a Lua chunk's return value —
    /// the list the state docs are written from: the JSON when it
    /// converts, the error's text when it refuses.
    fn bridge_json(chunk: &str) -> Result<serde_json::Value, String> {
        let lua = Lua::new();
        let value: Value = lua.load(chunk).eval().expect("the chunk returns a value");
        lua.from_value::<serde_json::Value>(value)
            .map_err(|err| err.to_string())
    }

    #[test]
    fn the_bridge_converts_the_storable_shapes() {
        for (chunk, expected) in [
            ("return true", serde_json::json!(true)),
            ("return false", serde_json::json!(false)),
            ("return 7", serde_json::json!(7)),
            ("return math.maxinteger", serde_json::json!(i64::MAX)),
            ("return math.mininteger", serde_json::json!(i64::MIN)),
            ("return 2.5", serde_json::json!(2.5)),
            ("return 3.0", serde_json::json!(3.0)),
            ("return 'text'", serde_json::json!("text")),
            ("return {}", serde_json::json!({})),
            ("return {1, 2, 'x'}", serde_json::json!([1, 2, "x"])),
            (
                "return {a = 1, b = 'x'}",
                serde_json::json!({ "a": 1, "b": "x" }),
            ),
            (
                "return {list = {1, {deep = true}}, empty = {}, nothing = false}",
                serde_json::json!({ "list": [1, { "deep": true }], "empty": {}, "nothing": false }),
            ),
            (
                "local shared = {1}; return {shared, shared}",
                serde_json::json!([[1], [1]]),
            ),
            (
                "return '\\u{1F600}\\n\"q\"'",
                serde_json::json!("\u{1F600}\n\"q\""),
            ),
        ] {
            assert_eq!(bridge_json(chunk), Ok(expected), "{chunk}");
        }
    }

    #[test]
    fn the_bridge_mangles_the_two_shapes_the_port_refuses_itself() {
        // A table with a border encodes as an array of that length,
        // and its keyed part leaves without a word.
        assert_eq!(bridge_json("return {1, x = 2}"), Ok(serde_json::json!([1])));
        assert_eq!(
            bridge_json("return {[0] = 'z', [1] = 'a'}"),
            Ok(serde_json::json!(["a"]))
        );
        // A number that is not finite reaches serde_json's visitor,
        // which reads it as null.
        assert_eq!(bridge_json("return 0/0"), Ok(serde_json::Value::Null));
        assert_eq!(bridge_json("return 1/0"), Ok(serde_json::Value::Null));
        assert_eq!(bridge_json("return -1/0"), Ok(serde_json::Value::Null));
        assert_eq!(
            bridge_json("return {ratio = 0/0}"),
            Ok(serde_json::json!({ "ratio": null }))
        );
        // A nil at the top of the value reads the same way: why `set`
        // deletes on nil before any conversion.
        assert_eq!(bridge_json("return nil"), Ok(serde_json::Value::Null));
    }

    #[test]
    fn the_bridge_refuses_what_json_cannot_carry() {
        for (chunk, words) in [
            ("return function() end", "unsupported value type `function`"),
            (
                "return {fn = function() end}",
                "unsupported value type `function`",
            ),
            (
                "return coroutine.create(function() end)",
                "unsupported value type `thread`",
            ),
            (
                "local cyclic = {}; cyclic.self = cyclic; return cyclic",
                "recursive table detected",
            ),
            ("return '\\xff'", "byte array"),
            ("return {['\\xff'] = 1}", "byte array"),
            ("return {[3] = 'c'}", "integer `3`"),
            ("return {[true] = 1}", "boolean `true`"),
        ] {
            let refused = bridge_json(chunk).expect_err("the bridge refuses it");
            assert!(refused.contains(words), "{chunk}: {refused}");
        }
    }

    #[test]
    fn the_bridge_caps_nesting_at_128_tables() {
        let nested =
            |depth: usize| format!("local t = 0; for i = 1, {depth} do t = {{t}} end; return t");
        let deepest = bridge_json(&nested(128)).expect("128 tables deep converts");
        let mut depth = 0;
        let mut value = &deepest;
        while let Some(inner) = value.as_array().and_then(|items| items.first()) {
            depth += 1;
            value = inner;
        }
        assert_eq!(
            depth, 128,
            "whole, down to the integer at the bottom: {deepest}"
        );
        assert!(value.is_i64(), "the bottom is the integer: {deepest}");
        let refused = bridge_json(&nested(129)).expect_err("129 tables is past the limit");
        assert!(refused.contains("recursion limit exceeded"), "{refused}");
    }

    // --- `set`, the vocabulary, and the caps (plugin-storage spec, STO2) ---

    /// The log lines the state verbs refused, without the
    /// `dropterm: plugins:` prefix.
    fn state_refusals(lines: &[String]) -> Vec<String> {
        lines
            .iter()
            .filter(|line| line.contains("state "))
            .map(|line| {
                line.strip_prefix("dropterm: plugins: ")
                    .unwrap_or(line)
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn state_set_then_get_in_one_dispatch_and_across_two() {
        let root = TempDir::new("state-set");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "counter.lua",
            &format!(
                "{PORT}\n\
                 d.command('bump', 'Count a run', function()\n\
                   local runs = d.state.get('runs') or 0\n\
                   d.state.set('runs', runs + 1)\n\
                   print('after the set', d.state.get('runs'))\n\
                 end)\n\
                 d.command('read', 'Read the count', function()\n\
                   print('a later dispatch', d.state.get('runs'))\n\
                 end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "bump");
        run(&host, "bump");
        run(&host, "read");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            [
                "after the set\t1",
                "after the set\t2",
                "a later dispatch\t2",
            ]
            .map(str::to_owned),
            "the spec's own example: set then get in one dispatch, still there in the next, counting in integers: {lines:?}"
        );
    }

    #[test]
    fn state_set_with_a_nil_or_an_absent_value_deletes_the_key() {
        let root = TempDir::new("state-delete");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('put', 'Put a list', function()\n\
                   d.state.set('k', {{1, 2}})\n\
                   print('put', #d.state.get('k'))\n\
                 end)\n\
                 d.command('drop-nil', 'Delete with nil', function()\n\
                   d.state.set('k', nil)\n\
                   print('after nil', d.state.get('k'))\n\
                 end)\n\
                 d.command('drop-absent', 'Delete with no value', function()\n\
                   d.state.set('k', 2)\n\
                   d.state.set('k')\n\
                   print('after absent', d.state.get('k'))\n\
                 end)\n\
                 d.command('drop-missing', 'Delete a key never set', function()\n\
                   d.state.set('never-set', nil)\n\
                   print('after a missing key', d.state.get('never-set'))\n\
                 end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        for command in ["put", "drop-nil", "drop-absent", "drop-missing"] {
            run(&host, command);
        }
        // Four commands queued at once: wait for the last publish's
        // line rather than the quiet window, which a host thread
        // starved by the suite's parallel load can reach between
        // dispatches (the runaway tests' own wait, above).
        let mut lines = logs_until(
            &host,
            |line| line.contains("after a missing key"),
            LONG_WAIT,
        );
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            prints(&lines),
            [
                "put\t2",
                "after nil\tnil",
                "after absent\tnil",
                "after a missing key\tnil",
            ]
            .map(str::to_owned),
            "nil and an absent value both delete: {lines:?}"
        );
        assert!(
            state_refusals(&lines).is_empty(),
            "a delete, even of a key never set, costs nothing: {lines:?}"
        );
    }

    #[test]
    fn a_table_round_trips_through_state() {
        let root = TempDir::new("state-table");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('put', 'Put a table', function()\n\
                   d.state.set('last-run', {{ at = 1735000000, ok = true, tags = {{'a', 1}} }})\n\
                   local got = d.state.get('last-run')\n\
                   print('the table', got.at, got.ok, #got.tags, got.tags[1], got.tags[2])\n\
                   d.state.set('empty', {{}})\n\
                   local empty = d.state.get('empty')\n\
                   print('an empty table', next(empty), type(empty))\n\
                   d.state.set('nested', {{ {{x = 1}}, {{y = 2}} }})\n\
                   print('nested', d.state.get('nested')[2].y)\n\
                 end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "put");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            [
                "the table\t1735000000\ttrue\t2\ta\t1",
                "an empty table\tnil\ttable",
                "nested\t2",
            ]
            .map(str::to_owned),
            "a table comes back with its shape and its types: {lines:?}"
        );
    }

    /// The isolation pin (plugin-storage spec): each plugin's `runs`
    /// is its own, even when one plugin's handler calls the other's.
    #[test]
    fn two_plugins_are_isolated_by_their_key_including_through_a_nested_emit() {
        let root = TempDir::new("state-isolated");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.command('go', 'Go', function()\n\
                   d.emit('cross', {{}})\n\
                   d.state.set('runs', (d.state.get('runs') or 0) + 1)\n\
                   print('a', d.state.get('runs'))\n\
                 end)"
            ),
        );
        script_in(
            &plugins,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.on('cross', function()\n\
                   d.state.set('runs', (d.state.get('runs') or 0) + 1)\n\
                   print('b', d.state.get('runs'))\n\
                 end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "go");
        run(&host, "go");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            ["b\t1", "a\t1", "b\t2", "a\t2"].map(str::to_owned),
            "one key name, two counts: the nested handler writes b's, the enclosing handler finds a's again: {lines:?}"
        );
    }

    #[test]
    fn a_set_at_load_time_belongs_to_the_loading_plugin() {
        let root = TempDir::new("state-load-time");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.state.set('loaded-at', 7)\n\
                 d.command('show', 'Show it', function()\n\
                   print('from the load', d.state.get('loaded-at'))\n\
                 end)"
            ),
        );
        script_in(
            &plugins,
            "other.lua",
            &format!(
                "{PORT}\n\
                 d.command('peek', 'Peek', function()\n\
                   print('the other plugin', d.state.get('loaded-at'))\n\
                 end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "show");
        run(&host, "peek");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            ["from the load\t7", "the other plugin\tnil"].map(str::to_owned),
            "a load-time set is the loading plugin's own: {lines:?}"
        );
    }

    #[test]
    fn every_unstorable_value_costs_one_line_and_writes_nothing() {
        let root = TempDir::new("state-unstorable");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 local s = d.state\n\
                 d.command('try', 'Try every bad shape', function()\n\
                   s.set('k', print)\n\
                   print('after the function', s.get('k'))\n\
                   local cyclic = {{}}\n\
                   cyclic.self = cyclic\n\
                   s.set('k', cyclic)\n\
                   print('after the cyclic table', s.get('k'))\n\
                   s.set('k', {{1, x = 2}})\n\
                   print('after the mixed table', s.get('k'))\n\
                   s.set('k', 0 / 0)\n\
                   print('after the nan', s.get('k'))\n\
                   s.set('k', 1 / 0)\n\
                   print('after the infinity', s.get('k'))\n\
                   s.set('k', {{ok = true, bad = print}})\n\
                   print('after the nested function', s.get('k'))\n\
                   s.set('k', {{[0] = 'z'}})\n\
                   print('after the zero key', s.get('k'))\n\
                   s.set('k', {{[true] = 1}})\n\
                   print('after the boolean key', s.get('k'))\n\
                   s.set('k', '\\xff')\n\
                   print('after the byte string', s.get('k'))\n\
                   s.set('k', coroutine.create(function() end))\n\
                   print('after the thread', s.get('k'))\n\
                 end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "try");
        let lines = logs_until_quiet(&host);
        let refused = "state set rejected for 'toolkit' ('k'): ";
        assert_eq!(
            state_refusals(&lines),
            [
                format!("{refused}a value of type function cannot be stored"),
                format!("{refused}a table that contains itself cannot be stored"),
                format!(
                    "{refused}a table must be an array (keys exactly 1..n) or an object (string keys only)"
                ),
                format!("{refused}a number must be finite"),
                format!("{refused}a number must be finite"),
                format!("{refused}a value of type function cannot be stored"),
                format!(
                    "{refused}a table must be an array (keys exactly 1..n) or an object (string keys only)"
                ),
                format!(
                    "{refused}a table must be an array (keys exactly 1..n) or an object (string keys only)"
                ),
                format!("{refused}a string must be UTF-8 text"),
                format!("{refused}a value of type thread cannot be stored"),
            ],
            "one line per refused shape, each naming the plugin, the key, and the reason: {lines:?}"
        );
        assert_eq!(
            prints(&lines),
            [
                "after the function\tnil",
                "after the cyclic table\tnil",
                "after the mixed table\tnil",
                "after the nan\tnil",
                "after the infinity\tnil",
                "after the nested function\tnil",
                "after the zero key\tnil",
                "after the boolean key\tnil",
                "after the byte string\tnil",
                "after the thread\tnil",
            ]
            .map(str::to_owned),
            "the handler runs on past every refusal, and nothing landed: {lines:?}"
        );
    }

    #[test]
    fn a_wrong_shaped_state_key_costs_one_line_on_both_verbs() {
        let root = TempDir::new("state-bad-key");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 local s = d.state\n\
                 d.command('try', 'Try bad keys', function()\n\
                   print('a number key reads', s.get(42))\n\
                   s.set(42, 'v')\n\
                   print('after the number key', s.get('42'))\n\
                   print('a missing key reads', s.get())\n\
                   s.set()\n\
                   print('after the missing key', s.get('v'))\n\
                   print('a byte string key reads', s.get('\\xff'))\n\
                   s.set('\\xff', 'v')\n\
                   print('after the byte string key', s.get('v'))\n\
                   print('a table key reads', s.get({{}}))\n\
                   print('the store', s.get('42'), s.get('v'))\n\
                 end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "try");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            state_refusals(&lines),
            [
                "state key rejected: the key is of type integer, not string",
                "state key rejected: the key is of type integer, not string",
                "state key rejected: the key is of type nil, not string",
                "state key rejected: the key is of type nil, not string",
                "state key rejected: the key is not UTF-8 text",
                "state key rejected: the key is not UTF-8 text",
                "state key rejected: the key is of type table, not string",
            ]
            .map(str::to_owned),
            "one line per bad key on either verb, and a number is never coerced into a key: {lines:?}"
        );
        assert_eq!(
            prints(&lines),
            [
                "a number key reads\tnil",
                "after the number key\tnil",
                "a missing key reads\tnil",
                "after the missing key\tnil",
                "a byte string key reads\tnil",
                "after the byte string key\tnil",
                "a table key reads\tnil",
                "the store\tnil\tnil",
            ]
            .map(str::to_owned),
            "the handler runs on, and nothing landed: {lines:?}"
        );
    }

    #[test]
    fn the_state_caps_refuse_one_line_each_and_pass_at_their_boundary() {
        let root = TempDir::new("state-caps");
        let plugins = state_plugins(&root);
        let key_cap = plugins_manifest::MAX_STATE_KEY_BYTES;
        let value_cap = plugins_manifest::MAX_STATE_VALUE_BYTES;
        // The plugin holds two keys when the loop starts (`fits` and
        // `blob`), so k1..k254 fill the count to its cap exactly.
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 local s = d.state\n\
                 local fits = string.rep('k', {key_cap})\n\
                 local overlong = string.rep('k', {})\n\
                 d.command('try', 'Ride the caps', function()\n\
                   s.set(fits, 'fits')\n\
                   print('the 128-byte key', s.get(fits))\n\
                   s.set(overlong, 'v')\n\
                   print('after the 129-byte key', s.get(overlong))\n\
                   s.set('blob', string.rep('x', {}))\n\
                   print('the value at the cap', #s.get('blob'))\n\
                   s.set('blob', string.rep('x', {}))\n\
                   print('after the value past the cap', #s.get('blob'))\n\
                   for i = 1, 254 do s.set('k' .. i, i) end\n\
                   s.set('k1', 'again')\n\
                   print('the overwrite at the count cap', s.get('k1'))\n\
                   s.set('one-too-many', 1)\n\
                   print('after the 257th key', s.get('one-too-many'))\n\
                 end)",
                key_cap + 1,
                value_cap - 2,
                value_cap - 1,
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "try");
        let lines = logs_until_quiet(&host);
        let refused = "state set rejected for 'toolkit' (";
        assert_eq!(
            state_refusals(&lines),
            [
                format!(
                    "{refused}'{}'): a key is at most 128 bytes",
                    "k".repeat(key_cap + 1)
                ),
                format!("{refused}'blob'): a value is at most 65536 bytes of JSON"),
                format!("{refused}'one-too-many'): a plugin keeps at most 256 keys"),
            ],
            "three refusals for the three rides past a cap: {lines:?}"
        );
        assert_eq!(
            prints(&lines),
            [
                "the 128-byte key\tfits",
                "after the 129-byte key\tnil",
                "the value at the cap\t65534",
                "after the value past the cap\t65534",
                "the overwrite at the count cap\tagain",
                "after the 257th key\tnil",
            ]
            .map(str::to_owned),
            "each cap passes on one side and refuses on the other; a refused write leaves what stood: {lines:?}"
        );
    }

    // --- durability: the dirty mark and its flush (plugin-storage spec, STO3) ---

    /// One plugin's keys as the state file should hold them.
    fn state_of(plugin: &str, rows: &[(&str, serde_json::Value)]) -> StateValues {
        StateValues::from([(
            plugin.to_owned(),
            rows.iter()
                .map(|(key, value)| ((*key).to_owned(), value.clone()))
                .collect(),
        )])
    }

    /// Wait for a fixture's state file to appear (a flush may still be
    /// under way) and read it back through the tolerant reader.
    fn state_on_disk(root: &TempDir) -> StateValues {
        let deadline = Instant::now() + LONG_WAIT;
        loop {
            if state_file(root).is_file() {
                let (values, logs) = plugins_manifest::read_state(&state_file(root));
                assert!(logs.is_empty(), "{logs:?}");
                return values;
            }
            assert!(
                Instant::now() < deadline,
                "the state file never appeared: {}",
                state_file(root).display()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// One unit, five writes, one flush — and none of it before the
    /// unit ends. The handler blocks inside a C call (reading a pipe
    /// from a shell that waits for a file the test creates), so the
    /// test can look at the disk while the unit is still open.
    #[test]
    fn a_units_writes_land_once_and_only_once_the_unit_ends() {
        let root = TempDir::new("state-one-write");
        let plugins = state_plugins(&root);
        let gate = root.join("gate");
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('burst', 'Five writes', function()\n\
                   for i = 1, 5 do d.state.set('k' .. i, i) end\n\
                   print('half', 5)\n\
                   local release = io.popen('while [ ! -e \"{gate}\" ]; do sleep 0.01; done')\n\
                   release:read('a')\n\
                   release:close()\n\
                   print('done', 5)\n\
                 end)",
                gate = gate.display(),
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "burst");
        let lines = logs_until(&host, |line| line.contains("half\t5"), LONG_WAIT);
        // The unit is open: the handler is back in Lua or inside its
        // C call, and cannot return until the gate file exists.
        let on_disk = fs::read(state_file(&root)).ok();
        fs::write(&gate, "").expect("open the gate");
        assert_eq!(
            on_disk, None,
            "nothing reaches the disk while the unit is open: {lines:?}"
        );
        logs_until(&host, |line| line.contains("done\t5"), LONG_WAIT);
        assert_eq!(
            state_on_disk(&root),
            state_of(
                "toolkit",
                &[
                    ("k1", serde_json::json!(1)),
                    ("k2", serde_json::json!(2)),
                    ("k3", serde_json::json!(3)),
                    ("k4", serde_json::json!(4)),
                    ("k5", serde_json::json!(5)),
                ]
            ),
            "the unit's five writes land together once it ends"
        );
    }

    #[test]
    fn a_value_survives_a_reload_and_reads_in_the_next_dispatch() {
        let root = TempDir::new("state-reload");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('put', 'Put a value', function() d.state.set('k', 'v') end)\n\
                 d.command('take', 'Take it', function() print('take', d.state.get('k')) end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "put");
        let mut lines = logs_until_quiet(&host);
        host.send(HostCommand::Reload);
        lines.extend(logs_until_quiet(&host));
        run(&host, "take");
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("loaded toolkit"))
                .count(),
            2,
            "the reload re-ran the script on a fresh interpreter: {lines:?}"
        );
        assert_eq!(
            prints(&lines),
            ["take\tv"].map(str::to_owned),
            "the rebuilt interpreter's handler reads what the old one wrote: {lines:?}"
        );
        assert_eq!(
            state_on_disk(&root),
            state_of("toolkit", &[("k", serde_json::json!("v"))])
        );
    }

    /// The hard-cap path: a handler that writes and then spins is
    /// aborted and its interpreter torn down — the write is on disk
    /// all the same, and the rebuilt generation reads it.
    #[test]
    fn a_write_before_a_runaway_handler_survives_the_hard_cap_on_disk() {
        let root = TempDir::new("state-hard-cap");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('spin', 'Write, then spin', function()\n\
                   d.state.set('k', 'kept')\n\
                   while true do end\n\
                 end)\n\
                 d.command('take', 'Take it', function() print('take', d.state.get('k')) end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "spin");
        let mut lines = logs_until(
            &host,
            |line| line.contains("ran past the hard cap"),
            LONG_WAIT,
        );
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            state_on_disk(&root),
            state_of("toolkit", &[("k", serde_json::json!("kept"))]),
            "the write is on disk though its handler never returned: {lines:?}"
        );
        run(&host, "take");
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            prints(&lines),
            ["take\tkept"].map(str::to_owned),
            "and the rebuilt generation still reads it: {lines:?}"
        );
    }

    #[test]
    fn dropping_the_host_handle_flushes_a_pending_set() {
        let root = TempDir::new("state-drop");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('put', 'Put a value', function()\n\
                   d.state.set('k', 'v')\n\
                   print('put', 'v')\n\
                 end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "put");
        logs_until(&host, |line| line.contains("put\tv"), LONG_WAIT);
        drop(host);
        assert_eq!(
            state_on_disk(&root),
            state_of("toolkit", &[("k", serde_json::json!("v"))]),
            "the thread's exit leaves no write behind"
        );
    }

    #[test]
    fn a_failed_flush_costs_one_line_and_the_next_unit_retries() {
        let root = TempDir::new("state-failed-flush");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('put', 'Put a value', function()\n\
                   d.state.set('k', 'v')\n\
                   print('put', 'v')\n\
                 end)\n\
                 d.command('noop', 'Write nothing', function() print('noop') end)"
            ),
        );
        // The temp path occupied by a directory: no write can start.
        let temp = root
            .0
            .join(format!("{}.tmp", plugins_manifest::STATE_FILE_NAME));
        fs::create_dir_all(&temp).expect("the temp path as a directory");

        let host = LuaHost::new(&plugins);
        run(&host, "put");
        let mut lines = logs_until(
            &host,
            |line| line.contains("plugins-state.json would not write"),
            LONG_WAIT,
        );
        assert!(
            !state_file(&root).exists(),
            "a failed write lands nothing: {lines:?}"
        );
        fs::remove_dir(&temp).expect("clear the temp path");
        run(&host, "noop");
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("would not write"))
                .count(),
            1,
            "one line for the failed unit, and none once the retry lands: {lines:?}"
        );
        assert_eq!(
            state_on_disk(&root),
            state_of("toolkit", &[("k", serde_json::json!("v"))]),
            "the next unit retries the write it still owes, though it wrote nothing itself: {lines:?}"
        );
    }

    #[test]
    fn a_unit_without_a_write_writes_nothing() {
        let root = TempDir::new("state-clean");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('put', 'Put a value', function() d.state.set('k', 'v') end)\n\
                 d.command('noop', 'Write nothing', function() print('noop') end)"
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "put");
        logs_until_quiet(&host);
        assert_eq!(
            state_on_disk(&root),
            state_of("toolkit", &[("k", serde_json::json!("v"))])
        );
        fs::remove_file(state_file(&root)).expect("take the file away");
        run(&host, "noop");
        let lines = logs_until_quiet(&host);
        assert!(
            !state_file(&root).exists(),
            "a unit that wrote nothing costs no write: {lines:?}"
        );
    }

    /// The orphan rule (plugin-storage spec): nothing deletes stored
    /// data because a directory went missing — a block whose plugin is
    /// gone stays through another plugin's write — while a plugin that
    /// deletes its own last key takes its own block with it.
    #[test]
    fn a_removed_plugins_block_stays_and_an_emptied_block_leaves() {
        let root = TempDir::new("state-orphans");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.command('put', 'Put a value', function() d.state.set('x', 1) end)\n\
                 d.command('drop', 'Delete it', function() d.state.set('x', nil) end)"
            ),
        );
        seed_state(&root, "gone", &[("k", serde_json::json!(1))]);

        let host = LuaHost::new(&plugins);
        run(&host, "put");
        logs_until_quiet(&host);
        let mut expected = state_of("gone", &[("k", serde_json::json!(1))]);
        expected.extend(state_of("toolkit", &[("x", serde_json::json!(1))]));
        assert_eq!(
            state_on_disk(&root),
            expected,
            "a missing directory costs a plugin nothing, through another plugin's write"
        );
        run(&host, "drop");
        logs_until_quiet(&host);
        assert_eq!(
            state_on_disk(&root),
            state_of("gone", &[("k", serde_json::json!(1))]),
            "the emptied block leaves the file; the removed plugin's stays"
        );
    }

    // --- the owner's walk fixture, run headlessly (plugin-storage spec, STO4) ---

    /// The docs' State example, lifted from docs/docs/plugin-state.md: the
    /// first fenced Lua block of its State section, so the walk fixture
    /// runs what the docs teach and not a copy that could drift.
    fn docs_state_example() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-state.md");
        let (_, rest) = docs
            .split_once("\n## State\n")
            .expect("the docs carry the State section");
        let (_, block) = rest
            .split_once("```lua\n")
            .expect("the section opens with its example");
        block
            .split_once("```")
            .expect("the example's fence closes")
            .0
            .trim_end()
    }

    /// One walk fixture plugin, the files the chunk's handoff shows: a
    /// manifest declaring one command, and a script whose handler runs
    /// the docs' State example — the example's first line is the
    /// script's header — and prints the count it just stored.
    fn walk_plugin(plugins: &Path, id: &str, name: &str, command: &str) {
        let (header, example) = docs_state_example()
            .split_once('\n')
            .expect("the example is several lines");
        let dir = plugins.join(id);
        fs::create_dir_all(&dir).expect("create the plugin dir");
        fs::write(
            dir.join(plugins_manifest::MANIFEST_FILE_NAME),
            format!(
                "{{\n  \"name\": \"{name}\",\n  \"commands\": [\n    {{ \"id\": \"{command}\", \"description\": \"{name}: {command}\" }}\n  ]\n}}\n"
            ),
        )
        .expect("write the manifest");
        fs::write(
            dir.join(SCRIPT_FILE_NAME),
            format!(
                "{header}\n\n\
                 dropterm.command('{command}', '{name}: {command}', function()\n\
                 {example}\n\
                 print('runs', dropterm.state.get('runs'))\n\
                 end)\n"
            ),
        )
        .expect("write the script");
    }

    /// The walk of Checkpoint STO-C, headlessly: three presses, a
    /// quit, a relaunch, a fourth press — 1, 2, 3, then 4 — and a
    /// second plugin with the same handler and the same key starting
    /// from its own 1; the file holds both plugins' blocks.
    #[test]
    fn the_walk_fixture_counts_per_plugin_and_across_a_relaunch() {
        let root = TempDir::new("state-walk-fixture");
        let plugins = state_plugins(&root);
        walk_plugin(&plugins, "state-walk", "State walk", "run");
        walk_plugin(&plugins, "state-walk-two", "State walk two", "run-too");

        let host = LuaHost::new(&plugins);
        for _ in 0..3 {
            run(&host, "run");
        }
        // Three presses queued at once: wait for the third publish's
        // line rather than the quiet window, which a starved host
        // thread can reach between dispatches (the delete pin above
        // waits the same way).
        let mut lines = logs_until(&host, |line| line.contains("runs\t3"), LONG_WAIT);
        lines.extend(logs_until_quiet(&host));
        // Quit, and relaunch over the same plugins dir. The handle's
        // drop disconnects the channel; the thread notices, exits, and
        // its exit flush lands some time after — a whole-file write of
        // this host's own store. The relaunch reads and writes the
        // same file, so the wait below holds the relaunch until the
        // exit flush's signature (runs back to 3 on disk) has landed:
        // past it the first host never writes again, and the second
        // host's blocks cannot be clobbered by a stale whole-file
        // write arriving late.
        drop(host);
        let exit_flush = Instant::now() + LONG_WAIT;
        loop {
            let landed = state_file(&root).is_file().then(|| {
                let (values, logs) = plugins_manifest::read_state(&state_file(&root));
                assert!(logs.is_empty(), "{logs:?}");
                values["state-walk"]["runs"] == serde_json::json!(3)
            });
            if landed == Some(true) {
                break;
            }
            assert!(
                Instant::now() < exit_flush,
                "the first host's exit flush never landed: {lines:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let host = LuaHost::new(&plugins);
        run(&host, "run");
        run(&host, "run-too");
        // The second plugin's first publish is the last line this
        // launch writes: wait for it, then drain the rest.
        lines.extend(logs_until(
            &host,
            |line| line.contains("runs\t1"),
            LONG_WAIT,
        ));
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            prints(&lines),
            ["runs\t1", "runs\t2", "runs\t3", "runs\t4", "runs\t1",].map(str::to_owned),
            "three presses, a relaunch, a fourth; then the second plugin's own first: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("state-walk: activating for command 'run'"))
                .count(),
            2,
            "each launch's first press pays the load, on the lazy activation path the owner's press takes: {lines:?}"
        );
        let on_disk = state_on_disk(&root);
        assert_eq!(
            on_disk.keys().collect::<Vec<_>>(),
            ["state-walk", "state-walk-two"]
        );
        assert_eq!(
            on_disk["state-walk"]["runs"],
            serde_json::json!(4),
            "an integer in the file: {on_disk:?}"
        );
        assert_eq!(on_disk["state-walk-two"]["runs"], serde_json::json!(1));
        let last_run = on_disk["state-walk"]["last-run"]
            .as_object()
            .expect("the example stores a table");
        assert_eq!(
            last_run.len(),
            2,
            "the example's last-run shape, in whatever order the script's table yielded it: {last_run:?}"
        );
        assert!(
            last_run["at"].is_i64(),
            "os.time() stays an integer: {last_run:?}"
        );
        assert_eq!(last_run["ok"], serde_json::json!(true));
    }

    /// Walk row 3, headlessly: a handler whose whole body is one bad
    /// `set` costs exactly one line per press, and the press leaves the
    /// file as it found it.
    #[test]
    fn the_walks_wrong_shape_row_costs_one_line_and_leaves_the_file_as_it_was() {
        let root = TempDir::new("state-walk-bad-shape");
        let plugins = state_plugins(&root);
        walk_plugin(&plugins, "state-walk", "State walk", "run");
        let host = LuaHost::new(&plugins);
        // One good press first, so the file holds something to keep.
        run(&host, "run");
        logs_until_quiet(&host);
        let before = fs::read(state_file(&root)).expect("the file holds the first press");

        // The handoff's edit, and the reload a save triggers in the app.
        fs::write(
            plugins.join("state-walk").join(SCRIPT_FILE_NAME),
            format!(
                "{PORT}\n\
                 d.command('run', 'State walk: run', function() d.state.set('x', print) end)\n"
            ),
        )
        .expect("the edited handler");
        host.send(HostCommand::Reload);
        logs_until_quiet(&host);

        run(&host, "run");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            lines,
            ["dropterm: plugins: state set rejected for 'state-walk' ('x'): a value of type function cannot be stored"]
                .map(str::to_owned),
            "one press, one dropterm: line, and it is the refusal itself: {lines:?}"
        );
        let after = fs::read(state_file(&root)).expect("the file still stands");
        assert_eq!(
            after, before,
            "the refused press leaves the file as it found it"
        );
    }

    /// The nesting cap is what the file can hold: a value at the cap
    /// round-trips through the disk and a relaunch, and one table
    /// deeper is refused before it can make the file unreadable.
    #[test]
    fn a_value_at_the_nesting_cap_round_trips_through_the_file_and_one_deeper_is_refused() {
        let root = TempDir::new("state-depth");
        let plugins = state_plugins(&root);
        script_in(
            &plugins,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 local function nested(depth)\n\
                   local t = 'bottom'\n\
                   for _ = 1, depth do t = {{t}} end\n\
                   return t\n\
                 end\n\
                 d.command('put', 'Put nested values', function()\n\
                   d.state.set('at-cap', nested({cap}))\n\
                   d.state.set('one-deeper', nested({deeper}))\n\
                 end)\n\
                 d.command('take', 'Read it back', function()\n\
                   local value = d.state.get('at-cap')\n\
                   local depth = 0\n\
                   while type(value) == 'table' do depth = depth + 1; value = value[1] end\n\
                   print('the depth', depth, value)\n\
                   print('one deeper', d.state.get('one-deeper'))\n\
                 end)",
                cap = MAX_STATE_DEPTH,
                deeper = MAX_STATE_DEPTH + 1,
            ),
        );

        let host = LuaHost::new(&plugins);
        run(&host, "put");
        let mut lines = logs_until_quiet(&host);
        // Quit, and relaunch over the same plugins dir: the file must
        // read back whole, the deep value inside it.
        drop(host);
        let host = LuaHost::new(&plugins);
        run(&host, "take");
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            state_refusals(&lines),
            [format!(
                "state set rejected for 'toolkit' ('one-deeper'): a value may nest at most {MAX_STATE_DEPTH} tables deep"
            )],
            "one table deeper than the cap is refused, at its one line: {lines:?}"
        );
        assert_eq!(
            prints(&lines),
            [
                format!("the depth\t{MAX_STATE_DEPTH}\tbottom"),
                "one deeper\tnil".to_owned(),
            ],
            "the value at the cap comes back from the file as deep as it went in: {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("is not valid JSON")),
            "a value the port admits must never make the file unreadable: {lines:?}"
        );
    }

    // --- the progress seat: the port and the birth (progress-slot
    // spec, PG3) ---

    /// The items the events carry, in arrival order: one per
    /// `Progress` report, `None` for an emptied seat.
    fn progress_items(events: &[HostEvent]) -> Vec<Option<ProgressItem>> {
        events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Progress { item } => Some(item.clone()),
                _ => None,
            })
            .collect()
    }

    /// The lines the events carry that speak of the progress seat.
    fn progress_lines(events: &[HostEvent]) -> Vec<String> {
        log_lines(events)
            .into_iter()
            .filter(|line| line.contains(": progress "))
            .cloned()
            .collect()
    }

    /// `deploy` as the spec's example opens it.
    fn deploy_item() -> ProgressItem {
        ProgressItem {
            id: "deploy".to_owned(),
            title: "Deploying".to_owned(),
            total: Some(10),
            done: 0,
            cancellable: true,
        }
    }

    /// Drain the spawn's own events first, the first birth's empty
    /// seat report among them, so a test reads its handler's alone.
    fn settle_birth(host: &LuaHost) {
        emit(host, "wake");
        let _ = events_until_quiet(host);
    }

    #[test]
    fn the_progress_port_reports_the_whole_item_on_each_verb() {
        let dir = TempDir::new("progress");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.on('deploy', function()\n\
                   d.progress.open('deploy', {{ title = 'Deploying', total = 10, cancellable = true }})\n\
                   d.progress.advance('deploy', 3)\n\
                   d.progress.advance('deploy')\n\
                   d.progress.advance('deploy', 50)\n\
                   d.progress.finish('deploy')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        settle_birth(&host);
        emit(&host, "deploy");
        let events = events_until_quiet(&host);
        let item = |done: u32| {
            Some(ProgressItem {
                done,
                ..deploy_item()
            })
        };
        assert_eq!(
            progress_items(&events),
            [item(0), item(3), item(4), item(10), None],
            "each change reports the whole item, an advance by default 1, the \
             one past the total clamps, finish empties the seat: {events:?}"
        );
        // A good open is the one line the calls cost; advance and
        // finish log nothing.
        assert_eq!(
            progress_lines(&events),
            ["dropterm: plugins: progress 'deploy' opened".to_owned()],
            "{events:?}"
        );
    }

    #[test]
    fn each_bad_progress_shape_costs_one_line_and_no_event() {
        let dir = TempDir::new("progress-bad");
        script(
            &dir,
            "progress-bad.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function()\n\
                   d.progress.open(7)\n\
                   d.progress.open({{}})\n\
                   d.progress.open('\\xff')\n\
                   d.progress.open('Deploy')\n\
                   d.progress.open('opts', 'Deploying')\n\
                   d.progress.open('key', {{ colour = 'red' }})\n\
                   d.progress.open('numkey', {{ [1] = 'x' }})\n\
                   d.progress.open('title', {{ title = '' }})\n\
                   d.progress.open('title-type', {{ title = 3 }})\n\
                   d.progress.open('zero', {{ total = 0 }})\n\
                   d.progress.open('fraction', {{ total = 2.5 }})\n\
                   d.progress.open('negative', {{ total = -5 }})\n\
                   d.progress.open('count', {{ total = 'ten' }})\n\
                   d.progress.open('flag', {{ cancellable = 'yes' }})\n\
                   d.progress.advance('ghost', 1)\n\
                   d.progress.advance('ghost')\n\
                   d.progress.finish('ghost')\n\
                   d.progress.advance(9, 1)\n\
                   d.progress.advance(nil, 0)\n\
                   d.progress.advance(nil, 1.5)\n\
                   d.progress.open('deploy', {{ total = 4.0 }})\n\
                   d.progress.open('deploy', {{ total = 9 }})\n\
                   d.progress.advance('deploy', 0)\n\
                   d.progress.finish(nil)\n\
                   d.progress.open('build')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        settle_birth(&host);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        // Every bad call is one line, in call order, and nothing else
        // speaks: a float with no fraction passes as a total.
        let line = |text: &str| format!("dropterm: plugins: progress {text}");
        let slug = format!(
            "rejected: ids are lowercase slugs (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters",
        );
        let total = "rejected: total must be a positive whole number";
        let unknown = "dropped: no item of that id is open";
        let no_id = "rejected: the id is of type";
        assert_eq!(
            progress_lines(&events),
            [
                line(&format!("open {no_id} integer, not string")),
                line(&format!("open {no_id} table, not string")),
                line("open rejected: the id is not UTF-8 text"),
                line(&format!("open 'Deploy' {slug}")),
                line("open 'opts' rejected: the options are a string, not a table"),
                line("open 'key' rejected: unknown option 'colour' (title, total, cancellable)"),
                line("open 'numkey' rejected: an option key is of type integer, not string"),
                line("open 'title' rejected: the title is empty"),
                line("open 'title-type' rejected: the title is of type integer, not string"),
                line(&format!("open 'zero' {total}")),
                line(&format!("open 'fraction' {total}")),
                line(&format!("open 'negative' {total}")),
                line(&format!("open 'count' {total}")),
                line("open 'flag' rejected: cancellable is of type string, not boolean"),
                line(&format!("advance 'ghost' {unknown}")),
                line(&format!("advance 'ghost' {unknown}")),
                line(&format!("finish 'ghost' {unknown}")),
                line(&format!("advance {no_id} integer, not string")),
                line(&format!("advance {no_id} nil, not string")),
                line(&format!("advance {no_id} nil, not string")),
                line("'deploy' opened"),
                line("'deploy' dropped: that item is already open"),
                line("advance 'deploy' rejected: by must be a positive whole number"),
                line(&format!("finish {no_id} nil, not string")),
                line("'build' replaced 'deploy' (one live item)"),
            ],
            "{events:?}"
        );
        // An untitled, uncancelled item reads its id.
        let plain = |id: &str, total: Option<u32>| {
            Some(ProgressItem {
                id: id.to_owned(),
                title: id.to_owned(),
                total,
                done: 0,
                cancellable: false,
            })
        };
        assert_eq!(
            progress_items(&events),
            [plain("deploy", Some(4)), plain("build", None)],
            "only the two good opens move the seat: {events:?}"
        );
    }

    #[test]
    fn advancing_an_indeterminate_item_costs_no_line_and_no_event() {
        let dir = TempDir::new("progress-indeterminate");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function()\n\
                   d.progress.open('deploy')\n\
                   d.progress.advance('deploy')\n\
                   d.progress.advance('deploy', 5)\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        settle_birth(&host);
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            progress_items(&events),
            [Some(ProgressItem {
                title: "deploy".to_owned(),
                total: None,
                cancellable: false,
                ..deploy_item()
            })],
            "the open reports; the two advances against no total report nothing: {events:?}"
        );
        assert_eq!(
            progress_lines(&events),
            ["dropterm: plugins: progress 'deploy' opened".to_owned()],
            "{events:?}"
        );
    }

    #[test]
    fn every_generation_birth_reports_the_empty_seat_and_names_a_standing_item_once() {
        let dir = TempDir::new("progress-birth");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.on('go', function() d.progress.open('deploy', {{ total = 10 }}) end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        // The first birth: the empty seat rides beside the interpreter's
        // marker, before any script loads, and nothing stood to name.
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let birth = events
            .iter()
            .position(|event| matches!(event, HostEvent::StylesReset))
            .expect("the first birth's marker");
        assert!(
            matches!(&events[birth + 1], HostEvent::Progress { item: None }),
            "the empty seat rides the first birth: {events:?}"
        );
        assert!(
            progress_lines(&events).is_empty(),
            "nothing stood at the first birth: {events:?}"
        );

        // An item stands across a dispatch boundary.
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(
            progress_items(&events),
            [Some(ProgressItem {
                title: "deploy".to_owned(),
                cancellable: false,
                ..deploy_item()
            })]
        );

        // The reload: the next birth's marker leads, the empty seat
        // rides beside it, and one line names the item that died with
        // the old interpreter.
        host.send(HostCommand::Reload);
        let events = events_until_quiet(&host);
        let birth = events
            .iter()
            .position(|event| matches!(event, HostEvent::StylesReset))
            .expect("the reload's birth marker");
        assert_eq!(
            birth, 0,
            "the reload's own events lead with the marker: {events:?}"
        );
        assert!(
            matches!(&events[birth + 1], HostEvent::Progress { item: None }),
            "the empty seat rides the reload's birth: {events:?}"
        );
        assert_eq!(
            progress_lines(&events),
            [
                "dropterm: plugins: progress 'deploy' cleared: the interpreter was reloaded"
                    .to_owned()
            ],
            "{events:?}"
        );

        // The reloaded script's handler opens onto a fresh seat.
        emit(&host, "go");
        let events = events_until_quiet(&host);
        assert_eq!(progress_items(&events).len(), 1, "{events:?}");
    }

    #[test]
    fn a_hard_cap_teardown_clears_the_seat_the_same_way() {
        let dir = TempDir::new("progress-hard-cap");
        script(
            &dir,
            "toolkit.lua",
            &format!(
                "{PORT}\n\
                 d.on('runaway', function()\n\
                   d.progress.open('deploy', {{ total = 10 }})\n\
                   while true do end\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "runaway");
        // The phase's last line ends the wait: the quiet-window drain
        // cannot bridge the silence between the two bounds.
        let first = events_until(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("ran past the hard cap")),
            LONG_WAIT,
        );
        assert!(
            first
                .iter()
                .any(|event| matches!(event, HostEvent::Progress { item: Some(_) })),
            "the item stood in the dying generation: {first:?}"
        );
        let rest = events_until_quiet(&host);
        assert!(
            matches!(rest.first(), Some(HostEvent::StylesReset)),
            "the teardown's birth marker leads: {rest:?}"
        );
        assert!(
            matches!(rest.get(1), Some(HostEvent::Progress { item: None })),
            "the empty seat rides the teardown's birth: {rest:?}"
        );
        let mut events = first;
        events.extend(rest);
        assert_eq!(
            progress_lines(&events),
            [
                "dropterm: plugins: progress 'deploy' opened".to_owned(),
                "dropterm: plugins: progress 'deploy' cleared: the interpreter was reloaded"
                    .to_owned()
            ],
            "{events:?}"
        );
    }

    // --- the owner's walk fixture, run headlessly (progress-slot spec, PG5) ---

    /// The walk plugin of Checkpoint PG-C, the files the chunk's
    /// handoff shows: a manifest declaring two commands, and a script
    /// whose `deploy` handler runs the docs' `open` and three
    /// `advance` calls (three of ten), whose `sync` handler opens an
    /// item with no title and no total, and whose `slot-event` handler
    /// prints its cancel line and finishes the item, the docs'
    /// example's own shape.
    const PROGRESS_WALK_MANIFEST: &str = r#"{
  "name": "Progress walk",
  "commands": [
    { "id": "deploy", "description": "Open a cancellable job at 30%" },
    { "id": "sync", "description": "Open an untitled, unmeasured job" }
  ]
}
"#;

    const PROGRESS_WALK_SCRIPT: &str = r"local dropterm = require('dropterm')

dropterm.command('deploy', 'Open a cancellable job at 30%', function()
  dropterm.progress.open('deploy', { title = 'Deploying', total = 10, cancellable = true })
  dropterm.progress.advance('deploy')
  dropterm.progress.advance('deploy')
  dropterm.progress.advance('deploy')
  print('deploy opened at 30%')
end)

dropterm.command('sync', 'Open an untitled, unmeasured job', function()
  dropterm.progress.open('sync')
  print('sync opened')
end)

dropterm.on('slot-event', function(p)
  if p.kind == 'cancel' and p.element_id == 'deploy' then
    -- the user clicked the chip: stop the work, then finish it
    print('cancel', p.element_id)
    dropterm.progress.finish('deploy')
  end
end)
";

    /// Write the walk plugin under `plugins/`, the dir-per-plugin
    /// layout.
    fn progress_walk_plugin(plugins: &Path) {
        let dir = plugins.join("progress-walk");
        fs::create_dir_all(&dir).expect("create the plugin dir");
        fs::write(
            dir.join(plugins_manifest::MANIFEST_FILE_NAME),
            PROGRESS_WALK_MANIFEST,
        )
        .expect("write the manifest");
        fs::write(dir.join(SCRIPT_FILE_NAME), PROGRESS_WALK_SCRIPT).expect("write the script");
    }

    /// The walk of Checkpoint PG-C, headlessly. The `deploy` press
    /// stands the chip at 30% (`Deploying 30%`), the click's cancel
    /// reaches the handler once and the chip leaves; the `sync` press
    /// stands `sync …`, and a reload clears it with one line naming
    /// it. The key's own row (key off, no chip, the open line still
    /// logged) is the shell's drain pin's.
    #[test]
    fn the_walk_fixture_shows_30_percent_cancels_once_and_clears_on_reload() {
        let scratch = TempDir::new("progress-walk-fixture");
        let plugins = scratch.join("plugins");
        progress_walk_plugin(&plugins);
        let at = |done: u32| {
            Some(ProgressItem {
                done,
                ..deploy_item()
            })
        };

        let host = LuaHost::new(&plugins);
        run(&host, "deploy");
        let events = events_until_quiet(&host);
        // The lazy activation's load pays a birth first: its empty
        // report leads the handler's.
        let items: Vec<_> = progress_items(&events)
            .into_iter()
            .skip_while(Option::is_none)
            .collect();
        assert_eq!(
            items,
            [at(0), at(1), at(2), at(3)],
            "the docs' open and three advances of one: {events:?}"
        );
        assert_eq!(
            items
                .last()
                .and_then(|item| item.as_ref())
                .map(ProgressItem::display),
            Some("Deploying 30%".to_owned()),
            "the chip the first row reads"
        );
        assert!(
            log_lines(&events)
                .iter()
                .any(|line| line.contains("deploy opened at 30%")),
            "{events:?}"
        );

        // The click: the band's own four-key cancel rides the bus.
        host.send(HostCommand::Emit {
            event: crate::core::slots::SLOT_EVENT.to_owned(),
            payload: serde_json::json!({
                "surface": "band",
                "slot": "progress",
                "element_id": "deploy",
                "kind": "cancel",
            }),
        });
        let events = events_until_quiet(&host);
        let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        assert_eq!(
            prints(&lines),
            ["cancel\tdeploy".to_owned()],
            "the handler prints its cancel line once: {events:?}"
        );
        assert_eq!(progress_items(&events), [None], "and the chip leaves");

        // The second command: an item with no title and no total,
        // then the reload that clears it.
        run(&host, "sync");
        let events = events_until_quiet(&host);
        assert_eq!(
            progress_items(&events),
            [Some(ProgressItem {
                id: "sync".to_owned(),
                title: "sync".to_owned(),
                total: None,
                cancellable: false,
                ..deploy_item()
            })],
            "no title, no total: the chip reads `sync …`"
        );
        host.send(HostCommand::Reload);
        let events = events_until_quiet(&host);
        assert_eq!(progress_items(&events), [None]);
        assert_eq!(
            progress_lines(&events),
            [
                "dropterm: plugins: progress 'sync' cleared: the interpreter was reloaded"
                    .to_owned()
            ],
            "{events:?}"
        );
    }

    // --- the clipboard verbs: `read` and `write` over the transport
    // seam (clipboard-verb spec, CB1 and CB2) ---

    /// The clipboard transport's test double: every write it
    /// received, as the text and the `primary` flag, every read, as
    /// the flag it asked for, and the one answer each kind gives. The
    /// shell that runs the suite can sit in a live compositor
    /// session, where the real transport would replace or read the
    /// owner's clipboard, so an admitted shape runs over nothing but
    /// this.
    struct ClipboardRecorder {
        calls: RefCell<Vec<(String, bool)>>,
        answer: Result<(), ClipboardRefusal>,
        reads: RefCell<Vec<bool>>,
        read_answer: Result<Option<String>, ClipboardRefusal>,
    }

    impl ClipboardRecorder {
        /// A recorder that answers every write with `answer`.
        fn answering(answer: Result<(), ClipboardRefusal>) -> Self {
            Self {
                calls: RefCell::default(),
                answer,
                reads: RefCell::default(),
                read_answer: Ok(None),
            }
        }

        /// A recorder that answers every read with `answer`.
        fn reading(read_answer: Result<Option<String>, ClipboardRefusal>) -> Self {
            Self {
                calls: RefCell::default(),
                answer: Ok(()),
                reads: RefCell::default(),
                read_answer,
            }
        }
    }

    impl ClipboardTransport for ClipboardRecorder {
        fn write(&self, text: &str, primary: bool) -> Result<(), ClipboardRefusal> {
            self.calls.borrow_mut().push((text.to_owned(), primary));
            self.answer.clone()
        }

        fn read(&self, primary: bool) -> Result<Option<String>, ClipboardRefusal> {
            self.reads.borrow_mut().push(primary);
            self.read_answer.clone()
        }
    }

    /// A bare interpreter whose `require('dropterm')` carries the
    /// clipboard table alone, over `recorder`, with `print` reaching
    /// the returned channel as the host's does. No host thread stands
    /// behind it: a call and its line land before the chunk returns.
    fn clipboard_lua(recorder: Rc<dyn ClipboardTransport>) -> (Lua, Receiver<HostEvent>) {
        let lua = Lua::new();
        let (tx, rx) = mpsc::channel();
        let module = lua.create_table().expect("create the module table");
        let clipboard =
            install_clipboard(&lua, &tx, recorder).expect("install the clipboard table");
        module
            .set("clipboard", clipboard)
            .expect("set the clipboard table");
        let loaded: Table = lua
            .load("return package.loaded")
            .eval()
            .expect("package.loaded is a table");
        loaded.set("dropterm", module).expect("preload the module");
        install_print(&lua, &tx).expect("install print");
        (lua, rx)
    }

    /// Run `chunk` over `transport`: every line the chunk made the
    /// port log or print, in order and without the host's prefix. A
    /// raise ends the chunk and fails here, so a line the chunk
    /// prints after a call shows it ran on past that call.
    fn clipboard_lines(transport: Rc<dyn ClipboardTransport>, chunk: &str) -> Vec<String> {
        let (lua, lines) = clipboard_lua(transport);
        lua.load(chunk).exec().expect("the chunk runs to its end");
        lines
            .try_iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(bare(&line).to_owned()),
                _ => None,
            })
            .collect()
    }

    /// Run `chunk` over a recorder that answers `answer` to every
    /// write: the lines, then the recorder's calls.
    fn clipboard_chunk(
        answer: Result<(), ClipboardRefusal>,
        chunk: &str,
    ) -> (Vec<String>, Vec<(String, bool)>) {
        let recorder = Rc::new(ClipboardRecorder::answering(answer));
        let transport: Rc<dyn ClipboardTransport> = recorder.clone();
        (
            clipboard_lines(transport, chunk),
            recorder.calls.borrow().clone(),
        )
    }

    /// Run `chunk` over a recorder that answers `answer` to every
    /// read: the lines, then the `primary` flag each read asked for.
    fn clipboard_read_chunk(
        answer: Result<Option<String>, ClipboardRefusal>,
        chunk: &str,
    ) -> (Vec<String>, Vec<bool>) {
        let recorder = Rc::new(ClipboardRecorder::reading(answer));
        let transport: Rc<dyn ClipboardTransport> = recorder.clone();
        (
            clipboard_lines(transport, chunk),
            recorder.reads.borrow().clone(),
        )
    }

    #[test]
    fn clipboard_write_hands_the_transport_its_text_and_flag_and_answers_true() {
        let (lines, calls) = clipboard_chunk(
            Ok(()),
            &format!(
                "{PORT}\n\
                 print('regular', d.clipboard.write('abc'))\n\
                 print('primary', d.clipboard.write('x', {{ primary = true }}))\n\
                 print('explicit off', d.clipboard.write('y', {{ primary = false }}))"
            ),
        );
        assert_eq!(
            calls,
            [
                ("abc".to_owned(), false),
                ("x".to_owned(), true),
                ("y".to_owned(), false),
            ],
            "each write hands the transport its text and the flag its options pick"
        );
        assert_eq!(
            lines,
            ["regular\ttrue", "primary\ttrue", "explicit off\ttrue"],
            "a landed write answers true and logs nothing: {lines:?}"
        );
    }

    #[test]
    fn the_empty_clipboard_write_is_a_write_of_the_empty_string() {
        let (lines, calls) = clipboard_chunk(
            Ok(()),
            &format!("{PORT}\nprint('empty', d.clipboard.write(''))"),
        );
        assert_eq!(calls, [(String::new(), false)]);
        assert_eq!(lines, ["empty\ttrue"], "{lines:?}");
    }

    #[test]
    fn a_wrong_clipboard_write_text_costs_one_line_false_and_no_transport_call() {
        let (lines, calls) = clipboard_chunk(
            Ok(()),
            &format!(
                "{PORT}\n\
                 print('none', d.clipboard.write())\n\
                 print('nil', d.clipboard.write(nil))\n\
                 print('integer', d.clipboard.write(7))\n\
                 print('table', d.clipboard.write({{}}))\n\
                 print('boolean', d.clipboard.write(true))\n\
                 print('function', d.clipboard.write(print))\n\
                 print('bytes', d.clipboard.write('\\xff'))\n\
                 print('after', 'ran on')"
            ),
        );
        let rejected = "clipboard write rejected: the text";
        assert_eq!(
            lines,
            [
                format!("{rejected} is of type nil, not string"),
                "none\tfalse".to_owned(),
                format!("{rejected} is of type nil, not string"),
                "nil\tfalse".to_owned(),
                format!("{rejected} is of type integer, not string"),
                "integer\tfalse".to_owned(),
                format!("{rejected} is of type table, not string"),
                "table\tfalse".to_owned(),
                format!("{rejected} is of type boolean, not string"),
                "boolean\tfalse".to_owned(),
                format!("{rejected} is of type function, not string"),
                "function\tfalse".to_owned(),
                format!("{rejected} is not UTF-8 text"),
                "bytes\tfalse".to_owned(),
                "after\tran on".to_owned(),
            ],
            "one line per wrong shape, then the chunk's own next line: {lines:?}"
        );
        assert!(
            calls.is_empty(),
            "no wrong shape reaches the transport: {calls:?}"
        );
    }

    #[test]
    fn a_wrong_clipboard_write_options_table_costs_one_line_false_and_no_transport_call() {
        let (lines, calls) = clipboard_chunk(
            Ok(()),
            &format!(
                "{PORT}\n\
                 print('string options', d.clipboard.write('x', 'regular'))\n\
                 print('boolean options', d.clipboard.write('x', true))\n\
                 print('integer key', d.clipboard.write('x', {{ [1] = 'y' }}))\n\
                 print('unknown option', d.clipboard.write('x', {{ regular = true }}))\n\
                 print('string primary', d.clipboard.write('x', {{ primary = 'yes' }}))\n\
                 print('integer primary', d.clipboard.write('x', {{ primary = 1 }}))\n\
                 print('table primary', d.clipboard.write('x', {{ primary = {{}} }}))\n\
                 print('after', 'ran on')"
            ),
        );
        let rejected = "clipboard write rejected: ";
        assert_eq!(
            lines,
            [
                format!("{rejected}the options are a string, not a table"),
                "string options\tfalse".to_owned(),
                format!("{rejected}the options are a boolean, not a table"),
                "boolean options\tfalse".to_owned(),
                format!("{rejected}an option key is of type integer, not string"),
                "integer key\tfalse".to_owned(),
                format!("{rejected}unknown option 'regular' (primary)"),
                "unknown option\tfalse".to_owned(),
                format!("{rejected}primary is of type string, not boolean"),
                "string primary\tfalse".to_owned(),
                format!("{rejected}primary is of type integer, not boolean"),
                "integer primary\tfalse".to_owned(),
                format!("{rejected}primary is of type table, not boolean"),
                "table primary\tfalse".to_owned(),
                "after\tran on".to_owned(),
            ],
            "one line per bad options table, then the chunk's own next line: {lines:?}"
        );
        assert!(
            calls.is_empty(),
            "no bad options table reaches the transport: {calls:?}"
        );
    }

    #[test]
    fn a_clipboard_write_at_the_cap_reaches_the_transport_and_one_byte_more_is_refused() {
        let (lines, calls) = clipboard_chunk(
            Ok(()),
            &format!(
                "{PORT}\n\
                 local at = string.rep('a', {CLIPBOARD_CAP})\n\
                 print('at', d.clipboard.write(at))\n\
                 print('over', d.clipboard.write(at .. 'a'))"
            ),
        );
        assert_eq!(
            calls,
            [("a".repeat(CLIPBOARD_CAP), false)],
            "the write at the cap reaches the transport whole; the one past it never does"
        );
        assert_eq!(
            lines,
            [
                "at\ttrue",
                "clipboard write refused: 1048577 bytes is over the 1048576-byte clipboard cap",
                "over\tfalse",
            ],
            "{lines:?}"
        );
    }

    #[test]
    fn a_clipboard_write_the_transport_refuses_answers_false_at_one_failed_line() {
        let (lines, calls) = clipboard_chunk(
            Err(ClipboardRefusal::Unavailable(
                "The compositor does not support primary selection".to_owned(),
            )),
            &format!(
                "{PORT}\n\
                 print('after', d.clipboard.write('x', {{ primary = true }}))"
            ),
        );
        assert_eq!(calls, [("x".to_owned(), true)]);
        assert_eq!(
            lines,
            [
                "clipboard write failed: The compositor does not support primary selection",
                "after\tfalse",
            ],
            "{lines:?}"
        );
    }

    #[test]
    fn clipboard_read_asks_the_transport_for_its_clipboard_and_returns_its_text() {
        let (lines, reads) = clipboard_read_chunk(
            Ok(Some("hello".to_owned())),
            &format!(
                "{PORT}\n\
                 local text = d.clipboard.read()\n\
                 print('bare', text, type(text), #text)\n\
                 print('empty options', d.clipboard.read({{}}))\n\
                 print('nil options', d.clipboard.read(nil))\n\
                 print('primary', d.clipboard.read({{ primary = true }}))"
            ),
        );
        assert_eq!(
            reads,
            [false, false, false, true],
            "each read asks for the clipboard its options pick"
        );
        assert_eq!(
            lines,
            [
                "bare\thello\tstring\t5",
                "empty options\thello",
                "nil options\thello",
                "primary\thello",
            ],
            "the text comes back as a Lua string, and a good read logs nothing: {lines:?}"
        );
    }

    #[test]
    fn a_clipboard_read_of_no_text_answers_nil() {
        let (lines, reads) = clipboard_read_chunk(
            Ok(None),
            &format!(
                "{PORT}\n\
                 print('none', d.clipboard.read(), type(d.clipboard.read()))"
            ),
        );
        assert_eq!(reads, [false, false]);
        assert_eq!(lines, ["none\tnil\tnil"], "{lines:?}");
    }

    #[test]
    fn an_empty_clipboard_offer_reads_as_the_empty_string_not_nil() {
        let (lines, reads) = clipboard_read_chunk(
            Ok(Some(String::new())),
            &format!(
                "{PORT}\n\
                 local text = d.clipboard.read()\n\
                 print('empty', text, type(text), #text)"
            ),
        );
        assert_eq!(reads, [false]);
        assert_eq!(lines, ["empty\t\tstring\t0"], "{lines:?}");
    }

    #[test]
    fn a_wrong_clipboard_read_options_table_costs_one_line_nil_and_no_transport_call() {
        let (lines, reads) = clipboard_read_chunk(
            Ok(Some("hello".to_owned())),
            &format!(
                "{PORT}\n\
                 print('string', d.clipboard.read('regular'))\n\
                 print('boolean', d.clipboard.read(true))\n\
                 print('integer', d.clipboard.read(7))\n\
                 print('integer key', d.clipboard.read({{ [1] = 'y' }}))\n\
                 print('unknown option', d.clipboard.read({{ regular = true }}))\n\
                 print('string primary', d.clipboard.read({{ primary = 'yes' }}))\n\
                 print('integer primary', d.clipboard.read({{ primary = 1 }}))\n\
                 print('table primary', d.clipboard.read({{ primary = {{}} }}))\n\
                 print('after', 'ran on')"
            ),
        );
        let rejected = "clipboard read rejected: ";
        assert_eq!(
            lines,
            [
                format!("{rejected}the options are a string, not a table"),
                "string\tnil".to_owned(),
                format!("{rejected}the options are a boolean, not a table"),
                "boolean\tnil".to_owned(),
                format!("{rejected}the options are a integer, not a table"),
                "integer\tnil".to_owned(),
                format!("{rejected}an option key is of type integer, not string"),
                "integer key\tnil".to_owned(),
                format!("{rejected}unknown option 'regular' (primary)"),
                "unknown option\tnil".to_owned(),
                format!("{rejected}primary is of type string, not boolean"),
                "string primary\tnil".to_owned(),
                format!("{rejected}primary is of type integer, not boolean"),
                "integer primary\tnil".to_owned(),
                format!("{rejected}primary is of type table, not boolean"),
                "table primary\tnil".to_owned(),
                "after\tran on".to_owned(),
            ],
            "one line per bad options table, then the chunk's own next line: {lines:?}"
        );
        assert!(
            reads.is_empty(),
            "no bad options table reaches the transport: {reads:?}"
        );
    }

    #[test]
    fn a_clipboard_read_the_transport_refuses_answers_nil_at_its_one_line() {
        for (answer, line) in [
            (
                Err(ClipboardRefusal::OfferOverCap),
                "clipboard read refused: the offer is over the 1048576-byte clipboard cap",
            ),
            (
                Err(ClipboardRefusal::NotUtf8),
                "clipboard read failed: the offer is not UTF-8 text",
            ),
            (
                Err(ClipboardRefusal::Unavailable(
                    "The compositor does not support primary selection".to_owned(),
                )),
                "clipboard read failed: The compositor does not support primary selection",
            ),
        ] {
            let (lines, reads) = clipboard_read_chunk(
                answer,
                &format!(
                    "{PORT}\n\
                     print('after', d.clipboard.read({{ primary = true }}))"
                ),
            );
            assert_eq!(reads, [true], "{line}");
            assert_eq!(lines, [line.to_owned(), "after\tnil".to_owned()], "{line}");
        }
    }

    /// The docs' Clipboard example, lifted from docs/docs/plugin-state.md: the
    /// first fenced Lua block of its Clipboard section, so the pin runs
    /// what the docs teach and not a copy that could drift.
    fn docs_clipboard_example() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-state.md");
        let (_, rest) = docs
            .split_once("\n## Clipboard\n")
            .expect("the docs carry the Clipboard section");
        let (_, block) = rest
            .split_once("```lua\n")
            .expect("the section opens with its example");
        block
            .split_once("```")
            .expect("the example's fence closes")
            .0
            .trim_end()
    }

    /// A `command` stand-in for a bare interpreter: it runs the
    /// handler at once, where the host's registers it for a later run.
    const COMMAND_STUB: &str = "local dropterm = require('dropterm')\ndropterm.command = function(_, _, handler) handler() end";

    #[test]
    fn the_docs_clipboard_example_runs_as_written() {
        let recorder = Rc::new(ClipboardRecorder::reading(Ok(Some("hello".to_owned()))));
        let transport: Rc<dyn ClipboardTransport> = recorder.clone();
        let lines = clipboard_lines(
            transport,
            &format!("{COMMAND_STUB}\n{}", docs_clipboard_example()),
        );
        assert_eq!(
            *recorder.reads.borrow(),
            [false, true],
            "the example reads the clipboard, then the primary selection"
        );
        assert_eq!(
            *recorder.calls.borrow(),
            [("HELLO".to_owned(), false), ("chosen".to_owned(), true)],
            "the example writes the upper-cased text, then its choice to the primary selection"
        );
        assert!(
            lines.is_empty(),
            "the example's good calls log nothing: {lines:?}"
        );
    }

    /// Through the real host the port's table carries `clipboard`,
    /// and the table its two verbs. The pin calls no verb: the live
    /// transport stands behind it, in a session that may be the
    /// owner's own.
    #[test]
    fn the_port_carries_the_clipboard_table_and_its_two_verbs() {
        let dir = TempDir::new("clipboard-port");
        script(
            &dir,
            "keys.lua",
            &format!(
                "{PORT}\n\
                 local keys = {{}}\n\
                 for key in pairs(d) do keys[#keys + 1] = key end\n\
                 table.sort(keys)\n\
                 print('port', table.concat(keys, ' '))\n\
                 local verbs = {{}}\n\
                 for key in pairs(d.clipboard) do verbs[#verbs + 1] = key end\n\
                 table.sort(verbs)\n\
                 print('clipboard', table.concat(verbs, ' '))"
            ),
        );
        let host = LuaHost::new(&dir.0);
        emit(&host, "wake");
        let events = events_until_quiet(&host);
        let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        assert_eq!(
            prints(&lines),
            [
                "port\tclipboard command dialog emit hide on open_url output panel_view panels progress run send_text state status_segment styles tab_chips tab_rows tab_title tabs".to_owned(),
                "clipboard\tread write".to_owned(),
            ],
            "every shipped entry and `clipboard`, and no other; the table's two verbs: {events:?}"
        );
    }

    // --- the clipboard change: the permitted audience
    // (clipboard-signal, CS2) ---

    /// A permitted plugin's manifest (clipboard-signal spec): it
    /// declares `clipboard-watch` and loads at host start, since an
    /// event never activates a lazy plugin.
    const WATCHER_MANIFEST: &str =
        r#"{ "permissions": ["clipboard-watch"], "activation": ["on_startup"] }"#;

    /// The two plugins of the audience pins: `clip` asks, with
    /// `clip_handler` as its `clipboard-change` handler, and `quiet`
    /// does not; both load at start and both answer `ping`.
    fn watcher_and_quiet(dir: &TempDir, clip_handler: &str) {
        manifest(dir, "clip", WATCHER_MANIFEST);
        script(
            dir,
            "clip.lua",
            &format!(
                "{PORT}\n\
                 d.on('ping', function() print('ping', 'clip') end)\n\
                 {clip_handler}"
            ),
        );
        manifest(dir, "quiet", r#"{ "activation": ["on_startup"] }"#);
        script(
            dir,
            "quiet.lua",
            &format!(
                "{PORT}\n\
                 d.on('clipboard-change', function(p) print('quiet saw', #p.text) end)\n\
                 d.on('ping', function() print('ping', 'quiet') end)"
            ),
        );
    }

    /// Send one clipboard change, as the watch will (clipboard-signal
    /// spec): the event's text riding the command.
    fn change(host: &LuaHost, text: &str) {
        host.send(HostCommand::ClipboardChange {
            text: text.to_owned(),
        });
    }

    #[test]
    fn clipboard_change_reaches_the_permitted_plugin() {
        let dir = TempDir::new("clipboard-change");
        watcher_and_quiet(
            &dir,
            "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
        );
        let host = LuaHost::new(&dir.0);
        change(&host, "hello");
        let events = events_until_quiet(&host);
        let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        assert!(
            lines.iter().any(|line| line.contains("loaded clip")),
            "the permitted plugin is loaded: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("loaded quiet")),
            "the plain plugin is loaded too: {lines:?}"
        );
        assert_eq!(
            prints(&lines),
            ["clip saw\t5".to_owned()],
            "the permitted plugin's handler alone prints, once: {lines:?}"
        );
        // The neighbor proof: both plugins answer a bus event, so the
        // plain one's silence above is the audience's doing.
        emit(&host, "ping");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            ["ping\tclip".to_owned(), "ping\tquiet".to_owned()],
            "both answer the bus: {lines:?}"
        );
    }

    #[test]
    fn the_clipboard_change_payload_is_exactly_the_text_key() {
        let dir = TempDir::new("clipboard-change-payload");
        watcher_and_quiet(
            &dir,
            "d.on('clipboard-change', function(p, ctx)\n\
             local keys = {}\n\
             for key in pairs(p) do keys[#keys + 1] = key end\n\
             table.sort(keys)\n\
             print('payload', table.concat(keys, ' '), #p.text, p.text == 'line\\n', type(ctx), \
             ctx.settings ~= nil, ctx.tab)\n\
             end)",
        );
        let host = LuaHost::new(&dir.0);
        change(&host, "line\n");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            ["payload\ttext\t5\ttrue\ttable\ttrue\tnil".to_owned()],
            "one key; the text verbatim, its newline included; the settings ctx second, with no tab: {lines:?}"
        );
    }

    #[test]
    fn a_raising_clipboard_change_handler_costs_one_line_and_its_sibling_runs() {
        let dir = TempDir::new("clipboard-change-raise");
        watcher_and_quiet(
            &dir,
            "d.on('clipboard-change', function() error('kaboom') end)\n\
             d.on('clipboard-change', function(p) print('sibling saw', #p.text) end)",
        );
        let host = LuaHost::new(&dir.0);
        change(&host, "hello");
        let events = events_until_quiet(&host);
        let raises: Vec<String> = log_lines(&events)
            .into_iter()
            .filter(|line| line.contains("raised:"))
            .cloned()
            .collect();
        assert_eq!(raises.len(), 1, "exactly one raise line: {events:?}");
        assert!(
            raises[0].starts_with("dropterm: plugins: a handler for 'clipboard-change' raised: "),
            "the frame names the event: {}",
            raises[0]
        );
        assert!(raises[0].contains("kaboom"), "{}", raises[0]);
        // The raise line carries the traceback's tabs, so the sibling's
        // print is counted by its whole text rather than through
        // `prints`.
        let siblings = events
            .iter()
            .filter_map(|event| match event {
                HostEvent::Log(line) => Some(bare(line)),
                _ => None,
            })
            .filter(|line| *line == "sibling saw\t5")
            .count();
        assert_eq!(
            siblings, 1,
            "the sibling handler in the same plugin runs: {events:?}"
        );
    }

    #[test]
    fn send_text_in_a_clipboard_change_handler_drops() {
        let dir = TempDir::new("clipboard-change-send-text");
        watcher_and_quiet(
            &dir,
            "d.on('clipboard-change', function(p) d.send_text(p.text) end)",
        );
        let host = LuaHost::new(&dir.0);
        change(&host, "typed by a plugin");
        let events = events_until_quiet(&host);
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, HostEvent::SendText { .. })),
            "an event nobody typed cannot type into a pane: {events:?}"
        );
        let drops = log_lines(&events)
            .into_iter()
            .filter(|line| {
                *line == "dropterm: plugins: send_text dropped: no ctx tab on this dispatch"
            })
            .count();
        assert_eq!(drops, 1, "the standing line, once: {events:?}");
    }

    #[test]
    fn an_ownerless_handler_never_hears_a_clipboard_change() {
        let dir = TempDir::new("clipboard-change-ownerless");
        manifest(&dir, "clip", WATCHER_MANIFEST);
        script(
            &dir,
            "clip.lua",
            &format!(
                "{PORT}\n\
                 d.on('arm', function()\n\
                 d.on('clipboard-change', function() print('ownerless', 'saw') end)\n\
                 end)\n\
                 d.on('clipboard-change', function(p) print('clip saw', #p.text) end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        // A handler registered from inside a handler carries no owner.
        emit(&host, "arm");
        let _ = logs_until_quiet(&host);
        change(&host, "hello");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            ["clip saw\t5".to_owned()],
            "the load-time handler hears it; the ownerless one is in no plugin list: {lines:?}"
        );
        // The ownerless handler stands, and hears the bus: a scripted
        // emit of the name is an ordinary bus emit.
        host.send(HostCommand::Emit {
            event: "clipboard-change".to_owned(),
            payload: serde_json::json!({ "text": "bus" }),
        });
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            ["clip saw\t3".to_owned(), "ownerless\tsaw".to_owned()],
            "on the bus both run, in registration order: {lines:?}"
        );
    }

    #[test]
    fn a_clipboard_change_in_a_reload_burst_is_served_after_the_reload() {
        let dir = TempDir::new("clipboard-change-reload");
        manifest(&dir, "clip", WATCHER_MANIFEST);
        script(
            &dir,
            "clip.lua",
            &format!(
                "{PORT}\n\
                 d.on('clipboard-change', function() print('generation one') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        script(
            &dir,
            "clip.lua",
            &format!(
                "{PORT}\n\
                 d.on('clipboard-change', function() print('generation two') end)"
            ),
        );
        // The change lands right behind a reload: held through it, and
        // served once on the generation it builds.
        host.send(HostCommand::Reload);
        change(&host, "hello");
        let mut lines = logs_until(&host, |line| bare(line) == "generation two", LONG_WAIT);
        lines.extend(logs_until_quiet(&host));
        let generations: Vec<&str> = lines
            .iter()
            .filter_map(|line| bare(line).strip_prefix("generation "))
            .collect();
        assert_eq!(
            generations,
            ["two"],
            "held across the reload, served once on the reloaded generation: {lines:?}"
        );
    }

    #[test]
    fn a_clipboard_change_as_the_first_command_spawns_the_host() {
        let dir = TempDir::new("clipboard-change-first");
        watcher_and_quiet(
            &dir,
            "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
        );
        let host = LuaHost::new(&dir.0);
        assert!(!host.spawned(), "nothing spawned before a command");
        change(&host, "hello");
        assert!(host.spawned(), "the first command materialized the host");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            ["clip saw\t5".to_owned()],
            "the lazy load ran, and the change reached the permitted plugin: {lines:?}"
        );
    }

    // --- the clipboard watch, end to end over a fake (clipboard-signal, CS3) ---

    #[test]
    fn a_clipboard_change_over_a_fake_watch_reaches_the_permitted_plugin() {
        let dir = TempDir::new("clipboard-watch-change");
        watcher_and_quiet(
            &dir,
            "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
        );
        let fake = FakeWatch::new();
        let mut host = LuaHost::new(&dir.0);
        host.watch_clipboard(fake.sessions());
        assert!(!host.spawned(), "arming spawns nothing");
        host.clipboard_watch_permitted(&BTreeSet::from(["clip".to_owned()]));
        // The change is the channel's first command.
        fake.feed(FakeStep::Text(b"hello".to_vec()));
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("clip saw")),
            LONG_WAIT,
        );
        assert!(
            host.spawned(),
            "the change as the first command spawned the host"
        );
        let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        lines.extend(logs_until_quiet(&host));
        assert!(
            lines.iter().any(|line| line.contains("loaded clip")),
            "the permitted plugin is loaded: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("loaded quiet")),
            "the plain plugin is loaded too: {lines:?}"
        );
        assert_eq!(
            prints(&lines),
            ["clip saw\t5".to_owned()],
            "the step's text reaches the permitted plugin's handler, once: {lines:?}"
        );
    }

    #[test]
    fn an_unarmed_host_ignores_the_clipboard_permitted_set() {
        let dir = TempDir::new("clipboard-watch-unarmed");
        watcher_and_quiet(
            &dir,
            "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
        );
        let host = LuaHost::new(&dir.0);
        host.clipboard_watch_permitted(&BTreeSet::from(["clip".to_owned()]));
        host.clipboard_watch_permitted(&BTreeSet::new());
        assert!(!host.spawned(), "nothing starts and nothing spawns");
        assert!(
            matches!(
                host.events.recv_timeout(Duration::from_millis(50)),
                Err(RecvTimeoutError::Timeout)
            ),
            "and no event lands"
        );
    }

    // --- the docs pins of the clipboard change (clipboard-signal, CS5) ---

    /// The spec's example handler, verbatim (the Objective's; from CS5
    /// on docs/docs/plugin-state.md's "Clipboard change" carries the same text).
    const CLIPBOARD_CHANGE_EXAMPLE: &str = "local dropterm = require('dropterm')

dropterm.on('clipboard-change', function(p)
  print('copied', #p.text) -- { text }: what the clipboard holds now
end)";

    /// The docs' Clipboard change example, lifted from
    /// docs/docs/plugin-state.md: the first fenced Lua block of its section.
    fn docs_clipboard_change_example() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-state.md");
        let (_, rest) = docs
            .split_once("\n## Clipboard change\n")
            .expect("the docs carry the Clipboard change section");
        let (_, block) = rest
            .split_once("```lua\n")
            .expect("the section opens with its example");
        block
            .split_once("```")
            .expect("the example's fence closes")
            .0
            .trim_end()
    }

    /// The docs' Permissions example manifest, lifted from
    /// docs/docs/plugin-manifest.md: the first fenced JSON block of its
    /// subsection.
    fn docs_permissions_manifest() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-manifest.md");
        let (_, rest) = docs
            .split_once("\n### Permissions\n")
            .expect("the docs carry the Permissions subsection");
        let (_, block) = rest
            .split_once("```json\n")
            .expect("the subsection opens with its example");
        block
            .split_once("```")
            .expect("the example's fence closes")
            .0
            .trim_end()
    }

    #[test]
    fn the_docs_carry_the_clipboard_change_example_verbatim() {
        assert_eq!(
            docs_clipboard_change_example(),
            CLIPBOARD_CHANGE_EXAMPLE,
            "docs/docs/plugin-state.md's Clipboard change example must carry the spec's Lua verbatim"
        );
    }

    /// The docs' example as a plugin author copies it: the Permissions
    /// example's manifest with the Clipboard change example's script,
    /// and one copy over a fake watch.
    #[test]
    fn the_docs_clipboard_change_example_runs_as_written() {
        let dir = TempDir::new("docs-clipboard-change");
        manifest(&dir, "clip", docs_permissions_manifest());
        script(&dir, "clip.lua", docs_clipboard_change_example());
        let fake = FakeWatch::new();
        let mut host = LuaHost::new(&dir.0);
        host.watch_clipboard(fake.sessions());
        host.clipboard_watch_permitted(&BTreeSet::from(["clip".to_owned()]));
        fake.feed(FakeStep::Text(b"hello".to_vec()));
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("copied")),
            LONG_WAIT,
        );
        let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            prints(&lines),
            ["copied\t5".to_owned()],
            "a fake step of hello prints copied with 5: {lines:?}"
        );
    }
    // --- the link-open chain (link-hooks Task 3) ---

    /// Send one link ask under `token`: a tagged link for `url`,
    /// clicked on `tab`. The shape every chain test asks with.
    fn ask_link(host: &LuaHost, token: u64, tab: u32, url: &str) {
        host.send(HostCommand::LinkOpen {
            token,
            tab,
            link: LinkAsk {
                hit: LinkHit {
                    kind: LinkKind::Tagged,
                    url: url.to_owned(),
                    text: url.to_owned(),
                    path: None,
                    line: None,
                    col: None,
                },
                via: LinkVia::Click,
            },
        });
    }

    /// The whole round an ask draws out of the host: wait for the one
    /// reply the token names (a slow trip sleeps wall-clock time, so
    /// the reply is waited on, never assumed), then drain to the
    /// silence, and hand the log lines back for the handler-behavior
    /// asserts. One stream per round: the lines and the reply read
    /// from the same collected events.
    fn link_round(host: &LuaHost, token: u64) -> (LinkAnswer, bool, Vec<String>) {
        let mut events = events_until(
            host,
            |event| matches!(event, HostEvent::LinkAnswer { token: t, .. } if *t == token),
            LONG_WAIT,
        );
        events.extend(events_until_quiet(host));
        let (answer, stale) = events
            .iter()
            .find_map(|event| match event {
                HostEvent::LinkAnswer {
                    token: t,
                    answer,
                    stale,
                } if *t == token => Some((answer.clone(), *stale)),
                _ => None,
            })
            .expect("the chain replies exactly once");
        let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        (answer, stale, lines)
    }

    #[test]
    fn the_first_claimed_answer_stops_the_chain() {
        // Three handlers, each printing its own word: only the first's
        // word prints, and the reply is its claim. The handlers behind
        // a decision never run.
        let dir = TempDir::new("link-chain-claim");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('a saw', p.url)\n\
                   return {{ handled = true }}\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('b saw', p.url)\n\
                   return {{ handled = true }}\n\
                 end)"
            ),
        );
        script(
            &dir,
            "c.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p) print('c saw', p.url) end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 1, 4, "https://example.org");
        let (answer, stale, lines) = link_round(&host, 1);
        assert_eq!(answer, LinkAnswer::Claimed);
        assert!(!stale, "a swift chain replies fresh");
        assert_eq!(
            prints(&lines),
            ["a saw\thttps://example.org".to_owned()],
            "the first handler ran, and nobody behind it: {lines:?}"
        );
    }

    #[test]
    fn a_warn_wins_over_a_later_claimed() {
        // The first handler refuses with the text, the second would
        // claim: the reply is the warn, and the claimer never ran.
        let dir = TempDir::new("link-chain-warn");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('a refuses', p.url)\n\
                   return {{ warn = 'no' }}\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('b claims', p.url)\n\
                   return {{ handled = true }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 2, 4, "dropterm://dropterm.quit");
        let (answer, _stale, lines) = link_round(&host, 2);
        assert_eq!(answer, LinkAnswer::Warn("no".to_owned()));
        assert_eq!(
            prints(&lines),
            ["a refuses\tdropterm://dropterm.quit".to_owned()],
            "the warner ran alone: {lines:?}"
        );
    }

    #[test]
    fn every_handler_passing_replies_pass_once() {
        // Two handlers that return nothing: both run, the reply is
        // Pass, and exactly one reply is sent for the one ask.
        let dir = TempDir::new("link-chain-pass");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p) print('a passed', p.url) end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p) return nil end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 3, 4, "mailto:a@b.c");
        let (answer, stale, lines) = link_round(&host, 3);
        assert_eq!(answer, LinkAnswer::Pass);
        assert!(!stale, "a pass costs no wait");
        assert_eq!(
            prints(&lines),
            ["a passed\tmailto:a@b.c".to_owned()],
            "every passing handler ran: {lines:?}"
        );
        // No second reply follows the quiet.
        assert!(
            !events_until_quiet(&host)
                .iter()
                .any(|event| matches!(event, HostEvent::LinkAnswer { .. })),
            "the chain replies once"
        );
    }

    #[test]
    fn a_bad_answer_shape_costs_one_line_and_passes() {
        // A string answer, and a table carrying a key the chain does
        // not know: each costs one line, and each ask still replies
        // Pass once.
        let dir = TempDir::new("link-chain-bad");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p) return 'yes' end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 4, 4, "https://example.org");
        let (answer, _stale, lines) = link_round(&host, 4);
        assert_eq!(answer, LinkAnswer::Pass);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("answered a shape"))
                .count(),
            1,
            "a non-table answer costs exactly one line: {lines:?}"
        );
        // The unknown-key table: another one-liner, another pass. The
        // decided shapes stay legal on the same handler.
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   if p.url == 'second' then return {{ nope = 1 }} end\n\
                   return {{ handled = false }}\n\
                 end)"
            ),
        );
        ask_link(&host, 5, 4, "second");
        let (answer, _stale, lines) = link_round(&host, 5);
        assert_eq!(answer, LinkAnswer::Pass);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("answered a shape"))
                .count(),
            1,
            "an unknown key costs exactly one line: {lines:?}"
        );
    }

    #[test]
    fn a_raising_handler_passes_and_costs_one_line() {
        // The raise is `dispatch`'s rule: one line, the chain passes
        // over it, and the next handler's claim still wins.
        let dir = TempDir::new("link-chain-raise");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p) error('kaboom') end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p) return {{ handled = true }} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 6, 4, "https://example.org");
        let (answer, _stale, lines) = link_round(&host, 6);
        assert_eq!(answer, LinkAnswer::Claimed);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("raised:") && line.contains("kaboom"))
                .count(),
            1,
            "the raise costs exactly one line: {lines:?}"
        );
    }

    #[test]
    fn a_scoped_tab_asks_only_its_allowed_plugins() {
        // Tab 7 is scoped to `a`: its claim wins and `b` never runs.
        // Tab 8 stays on the bus: `b`'s warn wins there. The ask's own
        // tab is the scope key, the rule every per-tab dispatch
        // follows.
        let dir = TempDir::new("link-chain-scope");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('a on', p.tab)\n\
                   if p.tab == 7 then return {{ handled = true }} end\n\
                 end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('b on', p.tab)\n\
                   return {{ warn = 'b only' }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        scope(&host, 7, &["a"]);
        ask_link(&host, 7, 7, "https://example.org");
        let (answer, _stale, lines) = link_round(&host, 7);
        assert_eq!(answer, LinkAnswer::Claimed);
        assert_eq!(
            prints(&lines),
            ["a on\t7".to_owned()],
            "the scoped tab asks a alone: {lines:?}"
        );
        ask_link(&host, 8, 8, "https://example.org");
        let (answer, _stale, lines) = link_round(&host, 8);
        assert_eq!(answer, LinkAnswer::Warn("b only".to_owned()));
        assert_eq!(
            prints(&lines),
            ["a on\t8".to_owned(), "b on\t8".to_owned()],
            "the unscoped tab asks both, in registration order: {lines:?}"
        );
    }

    #[test]
    fn a_chain_nobody_claims_replies_pass_at_once() {
        // Three handlers that all pass on a tagged link, one claiming
        // only on a path: the tagged ask runs them all and replies
        // Pass — no decided answer, no wait. The reply is fresh.
        let dir = TempDir::new("link-chain-nobody");
        for name in ["a.lua", "b.lua", "c.lua"] {
            script(
                &dir,
                name,
                &format!(
                    "{PORT}\n\
                     d.on('link-open', function(p)\n\
                       if p.kind == 'path' then return {{ handled = true }} end\n\
                     end)"
                ),
            );
        }
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 9, 4, "https://example.org");
        let (answer, stale, _lines) = link_round(&host, 9);
        assert_eq!(answer, LinkAnswer::Pass);
        assert!(!stale, "a chain nobody claims waits out no bound");
    }

    #[test]
    fn a_link_ask_wakes_a_dormant_host() {
        // An empty plugins dir, a host that has never run: the ask is
        // the first command, and its reply still lands. Criterion 10's
        // wake half; the embedded half is Task 8's.
        let dir = TempDir::new("link-chain-wake");
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 10, 4, "https://example.org");
        let (answer, _stale, _lines) = link_round(&host, 10);
        assert_eq!(answer, LinkAnswer::Pass);
    }

    #[test]
    fn an_answer_past_the_soft_bound_is_marked_stale() {
        // One handler spinning past the soft bound and then claiming:
        // the reply still lands once, marked stale.
        let dir = TempDir::new("link-chain-stale");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{ handled = true }}\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 11, 4, "https://example.org");
        let (answer, stale, lines) = link_round(&host, 11);
        assert_eq!(answer, LinkAnswer::Claimed);
        assert!(stale, "a trip past the soft bound replies stale");
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("going stale"))
                .count(),
            1,
            "the stale line fires once: {lines:?}"
        );
    }

    #[test]
    fn a_scripted_emit_of_link_open_stays_an_ordinary_bus_emit() {
        // The chain's name is not a reserved emit word: a script
        // emitting it dispatches over the bus and never draws a
        // LinkAnswer.
        let dir = TempDir::new("link-chain-emit");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p) print('bus', p.where) end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\n\
                 d.emit('link-open', {{ where = 'here' }})"
            ),
        );
        let host = LuaHost::new(&dir.0);
        // One unrelated emit wakes the host, whose first load runs
        // both scripts in dir order: a registers, b emits.
        emit(&host, "unrelated");
        let events = events_until_quiet(&host);
        let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        assert_eq!(
            prints(&lines),
            ["bus\there".to_owned()],
            "the scripted emit dispatches over the bus: {lines:?}"
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, HostEvent::LinkAnswer { .. })),
            "a scripted emit of the chain's name answers nothing"
        );
    }

    // --- the embedded core-links plugin (link-hooks Task 8) ---

    /// One embedded round: wait for the token's reply, drain to the
    /// silence, hand back the events for the emits the handler made.
    /// [`link_round`]'s events-and-answer shape: the round reads from
    /// one collected stream.
    fn embedded_round(host: &LuaHost, token: u64) -> (Vec<HostEvent>, LinkAnswer, bool) {
        let mut events = events_until(
            host,
            |event| matches!(event, HostEvent::LinkAnswer { token: t, .. } if *t == token),
            LONG_WAIT,
        );
        events.extend(events_until_quiet(host));
        let (answer, stale) = events
            .iter()
            .find_map(|event| match event {
                HostEvent::LinkAnswer {
                    token: t,
                    answer,
                    stale,
                } if *t == token => Some((answer.clone(), *stale)),
                _ => None,
            })
            .expect("the chain replies exactly once");
        (events, answer, stale)
    }

    #[test]
    fn the_embedded_plugin_answers_after_every_user_plugin() {
        // A user handler that passes everything: the chain's user
        // pass decides nothing, and the embedded `core-links` answers
        // from the last seat — the open leaves, the chain claims.
        // The user handler's word prints first, the two-pass order's
        // own trace.
        let dir = TempDir::new("core-links-last");
        script(
            &dir,
            "mine.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('mine passed', p.url)\n\
                 end)"
            ),
        );
        let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
        ask_link(&host, 1, 2, "https://example.org/last-seat");
        let (events, answer, stale) = embedded_round(&host, 1);
        assert_eq!(
            answer,
            LinkAnswer::Claimed,
            "the embedded plugin took the link the user passed over"
        );
        assert!(!stale, "the embedded answer rides inside the bound");
        assert_eq!(
            open_urls(&events),
            [("https://example.org/last-seat".to_owned(), true)],
            "the embedded floor's open, hide set"
        );
        let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        assert_eq!(
            prints(&lines),
            ["mine passed\thttps://example.org/last-seat".to_owned()],
            "the user handler ran before the embedded answer: the two-pass order"
        );
    }

    #[test]
    fn a_web_link_yields_open_url_then_a_claim() {
        let dir = TempDir::new("core-links-web");
        let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
        ask_link(&host, 1, 2, "https://example.org/page");
        let (events, answer, _stale) = embedded_round(&host, 1);
        assert_eq!(
            answer,
            LinkAnswer::Claimed,
            "the floor claims what it opens"
        );
        assert_eq!(
            open_urls(&events),
            [("https://example.org/page".to_owned(), true)],
            "one open, hide set"
        );
        let open_pos = events
            .iter()
            .position(|event| matches!(event, HostEvent::OpenUrl { .. }))
            .expect("the open");
        let reply_pos = events
            .iter()
            .position(|event| matches!(event, HostEvent::LinkAnswer { token: 1, .. }))
            .expect("the reply");
        assert!(
            open_pos < reply_pos,
            "the open leaves before the chain's claim: {events:?}"
        );
    }

    #[test]
    fn a_foreign_file_link_yields_the_warn() {
        let dir = TempDir::new("core-links-file");
        let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
        ask_link(&host, 1, 2, "file://bigbox/share/report.pdf");
        let (events, answer, _stale) = embedded_round(&host, 1);
        assert_eq!(
            answer,
            LinkAnswer::Warn("That file is on another machine".to_owned()),
            "the foreign host's file is refused with the spec's text"
        );
        assert!(
            open_urls(&events).is_empty(),
            "nothing opens for a foreign file: {events:?}"
        );
    }

    #[test]
    fn a_foreign_namespace_yields_a_pass() {
        let dir = TempDir::new("core-links-foreign");
        let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
        // A web ask first proves the embedded plugin is loaded and
        // answering: the pass below is its `another namespace` branch,
        // never an empty registry's.
        ask_link(&host, 1, 2, "https://example.org/proof");
        let (events, answer, _stale) = embedded_round(&host, 1);
        assert_eq!(answer, LinkAnswer::Claimed, "the floor stands loaded");
        assert_eq!(open_urls(&events).len(), 1, "and it opens");
        ask_link(&host, 2, 2, "dropterm://other.greet");
        let (events, answer, _stale) = embedded_round(&host, 2);
        assert_eq!(
            answer,
            LinkAnswer::Pass,
            "another namespace's owner answers: the floor passes"
        );
        assert!(
            open_urls(&events).is_empty() && row_runs(&events).is_empty(),
            "the pass emits nothing: {events:?}"
        );
    }

    #[test]
    fn a_link_ask_loads_the_embedded_plugin_in_a_session_with_no_plugins_dir() {
        // The plugins dir does not exist at all: the ask loads the
        // embedded plugin and gets its answer anyway (criterion 10's
        // embedded half).
        let missing = std::env::temp_dir().join(format!(
            "dropterm-no-plugins-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock stands")
                .as_nanos()
        ));
        let host = LuaHost::with_embedded(missing, plugins_manifest::core_plugins());
        ask_link(&host, 1, 2, "https://example.org/boot");
        let (events, answer, _stale) = embedded_round(&host, 1);
        assert_eq!(
            answer,
            LinkAnswer::Claimed,
            "the embedded plugin loaded and claimed"
        );
        assert_eq!(
            open_urls(&events),
            [("https://example.org/boot".to_owned(), true)],
            "its open left with the ask's address"
        );
    }

    // --- the link-hover forward (link-hooks Task 4) ---

    /// A link-watch declarer's manifest: the permission plus the
    /// startup load, since an event never activates a lazy plugin.
    const LINK_WATCHER_MANIFEST: &str =
        r#"{ "permissions": ["link-watch"], "activation": ["on_startup"] }"#;

    /// Send one hover: the tagged hit for `url` on `tab`, or the
    /// leave when `url` is none.
    fn hover(host: &LuaHost, tab: u32, url: Option<&str>) {
        host.send(HostCommand::LinkHover {
            tab,
            link: url.map(|url| LinkHit {
                kind: LinkKind::Tagged,
                url: url.to_owned(),
                text: url.to_owned(),
                path: None,
                line: None,
                col: None,
            }),
        });
    }

    #[test]
    fn a_hover_reaches_a_link_watch_declarer_alone() {
        // The watcher declares and hears; the quiet plugin registers
        // for the same name and never does. The payload is the shared
        // shape with no via: hover has one origin.
        let dir = TempDir::new("link-hover-audience");
        manifest(&dir, "watcher", LINK_WATCHER_MANIFEST);
        script(
            &dir,
            "watcher.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-hover', function(p, ctx)\n\
                   print('hover saw', p.tab, p.url, p.kind, p.via == nil, type(ctx))\n\
                 end)"
            ),
        );
        manifest(&dir, "quiet", r#"{ "activation": ["on_startup"] }"#);
        script(
            &dir,
            "quiet.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-hover', function(p) print('quiet saw', p.url) end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        hover(&host, 5, Some("https://example.org"));
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("hover saw")),
            LONG_WAIT,
        );
        let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            prints(&lines),
            ["hover saw\t5\thttps://example.org\ttagged\ttrue\ttable".to_owned()],
            "the declarer's handler alone, the shared shape minus via: {lines:?}"
        );
    }

    #[test]
    fn a_hover_leave_is_the_tab_alone() {
        // The leave's payload is one key: the tab.
        let dir = TempDir::new("link-hover-leave");
        manifest(&dir, "watcher", LINK_WATCHER_MANIFEST);
        script(
            &dir,
            "watcher.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-hover', function(p)\n\
                   local keys = {{}}\n\
                   for key in pairs(p) do keys[#keys + 1] = key end\n\
                   table.sort(keys)\n\
                   print('leave', table.concat(keys, ' '), p.tab)\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        hover(&host, 7, None);
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("leave")),
            LONG_WAIT,
        );
        let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
        lines.extend(logs_until_quiet(&host));
        assert_eq!(
            prints(&lines),
            ["leave\ttab\t7".to_owned()],
            "the leave carries the tab alone: {lines:?}"
        );
    }

    #[test]
    fn a_hover_handlers_return_is_dropped() {
        // Watch-only: whatever the handler answers, nothing comes
        // back — no LinkAnswer ever leaves the host for a hover.
        let dir = TempDir::new("link-hover-dropped");
        manifest(&dir, "watcher", LINK_WATCHER_MANIFEST);
        script(
            &dir,
            "watcher.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-hover', function(p) return {{ handled = true }} end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        hover(&host, 5, Some("https://example.org"));
        let events = events_until_quiet(&host);
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, HostEvent::LinkAnswer { .. })),
            "a hover's returns are dropped: {events:?}"
        );
    }

    #[test]
    fn a_scripted_emit_of_link_hover_stays_an_ordinary_bus_emit() {
        // The hover's name is not a reserved emit word either: a
        // script emitting it dispatches over the bus.
        let dir = TempDir::new("link-hover-emit");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-hover', function(p) print('bus', p.where) end)"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!("{PORT}\nd.emit('link-hover', {{ where = 'here' }})"),
        );
        let host = LuaHost::new(&dir.0);
        // One unrelated emit wakes the host, whose first load runs
        // both scripts in dir order: a registers, b emits.
        emit(&host, "unrelated");
        let lines = logs_until_quiet(&host);
        assert_eq!(
            prints(&lines),
            ["bus\there".to_owned()],
            "the scripted emit dispatches over the bus: {lines:?}"
        );
    }

    // --- the core rules and their proof (link-open Task 3) ---

    /// The parity pin, alone in a module so the chunk's `just test
    /// default_rule` reaches it beside the rule's own pins in `links`.
    mod default_rule {
        use super::*;
        use crate::core::links::{DefaultAction, default_rule};

        /// What the embedded plugin did with one link, read in the
        /// rule's own vocabulary: a claim over its open or its row
        /// run, the warn's text — and a pass, which is the plugin
        /// leaving the link to the Rust floor, so the floor's answer
        /// stands in for it.
        fn plugin_answer(
            events: &[HostEvent],
            answer: &LinkAnswer,
            hit: &LinkHit,
        ) -> DefaultAction {
            match answer {
                LinkAnswer::Claimed => {
                    let opens = open_urls(events);
                    let runs = row_runs(events);
                    assert!(
                        opens.is_empty() || runs.is_empty(),
                        "one claim, one act: {events:?}"
                    );
                    if let [(url, true)] = opens.as_slice() {
                        DefaultAction::Open(url.clone())
                    } else if let [(_, name, args)] = runs.as_slice() {
                        DefaultAction::RunRow {
                            name: name.clone(),
                            args: args.clone(),
                        }
                    } else {
                        panic!("a claim with no act: {events:?}");
                    }
                }
                LinkAnswer::Warn(text) => DefaultAction::Verdict(text.clone()),
                LinkAnswer::Pass => {
                    assert!(
                        open_urls(events).is_empty() && row_runs(events).is_empty(),
                        "the pass emits nothing: {events:?}"
                    );
                    default_rule(hit)
                }
            }
        }

        #[test]
        fn the_core_plugin_and_the_default_rule_agree_on_every_branch() {
            // The embedded `core-links` plugin and the Rust floor
            // answer the same five links the same way, so the two
            // cannot drift: a later module that adds an address shape
            // extends both, and this pin keeps them equal.
            let dir = TempDir::new("core-links-parity");
            let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
            let links = [
                ("https://example.org/page", "a web link"),
                ("dropterm://dropterm.quit", "a dropterm. action"),
                ("dropterm://other.greet", "a foreign namespace"),
                ("dropterm://", "a malformed dropterm:// address"),
                (
                    "file://bigbox/share/report.pdf",
                    "a foreign file:// address",
                ),
            ];
            for (token, (url, what)) in (1..).zip(links) {
                let hit = LinkHit {
                    kind: LinkKind::Tagged,
                    url: url.to_owned(),
                    text: url.to_owned(),
                    path: None,
                    line: None,
                    col: None,
                };
                ask_link(&host, token, 2, url);
                let (events, answer, stale) = embedded_round(&host, token);
                assert!(!stale, "{what}: the answer rides inside the bound");
                assert_eq!(
                    plugin_answer(&events, &answer, &hit),
                    default_rule(&hit),
                    "{what}: {url}"
                );
            }
        }
    }
}
