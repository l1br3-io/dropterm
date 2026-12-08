// SPDX-License-Identifier: GPL-3.0-only

//! Every call out to plugin handlers: audiences, the link chain, providers, scripts, commands.

use std::time::Instant;

use super::host_thread::{
    ActivationState, Generation, SharedManifests, SharedSettings, TimeoutFrame, settings_object,
};
use super::{
    BTreeSet, CommandRow, Function, HostEvent, LINK_OPEN_EVENT, LinkAnswer, LinkAsk, Lua,
    LuaSerdeExt, MenuSite, MultiValue, PanelAnswerRow, PanelSeat, PanelViewRow, Path, Rc,
    SCRIPT_FILE_NAME, SOFT_BOUND, Sender, StatusInputs, TabChipValue, TabChipsAsk, TabContent,
    TabDecoration, TabLabel, TabRowValue, TabRowsAsk, TabScopes, TabTitleAsk, TabTitleValue, Table,
    Value, log, merge_decoration, plugins_manifest,
};

/// Deliver one event to every handler registered under it, on this thread,
/// in registration order. An event nobody registered for dispatches to
/// nobody, silently. A raising handler costs one log line and never stops
/// its siblings, unless the raise is the hard cap's abort, which the hook
/// already logged and which unwinds every nested dispatch: a scripted
/// `emit` inside a handler shares the enclosing dispatch's frame, so the
/// bounds measure the whole command's work, nested emits included. The
/// audience narrows who runs; it never reorders them.
///
/// Who one dispatch reaches. The bus-wide callers pass [`Audience::Bus`]; a
/// rail field's event passes the view's owner, so it reaches that plugin's
/// handlers alone. An entry with no owner (a handler registered from inside
/// a handler) is in no plugin list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Audience<'a> {
    /// Every handler registered for the event.
    Bus,
    /// Only the handlers whose entry carries one of these plugins.
    Plugins(&'a BTreeSet<String>),
}

impl<'a> Audience<'a> {
    /// Who a dispatch under the frame's ctx tab reaches: the tab's scope
    /// when the tab is scoped, the bus otherwise. The host-driven `Emit`
    /// and a scripted `emit` both resolve through here, which is what makes
    /// a nested emit inherit its enclosing dispatch's scope: it never
    /// begins a unit, so the ctx tab it reads is the enclosing dispatch's.
    pub(super) fn under_ctx_tab(scopes: &'a TabScopes, frame: &TimeoutFrame) -> Self {
        match tab_audience(scopes, frame) {
            Some(allowed) => Self::Plugins(allowed),
            None => Self::Bus,
        }
    }
}

/// The scope `tab` is under: the plugins allowed to reach it, or `None`
/// when the map does not list the tab and it stands on the bus. The one
/// lookup: no dispatch site reads the map itself, so the rule cannot fork
/// between them.
fn tab_scope(scopes: &TabScopes, tab: u32) -> Option<&BTreeSet<String>> {
    scopes.get(&tab)
}

/// The scope the dispatch on the frame is under: [`tab_scope`] for the
/// frame's ctx tab, `None` too when the dispatch carries no tab.
pub(super) fn tab_audience<'a>(
    scopes: &'a TabScopes,
    frame: &TimeoutFrame,
) -> Option<&'a BTreeSet<String>> {
    frame.ctx_tab.get().and_then(|tab| tab_scope(scopes, tab))
}

/// Whether `tab`'s scope lets `owner` reach it, for a dispatch site
/// that holds a tab id and an owner instead of a frame (the run gate,
/// the asks). An unscoped tab admits everyone; a scoped tab admits a
/// listed owner alone, so an ownerless entry, in no set, is left out.
pub(super) fn scope_admits(scopes: &TabScopes, tab: u32, owner: Option<&str>) -> bool {
    match tab_scope(scopes, tab) {
        None => true,
        Some(allowed) => owner.is_some_and(|owner| allowed.contains(owner)),
    }
}

/// Who a command run of `name` would answer under: the run gate's
/// resolution, which has to tell three cases apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CommandOwner {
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

