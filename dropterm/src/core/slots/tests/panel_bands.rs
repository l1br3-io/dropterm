use super::*;
// --- the chip row (panel-bands, PB1) ---

/// A chip with plain text and every optional key but `action`,
/// which never stands beside `copy`.
#[test]
fn a_chip_row_parses_with_its_keys() {
    let mut drops = Vec::new();
    let content = parse_panel_content(
        &json!({
            "rows": [{
                "chip": "clock",
                "text": "◷ 12:30",
                "badge": "utc",
                "tip": "Click to copy",
                "class": "clock",
                "copy": "12:30",
            }],
        }),
        &mut drops,
    )
    .expect("a chip row parses");
    assert!(drops.is_empty(), "a chip row costs no line: {drops:?}");
    let PanelContent::Rows { rows } = content else {
        panic!("a rows table parses as Rows");
    };
    assert_eq!(
        rows,
        [PanelItem::Chip(PanelChip {
            chip: "clock".to_owned(),
            text: Some("◷ 12:30".to_owned()),
            spans: None,
            badge: Some("utc".to_owned()),
            tip: Some("Click to copy".to_owned()),
            class: Some("clock".to_owned()),
            copy: Some("12:30".to_owned()),
            action: None,
        })]
    );
}

/// A chip labelled by spans may carry the one shell action in
/// place of a copy value.
#[test]
fn a_chip_takes_spans_and_the_shell_action() {
    let content = parse_panel_content(
        &json!({
            "rows": [{
                "chip": "scrolled",
                "spans": [{ "text": "↑", "class": "chip-arrow" }, { "text": " 12" }],
                "tip": "Scrolled back 12 lines",
                "action": "scroll_to_bottom",
            }],
        }),
        &mut Vec::new(),
    )
    .expect("a chip row parses");
    let PanelContent::Rows { rows } = content else {
        panic!("a rows table parses as Rows");
    };
    assert_eq!(
        rows,
        [PanelItem::Chip(PanelChip {
            chip: "scrolled".to_owned(),
            text: None,
            spans: Some(vec![
                Span {
                    text: "↑".to_owned(),
                    class: Some("chip-arrow".to_owned()),
                    id: None,
                    style: Vec::new(),
                },
                Span {
                    text: " 12".to_owned(),
                    class: None,
                    id: None,
                    style: Vec::new(),
                },
            ]),
            badge: None,
            tip: Some("Scrolled back 12 lines".to_owned()),
            class: None,
            copy: None,
            action: Some(ChipAction::ScrollToBottom),
        })]
    );
}

/// The action set's second word (py-6 revival): the pasted
/// chip's door, parsing to its variant.
#[test]
fn a_chip_takes_the_images_panel_action() {
    let content = parse_panel_content(
        &json!({
            "rows": [{
                "chip": "pasted",
                "text": "▦ 2 images",
                "tip": "Pasted images in this tab. Click to open the panel",
                "action": "open_images_panel",
            }],
        }),
        &mut Vec::new(),
    )
    .expect("a chip row parses");
    let PanelContent::Rows { rows } = content else {
        panic!("a rows table parses as Rows");
    };
    assert_eq!(
        rows,
        [PanelItem::Chip(PanelChip {
            chip: "pasted".to_owned(),
            text: Some("▦ 2 images".to_owned()),
            spans: None,
            badge: None,
            tip: Some("Pasted images in this tab. Click to open the panel".to_owned()),
            class: None,
            copy: None,
            action: Some(ChipAction::OpenImagesPanel),
        })]
    );
}

