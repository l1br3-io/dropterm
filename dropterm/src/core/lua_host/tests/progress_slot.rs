use super::*;
// --- the progress seat: the port and the birth (progress-slot
// spec, PG3) ---

/// The items the events carry, in arrival order: one per
/// `Progress` report, `None` for an emptied seat.
fn progress_items(events: &[HostEvent]) -> Vec<Option<ProgressItem>> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Progress { item } => Some(item.clone()),
            _ => None,
        })
        .collect()
}

/// The lines the events carry that speak of the progress seat.
fn progress_lines(events: &[HostEvent]) -> Vec<String> {
    log_lines(events)
        .into_iter()
        .filter(|line| line.contains(": progress "))
        .cloned()
        .collect()
}

/// `deploy` as the spec's example opens it.
fn deploy_item() -> ProgressItem {
    ProgressItem {
        id: "deploy".to_owned(),
        title: "Deploying".to_owned(),
        total: Some(10),
        done: 0,
        cancellable: true,
    }
}

/// Drain the spawn's own events first, the first birth's empty
/// seat report among them, so a test reads its handler's alone.
fn settle_birth(host: &LuaHost) {
    emit(host, "wake");
    let _ = events_until_quiet(host);
}

#[test]
fn the_progress_port_reports_the_whole_item_on_each_verb() {
    let dir = TempDir::new("progress");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.on('deploy', function()\n\
                   d.progress.open('deploy', {{ title = 'Deploying', total = 10, cancellable = true }})\n\
                   d.progress.advance('deploy', 3)\n\
                   d.progress.advance('deploy')\n\
                   d.progress.advance('deploy', 50)\n\
                   d.progress.finish('deploy')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    settle_birth(&host);
    emit(&host, "deploy");
    let events = events_until_quiet(&host);
    let item = |done: u32| {
        Some(ProgressItem {
            done,
            ..deploy_item()
        })
    };
    assert_eq!(
        progress_items(&events),
        [item(0), item(3), item(4), item(10), None],
        "each change reports the whole item, an advance by default 1, the \
             one past the total clamps, finish empties the seat: {events:?}"
    );
    // A good open is the one line the calls cost; advance and
    // finish log nothing.
    assert_eq!(
        progress_lines(&events),
        ["dropterm: plugins: progress 'deploy' opened".to_owned()],
        "{events:?}"
    );
}

#[test]
fn each_bad_progress_shape_costs_one_line_and_no_event() {
    let dir = TempDir::new("progress-bad");
    script(
        &dir,
        "progress-bad.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   d.progress.open(7)\n\
                   d.progress.open({{}})\n\
                   d.progress.open('\\xff')\n\
                   d.progress.open('Deploy')\n\
                   d.progress.open('opts', 'Deploying')\n\
                   d.progress.open('key', {{ colour = 'red' }})\n\
                   d.progress.open('numkey', {{ [1] = 'x' }})\n\
                   d.progress.open('title', {{ title = '' }})\n\
                   d.progress.open('title-type', {{ title = 3 }})\n\
                   d.progress.open('zero', {{ total = 0 }})\n\
                   d.progress.open('fraction', {{ total = 2.5 }})\n\
                   d.progress.open('negative', {{ total = -5 }})\n\
                   d.progress.open('count', {{ total = 'ten' }})\n\
                   d.progress.open('flag', {{ cancellable = 'yes' }})\n\
                   d.progress.advance('ghost', 1)\n\
                   d.progress.advance('ghost')\n\
                   d.progress.finish('ghost')\n\
                   d.progress.advance(9, 1)\n\
                   d.progress.advance(nil, 0)\n\
                   d.progress.advance(nil, 1.5)\n\
                   d.progress.open('deploy', {{ total = 4.0 }})\n\
                   d.progress.open('deploy', {{ total = 9 }})\n\
                   d.progress.advance('deploy', 0)\n\
                   d.progress.finish(nil)\n\
                   d.progress.open('build')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    settle_birth(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    // Every bad call is one line, in call order, and nothing else
    // speaks: a float with no fraction passes as a total.
    let line = |text: &str| format!("dropterm: plugins: progress {text}");
    let slug = format!(
        "rejected: ids are lowercase slugs (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters",
    );
    let total = "rejected: total must be a positive whole number";
    let unknown = "dropped: no item of that id is open";
    let no_id = "rejected: the id is of type";
    assert_eq!(
        progress_lines(&events),
        [
            line(&format!("open {no_id} integer, not string")),
            line(&format!("open {no_id} table, not string")),
            line("open rejected: the id is not UTF-8 text"),
            line(&format!("open 'Deploy' {slug}")),
            line("open 'opts' rejected: the options are a string, not a table"),
            line("open 'key' rejected: unknown option 'colour' (title, total, cancellable)"),
            line("open 'numkey' rejected: an option key is of type integer, not string"),
            line("open 'title' rejected: the title is empty"),
            line("open 'title-type' rejected: the title is of type integer, not string"),
            line(&format!("open 'zero' {total}")),
            line(&format!("open 'fraction' {total}")),
            line(&format!("open 'negative' {total}")),
            line(&format!("open 'count' {total}")),
            line("open 'flag' rejected: cancellable is of type string, not boolean"),
            line(&format!("advance 'ghost' {unknown}")),
            line(&format!("advance 'ghost' {unknown}")),
            line(&format!("finish 'ghost' {unknown}")),
            line(&format!("advance {no_id} integer, not string")),
            line(&format!("advance {no_id} nil, not string")),
            line(&format!("advance {no_id} nil, not string")),
            line("'deploy' opened"),
            line("'deploy' dropped: that item is already open"),
            line("advance 'deploy' rejected: by must be a positive whole number"),
            line(&format!("finish {no_id} nil, not string")),
            line("'build' replaced 'deploy' (one live item)"),
        ],
        "{events:?}"
    );
    // An untitled, uncancelled item reads its id.
    let plain = |id: &str, total: Option<u32>| {
        Some(ProgressItem {
            id: id.to_owned(),
            title: id.to_owned(),
            total,
            done: 0,
            cancellable: false,
        })
    };
    assert_eq!(
        progress_items(&events),
        [plain("deploy", Some(4)), plain("build", None)],
        "only the two good opens move the seat: {events:?}"
    );
}

#[test]
fn advancing_an_indeterminate_item_costs_no_line_and_no_event() {
    let dir = TempDir::new("progress-indeterminate");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   d.progress.open('deploy')\n\
                   d.progress.advance('deploy')\n\
                   d.progress.advance('deploy', 5)\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    settle_birth(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        progress_items(&events),
        [Some(ProgressItem {
            title: "deploy".to_owned(),
            total: None,
            cancellable: false,
            ..deploy_item()
        })],
        "the open reports; the two advances against no total report nothing: {events:?}"
    );
    assert_eq!(
        progress_lines(&events),
        ["dropterm: plugins: progress 'deploy' opened".to_owned()],
        "{events:?}"
    );
}

#[test]
fn every_generation_birth_reports_the_empty_seat_and_names_a_standing_item_once() {
    let dir = TempDir::new("progress-birth");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function() d.progress.open('deploy', {{ total = 10 }}) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // The first birth: the empty seat rides beside the interpreter's
    // marker, before any script loads, and nothing stood to name.
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let birth = events
        .iter()
        .position(|event| matches!(event, HostEvent::StylesReset))
        .expect("the first birth's marker");
    assert!(
        matches!(&events[birth + 1], HostEvent::Progress { item: None }),
        "the empty seat rides the first birth: {events:?}"
    );
    assert!(
        progress_lines(&events).is_empty(),
        "nothing stood at the first birth: {events:?}"
    );

    // An item stands across a dispatch boundary.
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        progress_items(&events),
        [Some(ProgressItem {
            title: "deploy".to_owned(),
            cancellable: false,
            ..deploy_item()
        })]
    );

    // The reload: the next birth's marker leads, the empty seat
    // rides beside it, and one line names the item that died with
    // the old interpreter.
    host.send(HostCommand::Reload);
    let events = events_until_quiet(&host);
    let birth = events
        .iter()
        .position(|event| matches!(event, HostEvent::StylesReset))
        .expect("the reload's birth marker");
    assert_eq!(
        birth, 0,
        "the reload's own events lead with the marker: {events:?}"
    );
    assert!(
        matches!(&events[birth + 1], HostEvent::Progress { item: None }),
        "the empty seat rides the reload's birth: {events:?}"
    );
    assert_eq!(
        progress_lines(&events),
        ["dropterm: plugins: progress 'deploy' cleared: the interpreter was reloaded".to_owned()],
        "{events:?}"
    );

    // The reloaded script's handler opens onto a fresh seat.
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(progress_items(&events).len(), 1, "{events:?}");
}

#[test]
fn a_hard_cap_teardown_clears_the_seat_the_same_way() {
    let dir = TempDir::new("progress-hard-cap");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.on('runaway', function()\n\
                   d.progress.open('deploy', {{ total = 10 }})\n\
                   while true do end\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "runaway");
    // The phase's last line ends the wait: the quiet-window drain
    // cannot bridge the silence between the two bounds.
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("ran past the hard cap")),
        LONG_WAIT,
    );
    assert!(
        first
            .iter()
            .any(|event| matches!(event, HostEvent::Progress { item: Some(_) })),
        "the item stood in the dying generation: {first:?}"
    );
    let rest = events_until_quiet(&host);
    assert!(
        matches!(rest.first(), Some(HostEvent::StylesReset)),
        "the teardown's birth marker leads: {rest:?}"
    );
    assert!(
        matches!(rest.get(1), Some(HostEvent::Progress { item: None })),
        "the empty seat rides the teardown's birth: {rest:?}"
    );
    let mut events = first;
    events.extend(rest);
    assert_eq!(
        progress_lines(&events),
        [
            "dropterm: plugins: progress 'deploy' opened".to_owned(),
            "dropterm: plugins: progress 'deploy' cleared: the interpreter was reloaded".to_owned()
        ],
        "{events:?}"
    );
}

