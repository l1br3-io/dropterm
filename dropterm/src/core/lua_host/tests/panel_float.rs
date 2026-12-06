use super::*;
// --- a view's and a channel's `panel` (panel-float, PF2) ---

/// A sync row as the membership pins compare one: seated in the
/// rail, under `plugin`, a member of `panel` when it names one.
fn member(id: &str, title: &str, plugin: &str, panel: Option<&str>) -> PanelViewRow {
    PanelViewRow {
        id: id.to_owned(),
        title: title.to_owned(),
        container: RIGHT_RAIL.to_owned(),
        panel: panel.map(str::to_owned),
        plugin: Some(plugin.to_owned()),
    }
}

#[test]
fn a_view_with_a_panel_syncs_a_row_carrying_it_and_its_plugin() {
    // A view with no `panel` key, and one with an explicit `nil`,
    // both register as before: the row's two new fields are `None`.
    let dir = TempDir::new("panel-member");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks', panel = 'review' }}, function() end)\n\
                 d.panel_view('loose', {{ container = 'right-rail', title = 'Loose' }}, function() end)\n\
                 d.panel_view('blank', {{ container = 'right-rail', title = 'Blank', panel = nil }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![
            member("tasks", "Tasks", "views", Some("review")),
            member("loose", "Loose", "views", None),
            member("blank", "Blank", "views", None),
        ]),
        "the row carries the Panel a view names, and its plugin: {events:?}"
    );
    assert!(
        panel_view_lines(&events).is_empty(),
        "a good shape costs no line: {events:?}"
    );
}

