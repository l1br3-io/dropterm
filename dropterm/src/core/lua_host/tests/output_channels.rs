use super::*;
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
    let tab_snapshot: SharedTabSnapshot = Rc::new(std::cell::RefCell::new(Vec::new()));
    let panels: SharedPanels = Rc::new(std::cell::RefCell::new(Vec::new()));
    let tab_scopes: SharedTabScopes = Rc::new(std::cell::RefCell::new(TabScopes::new()));
    let jobs: SharedJobs = Rc::new(std::cell::RefCell::new(JobTable::new(
        mpsc::channel().0,
        events_tx.clone(),
        JobRegistry::default(),
    )));
    let Some(generation) = Generation::build(
        &events_tx,
        &frame,
        &current_plugin,
        &settings,
        &manifests,
        &state,
        &tabs,
        &tab_snapshot,
        &panels,
        &tab_scopes,
        &jobs,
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