// --- the owner's walk fixture, run headlessly (progress-slot spec, PG5) ---

/// The walk plugin of Checkpoint PG-C, the files the chunk's
/// handoff shows: a manifest declaring two commands, and a script
/// whose `deploy` handler runs the docs' `open` and three
/// `advance` calls (three of ten), whose `sync` handler opens an
/// item with no title and no total, and whose `slot-event` handler
/// prints its cancel line and finishes the item, the docs'
/// example's own shape.
const PROGRESS_WALK_MANIFEST: &str = r#"{
  "name": "Progress walk",
  "commands": [
    { "id": "deploy", "description": "Open a cancellable job at 30%" },
    { "id": "sync", "description": "Open an untitled, unmeasured job" }
  ]
}
"#;

const PROGRESS_WALK_SCRIPT: &str = r"local dropterm = require('dropterm')

dropterm.command('deploy', 'Open a cancellable job at 30%', function()
  dropterm.progress.open('deploy', { title = 'Deploying', total = 10, cancellable = true })
  dropterm.progress.advance('deploy')
  dropterm.progress.advance('deploy')
  dropterm.progress.advance('deploy')
  print('deploy opened at 30%')
end)

dropterm.command('sync', 'Open an untitled, unmeasured job', function()
  dropterm.progress.open('sync')
  print('sync opened')
end)