#[test]
fn a_panel_that_is_not_a_string_and_one_that_is_not_a_slug_each_cost_one_line_and_take_no_seat() {
    let dir = TempDir::new("panel-bad-value");
    let long = "x".repeat(65);
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('num', {{ container = 'right-rail', title = 'Number', panel = 7 }}, function() end)\n\
                 d.panel_view('spaced', {{ container = 'right-rail', title = 'Spaced', panel = 'Web Prod' }}, function() end)\n\
                 d.panel_view('long', {{ container = 'right-rail', title = 'Long', panel = '{long}' }}, function() end)\n\
                 d.panel_view('bin', {{ container = 'right-rail', title = 'Binary', panel = string.char(255) }}, function() end)\n\
                 d.panel_view('ok', {{ container = 'right-rail', title = 'Fine', panel = 'build' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![member("ok", "Fine", "views", Some("build"))]),
        "a bad panel takes no seat, and its siblings stand: {events:?}"
    );
    let slug = "is not a lowercase slug (letters, digits, hyphens) up to 64 characters";
    assert_eq!(
        panel_view_lines(&events),
        vec![
            "panel_view 'num' rejected: the panel key is not a string".to_owned(),
            format!("panel_view 'spaced' rejected: the panel 'Web Prod' {slug}"),
            format!("panel_view 'long' rejected: the panel '{long}' {slug}"),
            "panel_view 'bin' rejected: the panel is not UTF-8 text".to_owned(),
        ],
        "one line per bad value, in registration order: {events:?}"
    );
}

#[test]
fn a_view_registered_inside_a_handler_syncs_its_plugin() {
    // `a-late` registers its view from a handler that `b-emits`'s
    // load calls into (scripts load in id order, so the handler
    // stands first). The view's plugin is the handler's owner,
    // read off the frame, never the load under way.
    let dir = TempDir::new("panel-in-handler");
    script(
        &dir,
        "a-late.lua",
        &format!(
            "{PORT}\n\
                 d.on('cross', function()\n\
                   d.panel_view('late-view', {{ container = 'right-rail', title = 'Late', panel = 'review' }}, function() end)\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b-emits.lua",
        &format!("{PORT}\nd.emit('cross', {{}})"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![member("late-view", "Late", "a-late", Some("review"))]),
        "the view belongs to the plugin whose handler registered it: {events:?}"
    );
}

#[test]
fn a_panel_on_a_view_seated_outside_the_rail_costs_one_line_and_the_seat_stands_without_it() {
    // A band-seated view and a strip-seated view join no Panel
    // whatever their `panel` says (the owner's ruling of
    // 2026-11-30): the note is said once, and the seat stands.
    let dir = TempDir::new("panel-seated-elsewhere");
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
                 d.panel_view('w', {{ container = 'build', title = 'Build', panel = 'review' }}, function() end)\n\
                 d.panel_view('s', {{ container = 'tab-strip', title = 'Strip', panel = 'review' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let seated_under = |id: &str, title: &str, container: &str| PanelViewRow {
        id: id.to_owned(),
        title: title.to_owned(),
        container: container.to_owned(),
        panel: None,
        plugin: Some("bands".to_owned()),
    };
    assert_eq!(
        the_rows(&events),
        Some(vec![
            seated_under("w", "Build", "build"),
            seated_under("s", "Strip", "tab-strip"),
        ]),
        "each keeps its seat, and joins no Panel: {events:?}"
    );
    assert_eq!(
        panel_view_lines(&events),
        vec![
            "panel_view 'w' carries the panel 'review' but is seated in 'build': \
                 that view joins no panel"
                .to_owned(),
            "panel_view 's' carries the panel 'review' but is seated in 'tab-strip': \
                 that view joins no panel"
                .to_owned(),
        ],
        "one quiet line each: {events:?}"
    );
}

/// Membership is read on a rail view, on either rail (left-rail
/// spec): a left-rail view naming a Panel keeps it, at no line.
#[test]
fn a_view_on_either_rail_joins_the_panel_it_names() {
    let dir = TempDir::new("panel-left-member");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('notes', {{ container = 'left-rail', title = 'Notes', panel = 'review' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![PanelViewRow {
            container: "left-rail".to_owned(),
            ..member("notes", "Notes", "views", Some("review"))
        }]),
        "the view keeps the Panel it names: {events:?}"
    );
    assert!(
        panel_view_lines(&events).is_empty(),
        "a rail view costs no line, on either rail: {events:?}"
    );
}

/// The channel opens the events carry, with their Panel: the
/// `(plugin, name, panel)` triple off every `OutputOpen`.
fn output_opens_with_panel(events: &[HostEvent]) -> Vec<(String, String, Option<String>)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OutputOpen {
                plugin,
                name,
                panel,
            } => Some((plugin.clone(), name.clone(), panel.clone())),
            _ => None,
        })
        .collect()
}

/// The log lines `events` carry about an output channel, without
/// the `dropterm: plugins:` prefix.
fn output_lines(events: &[HostEvent]) -> Vec<String> {
    the_lines(events)
        .into_iter()
        .filter(|line| line.contains("output channel '"))
        .collect()
}

#[test]
fn an_output_call_naming_a_panel_opens_the_channel_and_the_event_carries_it() {
    let dir = TempDir::new("output-panel");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 assert(d.output('review-log', {{ panel = 'review' }}) ~= nil, 'a handle comes back')\n\
                 assert(d.output('loose-log') ~= nil, 'the one-argument call stands')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens_with_panel(&events),
        vec![
            (
                "toolkit".to_owned(),
                "review-log".to_owned(),
                Some("review".to_owned()),
            ),
            ("toolkit".to_owned(), "loose-log".to_owned(), None),
        ],
        "each call opens its channel, and the event carries the Panel: {events:?}"
    );
    assert!(
        output_lines(&events).is_empty(),
        "a good shape costs no line: {events:?}"
    );
}

#[test]
fn the_latest_output_call_for_a_channel_sets_its_panel() {
    let dir = TempDir::new("output-panel-latest");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.output('log')\n\
                 d.output('log', {{ panel = 'review' }})"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens_with_panel(&events),
        vec![
            ("toolkit".to_owned(), "log".to_owned(), None),
            (
                "toolkit".to_owned(),
                "log".to_owned(),
                Some("review".to_owned()),
            ),
        ],
        "every successful call sends its event, so the last one stands: {events:?}"
    );
}

#[test]
fn a_bad_panel_on_an_output_call_costs_one_line_and_returns_nil() {
    let dir = TempDir::new("output-panel-bad");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 assert(d.output('spaced', {{ panel = 'Web Prod' }}) == nil, 'a bad panel answers nil')\n\
                 assert(d.output('numbered', {{ panel = 7 }}) == nil, 'a number is no slug')\n\
                 assert(d.output('binary', {{ panel = string.char(255) }}) == nil, 'a panel is UTF-8 text')\n\
                 assert(d.output('keyed', {{ [7] = 'review' }}) == nil, 'an option key is a string')\n\
                 assert(d.output('plain-opts', 'review') == nil, 'the options are a table')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert!(
        output_opens_with_panel(&events).is_empty(),
        "nothing opens: {events:?}"
    );
    let slug = "is not a lowercase slug (letters, digits, hyphens) up to 64 characters";
    assert_eq!(
        output_lines(&events),
        vec![
            format!("output channel 'spaced' rejected: the panel 'Web Prod' {slug}"),
            format!("output channel 'numbered' rejected: the panel '7' {slug}"),
            "output channel 'binary' rejected: the panel is not UTF-8 text".to_owned(),
            "output channel 'keyed' rejected: an option key is of type integer, not string"
                .to_owned(),
            "output channel 'plain-opts' rejected: the options are a string, not a table"
                .to_owned(),
        ],
        "one line per bad call, and no raise into the script: {events:?}"
    );
}

#[test]
fn an_unknown_output_option_costs_one_line_and_returns_nil() {
    let dir = TempDir::new("output-panel-unknown");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 assert(d.output('log', {{ panel = 'review', window = true }}) == nil, 'an unknown option answers nil')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert!(
        output_opens_with_panel(&events).is_empty(),
        "nothing opens: {events:?}"
    );
    assert_eq!(
        output_lines(&events),
        vec!["output channel 'log' rejected: unknown option 'window' (panel)".to_owned()],
        "one line, the clipboard options' rule: {events:?}"
    );
}
// --- the wake: a summon wakes a sleeping plugin (panel-float, PF8) ---

/// A lazy plugin `id` declaring the Panel `panel`, its script
/// seating one view in it (and, with `command`, declaring that
/// command too).
fn lazy_declarer(dir: &TempDir, id: &str, panel: &str, command: Option<&str>) {
    let commands = command.map_or(String::new(), |command| {
        format!(r#", "commands": [{{ "id": "{command}", "description": "Go" }}]"#)
    });
    manifest(
        dir,
        id,
        &format!(r#"{{ "panels": [{{ "id": "{panel}", "title": "P" }}]{commands} }}"#),
    );
    script(
        dir,
        &format!("{id}.lua"),
        &format!(
            "{PORT}\n\
                 d.panel_view('mail-{id}', {{ container = 'right-rail', title = 'Mail', panel = '{panel}' }}, function()\n\
                   return {{ rows = {{}} }}\n\
                 end)\n\
                 d.command('go-{id}', 'Go', function() print('went {id}') end)"
        ),
    );
}

/// The wake's lines in `events`, in order, without their prefix.
fn wake_lines(events: &[HostEvent]) -> Vec<String> {
    the_lines(events)
        .into_iter()
        .filter(|line| line.contains("activating for panel"))
        .collect()
}

#[test]
fn summoning_a_declared_memberless_panel_wakes_an_inactive_lazy_declarer() {
    let dir = TempDir::new("panel-wake");
    lazy_declarer(&dir, "inbox", "inbox", None);
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let lines = logs_until_quiet(&host);
    assert!(
        !lines.iter().any(|line| line.contains("loaded inbox")),
        "a lazy plugin loads nothing at the mark: {lines:?}"
    );
    host.send(HostCommand::WakePanel {
        id: "inbox".to_owned(),
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        wake_lines(&events),
        vec!["inbox: activating for panel 'inbox'".to_owned()],
        "the wake's line, once"
    );
    let lines = the_lines(&events);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("loaded inbox"))
            .count(),
        1,
        "the reload loads the declarer, once: {lines:?}"
    );
    let rows = the_rows(&events).unwrap_or_default();
    assert!(
        rows.iter()
            .any(|row| row.id == "mail-inbox" && row.panel.as_deref() == Some("inbox")),
        "and the report that follows carries its view in the Panel: {events:?}"
    );
    // An awake declarer costs no line, and the bare report follows.
    host.send(HostCommand::WakePanel {
        id: "inbox".to_owned(),
    });
    let events = events_until_quiet(&host);
    assert!(
        the_lines(&events).is_empty(),
        "an active declarer costs no line: {:?}",
        the_lines(&events)
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, HostEvent::PanelViewsSync { .. }))
            .count(),
        1,
        "one views report, so a parked summon always has the report it waits for"
    );
}

