use super::*;
// --- the clipboard change: the permitted audience
// (clipboard-signal, CS2) ---

/// A permitted plugin's manifest (clipboard-signal spec): it
/// declares `clipboard-watch` and loads at host start, since an
/// event never activates a lazy plugin.
const WATCHER_MANIFEST: &str =
    r#"{ "permissions": ["clipboard-watch"], "activation": ["on_startup"] }"#;

/// The two plugins of the audience pins: `clip` asks, with
/// `clip_handler` as its `clipboard-change` handler, and `quiet`
/// does not; both load at start and both answer `ping`.
fn watcher_and_quiet(dir: &TempDir, clip_handler: &str) {
    manifest(dir, "clip", WATCHER_MANIFEST);
    script(
        dir,
        "clip.lua",
        &format!(
            "{PORT}\n\
                 d.on('ping', function() print('ping', 'clip') end)\n\
                 {clip_handler}"
        ),
    );
    manifest(dir, "quiet", r#"{ "activation": ["on_startup"] }"#);
    script(
        dir,
        "quiet.lua",
        &format!(
            "{PORT}\n\
                 d.on('clipboard-change', function(p) print('quiet saw', #p.text) end)\n\
                 d.on('ping', function() print('ping', 'quiet') end)"
        ),
    );
}

/// Send one clipboard change, as the watch will (clipboard-signal
/// spec): the event's text riding the command.
fn change(host: &LuaHost, text: &str) {
    host.send(HostCommand::ClipboardChange {
        text: text.to_owned(),
    });
}

#[test]
fn clipboard_change_reaches_the_permitted_plugin() {
    let dir = TempDir::new("clipboard-change");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    change(&host, "hello");
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert!(
        lines.iter().any(|line| line.contains("loaded clip")),
        "the permitted plugin is loaded: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("loaded quiet")),
        "the plain plugin is loaded too: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        ["clip saw\t5".to_owned()],
        "the permitted plugin's handler alone prints, once: {lines:?}"
    );
    // The neighbor proof: both plugins answer a bus event, so the
    // plain one's silence above is the audience's doing.
    emit(&host, "ping");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["ping\tclip".to_owned(), "ping\tquiet".to_owned()],
        "both answer the bus: {lines:?}"
    );
}

#[test]
fn the_clipboard_change_payload_is_exactly_the_text_key() {
    let dir = TempDir::new("clipboard-change-payload");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p, ctx)\n\
             local keys = {}\n\
             for key in pairs(p) do keys[#keys + 1] = key end\n\
             table.sort(keys)\n\
             print('payload', table.concat(keys, ' '), #p.text, p.text == 'line\\n', type(ctx), \
             ctx.settings ~= nil, ctx.tab)\n\
             end)",
    );
    let host = LuaHost::new(&dir.0);
    change(&host, "line\n");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["payload\ttext\t5\ttrue\ttable\ttrue\tnil".to_owned()],
        "one key; the text verbatim, its newline included; the settings ctx second, with no tab: {lines:?}"
    );
}

#[test]
fn a_raising_clipboard_change_handler_costs_one_line_and_its_sibling_runs() {
    let dir = TempDir::new("clipboard-change-raise");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function() error('kaboom') end)\n\
             d.on('clipboard-change', function(p) print('sibling saw', #p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    change(&host, "hello");
    let events = events_until_quiet(&host);
    let raises: Vec<String> = log_lines(&events)
        .into_iter()
        .filter(|line| line.contains("raised:"))
        .cloned()
        .collect();
    assert_eq!(raises.len(), 1, "exactly one raise line: {events:?}");
    assert!(
        raises[0].starts_with("dropterm: plugins: a handler for 'clipboard-change' raised: "),
        "the frame names the event: {}",
        raises[0]
    );
    assert!(raises[0].contains("kaboom"), "{}", raises[0]);
    // The raise line carries the traceback's tabs, so the sibling's
    // print is counted by its whole text rather than through
    // `prints`.
    let siblings = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(bare(line)),
            _ => None,
        })
        .filter(|line| *line == "sibling saw\t5")
        .count();
    assert_eq!(
        siblings, 1,
        "the sibling handler in the same plugin runs: {events:?}"
    );
}