dropterm.on('slot-event', function(p)
  if p.kind == 'cancel' and p.element_id == 'deploy' then
    -- the user clicked the chip: stop the work, then finish it
    print('cancel', p.element_id)
    dropterm.progress.finish('deploy')
  end
end)
";

/// Write the walk plugin under `plugins/`, the dir-per-plugin
/// layout.
fn progress_walk_plugin(plugins: &Path) {
    let dir = plugins.join("progress-walk");
    fs::create_dir_all(&dir).expect("create the plugin dir");
    fs::write(
        dir.join(plugins_manifest::MANIFEST_FILE_NAME),
        PROGRESS_WALK_MANIFEST,
    )
    .expect("write the manifest");
    fs::write(dir.join(SCRIPT_FILE_NAME), PROGRESS_WALK_SCRIPT).expect("write the script");
}

/// The walk of Checkpoint PG-C, headlessly. The `deploy` press
/// stands the chip at 30% (`Deploying 30%`), the click's cancel
/// reaches the handler once and the chip leaves; the `sync` press
/// stands `sync …`, and a reload clears it with one line naming
/// it. The key's own row (key off, no chip, the open line still
/// logged) is the shell's drain pin's.
#[test]
fn the_walk_fixture_shows_30_percent_cancels_once_and_clears_on_reload() {
    let scratch = TempDir::new("progress-walk-fixture");
    let plugins = scratch.join("plugins");
    progress_walk_plugin(&plugins);
    let at = |done: u32| {
        Some(ProgressItem {
            done,
            ..deploy_item()
        })
    };

    let host = LuaHost::new(&plugins);
    run(&host, "deploy");
    let events = events_until_quiet(&host);
    // The lazy activation's load pays a birth first: its empty
    // report leads the handler's.
    let items: Vec<_> = progress_items(&events)
        .into_iter()
        .skip_while(Option::is_none)
        .collect();
    assert_eq!(
        items,
        [at(0), at(1), at(2), at(3)],
        "the docs' open and three advances of one: {events:?}"
    );
    assert_eq!(
        items
            .last()
            .and_then(|item| item.as_ref())
            .map(ProgressItem::display),
        Some("Deploying 30%".to_owned()),
        "the chip the first row reads"
    );
    assert!(
        log_lines(&events)
            .iter()
            .any(|line| line.contains("deploy opened at 30%")),
        "{events:?}"
    );

    // The click: the band's own four-key cancel rides the bus.
    host.send(HostCommand::Emit {
        event: crate::core::slots::SLOT_EVENT.to_owned(),
        payload: serde_json::json!({
            "surface": "band",
            "slot": "progress",
            "element_id": "deploy",
            "kind": "cancel",
        }),
    });
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert_eq!(
        prints(&lines),
        ["cancel\tdeploy".to_owned()],
        "the handler prints its cancel line once: {events:?}"
    );
    assert_eq!(progress_items(&events), [None], "and the chip leaves");

    // The second command: an item with no title and no total,
    // then the reload that clears it.
    run(&host, "sync");
    let events = events_until_quiet(&host);
    assert_eq!(
        progress_items(&events),
        [Some(ProgressItem {
            id: "sync".to_owned(),
            title: "sync".to_owned(),
            total: None,
            cancellable: false,
            ..deploy_item()
        })],
        "no title, no total: the chip reads `sync …`"
    );
    host.send(HostCommand::Reload);
    let events = events_until_quiet(&host);
    assert_eq!(progress_items(&events), [None]);
    assert_eq!(
        progress_lines(&events),
        ["dropterm: plugins: progress 'sync' cleared: the interpreter was reloaded".to_owned()],
        "{events:?}"
    );
}
