// SPDX-License-Identifier: GPL-3.0-only

//! The `dropterm` port: the table Lua calls the app through.

use super::dispatch::{Audience, MAX_LINE_BYTES, cut_line, dispatch, install_print, source_name};
use super::host_thread::{
    SharedChannels, SharedManifests, SharedPanels, SharedProgress, SharedSettings, SharedState,
    SharedTabScopes, SharedTabSnapshot, SharedTabs, TimeoutFrame,
};
use super::tables::{
    command_options, install_clipboard, install_panels, install_progress, install_tabs,
    link_call_string, not_a_slug, open_url_options, output_panel, run_options, set_refusal,
    spawn_options, state_key, state_value_json,
};
use super::{
    Function, HostEvent, Lua, LuaSerdeExt, MAX_COMMAND_NAME_LEN, PanelSeat, Rc, RefCell,
    STATUS_REFRESH_EVENT, Sender, SharedJobs, Table, Value, log, plugins_manifest,
    valid_command_name,
};

use crate::core::clipboard::DataControl;

/// Install the `dropterm` port into the interpreter: the registry table
/// behind `dropterm.on`/`dropterm.emit` (`WezTerm`'s registry-table
/// design), the tab-title provider seat behind `dropterm.tab_title`, the
/// decoration seat behind `dropterm.tab_chips`, the tab rows seat behind
/// `dropterm.tab_rows`, the command registry behind `dropterm.command`, the
/// module served to `require('dropterm')` through `package.loaded` (the
/// stdlib's own module cache, so no require path widens), and the `print`
/// forwarder. Returns the registries for host-side use. Every registration
/// stamps its entry's `owner` from the loader's current-plugin cell: the
/// ctx carry routes a handler's settings through the plugin that registered
/// it. The state store's verbs ride the same stamp: `dropterm.state` below.
/// The progress table behind `dropterm.progress` is built by
/// [`install_progress`], the tab verbs behind `dropterm.tabs` by
/// [`install_tabs`], the clipboard verbs behind `dropterm.clipboard` by
/// [`install_clipboard`], the Panel calls behind `dropterm.panels` by
/// [`install_panels`], and the `spawn` call, which starts a command on
/// its own worker thread, behind `dropterm.spawn`.
#[expect(
    clippy::too_many_arguments,
    reason = "six params over: the port's shared carries, one per cell its closures read, the progress seat the sixth"
)]
pub(super) fn install_port(
    lua: &Lua,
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
        // The sequence's next slot: registration order is dispatch order.
        // The entry carries its owner beside the handler: the ctx carry
        // routes by it.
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
            // The reserved name is translated, not dispatched: the dirty
            // request the tick drains into a requery.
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

    // `dropterm.status_segment` is retired. The name stays on the port, so
    // a plugin that still calls it costs one line and goes on loading. The
    // line names the retirement and where a status chip lives. Nothing is
    // read from the arguments beyond a name for the line, so no call can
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

    // The tab-title provider seat: one handler, and the last registration
    // wins, because titles are stable keybind-independent identity, so a
    // silent replacement would read as breakage; the seat spends one line
    // on each observable step, the replacement named as such.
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

    // The strip's decoration seat: one entry `{ handler, owner }` per
    // plugin, in registration order, since every registered source is asked
    // and the answers merge. A plugin registering again replaces its own
    // entry where it stands, in the same slot, so its precedence against
    // the others never moves, and each observable step spends its line, the
    // plugin's id leading.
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

    // The tab rows seat: one handler, and the last registration wins, each
    // observable step spending its line.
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

    // The command registry: an array of `{name, description, handler,
    // link_args}` entries, the segment registry's shape, with a repeated
    // name replacing its slot's description, handler and flag in place (one
    // live seat per name, the first position kept). The fourth argument is
    // optional, an options table whose one known key is `link_args`
    // (dropterm-scheme spec). Names are slugs (the persisted id's
    // charset); an invalid name rejects with one line, never a raise.
    let command_table = lua.create_table()?;
    let commands_for_register = command_table.clone();
    let command_owner = Rc::clone(current_plugin);
    let command_events = events.clone();
    let command =
        lua.create_function(
            move |lua,
                  (name, description, handler, options): (
                String,
                String,
                Function,
                Option<Value>,
            )| {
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
                let link_args =
                    command_options(options.unwrap_or(Value::Nil), &name, &command_events);
                for slot in 1..=commands_for_register.raw_len() {
                    let entry: Table = commands_for_register.get(slot)?;
                    if entry.get::<String>("name")? == name {
                        entry.set("description", description)?;
                        entry.set("handler", handler)?;
                        entry.set("link_args", link_args)?;
                        entry.set("owner", command_owner.borrow().clone())?;
                        log(&command_events, format!("command '{name}' replaced"));
                        return Ok(());
                    }
                }
                let entry = lua.create_table()?;
                entry.set("name", name.clone())?;
                entry.set("description", description)?;
                entry.set("handler", handler)?;
                entry.set("link_args", link_args)?;
                entry.set("owner", command_owner.borrow().clone())?;
                commands_for_register.set(commands_for_register.raw_len() + 1, entry)?;
                log(&command_events, format!("command '{name}' registered"));
                Ok(())
            },
        )?;

    // Push an outbound [`HostEvent::SendText`] and return, fire-and-forget
    // both directions: the host thread never blocks on the UI. The verb is
    // bus-global: every handler holds it, not only command handlers; the
    // frame's ctx tab names the pane the write lands on, and a call with no
    // ctx tab (load-time, a segment handler) drops with one line.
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

    // The three calls (`open_url`, `hide`, `run`): fire-and-forget
    // requests, one outbound event each, the shell acting at its drain.
    // Each validates at the port, so a bad shape costs one log line and
    // emits nothing, and `run` reads the frame's ctx tab the way
    // `send_text` does. A call from a dispatch that already went stale
    // drops the same way (link-open): the shell's floor acts on a stale
    // unit's behalf, and the two must never both act. The gate reads the
    // clock, not the hook's mark alone, since a handler back from a C
    // call has run no instruction the hook could look at.
    let open_url_events = events.clone();
    let open_url_frame = frame.clone();
    let open_url = lua.create_function(move |_lua, (url, opts): (Value, Value)| {
        if open_url_frame.past_soft_bound() {
            log(
                &open_url_events,
                "open_url dropped: the dispatch went stale",
            );
            return Ok(());
        }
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
    let hide_frame = frame.clone();
    let hide = lua.create_function(move |_, ()| {
        if hide_frame.past_soft_bound() {
            log(&hide_events, "hide dropped: the dispatch went stale");
            return Ok(());
        }
        let _ = hide_events.send(HostEvent::Hide);
        Ok(())
    })?;

    //
    // `run`'s optional second argument is its options table
    // (`run_options`): its `args` ride the row run; a key that is not
    // `args` costs one line and the call goes on, a fault inside `args`
    // one line and nothing (dropterm-scheme spec).
    let run_events = events.clone();
    let run_frame = frame.clone();
    let run = lua.create_function(move |_lua, (name, options): (Value, Option<Value>)| {
        if run_frame.past_soft_bound() {
            log(&run_events, "run dropped: the dispatch went stale");
            return Ok(());
        }
        match link_call_string("name", &name) {
            Ok(name) => match run_options(options.unwrap_or(Value::Nil), &run_events) {
                Ok(args) => match run_frame.ctx_tab.get() {
                    Some(tab) => {
                        let _ = run_events.send(HostEvent::RunRow { tab, name, args });
                    }
                    None => log(&run_events, "run dropped: no ctx tab on this dispatch"),
                },
                Err(reason) => log(&run_events, format!("run {reason}")),
            },
            Err(reason) => log(&run_events, format!("run {reason}")),
        }
        Ok(())
    })?;

    // `spawn` starts a command on its own worker thread and answers its
    // id at once (plugin-jobs spec): the job is the host's, its result
    // riding back as an ordinary bus event under the name the options
    // gave, under the scope of the tab the dispatch runs for, the way
    // `send_text` reads it. Validated at the port like the three calls
    // above, so a bad shape costs one line and starts nothing.
    let spawn_jobs = Rc::clone(jobs);
    let spawn_events = events.clone();
    let spawn_frame = Rc::clone(frame);
    let spawn = lua.create_function(move |_lua, (command, opts): (Value, Value)| {
        let tab = spawn_frame.ctx_tab.get();
        let started = link_call_string("command", &command).and_then(|command| {
            spawn_options(opts).map(|(event, timeout)| (command, event, timeout))
        });
        let answer: Value = match started {
            Ok((command, event, timeout)) => spawn_jobs
                .borrow_mut()
                .start(command, event, timeout, tab)
                .map_or(Value::Nil, |id| Value::Integer(i64::from(id))),
            Err(reason) => {
                log(&spawn_events, format!("spawn {reason}"));
                Value::Nil
            }
        };
        Ok(answer)
    })?;

    let dialog_events = events.clone();
    let dialog = lua.create_function(move |lua, spec: Value| {
        // Validate at the port: the whole table crosses via mlua's serde
        // path into the contract's parser; a bad shape costs one log line
        // and opens nothing.
        let mut drops = Vec::new();
        let parsed = match lua.from_value::<serde_json::Value>(spec) {
            Ok(json) => crate::core::slots::parse_dialog(&json, &mut drops),
            Err(err) => {
                log(&dialog_events, format!("dialog would not convert: {err}"));
                return Ok(());
            }
        };
        // The removed styling keys' one-line-each record: a dialog opens
        // once, so the parse-time lines print once.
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

    // The panel-view registry: one seat per view id, replacements logged,
    // the sync reporting id + title in registration order at every
    // load/reload.
    let panel_views = lua.create_table()?;
    let panel_events = events.clone();
    let panel_registry = panel_views.clone();
    let panel_frame = frame.clone();
    let panel_manifests = Rc::clone(manifests);
    let panel_view = lua.create_function(
        move |lua, (id, config, handler): (String, Table, Function)| {
            // The port's own validation: the id's shape, the container (a
            // rail's word, the strip's, or a band a scanned manifest
            // declares, read off the shared manifests the load has already
            // applied), the title, and the Panel it joins; a bad shape
            // costs one line and takes no seat.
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
            // The Panel the view joins. The value is matched as a string
            // itself: mlua's typed `String` read coerces a number, and `7`
            // would pass as the slug "7".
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
            // Membership is read on a rail view alone, on either rail: a
            // view seated in the strip or a band joins no Panel whatever
            // its `panel` says. Said once, and the seat stands.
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
            // One seat per id: a replacement takes the seat, logged (the
            // array registry scans by name, the segments' array shape, the
            // sync's walk unchanged), and the line says when the seat moved
            // to another surface.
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

    // The runtime style sheet: one call replaces the caller's whole sheet.
    // Each rule object parses by the engine's shared rule parse; the sheet
    // flows shell-ward as one StylesSync report. A raise inside the table's
    // construction follows the standing handler error path (the argument
    // conversion).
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

    // The output channel factory: the calling plugin is read off the frame,
    // so a handler's channel is the handler's own and a nested emit's is
    // the nested handler's. The name is a command slug, which becomes the
    // section's `#id` in the style tree, so it validates here; a bad name,
    // a call no plugin owns, and a bad options table each cost one line and
    // return nil. The optional second argument `{ panel = '<id>' }` names
    // the Panel the channel joins.
    //
    // The channels this generation opened, each written beside its event:
    // the `panels` port's read of a Panel a channel makes stand.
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

    // The state store's reader: the calling plugin is read off the frame,
    // the output channel's rule, so a handler reads its own plugin's keys
    // and never a sibling's. `get(key)` hands the stored value back as a
    // fresh Lua value, a copy and never a handle into the store, or nil for
    // a key the plugin never set. A wrong-shaped key, or a call no plugin
    // owns, costs one line and reads nil.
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

    // The state store's writer: `set(key, value)` stores the calling
    // plugin's value; `set(key, nil)`, or a call with no value, deletes the
    // key. A value outside the vocabulary (state_value_json) or one past a
    // cap costs one line and writes nothing: the store only ever moves by
    // whole, admitted values.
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
    let tabs = install_tabs(lua, events, tabs, tab_snapshot)?;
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
    module.set("spawn", spawn)?;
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