#[test]
fn send_text_in_a_clipboard_change_handler_drops() {
    let dir = TempDir::new("clipboard-change-send-text");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) d.send_text(p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    change(&host, "typed by a plugin");
    let events = events_until_quiet(&host);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, HostEvent::SendText { .. })),
        "an event nobody typed cannot type into a pane: {events:?}"
    );
    let drops = log_lines(&events)
        .into_iter()
        .filter(|line| *line == "dropterm: plugins: send_text dropped: no ctx tab on this dispatch")
        .count();
    assert_eq!(drops, 1, "the standing line, once: {events:?}");
}

#[test]
fn an_ownerless_handler_never_hears_a_clipboard_change() {
    let dir = TempDir::new("clipboard-change-ownerless");
    manifest(&dir, "clip", WATCHER_MANIFEST);
    script(
        &dir,
        "clip.lua",
        &format!(
            "{PORT}\n\
                 d.on('arm', function()\n\
                 d.on('clipboard-change', function() print('ownerless', 'saw') end)\n\
                 end)\n\
                 d.on('clipboard-change', function(p) print('clip saw', #p.text) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // A handler registered from inside a handler carries no owner.
    emit(&host, "arm");
    let _ = logs_until_quiet(&host);
    change(&host, "hello");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["clip saw\t5".to_owned()],
        "the load-time handler hears it; the ownerless one is in no plugin list: {lines:?}"
    );
    // The ownerless handler stands, and hears the bus: a scripted
    // emit of the name is an ordinary bus emit.
    host.send(HostCommand::Emit {
        event: "clipboard-change".to_owned(),
        payload: serde_json::json!({ "text": "bus" }),
    });
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["clip saw\t3".to_owned(), "ownerless\tsaw".to_owned()],
        "on the bus both run, in registration order: {lines:?}"
    );
}

#[test]
fn a_clipboard_change_in_a_reload_burst_is_served_after_the_reload() {
    let dir = TempDir::new("clipboard-change-reload");
    manifest(&dir, "clip", WATCHER_MANIFEST);
    script(
        &dir,
        "clip.lua",
        &format!(
            "{PORT}\n\
                 d.on('clipboard-change', function() print('generation one') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    script(
        &dir,
        "clip.lua",
        &format!(
            "{PORT}\n\
                 d.on('clipboard-change', function() print('generation two') end)"
        ),
    );
    // The change lands right behind a reload: held through it, and
    // served once on the generation it builds.
    host.send(HostCommand::Reload);
    change(&host, "hello");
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
fn a_clipboard_change_as_the_first_command_spawns_the_host() {
    let dir = TempDir::new("clipboard-change-first");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    assert!(!host.spawned(), "nothing spawned before a command");
    change(&host, "hello");
    assert!(host.spawned(), "the first command materialized the host");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["clip saw\t5".to_owned()],
        "the lazy load ran, and the change reached the permitted plugin: {lines:?}"
    );
}

// --- the clipboard watch, end to end over a fake (clipboard-signal, CS3) ---

#[test]
fn a_clipboard_change_over_a_fake_watch_reaches_the_permitted_plugin() {
    let dir = TempDir::new("clipboard-watch-change");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
    );
    let fake = FakeWatch::new();
    let mut host = LuaHost::new(&dir.0);
    host.watch_clipboard(fake.sessions());
    assert!(!host.spawned(), "arming spawns nothing");
    host.clipboard_watch_permitted(&BTreeSet::from(["clip".to_owned()]));
    // The change is the channel's first command.
    fake.feed(FakeStep::Text(b"hello".to_vec()));
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("clip saw")),
        LONG_WAIT,
    );
    assert!(
        host.spawned(),
        "the change as the first command spawned the host"
    );
    let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    lines.extend(logs_until_quiet(&host));
    assert!(
        lines.iter().any(|line| line.contains("loaded clip")),
        "the permitted plugin is loaded: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("loaded quiet")),
        "the plain plugin is loaded too: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        ["clip saw\t5".to_owned()],
        "the step's text reaches the permitted plugin's handler, once: {lines:?}"
    );
}

