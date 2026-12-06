use super::*;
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
fn ask(host: &LuaHost, token: u64, views: &[&str], mirror: serde_json::Value) -> Vec<HostEvent> {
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
                Some(crate::core::slots::PanelContent::Rows { rows }) => match rows.as_slice() {
                    [crate::core::slots::PanelItem::Row(row), ..] => row.spans[0].text.clone(),
                    _ => String::new(),
                },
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
            .filter(
                |line| *line == "core-chips: shadowed whole by the user's plugin dir with its id"
            )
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
        events
            .iter()
            .any(|event| matches!(event, HostEvent::PanelViewsSync { views } if views.is_empty())),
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
