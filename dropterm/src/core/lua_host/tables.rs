// SPDX-License-Identifier: GPL-3.0-only

//! The tables installed beside the port: progress, tabs, panels, clipboard, link, output, state.

use super::dispatch::{display_value, tab_rows_ctx};
use super::host_thread::{
    SharedChannels, SharedManifests, SharedPanels, SharedProgress, SharedTabSnapshot, SharedTabs,
};
use super::{
    CLIPBOARD_CAP, ClipboardOptions, ClipboardRefusal, ClipboardTransport, HostEvent, ItemMissing,
    ItemStanding, Lua, LuaSerdeExt, MAX_COMMAND_NAME_LEN, PanelCall, PanelSeat, PanelSuggestion,
    ProgressOpen, ProgressOptions, ProgressSeat, Rc, Sender, TabVerb, Table, Value, fmt, log,
    valid_command_name,
};

/// Install the `dropterm.progress` table: three verbs over one seat,
/// `open(id, opts)`, `advance(id, by)`, and `finish(id)`. Every shape is
/// validated here, so the seat only ever sees whole values. Each successful
/// change reports the whole item over [`HostEvent::Progress`]; each wrong
/// shape costs one line and reports nothing, never a raise, so the handler
/// runs on past it.
pub(super) fn install_progress(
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

/// Install the `dropterm.tabs` table: the nine tab verbs, eight that act
/// on the strip and `list`, which reads it. Each acting verb's argument is
/// checked at the port against the tab mirror the shell pushed. A
/// wrong-shaped argument, an id the mirror does not hold, or a `move` index
/// outside the row costs one line and answers `false`, never a raise. A
/// good call answers `true` and rides one outbound [`HostEvent::TabVerb`];
/// the shell applies it through the path the strip's own callback takes,
/// and a refusal only the shell can know is said there. None is gated. A
/// `move` index is counted from 1, as Lua counts, and crosses as the
/// 0-based row. `new` takes a directory beside its profile
/// ([`new_arguments`]): the tab spawns in it, through the spawn the call
/// names either way. `list` answers the tab snapshot's rows in strip order,
/// in the shape the tab rows ask carries ([`tab_rows_ctx`]), rides no event,
/// and never refuses.
pub(super) fn install_tabs(
    lua: &Lua,
    events: &Sender<HostEvent>,
    mirror: &SharedTabs,
    snapshot: &SharedTabSnapshot,
) -> mlua::Result<Table> {
    let new_events = events.clone();
    let new = lua.create_function(move |_, (profile, cwd): (mlua::Value, mlua::Value)| {
        let checked =
            new_arguments(profile, cwd).map(|(profile, cwd)| TabVerb::New { profile, cwd });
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

    let list_snapshot = Rc::clone(snapshot);
    let list = lua
        .create_function(move |lua, (): ()| lua.to_value(&tab_rows_ctx(&list_snapshot.borrow())))?;

    let table = lua.create_table()?;
    table.set("new", new)?;
    table.set("select", select)?;
    table.set("close", close)?;
    table.set("rename", rename)?;
    table.set("duplicate", duplicate)?;
    table.set("move", move_tab)?;
    table.set("pin", pin)?;
    table.set("label", label)?;
    table.set("list", list)?;
    Ok(table)
}

/// `tabs.new`'s two arguments: a profile's name or nil, and a directory
/// or nil. `Err` is the refusal's line, after the verb's name. A named
/// directory must be an absolute path that stands: a plugin learns at the
/// call that its directory is not there, where a person typing a path is
/// warned and degraded instead. The two arguments are checked apart, so a
/// directory never picks the profile.
fn new_arguments(
    profile: mlua::Value,
    cwd: mlua::Value,
) -> Result<(Option<String>, Option<std::path::PathBuf>), String> {
    let profile = match profile {
        mlua::Value::Nil => None,
        mlua::Value::String(name) => Some(
            name.to_str()
                .map_err(|err| format!("rejected: the profile is not UTF-8: {err}"))?
                .to_owned(),
        ),
        _ => return Err("rejected: the profile must be a name or nil".to_owned()),
    };
    let cwd = match cwd {
        mlua::Value::Nil => None,
        mlua::Value::String(dir) => {
            let dir = dir
                .to_str()
                .map_err(|err| format!("rejected: the directory is not UTF-8: {err}"))?;
            if dir.is_empty() {
                return Err("rejected: the directory must not be empty".to_owned());
            }
            let dir = std::path::PathBuf::from(&*dir);
            if !dir.is_absolute() {
                return Err("rejected: the directory must be an absolute path".to_owned());
            }
            if !dir.is_dir() {
                return Err(format!("dropped: {} is not a directory", dir.display()));
            }
            Some(dir)
        }
        _ => return Err("rejected: the directory must be a string or nil".to_owned()),
    };
    Ok((profile, cwd))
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

/// The reads a `dropterm.panels` call is judged by, cloned into the table's
/// closures: the manifests' declarations, the live view registry, this
/// generation's channels, and the shell's mirror, the four of
/// [`panel_stands`].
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

/// Install the `dropterm.panels` table: `open`, `float`, and `dock`, each
/// naming one Panel by its id; `open` and `float` take a `bounds` beside
/// it, a suggestion for the Panel's first open. The id is checked at the
/// port, and so is whether a Panel of that id stands, by [`panel_stands`]'
/// reads: a bad id, or an id nothing stands behind, costs one line and
/// answers `false`, never a raise. So does a `bounds` that is neither a
/// table nor nil ([`parse_panel_bounds`]); a malformed table costs one line
/// and the call goes on with no suggestion. A good call answers `true` and
/// rides one outbound [`HostEvent::PanelVerb`]; the shell applies it
/// through the path the user's own controls take, and a refusal only it can
/// know is said there. No `close`: close is dock back. None is gated and no
/// ctx tab is read, so every handler can call.
pub(super) fn install_panels(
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

/// How a call's `bounds` argument read: no suggestion; a suggestion, its
/// four numbers as given; or a table with something wrong, whose reason is
/// said at one line while the call goes on with no suggestion. A second
/// argument that is neither a table nor nil is none of these: the parse's
/// `Err`, a refusal.
#[derive(Debug, PartialEq)]
pub(super) enum Bounds {
    None,
    At(PanelSuggestion),
    Malformed(String),
}

/// Read a call's `bounds` argument, pure over the value: nil is no
/// suggestion; anything but a table is the refusal; a table is read field
/// by field, `x`, `y`, `width`, and `height`, each matched by hand as an
/// integer or a number and each required finite (mlua's typed number read
/// coerces a numeric string); a missing field, a non-number, and a negative
/// size are malformed. The clamp is the shell's, which alone knows the
/// drop-down's size, so zero and a size under the minimum parse.
#[expect(
    clippy::cast_precision_loss,
    reason = "a Lua integer of pixels: f32 is exact far past any drop-down"
)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "a bounds' fraction rounds at f32's precision, the screen's own"
)]
pub(super) fn parse_panel_bounds(arg: &Value) -> Result<Bounds, String> {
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

/// One Panel id argument: a slug, the rule a command name and a channel
/// name follow. `Err` is the refusal's line, after the call's name.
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

/// Whether a member makes the Panel `id` stand: a view's or a channel's
/// `panel` is the id, or is absent and its plugin is, which is the
/// auto-Panel's rule. The registry and the shell's derivation read the pair
/// the same way.
fn names_panel(id: &str, plugin: &str, panel: Option<&str>) -> bool {
    panel == Some(id) || (panel.is_none() && plugin == id)
}

/// Whether a Panel of the id stands, by what the host itself knows beside
/// the shell's mirror: the mirror; a manifest's declaration, since a
/// declared Panel stands from its manifest alone; a live rail view, by
/// [`names_panel`] over its owner and its `panel`; and a channel this
/// generation opened, the same way. A view seated in a band or the strip
/// makes nothing stand. The host thread is serial and the drain reads in
/// channel order, so the event that makes a Panel stand is always drained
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

/// Install the `dropterm.clipboard` table: `write(text, opts)` puts UTF-8
/// text on the clipboard, or on the primary selection under `{ primary =
/// true }`, and answers `true` when it landed; `read(opts)` answers the
/// clipboard's text, or `nil` when it holds none. Every shape is validated
/// here, and a write over [`CLIPBOARD_CAP`] is refused before the transport
/// is asked, so the transport only ever sees whole, capped text. A wrong
/// shape, a refused call, and a failed one each cost one line and answer
/// `false` or `nil`, never a raise, so the handler runs on past the call.
/// No plugin owns the calls: they work at load time and in any handler.
pub(super) fn install_clipboard(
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

/// `dropterm.clipboard.write`'s text argument: a UTF-8 string passes;
/// anything else is the rest of the one log line the call costs.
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

/// The one string argument of a link call: `open_url`'s address, `run`'s
/// row id. A literal string, never coerced: a number or nil there is a
/// script bug the log names. The error is the rest of the call's one log
/// line, after `<call> `.
pub(super) fn link_call_string(noun: &str, value: &Value) -> Result<String, String> {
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

/// `dropterm.open_url`'s options: an absent argument, nil, or an exact
/// table whose one known key is a boolean `hide`, `false` when the call
/// gave none. The error is the rest of the call's one log line, after
/// `open_url `.
pub(super) fn open_url_options(opts: Value) -> Result<bool, String> {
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

/// `dropterm.spawn`'s options (plugin-jobs spec): an exact table whose
/// keys are `event`, a string the call must give (the name the result
/// arrives under), and `timeout`, a number of seconds it may leave out.
/// A call without the table, a table that is not one, a key that is
/// neither, a key that is not a string, a missing or non-string `event`
/// and a non-number `timeout` each answer the first problem found, in
/// that order, as the rest of the call's one log line (after `spawn `).
/// Answers the event name and the timeout's seconds, `None` when the
/// call left the key out.
pub(super) fn spawn_options(opts: Value) -> Result<(String, Option<f64>), String> {
    if matches!(opts, Value::Nil) {
        return Err("rejected: the options are missing".to_owned());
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
    // The walk checks the keys alone; the two values are judged after
    // it, so an unknown key is named before a missing `event` is.
    let mut event = Value::Nil;
    let mut timeout = Value::Nil;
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
            "event" => event = value,
            "timeout" => timeout = value,
            other => {
                return Err(format!(
                    "rejected: unknown option '{other}' (event, timeout)"
                ));
            }
        }
    }
    let event = match event {
        Value::String(_) => link_call_string("event", &event)?,
        Value::Nil => return Err("rejected: the event is missing".to_owned()),
        other => {
            return Err(format!(
                "rejected: the event is of type {}, not string",
                other.type_name()
            ));
        }
    };
    let timeout = match timeout {
        Value::Nil => None,
        // Lua's two kinds of number: `timeout = 1` is an integer, and
        // `type(1)` is "number" all the same.
        Value::Integer(secs) => {
            #[expect(
                clippy::cast_precision_loss,
                reason = "a Lua integer of seconds: f64 is exact far past the 600 cap"
            )]
            let secs = secs as f64;
            Some(secs)
        }
        Value::Number(secs) => Some(secs),
        other => {
            return Err(format!(
                "rejected: timeout is of type {}, not number",
                other.type_name()
            ));
        }
    };
    Ok((event, timeout))
}

/// `dropterm.command`'s options: an absent argument or nil answers
/// `false`; a table's `link_args` is the flag when it is a boolean.
/// A key that is not `link_args`, a flag that is not a boolean, a key
/// that is not a string and options that are not a table each cost
/// one line through `log` and change nothing else: the command still
/// registers, its known keys applied (dropterm-scheme spec).
pub(super) fn command_options(options: Value, name: &str, events: &Sender<HostEvent>) -> bool {
    if matches!(options, Value::Nil) {
        return false;
    }
    let Value::Table(table) = options else {
        log(
            events,
            format!(
                "command '{name}': the options are a {}, not a table",
                options.type_name()
            ),
        );
        return false;
    };
    let entries: Vec<(Value, Value)> = table
        .pairs()
        .collect::<mlua::Result<_>>()
        .unwrap_or_default();
    let mut link_args = false;
    for (key, value) in entries {
        let Value::String(key) = key else {
            log(
                events,
                format!(
                    "command '{name}': an option key is of type {}, not string",
                    key.type_name()
                ),
            );
            continue;
        };
        let Ok(key) = key.to_str() else {
            log(
                events,
                format!("command '{name}': an option key is not UTF-8 text"),
            );
            continue;
        };
        let key: &str = &key;
        match (key, value) {
            ("link_args", Value::Boolean(set)) => link_args = set,
            ("link_args", other) => log(
                events,
                format!(
                    "command '{name}': link_args is of type {}, not boolean",
                    other.type_name()
                ),
            ),
            (other, _) => log(
                events,
                format!("command '{name}': unknown option '{other}' (link_args)"),
            ),
        }
    }
    link_args
}

/// `dropterm.run`'s options (dropterm-scheme spec): an absent argument,
/// nil, a table with no `args`, and options that are not a table all
/// answer an empty list, the call going on as `run(name)`. A key that is
/// not a string and a key that is not `args` each cost one line through
/// `log`, the call going on all the same. `args` is read first and
/// whole, so its fault is the call's one line: a table that is not one,
/// a key that is not a string and a value that is not a string answer
/// the rest of the call's one log line (`run ` before it), and nothing
/// is emitted.
pub(super) fn run_options(
    options: Value,
    events: &Sender<HostEvent>,
) -> Result<Vec<(String, String)>, String> {
    if matches!(options, Value::Nil) {
        return Ok(Vec::new());
    }
    let Value::Table(table) = options else {
        log(
            events,
            format!(
                "run: the options are a {}, not a table",
                options.type_name()
            ),
        );
        return Ok(Vec::new());
    };
    // Read raw, as `pairs` below walks raw: an `__index` metamethod
    // adds no key to a plugin's options.
    let args: Value = table.raw_get("args").unwrap_or(Value::Nil);
    let args = if matches!(args, Value::Nil) {
        Vec::new()
    } else {
        string_pairs(&args, "args")?
    };
    let entries: Vec<(Value, Value)> = table
        .pairs()
        .collect::<mlua::Result<_>>()
        .unwrap_or_default();
    for (key, _) in entries {
        let Value::String(key) = key else {
            log(
                events,
                format!(
                    "run: an option key is of type {}, not string",
                    key.type_name()
                ),
            );
            continue;
        };
        let Ok(key) = key.to_str() else {
            log(events, "run: an option key is not UTF-8 text");
            continue;
        };
        let key: &str = &key;
        if key != "args" {
            log(events, format!("run: unknown option '{key}' (args)"));
        }
    }
    Ok(args)
}

/// A table's pairs, every key and every value a string: `run`'s `args`.
/// The error is the rest of the call's one log line, naming `field`.
fn string_pairs(value: &Value, field: &str) -> Result<Vec<(String, String)>, String> {
    let Value::Table(table) = value else {
        return Err(format!(
            "rejected: {field} is of type {}, not table",
            value.type_name()
        ));
    };
    let entries: Vec<(Value, Value)> = table
        .pairs()
        .collect::<mlua::Result<_>>()
        .map_err(|err| format!("rejected: {field} would not read: {err}"))?;
    let mut pairs = Vec::with_capacity(entries.len());
    for (key, value) in entries {
        let key = link_call_string(&format!("key of {field}"), &key)?;
        let value = link_call_string(&format!("value of {field}.{key}"), &value)?;
        pairs.push((key, value));
    }
    Ok(pairs)
}

/// The rest of a "not a slug" line, in the manifest's own words: the
/// rule a Panel id shares with command and channel names.
pub(super) fn not_a_slug() -> String {
    format!(
        "is not a lowercase slug (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters"
    )
}

/// `dropterm.output`'s options: the one-key table `{ panel }`, the Panel
/// the channel joins, read off the Lua table itself as
/// [`clipboard_options`] reads its own. An absent table is a channel of the
/// plugin's auto-Panel. The value is matched as a string itself, since
/// mlua's typed `String` read coerces a number. The error is the rest of
/// the call's one log line, after `output channel '{name}' `.
pub(super) fn output_panel(lua: &Lua, opts: Value) -> Result<Option<String>, String> {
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

/// `dropterm.clipboard`'s options: the one-key table `{ primary }`, read
/// off the Lua table itself as [`progress_options`] reads its own. An
/// absent table is the regular clipboard. The error is the rest of the
/// call's one log line, after `clipboard <verb> `.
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

/// One whole-item report to the shell: the seat as it stands, an empty one
/// included.
fn report_progress(events: &Sender<HostEvent>, seat: &ProgressSeat) {
    let _ = events.send(HostEvent::Progress {
        item: seat.item().cloned(),
    });
}

/// A progress verb's id argument: a UTF-8 string in the command slug's
/// shape, the rule every script id follows. The error is the rest of the
/// call's one log line, after `progress <verb> `.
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

/// `dropterm.progress.open`'s options: the closed keyset `title`, `total`,
/// `cancellable`, read off the Lua table itself. The serde bridge is not
/// the reader here: it flattens a mixed table and nulls a non-finite number
/// where the port must refuse both. An absent table is every default. The
/// error is the rest of the call's one log line, after `progress open
/// '<id>' `.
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

/// A state verb's key argument: a UTF-8 string passes; anything else is the
/// one log line the call costs, never a raise, so the handler runs on past
/// it.
pub(super) fn state_key(key: &Value) -> Result<String, String> {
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
pub(super) fn set_refusal(plugin: &str, key: &str, reason: impl fmt::Display) -> String {
    format!("state set rejected for '{plugin}' ('{key}'): {reason}")
}

/// The most tables one state value may nest: what the state file can hold
/// and still read back. The file wraps every value in two objects of its
/// own, the store's and the plugin's, and the JSON reader stops at its
/// 128th nested container, so a value may nest 125 tables. The bridge would
/// carry three more; one of those lands on disk and makes the next launch
/// read the whole file as malformed, every plugin's state with it. So the
/// walk refuses it first, and the walk itself, which recurses once per
/// table, stays well inside the host thread's stack.
pub(super) const MAX_STATE_DEPTH: usize = 125;

/// Why a Lua value sits outside the state vocabulary: each is the one line
/// its `set` costs.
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

/// Check a Lua value against the state vocabulary before the bridge
/// converts it: a boolean, an integer, a finite number, a UTF-8 string, an
/// array, or an object of those. The bridge alone is not enough: it encodes
/// a mixed table as its array part and reads a non-finite number as `null`,
/// so this walk is what makes those shapes cost their one line instead.
/// `ancestors` holds the tables enclosing `value` on the way down: a table
/// found among them contains itself. A nil never reaches the walk, because
/// `set` deletes on it first.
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
/// integer keys exactly `1..n` an array, an empty table an object, and
/// anything else is neither; every value is checked in turn.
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

/// One Lua value's JSON for the state store, or the reason its `set` is
/// refused: the walk admits only the vocabulary, then the bridge converts.
/// The bridge's own refusal, never expected on an admitted value, is the
/// same one line.
pub(super) fn state_value_json(lua: &Lua, value: &Value) -> Result<serde_json::Value, String> {
    check_storable(value, &mut Vec::new()).map_err(|why| why.to_string())?;
    lua.from_value::<serde_json::Value>(value.clone())
        .map_err(|err| format!("the value would not convert: {err}"))
}