#[test]
fn an_unarmed_host_ignores_the_clipboard_permitted_set() {
    let dir = TempDir::new("clipboard-watch-unarmed");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    host.clipboard_watch_permitted(&BTreeSet::from(["clip".to_owned()]));
    host.clipboard_watch_permitted(&BTreeSet::new());
    assert!(!host.spawned(), "nothing starts and nothing spawns");
    assert!(
        matches!(
            host.events.recv_timeout(Duration::from_millis(50)),
            Err(RecvTimeoutError::Timeout)
        ),
        "and no event lands"
    );
}

// --- the docs pins of the clipboard change (clipboard-signal, CS5) ---

/// The spec's example handler, verbatim (the Objective's; from CS5
/// on docs/docs/plugin-state.md's "Clipboard change" carries the same text).
const CLIPBOARD_CHANGE_EXAMPLE: &str = "local dropterm = require('dropterm')

dropterm.on('clipboard-change', function(p)
  print('copied', #p.text) -- { text }: what the clipboard holds now
end)";

/// The docs' Clipboard change example, lifted from
/// docs/docs/plugin-state.md: the first fenced Lua block of its section.
fn docs_clipboard_change_example() -> &'static str {
    let docs = include_str!("../../../../../docs/docs/plugin-state.md");
    let (_, rest) = docs
        .split_once("\n## Clipboard change\n")
        .expect("the docs carry the Clipboard change section");
    let (_, block) = rest
        .split_once("```lua\n")
        .expect("the section opens with its example");
    block
        .split_once("```")
        .expect("the example's fence closes")
        .0
        .trim_end()
}

/// The docs' Permissions example manifest, lifted from
/// docs/docs/plugin-manifest.md: the first fenced JSON block of its
/// subsection.
fn docs_permissions_manifest() -> &'static str {
    let docs = include_str!("../../../../../docs/docs/plugin-manifest.md");
    let (_, rest) = docs
        .split_once("\n### Permissions\n")
        .expect("the docs carry the Permissions subsection");
    let (_, block) = rest
        .split_once("```json\n")
        .expect("the subsection opens with its example");
    block
        .split_once("```")
        .expect("the example's fence closes")
        .0
        .trim_end()
}

#[test]
fn the_docs_carry_the_clipboard_change_example_verbatim() {
    assert_eq!(
        docs_clipboard_change_example(),
        CLIPBOARD_CHANGE_EXAMPLE,
        "docs/docs/plugin-state.md's Clipboard change example must carry the spec's Lua verbatim"
    );
}

/// The docs' example as a plugin author copies it: the Permissions
/// example's manifest with the Clipboard change example's script,
/// and one copy over a fake watch.
#[test]
fn the_docs_clipboard_change_example_runs_as_written() {
    let dir = TempDir::new("docs-clipboard-change");
    manifest(&dir, "clip", docs_permissions_manifest());
    script(&dir, "clip.lua", docs_clipboard_change_example());
    let fake = FakeWatch::new();
    let mut host = LuaHost::new(&dir.0);
    host.watch_clipboard(fake.sessions());
    host.clipboard_watch_permitted(&BTreeSet::from(["clip".to_owned()]));
    fake.feed(FakeStep::Text(b"hello".to_vec()));
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("copied")),
        LONG_WAIT,
    );
    let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["copied\t5".to_owned()],
        "a fake step of hello prints copied with 5: {lines:?}"
    );
}