#[test]
fn two_plugins_declaring_one_panel_both_wake_in_id_order() {
    let dir = TempDir::new("panel-wake-two");
    lazy_declarer(&dir, "zed", "review", None);
    lazy_declarer(&dir, "alpha", "review", None);
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    host.send(HostCommand::WakePanel {
        id: "review".to_owned(),
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        wake_lines(&events),
        vec![
            "alpha: activating for panel 'review'".to_owned(),
            "zed: activating for panel 'review'".to_owned(),
        ],
        "one line each, in id order"
    );
    let lines = the_lines(&events);
    for id in ["alpha", "zed"] {
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains(&format!("loaded {id}")))
                .count(),
            1,
            "{id} loads once: {lines:?}"
        );
    }
    let rows = the_rows(&events).unwrap_or_default();
    assert_eq!(rows.len(), 2, "one report carries both views: {rows:?}");
}

#[test]
fn a_command_press_behind_the_wake_is_served_on_the_reloaded_generation() {
    let dir = TempDir::new("panel-wake-press");
    lazy_declarer(&dir, "inbox", "inbox", Some("go-inbox"));
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    host.send(HostCommand::WakePanel {
        id: "inbox".to_owned(),
    });
    press(&host, "go-inbox");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("activating for panel 'inbox'"))
            .count(),
        1,
        "the wake: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("went inbox"))
            .count(),
        1,
        "the press served once, on the reloaded generation: {lines:?}"
    );
}

