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
mod tests;