/// Every bad chip shape is its typed error, and the whole answer
/// is rejected.
#[test]
fn every_chip_bad_shape_yields_its_typed_error() {
    let error = |row: serde_json::Value| {
        parse_panel_content(&json!({ "rows": [row] }), &mut Vec::new())
            .expect_err("a bad chip row rejects the whole answer")
    };
    // `chip` itself: a string, and not empty.
    assert_eq!(
        error(json!({ "chip": 3, "text": "x" })),
        PanelError::WrongType("chip")
    );
    assert_eq!(
        error(json!({ "chip": "", "text": "x" })),
        PanelError::EmptyChipId
    );
    // The label: exactly one of `text` and `spans`.
    assert_eq!(error(json!({ "chip": "c" })), PanelError::ChipLabel);
    assert_eq!(
        error(json!({ "chip": "c", "text": "x", "spans": [] })),
        PanelError::ChipLabel
    );
    assert_eq!(
        error(json!({ "chip": "c", "spans": "x" })),
        PanelError::Body(SlotError::WrongType("spans"))
    );
    // The four text keys.
    for key in ["badge", "tip", "class", "copy"] {
        let mut row = json!({ "chip": "c", "text": "x" });
        row[key] = json!(3);
        assert_eq!(error(row), PanelError::WrongType(key), "for {key}");
    }
    // `action`: the closed set, two words today.
    assert_eq!(
        error(json!({ "chip": "c", "text": "x", "action": 3 })),
        PanelError::WrongType("action")
    );
    assert_eq!(
        error(json!({ "chip": "c", "text": "x", "action": "run" })),
        PanelError::UnknownChipAction("run".to_owned())
    );
    assert_eq!(
        error(json!({ "chip": "c", "text": "x", "copy": "y", "action": "scroll_to_bottom" })),
        PanelError::ChipClick
    );
    // A key of the other kinds is unknown, and the removed styling
    // keys' leniency is a text row's alone.
    for key in ["id", "field", "style", "color", "icon"] {
        let mut row = json!({ "chip": "c", "text": "x" });
        row[key] = json!("x");
        assert_eq!(
            error(row),
            PanelError::UnknownKey(key.to_owned()),
            "for {key}"
        );
    }
    // Two chips of one view sharing an id.
    assert_eq!(
            parse_panel_content(
                &json!({ "rows": [{ "chip": "c", "text": "x" }, { "text": "row" }, { "chip": "c", "text": "y" }] }),
                &mut Vec::new(),
            )
            .expect_err("two chips share an id"),
            PanelError::DuplicateChipId("c".to_owned())
        );
}

/// A rows answer carrying a chip crosses the wire and comes back
/// as itself: a chip labelled by `spans` must not read as a text
/// row on the way back.
#[test]
fn a_rows_answer_carrying_a_chip_round_trips_through_serde() {
    let content = parse_panel_content(
        &json!({
            "rows": [
                { "chip": "clock", "spans": [{ "text": "◷ 12:30" }], "badge": "utc" },
                { "id": 2, "text": "row" },
                { "chip": "jump", "text": "↑", "action": "scroll_to_bottom" },
                { "field": "q", "placeholder": "Filter…" },
            ],
        }),
        &mut Vec::new(),
    )
    .expect("parses");
    let wire = serde_json::to_vec(&content).expect("serializes");
    let value: serde_json::Value = serde_json::from_slice(&wire).expect("is JSON");
    assert_eq!(
        value["rows"][0],
        json!({ "chip": "clock", "spans": [{ "text": "◷ 12:30" }], "badge": "utc" }),
        "an absent key is absent on the wire"
    );
    let back: PanelContent = serde_json::from_slice(&wire).expect("round-trips");
    assert_eq!(back, content);
}

// --- the bands page's pins (panel-bands, PB21) ---

/// The bands spec's clock example, verbatim from its first line
/// of code. The block it stands in opens with a comment naming a
/// `res/plugins/core-chips/` path the build never had, so the
/// page and this pin leave that line out.
const CLOCK_EXAMPLE: &str = "\
dropterm.panel_view('clock', { container = 'chips', title = 'Clock' }, function(ctx)
  return { rows = {
    { chip = 'clock', text = '◷ ' .. ctx.clock, copy = ctx.clock,
      tip = 'Click to copy' },
  } }
end)";

