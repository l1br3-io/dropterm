use super::*;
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