/// The plugin a command run of `name` would run under, as [`CommandOwner`]
/// spells the three cases.
pub(super) fn command_owner(commands: &Table, state: &ActivationState, name: &str) -> CommandOwner {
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
pub(super) fn dispatch(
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
            // Unreachable for JSON payloads; honest if it ever fires: the
            // handler is skipped, with one line.
            log(
                events,
                format!("the settings carry for '{event}' would not convert"),
            );
            continue;
        };
        // The payload stays the handler's first argument exactly as
        // documented; the settings ctx rides the second, so an existing
        // one-parameter handler ignores it and a settings-aware one reads
        // it.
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

/// Ask the `link-open` chain for one link, the walk its own beside
/// [`dispatch`] because it needs the answers: the user handlers first in
/// registration order, then the `core-links`-owned ones. The embedded
/// plugins register before the user's, so the two passes keep the user's
/// handlers first. The first decided answer wins and the handlers behind it
/// never run; a chain nobody decides replies `Pass` at once. Only handlers
/// whose owner the tab's scope admits are asked ([`scope_admits`], the rule
/// every per-tab dispatch follows). A raising handler costs one line and
/// passes; the hard cap's abort unwinds with no reply, as every ask's does.
/// Exactly one [`HostEvent::LinkAnswer`] is sent, one per ask, stale-marked
/// past the soft bound. The bound is the ask's own `deadline`, the one the
/// shell times the same wait by: an ask reached past it is stale before
/// anyone is asked, and the walk's unit runs on it.
#[expect(
    clippy::too_many_arguments,
    reason = "the walk's seats one each: the ask's four facts (token, tab, link and the deadline the shell times it by), the scopes, the generation, the events and the frame"
)]
pub(super) fn ask_link_open(
    generation: &Generation,
    token: u64,
    tab: u32,
    link: &LinkAsk,
    deadline: Instant,
    scopes: &TabScopes,
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
) {
    if Instant::now() >= deadline {
        // The shell's floor has acted at the bound, or is about to: a
        // walk now would act a second time.
        log(
            events,
            "the link-open ask reached the host past its bound: stale, nobody asked",
        );
        let _ = events.send(HostEvent::LinkAnswer {
            token,
            answer: LinkAnswer::Pass,
            stale: true,
        });
        return;
    }
    // The walk's unit begins here, on the ask's own deadline: the soft
    // bound arms over the whole trip, the reply marks what outlived it.
    // The link's tab is the ctx tab from here on, so a handler's calls
    // act on the link's own pane.
    frame.begin(true, format_args!("the link-open ask"));
    frame.soft_deadline.set(deadline);
    frame.ctx_tab.set(Some(tab));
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
    // `LinkHit::payload`'s keys and nothing else.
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
        // Nobody registered for the chain: the reply is immediate, and the
        // shell's floor takes it (link-open's safety net).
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
                // Unreachable for JSON payloads; honest if it ever fires:
                // the handler is skipped, with one line.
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
                        // unwinds with no reply, as every ask's hard cap
                        // does.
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

/// Send the chain's one reply: the answer as the walk left it, stale when
/// the unit outlived its soft bound (the ask's deadline).
fn reply_link_answer(
    events: &Sender<HostEvent>,
    token: u64,
    answer: LinkAnswer,
    frame: &TimeoutFrame,
) {
    let stale = frame.past_soft_bound();
    let _ = events.send(HostEvent::LinkAnswer {
        token,
        answer,
        stale,
    });
}

/// Read one handler's answer: `{ handled = true }` claims, `{ warn = 'text'
/// }` refuses with its text, and every undecided shape (no return, nil, the
/// empty table, `{ handled = false }`) passes without a line. A non-table
/// answer, a table carrying a key the chain does not know, or a malformed
/// `handled`/`warn` value costs one log line (the `Err`) and passes. Both
/// keys present, the warn takes it: a refusal is the more specific intent.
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

/// Forward scripts' `print` to the host's log, the only channel a headless
/// host has: one line per call, arguments tab-joined like Lua's own
/// `print`.
pub(super) fn install_print(lua: &Lua, events: &Sender<HostEvent>) -> mlua::Result<()> {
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
pub(super) fn display_value(lua: &Lua, value: Value) -> String {
    match value {
        Value::Nil => "nil".to_owned(),
        Value::Boolean(flag) => flag.to_string(),
        other => match lua.coerce_string(other) {
            Ok(Some(text)) => text.to_string_lossy(),
            _ => "value".to_owned(),
        },
    }
}

/// The most one channel line carries, in bytes: a longer line is cut there,
/// on its character boundary. With the shell's line count this bounds what
/// the rail lays out.
pub(super) const MAX_LINE_BYTES: usize = 4096;

/// Cap one channel line at [`MAX_LINE_BYTES`] on its character
/// boundary: the kept text, and whether anything was cut.
pub(super) fn cut_line(text: &str) -> (&str, bool) {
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

/// Load the active set's scripts. The scan folds into `state`: its log
/// lines land verbatim, and the fresh `AtStartup` plugins join the
/// previously-active survivors (a lazy plugin that activated stays active
/// for the session; a plugin the fresh scan no longer sees drops). Each
/// active plugin's `plugins/<id>/plugin.lua` loads into the interpreter in
/// id order, so registration order is deterministic. The loader is
/// read-only, so nothing under the dir is written, moved, or renamed, and a
/// missing dir is the silent first run. A plugin dir without its script
/// loads nothing silently (its manifest rows still advertise); a script
/// that fails to parse or raises at load costs one log line and never stops
/// its siblings. Each script's load runs under the hard cap, never the soft
/// bound, because a load has no result to go stale; a tripped cap aborts
/// the remaining files, which load with the recreated interpreter's
/// deferred reload. Every completed pass, a reload into an empty dir
/// included, ends with the registries' reports, each its asking surface's
/// source of truth: the tab-title seat's, the command registry's, and the
/// panel registry's. The binary's embedded plugins load through this same
/// path, first: the merge puts each in front of the dir's scan, and its
/// script is the binary's own text where a dir plugin's is its file.
/// Nothing is written to disk.
#[expect(
    clippy::too_many_arguments,
    reason = "one registry table per script surface; the panel registry and the embedded list join their peers"
)]
pub(super) fn load_scripts(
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
    // The active set's loadable scripts, resolved against the fresh scan up
    // front: a plugin dir without its script loads nothing silently (the
    // manifest rows still advertise; the empty dir is a scaffold, not a
    // failure). The walk is the scan's order, so the embedded plugins load
    // before every dir plugin whatever the ids' order, and a later
    // registration of one of their view ids takes the seat; the dir plugins
    // keep their id order, the one the scan sorts by.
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
        // The owner stamp: every registration inside this exec reads the
        // plugin id into its entry's owner field, the ctx carry's routing.
        // The generation's cell, shared with the port closures.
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
                    // generation is dying, and its successor's load carries
                    // the next sync.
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

/// Report the live panel-view registry, the id+title rows in registration
/// order, at every load/reload: the rail's titled sections' source of
/// truth, empty after a reload into an empty dir. Each row carries the
/// Panel the view joins and the plugin that registered it, so a membership
/// change is a changed report.
pub(super) fn sync_panel_views(views: &Table, events: &Sender<HostEvent>) {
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

/// Report the tab-title seat's truth at every load/reload: present when a
/// `dropterm.tab_title` handler stands, absent after a reload into none,
/// the asking side's gate.
fn sync_tab_title_provider(seat: &Table, events: &Sender<HostEvent>) {
    let present = read_provider(seat, "the tab title seat", events).is_some();
    let _ = events.send(HostEvent::TabTitleProvider { present });
}

/// Report the decoration seat's sources at every load/reload: their owners
/// in registration order, `sync_panel_views`' shape, and empty after a
/// reload into none. The asking side's gate, and the list a changed set of
/// sources is read against.
fn sync_tab_chips_provider(seat: &Table, events: &Sender<HostEvent>) {
    let sources = tab_chips_sources(seat, events)
        .into_iter()
        .map(|source| source.owner)
        .collect();
    let _ = events.send(HostEvent::TabChipsProvider { sources });
}

/// Report the tab rows seat's truth at every load/reload, the asking side's
/// gate: present when a `dropterm.tab_rows` handler stands, absent after a
/// reload into none.
fn sync_tab_rows_provider(seat: &Table, events: &Sender<HostEvent>) {
    let present = read_provider(seat, "the tab rows seat", events).is_some();
    let _ = events.send(HostEvent::TabRowsProvider { present });
}

/// Report the live command registry, name, description, and owning plugin
/// per entry, in registration order, at every load/reload: the keybind
/// editor's runtime rows read this and nothing else, so rows exist only for
/// live commands (a persisted binding for a dead command stays in the file,
/// inert). The handlers stay host-side.
pub(super) fn sync_commands(commands: &Table, events: &Sender<HostEvent>) {
    let mut rows = Vec::new();
    for slot in 1..=commands.raw_len() {
        let read = commands.get::<Table>(slot).and_then(|entry| {
            Ok((
                entry.get::<String>("name")?,
                entry.get::<String>("description")?,
                entry.get::<Option<String>>("owner")?,
                // Absent on an entry the port never stamped (a handler
                // registered from inside a handler): off.
                entry.get::<Option<bool>>("link_args")?,
            ))
        });
        match read {
            Ok((name, description, plugin, link_args)) => rows.push(CommandRow {
                name,
                description,
                plugin,
                link_args: link_args.unwrap_or(false),
            }),
            Err(err) => log(
                events,
                format!("the command registry would not read: {err}"),
            ),
        }
    }
    let _ = events.send(HostEvent::CommandsSync { commands: rows });
}

/// Call the tab-title provider once per ask entry in one interpreter trip,
/// the soft/hard bounds over the trip whole. A string answer lands
/// verbatim, the empty string included; a nil lands as the default-title
/// fallback; and a tab the provider raised on omits from the reply, so the
/// asking side keeps its prior title. The first raise of a trip spends the
/// one line, and the siblings stay quiet (one verdict per trip, not one per
/// tab). No provider registered sends no reply at all. Past the soft bound
/// the reply is flagged stale, and the drain drops it whole; a hard-cap
/// abort sends no reply. A tab whose scope leaves the seat's owner out is
/// left out of the trip and of the reply, so it keeps its prior title.
pub(super) fn query_tab_titles(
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
    // The seat's owner resolves once: one provider, one settings carry for
    // the whole trip.
    let owner = seat_owner(&generation.tab_title);
    let settings_json = settings_object(
        owner.as_deref(),
        &generation.settings,
        &generation.manifests,
        events,
    );
    // The scope gate, ahead of the interpreter trip: an excluded tab costs
    // the provider no call. The provider is not told how many tabs it was
    // not shown; its ctx is the tabs it may decorate.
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
                    // The hook logged the reload line; the abort unwinds
                    // with no reply, and the tabs keep their priors.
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

/// One asked tab's standing in a tab-chips round: whether any source's list
/// carried it (only then does the reply give the tab a value), the keys
/// merged so far, and, per key, the source that stood it last, the earlier
/// source a clash line names.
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
pub(super) fn source_name(owner: Option<&str>) -> &str {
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

/// Ask every strip decoration source, once each, and merge their answers
/// into one reply. The sources walk in registration order, and each gets a
/// trip of its own over the tabs its owner's scope admits: the source
/// receives that list's state and answers, per tab id, a table of `badge`,
/// `class`, and `tip`. Every key a source sets overwrites what an earlier
/// source stood there, a clash costing one line naming both.
///
/// The reply gives a value to every tab some source was asked about (the
/// merged decoration, or `None` when no source set a key on it, so it
/// clears) and none to a tab no source may reach (it keeps its prior
/// decoration). No source registered sends no reply at all.
///
/// Fail to default, per source: a malformed entry costs one line and that
/// entry alone, and a raise or an answer that is not a table costs one line
/// and the source's whole contribution, never a sibling's. Every line names
/// the source, its plugin id leading, and no script's answer raises past
/// the host.
///
/// The bounds are each trip's own, and two carry a trap: `begin` restarts
/// the frame's clock per unit, so the reply's `stale` (any trip past the
/// soft bound, dropped whole at the drain) is carried across the trips; and
/// a hard-cap abort returns with no reply and without beginning another
/// unit, so the flag the host loop reads stands.
pub(super) fn query_tab_chips(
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
        // The scope gate, ahead of the interpreter trip: the list the
        // source reads is the tabs its owner may decorate.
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

/// One asked tab's entry off a decoration source's answer: `Ok(None)` is no
/// decoration (the entry was absent, nil, or empty), `Ok(Some)` the three
/// keys, and `Err` the verdict that completes the refusal's line, since the
/// source sets nothing on that tab.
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

/// Call the tab rows source over the whole tab list, one interpreter trip,
/// the soft/hard bounds over the trip whole. The source receives every
/// tab's row and answers, per tab id, a table of `class`, `wrap`, and
/// `rows`; a tab the answer leaves out, or whose entry is nil or empty, is
/// the app's own tab. A nil answer is the empty one: every tab returns to
/// the app's own. A malformed entry (any other key, a value of the wrong
/// type, a field row, an entry that is not a table) costs one line and
/// omits its tab from the reply, so that tab keeps its prior content. The
/// shared rows parse's dropped-key notes are logged one line each, as a
/// view's are. A raising trip costs one line and answers nothing; an answer
/// that is neither a table nor nil lands nothing. No source registered
/// sends no reply at all. Past the soft bound the reply is flagged stale,
/// and a hard-cap abort sends no reply.
pub(super) fn query_tab_rows(
    generation: &Generation,
    token: u64,
    tabs: &[TabRowsAsk],
    events: &Sender<HostEvent>,
    frame: &Rc<TimeoutFrame>,
) {
    let Some(source) = read_provider(&generation.tab_rows, "the tab rows seat", events) else {
        return;
    };
    let list = tab_rows_ctx(tabs);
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

/// The rows a tab rows ask carries: per tab its `id`, `title` and `name`,
/// then its folder, profile and label, each only when the tab has it. The
/// tab rows query's ctx and `tabs.list()`'s answer are both built here, so
/// a handler reads one row shape from either.
pub(super) fn tab_rows_ctx(tabs: &[TabRowsAsk]) -> Vec<serde_json::Value> {
    tabs.iter()
        .map(|ask| {
            let mut row =
                serde_json::json!({ "id": ask.tab, "title": ask.title, "name": ask.name });
            if let Some(object) = row.as_object_mut() {
                put_tab_facts(object, ask);
                put_tab_label(object, ask.label.as_ref());
            }
            row
        })
        .collect()
}

/// One asked tab's entry off the tab rows source's answer: `Ok(None)` is
/// the app's own tab (the entry was absent, nil, or empty), `Ok(Some)` the
/// class, the wrap choice, and the rows, and `Err` the verdict that
/// completes the refusal's line, since the tab omits from the reply and
/// keeps its prior content. The shared rows parse's dropped-key notes ride
/// back beside the content.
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
pub(super) fn seat_owner(seat: &Table) -> Option<String> {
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

/// Ask the registered panel views for their content, one interpreter trip:
/// each view's handler runs with an empty ctx (v1's carry, since the ask is
/// the content's own trip), the answer validating through the contract's
/// parser before it crosses. A raise or an unusable answer omits its id, so
/// the prior content keeps; a nil is carried as `None`, the fresh hide.
pub(super) fn query_panel_views(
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
        // The ctx fork: a view seated in a band receives the status mirror
        // flattened beside `settings`, so a handler reads `ctx.clock`; a
        // rail view's ctx is `{ settings }` alone, whichever rail it stands
        // on.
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
                    // The hook logged the reload line; the abort unwinds
                    // with no reply, and the views keep their priors.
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

/// What a command run carries beside `{ tab, settings }` and the ctx
/// tab's label: the three run kinds' own keys, one arm of `run_command`'s
/// ctx each. A kind's ctx is built in its own arm, so adding one leaves
/// the others byte for byte (the house rule on new run kinds).
#[derive(Clone, Copy)]
pub(super) enum RunKind<'a> {
    /// A chord press's or a palette row's run: nothing beside them.
    Press,
    /// A menu row's pick: the open's three facts about the pointer.
    Menu(&'a MenuSite),
    /// A `dropterm://` link's run of a row that opted in: the link's
    /// query, every value a string (dropterm-scheme spec).
    Link(&'a [(String, String)]),
}

/// Run one registered command's handler: fire-and-forget, with no reply
/// arm, so the sending side never waits. The handler receives `{ tab,
/// settings }` (the invoking pane's id and the settings carry) under the
/// soft/hard bounds; a menu run's `site` adds `selection`, `word`, and
/// `cwd` beside them, each a string or nil, and a link run's args add
/// `args`, a table of strings. An unknown name dispatches to
/// nobody with one line (registered then reloaded away, or never
/// registered: both read the same from the press); a raise costs one line
/// and the registry keeps its siblings.
pub(super) fn run_command(
    generation: &Generation,
    name: &str,
    tab: u32,
    labels: &[(u32, TabLabel)],
    kind: RunKind<'_>,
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
        let ctx = match kind {
            RunKind::Press => {
                let mut ctx = serde_json::json!({
                    "tab": tab,
                    "settings": settings,
                });
                // The ctx tab's label, when it has one: an absent key, a
                // real nil in the handler. It rides every run kind.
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
            RunKind::Menu(site) => {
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
            RunKind::Link(args) => {
                let mut fields = serde_json::Map::new();
                fields.insert("tab".to_owned(), tab.into());
                fields.insert("settings".to_owned(), settings);
                let mut pairs = serde_json::Map::new();
                for (key, value) in args {
                    pairs.insert(key.clone(), serde_json::Value::String(value.clone()));
                }
                fields.insert("args".to_owned(), serde_json::Value::Object(pairs));
                // The label, the ctx tab's own, on a link run too.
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

/// Build a panel ask's ctx payload: the [`StatusInputs`] mirror, every band
/// input the tick already gathers, and nothing more (no engine read rides
/// the ask). Absent inputs are absent keys; durations cross as seconds (Lua
/// numbers); the engine's standing reports carry their protocol's own
/// words. The scheme's red pair does not cross: v1 segments are plain text,
/// so render tokens stay shell-side.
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