/// The bands spec's scrolled example, verbatim with its comment.
const SCROLLED_EXAMPLE: &str = "\
-- The scrolled chip: shown only off the bottom, its click the jump
dropterm.panel_view('scrolled', { container = 'chips', title = 'Scrolled' }, function(ctx)
  local lines = ctx.scrolled_back
  if not lines or lines == 0 then return nil end
  return { rows = {
    { chip = 'scrolled', text = '↑' .. lines, class = 'scrolled',
      tip = 'Scrolled back ' .. lines .. ' lines. Click to jump to bottom.',
      action = 'scroll_to_bottom' },
  } }
end)";

/// The bands spec's build-widget example, verbatim.
const BUILD_WIDGET_EXAMPLE: &str = "\
local busy = false
dropterm.panel_view('build', {
  container = 'tab-strip',
  title = 'Build',
}, function()
  return { rows = {
    { chip = 'build', text = busy and 'building…' or 'ok',
      tip = 'The build widget' },
  } }
end)";

/// The bands spec's command-chip example, corrected: the spec's
/// text calls a `format` it never defines (the embedded plugin
/// defines it above the view), so a view written as the spec
/// stands raises on its first ask. The example carries the
/// function ahead of the spec's text, which follows verbatim.
const COMMAND_CHIP_EXAMPLE: &str = "\
-- Durations read `0:04`, `2:41`, and `1:00:00` past the hour.
local function format(seconds)
  seconds = math.floor(seconds)
  local hours = math.floor(seconds / 3600)
  local minutes = math.floor((seconds % 3600) / 60)
  local secs = seconds % 60
  if hours > 0 then
    return string.format('%d:%02d:%02d', hours, minutes, secs)
  end
  return string.format('%d:%02d', minutes, secs)
end

-- The command chip (core-chips): the live elapsed, the frozen pair,
-- the failed exit in the attention class
local ATTENTION = { class = 'attention' }

dropterm.panel_view('command', { container = 'chips', title = 'Command' }, function(ctx)
  local name, seconds
  if ctx.running_elapsed then
    name, seconds = ctx.foreground, ctx.running_elapsed
  elseif ctx.frozen then
    name, seconds = ctx.frozen.name, ctx.frozen.duration_seconds
  else
    return nil
  end
  local failed = ctx.exit_status ~= nil and ctx.exit_status ~= 0
  return { rows = {
    { chip = 'command', text = '⧗ ' .. name .. ' ' .. format(seconds),
      class = failed and 'attention' or nil,
      copy = failed and tostring(ctx.exit_status) or name,
      tip = failed and 'Last command failed. Click to copy the code.'
        or 'Click to copy the name' },
  } }
end)";

/// The bands spec's `Shell`-mode title recipe, verbatim. Its `tab`
/// is the handler's own parameter, the ctx table, whose `title` is
/// the tab's raw report.
const SHELL_TITLE_EXAMPLE: &str = "\
-- A plugin that names tabs the way the old `Shell` mode did
dropterm.tab_title(function(tab)
  return (tab.title ~= '' and tab.title) or nil
end)";

/// The bands spec's tab-chips example, verbatim.
const TAB_CHIPS_EXAMPLE: &str = "\
-- The strip's decoration source: a badge, a class, a tip; never the label
dropterm.tab_chips(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    if tab.title == 'ssh' or tab.title:match('^ssh ') then
      out[tab.id] = { badge = 'remote', tip = 'A remote shell' }
    end
  end
  return out
end)";

/// The tab-rows spec's example, verbatim: a filled tab's rows and
/// the press a chip reports.
const TAB_ROWS_EXAMPLE: &str = "\
-- A tab's rows: two chips and the tab's name; a long name wraps
dropterm.tab_rows(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    local host = tab.title:match('^ssh ([%w%._%-]+)')
    if host then
      out[tab.id] = { class = 'remote', rows = {
        { chip = 'host', text = '⇄', tip = 'Copy the host', copy = host },
        { chip = 'dup',  text = '⧉', tip = 'Open a copy of this tab' },
        { text = tab.name },
      } }
    elseif #tab.name > 24 then
      out[tab.id] = { wrap = true }
    end
  end
  return out
end)

