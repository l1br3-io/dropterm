use super::*;
// --- the panel field events (panel-controls, CTL3) ---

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
    let edited = WALK_SCRIPT.replacen("local query, set = '', 0", "local query, set = 'cha', 1", 1);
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
