use super::*;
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
            HostEvent::OutputLine { plugin, text, .. } if plugin == "owner" => Some(text.clone()),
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