-- A chip with neither `copy` nor `action` reports its press to this
-- plugin alone, naming its tab. Read `surface` first: on this surface
-- `slot` is the tab's id, a number.
dropterm.on('slot-event', function(p)
  if p.surface == 'tab' and p.kind == 'chip:press' and p.element_id == 'dup' then
    dropterm.tabs.duplicate(p.slot)
  end
end)";

/// The typed-answers section's example since `status_segment`
/// retired: its styled span, now a chip's label.
const TYPED_CHIP_EXAMPLE: &str = "\
dropterm.panel_view('net', { container = 'chips', title = 'Net' }, function()
  return { rows = {
    { chip = 'net', spans = {
      { text = ' 1.2 MB/s', class = 'net metric', id = 'rx',
        style = { ['font-weight'] = 'bold', color = 'accent', icon = '↓' } },
    } },
  } }
end)";

/// A `slot-event` handler printing one line per event it
/// receives: what an owner's handler sees.
const PRESS_LISTENER: &str = "\
dropterm.on('slot-event', function(p)
  print('press ' .. p.kind .. ' ' .. p.surface .. ' ' .. p.slot .. ' ' .. p.element_id)
end)";

#[test]
fn the_bands_page_carries_the_clock_example_verbatim() {
    assert!(
        bands_page().contains(CLOCK_EXAMPLE),
        "docs/docs/bands.md must carry the clock example verbatim"
    );
}

#[test]
fn the_bands_page_carries_the_scrolled_example_verbatim() {
    assert!(
        bands_page().contains(SCROLLED_EXAMPLE),
        "docs/docs/bands.md must carry the scrolled example verbatim"
    );
}

#[test]
fn the_bands_page_carries_the_build_widget_example_verbatim() {
    assert!(
        bands_page().contains(BUILD_WIDGET_EXAMPLE),
        "docs/docs/bands.md must carry the build-widget example verbatim"
    );
}

#[test]
fn the_bands_page_carries_the_command_chip_example_verbatim() {
    assert!(
        bands_page().contains(COMMAND_CHIP_EXAMPLE),
        "docs/docs/bands.md must carry the command-chip example verbatim"
    );
}

#[test]
fn the_bands_page_carries_the_shell_title_example_verbatim() {
    assert!(
        bands_page().contains(SHELL_TITLE_EXAMPLE),
        "docs/docs/bands.md must carry the `Shell`-mode title recipe verbatim"
    );
}

#[test]
fn the_bands_page_carries_the_tab_chips_example_verbatim() {
    assert!(
        bands_page().contains(TAB_CHIPS_EXAMPLE),
        "docs/docs/bands.md must carry the tab-chips example verbatim"
    );
}

#[test]
fn the_bands_page_carries_the_tab_rows_example_verbatim() {
    assert!(
        bands_page().contains(TAB_ROWS_EXAMPLE),
        "docs/docs/bands.md must carry the tab-rows example verbatim"
    );
}

#[test]
fn the_typed_answers_section_carries_its_chip_example_verbatim() {
    assert!(
        typed_answers_section().contains(TYPED_CHIP_EXAMPLE),
        "docs/docs/plugin-runtime.md's typed-answers section must carry its chip example verbatim"
    );
}

/// A plugin dir whose manifest declares the band `chips` and
/// activates at startup, `script` its plugin.lua after the
/// `require('dropterm')` line, whose local the examples'
/// `dropterm.` calls resolve.
fn chips_plugin(dir: &TempDir, script: &str) {
    let dir = dir.0.join("chips");
    fs::create_dir_all(&dir).expect("the plugin dir");
    fs::write(
        dir.join("plugin.json"),
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    )
    .expect("the manifest writes");
    fs::write(
        dir.join("plugin.lua"),
        format!("local dropterm = require('dropterm')\n{script}"),
    )
    .expect("the script writes");
}