#[test]
fn a_wake_panel_riding_a_reload_burst_is_held_and_served_after_it() {
    let dir = TempDir::new("panel-wake-ride");
    lazy_declarer(&dir, "inbox", "inbox", None);
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    host.send(HostCommand::Reload);
    host.send(HostCommand::WakePanel {
        id: "inbox".to_owned(),
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        wake_lines(&events),
        vec!["inbox: activating for panel 'inbox'".to_owned()],
        "held through the reload, then served once: {events:?}"
    );
    let lines = the_lines(&events);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("loaded inbox"))
            .count(),
        1,
        "and the declarer loads once: {lines:?}"
    );
}

#[test]
fn a_menu_run_riding_a_reload_burst_is_served_on_the_reloaded_generation() {
    let dir = TempDir::new("menu-run-reload");
    script(&dir, "ctx.lua", &ctx_script());
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    // The press lands right behind a reload: held through it, and
    // served once on the generation it builds.
    host.send(HostCommand::Reload);
    menu_press(&host, "show", 3, full_site());
    emit(&host, "wake");
    let lines = logs_until_quiet(&host);
    let served = lines
        .iter()
        .filter(|line| line.contains("site 3|git status|status|/home/jpt/src"))
        .count();
    assert_eq!(served, 1, "served once, site intact: {lines:?}");
}

#[test]
fn a_menu_run_of_an_unknown_command_dispatches_to_nobody_with_one_line() {
    let dir = TempDir::new("menu-run-ghost");
    script(&dir, "ctx.lua", &ctx_script());
    let host = LuaHost::new(&dir.0);
    menu_press(&host, "ghost", 1, full_site());
    let lines = logs_until(&host, |line| line.contains("ghost"), LONG_WAIT);
    assert_eq!(
        lines.iter().filter(|line| line.contains("ghost")).count(),
        1,
        "the unknown id costs exactly one line: {lines:?}"
    );
    // The host and the live command are unaffected.
    menu_press(&host, "show", 2, MenuSite::default());
    let second = logs_until(&host, |line| line.contains("site 2|"), LONG_WAIT);
    assert!(
        second
            .iter()
            .any(|line| line.contains("site 2|nil|nil|nil")),
        "the live command still answers: {second:?}"
    );
}

#[test]
fn a_raising_menu_run_handler_costs_one_line() {
    let dir = TempDir::new("menu-run-boom");
    script(
        &dir,
        "cmds.lua",
        &format!(
            "{PORT}\n\
                 d.command('boom', 'Raises', function(p) error('kaboom') end)\n\
                 d.command('fine', 'Behaves', function(p) print('fine ran') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    menu_press(&host, "boom", 3, full_site());
    let first = logs_until(&host, |line| line.contains("kaboom"), LONG_WAIT);
    assert_eq!(
        first.iter().filter(|line| line.contains("kaboom")).count(),
        1,
        "the handler's raise costs exactly one line: {first:?}"
    );
    menu_press(&host, "fine", 4, full_site());
    let second = logs_until(&host, |line| line.contains("fine ran"), LONG_WAIT);
    assert!(
        second.iter().any(|line| line.contains("fine ran")),
        "the sibling command answers after the raise: {second:?}"
    );
}