/// A manifest-less plugin `id` whose plugin.lua is `script` after
/// the `require('dropterm')` line: it loads eager, and a
/// `tab-strip` view of its own needs no declared band.
fn plain_plugin(dir: &TempDir, id: &str, script: &str) {
    let dir = dir.0.join(id);
    fs::create_dir_all(&dir).expect("the plugin dir");
    fs::write(
        dir.join("plugin.lua"),
        format!("local dropterm = require('dropterm')\n{script}"),
    )
    .expect("the script writes");
}

/// Wake the host and wait until the view `id` holds a seat.
fn wait_view_seated(host: &LuaHost, id: &str) {
    host.handle().emit(SLOT_EVENT, json!({}));
    wait_event(host, |event| {
        matches!(event, HostEvent::PanelViewsSync { views }
                if views.iter().any(|view| view.id == id))
    });
}

/// One ask of `views` over `mirror`: the answers that land, and
/// every event the host sent before them on the trip (a work item
/// sends all it has to before its answer).
fn ask_views(
    host: &LuaHost,
    views: &[&str],
    mirror: serde_json::Value,
) -> (Vec<crate::core::lua_host::PanelAnswerRow>, Vec<String>) {
    host.send(crate::core::lua_host::HostCommand::PanelAsk {
        token: 1,
        views: views.iter().map(|view| (*view).to_owned()).collect(),
        mirror,
    });
    let mut passed = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match host.try_event() {
            Some(HostEvent::PanelAnswer {
                token: 1, values, ..
            }) => return (values, passed),
            Some(event) => passed.push(format!("{event:?}")),
            None => {
                assert!(
                    Instant::now() < deadline,
                    "the panel answer for ask 1 never landed; passed over: {passed:?}"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

/// One chip answer: a rows table of the one chip.
fn chip_row(
    chip: &str,
    text: &str,
    class: Option<&str>,
    copy: Option<&str>,
    tip: Option<&str>,
    action: Option<ChipAction>,
) -> PanelContent {
    PanelContent::Rows {
        rows: vec![PanelItem::Chip(PanelChip {
            chip: chip.to_owned(),
            text: Some(text.to_owned()),
            spans: None,
            badge: None,
            tip: tip.map(str::to_owned),
            class: class.map(str::to_owned),
            copy: copy.map(str::to_owned),
            action,
        })],
    }
}

/// One ask's answer for the view `id`.
fn answered(rows: &[crate::core::lua_host::PanelAnswerRow], id: &str) -> Option<PanelContent> {
    rows.iter()
        .find(|row| row.id == id)
        .and_then(|row| row.content.clone())
}

/// Put a declaration list in a canonical order. A span's inline
/// `style` crosses as a Lua table, and Lua walks string keys in
/// an order that differs from interpreter to interpreter, so a
/// pin compares the declarations as a set.
fn sorted_declarations(style: &mut [Declaration]) {
    style.sort_by_key(|declaration| format!("{declaration:?}"));
}

/// The docs' chip examples are working views on this host, driven
/// as the shell drives them. One ask answers each: the
/// typed-answers example as a chip with its span list, and the
/// clock with its copy value. The copy chip's answer carries
/// `copy` and no `action`, the shape the shell's click fork reads
/// to write the clipboard and send nothing to Lua, and the ask's
/// own trip sends the owner no press. A press on the plain chip,
/// the command the shell sends for a chip with neither verb,
/// reaches the owning plugin's `slot-event` handler with the four
/// keys.
#[test]
fn the_docs_chip_examples_answer_an_ask_and_a_plain_press_reaches_the_owner() {
    let chips = TempDir::new("docs-chips");
    chips_plugin(
        &chips,
        &format!("{TYPED_CHIP_EXAMPLE}\n{CLOCK_EXAMPLE}\n{PRESS_LISTENER}"),
    );
    let host = LuaHost::new(&chips.0);
    wait_view_seated(&host, "clock");
    let (rows, trip) = ask_views(&host, &["net", "clock"], json!({ "clock": "12:30" }));
    let Some(PanelContent::Rows { rows: net }) = answered(&rows, "net") else {
        panic!(
            "the typed-answers example answers no rows: {:?}",
            answered(&rows, "net")
        );
    };
    assert_eq!(net.len(), 1, "one chip row: {net:?}");
    let PanelItem::Chip(chip) = &net[0] else {
        panic!("the row is no chip: {:?}", net[0]);
    };
    assert_eq!(
        (
            chip.chip.as_str(),
            chip.text.as_ref(),
            chip.badge.as_ref(),
            chip.tip.as_ref(),
            chip.class.as_ref(),
            chip.copy.as_ref(),
            chip.action.as_ref(),
        ),
        ("net", None, None, None, None, None, None),
        "the example's chip carries its span list and nothing else"
    );
    let Some([span]) = chip.spans.as_deref() else {
        panic!("the chip's label is one span: {:?}", chip.spans);
    };
    assert_eq!(
        (
            span.text.as_str(),
            span.class.as_deref(),
            span.id.as_deref()
        ),
        (" 1.2 MB/s", Some("net metric"), Some("rx")),
        "the span's text, class, and id"
    );
    let mut style = span.style.clone();
    sorted_declarations(&mut style);
    assert_eq!(
        style,
        vec![
            Declaration::Color(SlotColor::Token("accent".to_owned())),
            Declaration::Icon("↓".to_owned()),
            Declaration::Weight(crate::core::style_engine::FontWeight::Bold),
        ],
        "the span's three declarations, compared as a set: their order is Lua's"
    );
    assert_eq!(
        answered(&rows, "clock"),
        Some(chip_row(
            "clock",
            "◷ 12:30",
            None,
            Some("12:30"),
            Some("Click to copy"),
            None
        )),
        "the clock chip carries the mirror's clock and its copy value"
    );
    assert!(
        trip.iter().all(|event| !event.contains("press ")),
        "the ask's trip sends the owner no press: {trip:?}"
    );

    let strip = TempDir::new("docs-widget");
    plain_plugin(
        &strip,
        "build",
        &format!("{BUILD_WIDGET_EXAMPLE}\n{PRESS_LISTENER}"),
    );
    let host = LuaHost::new(&strip.0);
    wait_view_seated(&host, "build");
    let (rows, _) = ask_views(&host, &["build"], serde_json::Value::Null);
    assert_eq!(
        answered(&rows, "build"),
        Some(chip_row(
            "build",
            "ok",
            None,
            None,
            Some("The build widget"),
            None
        )),
        "the widget answers its plain chip, idle"
    );
    host.panel_chip("build", "build");
    let press = wait_event(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("press ")),
    );
    assert!(
        matches!(
            press,
            HostEvent::Log(ref line) if line.ends_with("press chip:press panel build build")
        ),
        "the owner's handler receives surface, slot, and element_id under kind `chip:press`: {press:?}"
    );
}

/// The docs' command-chip example is a working view: it answers
/// off the mirror's three command facts, and answers nil when no
/// command ran.
#[test]
fn the_docs_command_chip_example_answers_off_the_mirror() {
    let dir = TempDir::new("docs-command");
    chips_plugin(&dir, COMMAND_CHIP_EXAMPLE);
    let host = LuaHost::new(&dir.0);
    wait_view_seated(&host, "command");
    let command = |facts: serde_json::Value| {
        let (rows, _) = ask_views(&host, &["command"], facts);
        answered(&rows, "command")
    };
    assert_eq!(
        command(json!({ "foreground": "cargo", "running_elapsed": 4.0 })),
        Some(chip_row(
            "command",
            "⧗ cargo 0:04",
            None,
            Some("cargo"),
            Some("Click to copy the name"),
            None
        )),
        "a running command shows its live elapsed"
    );
    assert_eq!(
        command(json!({
            "frozen": { "name": "make", "duration_seconds": 161.0 },
            "exit_status": 3,
        })),
        Some(chip_row(
            "command",
            "⧗ make 2:41",
            Some("attention"),
            Some("3"),
            Some("Last command failed. Click to copy the code."),
            None
        )),
        "a failed command wears the attention class and copies its code"
    );
    assert_eq!(
        command(json!({})),
        None,
        "with no command the view answers nil"
    );
}
