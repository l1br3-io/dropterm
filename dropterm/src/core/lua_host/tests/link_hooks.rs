use super::*;
// --- the link-open chain (link-hooks Task 3) ---

/// The whole round an ask draws out of the host: wait for the one
/// reply the token names (a slow trip sleeps wall-clock time, so
/// the reply is waited on, never assumed), then drain to the
/// silence, and hand the log lines back for the handler-behavior
/// asserts. One stream per round: the lines and the reply read
/// from the same collected events.
fn link_round(host: &LuaHost, token: u64) -> (LinkAnswer, bool, Vec<String>) {
    let mut events = events_until(
        host,
        |event| matches!(event, HostEvent::LinkAnswer { token: t, .. } if *t == token),
        LONG_WAIT,
    );
    events.extend(events_until_quiet(host));
    let (answer, stale) = events
        .iter()
        .find_map(|event| match event {
            HostEvent::LinkAnswer {
                token: t,
                answer,
                stale,
            } if *t == token => Some((answer.clone(), *stale)),
            _ => None,
        })
        .expect("the chain replies exactly once");
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    (answer, stale, lines)
}

#[test]
fn the_first_claimed_answer_stops_the_chain() {
    // Three handlers, each printing its own word: only the first's
    // word prints, and the reply is its claim. The handlers behind
    // a decision never run.
    let dir = TempDir::new("link-chain-claim");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('a saw', p.url)\n\
                   return {{ handled = true }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('b saw', p.url)\n\
                   return {{ handled = true }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "c.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) print('c saw', p.url) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 1, 4, "https://example.org");
    let (answer, stale, lines) = link_round(&host, 1);
    assert_eq!(answer, LinkAnswer::Claimed);
    assert!(!stale, "a swift chain replies fresh");
    assert_eq!(
        prints(&lines),
        ["a saw\thttps://example.org".to_owned()],
        "the first handler ran, and nobody behind it: {lines:?}"
    );
}

#[test]
fn a_warn_wins_over_a_later_claimed() {
    // The first handler refuses with the text, the second would
    // claim: the reply is the warn, and the claimer never ran.
    let dir = TempDir::new("link-chain-warn");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('a refuses', p.url)\n\
                   return {{ warn = 'no' }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('b claims', p.url)\n\
                   return {{ handled = true }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 2, 4, "dropterm://dropterm.quit");
    let (answer, _stale, lines) = link_round(&host, 2);
    assert_eq!(answer, LinkAnswer::Warn("no".to_owned()));
    assert_eq!(
        prints(&lines),
        ["a refuses\tdropterm://dropterm.quit".to_owned()],
        "the warner ran alone: {lines:?}"
    );
}

#[test]
fn every_handler_passing_replies_pass_once() {
    // Two handlers that return nothing: both run, the reply is
    // Pass, and exactly one reply is sent for the one ask.
    let dir = TempDir::new("link-chain-pass");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) print('a passed', p.url) end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) return nil end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 3, 4, "mailto:a@b.c");
    let (answer, stale, lines) = link_round(&host, 3);
    assert_eq!(answer, LinkAnswer::Pass);
    assert!(!stale, "a pass costs no wait");
    assert_eq!(
        prints(&lines),
        ["a passed\tmailto:a@b.c".to_owned()],
        "every passing handler ran: {lines:?}"
    );
    // No second reply follows the quiet.
    assert!(
        !events_until_quiet(&host)
            .iter()
            .any(|event| matches!(event, HostEvent::LinkAnswer { .. })),
        "the chain replies once"
    );
}

#[test]
fn a_bad_answer_shape_costs_one_line_and_passes() {
    // A string answer, and a table carrying a key the chain does
    // not know: each costs one line, and each ask still replies
    // Pass once.
    let dir = TempDir::new("link-chain-bad");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) return 'yes' end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 4, 4, "https://example.org");
    let (answer, _stale, lines) = link_round(&host, 4);
    assert_eq!(answer, LinkAnswer::Pass);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("answered a shape"))
            .count(),
        1,
        "a non-table answer costs exactly one line: {lines:?}"
    );
    // The unknown-key table: another one-liner, another pass. The
    // decided shapes stay legal on the same handler.
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   if p.url == 'second' then return {{ nope = 1 }} end\n\
                   return {{ handled = false }}\n\
                 end)"
        ),
    );
    ask_link(&host, 5, 4, "second");
    let (answer, _stale, lines) = link_round(&host, 5);
    assert_eq!(answer, LinkAnswer::Pass);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("answered a shape"))
            .count(),
        1,
        "an unknown key costs exactly one line: {lines:?}"
    );
}

#[test]
fn a_raising_handler_passes_and_costs_one_line() {
    // The raise is `dispatch`'s rule: one line, the chain passes
    // over it, and the next handler's claim still wins.
    let dir = TempDir::new("link-chain-raise");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) error('kaboom') end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) return {{ handled = true }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 6, 4, "https://example.org");
    let (answer, _stale, lines) = link_round(&host, 6);
    assert_eq!(answer, LinkAnswer::Claimed);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("raised:") && line.contains("kaboom"))
            .count(),
        1,
        "the raise costs exactly one line: {lines:?}"
    );
}

#[test]
fn a_scoped_tab_asks_only_its_allowed_plugins() {
    // Tab 7 is scoped to `a`: its claim wins and `b` never runs.
    // Tab 8 stays on the bus: `b`'s warn wins there. The ask's own
    // tab is the scope key, the rule every per-tab dispatch
    // follows.
    let dir = TempDir::new("link-chain-scope");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('a on', p.tab)\n\
                   if p.tab == 7 then return {{ handled = true }} end\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('b on', p.tab)\n\
                   return {{ warn = 'b only' }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    scope(&host, 7, &["a"]);
    ask_link(&host, 7, 7, "https://example.org");
    let (answer, _stale, lines) = link_round(&host, 7);
    assert_eq!(answer, LinkAnswer::Claimed);
    assert_eq!(
        prints(&lines),
        ["a on\t7".to_owned()],
        "the scoped tab asks a alone: {lines:?}"
    );
    ask_link(&host, 8, 8, "https://example.org");
    let (answer, _stale, lines) = link_round(&host, 8);
    assert_eq!(answer, LinkAnswer::Warn("b only".to_owned()));
    assert_eq!(
        prints(&lines),
        ["a on\t8".to_owned(), "b on\t8".to_owned()],
        "the unscoped tab asks both, in registration order: {lines:?}"
    );
}

#[test]
fn a_chain_nobody_claims_replies_pass_at_once() {
    // Three handlers that all pass on a tagged link, one claiming
    // only on a path: the tagged ask runs them all and replies
    // Pass — no decided answer, no wait. The reply is fresh.
    let dir = TempDir::new("link-chain-nobody");
    for name in ["a.lua", "b.lua", "c.lua"] {
        script(
            &dir,
            name,
            &format!(
                "{PORT}\n\
                     d.on('link-open', function(p)\n\
                       if p.kind == 'path' then return {{ handled = true }} end\n\
                     end)"
            ),
        );
    }
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 9, 4, "https://example.org");
    let (answer, stale, _lines) = link_round(&host, 9);
    assert_eq!(answer, LinkAnswer::Pass);
    assert!(!stale, "a chain nobody claims waits out no bound");
}

#[test]
fn a_link_ask_wakes_a_dormant_host() {
    // An empty plugins dir, a host that has never run: the ask is
    // the first command, and its reply still lands. Criterion 10's
    // wake half; the embedded half is Task 8's.
    let dir = TempDir::new("link-chain-wake");
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 10, 4, "https://example.org");
    let (answer, _stale, _lines) = link_round(&host, 10);
    assert_eq!(answer, LinkAnswer::Pass);
}

#[test]
fn an_answer_past_the_soft_bound_is_marked_stale() {
    // One handler spinning past the soft bound and then claiming:
    // the reply still lands once, marked stale.
    let dir = TempDir::new("link-chain-stale");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{ handled = true }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 11, 4, "https://example.org");
    let (answer, stale, lines) = link_round(&host, 11);
    assert_eq!(answer, LinkAnswer::Claimed);
    assert!(stale, "a trip past the soft bound replies stale");
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("going stale"))
            .count(),
        1,
        "the stale line fires once: {lines:?}"
    );
}

#[test]
fn a_scripted_emit_of_link_open_stays_an_ordinary_bus_emit() {
    // The chain's name is not a reserved emit word: a script
    // emitting it dispatches over the bus and never draws a
    // LinkAnswer.
    let dir = TempDir::new("link-chain-emit");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) print('bus', p.where) end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.emit('link-open', {{ where = 'here' }})"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // One unrelated emit wakes the host, whose first load runs
    // both scripts in dir order: a registers, b emits.
    emit(&host, "unrelated");
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert_eq!(
        prints(&lines),
        ["bus\there".to_owned()],
        "the scripted emit dispatches over the bus: {lines:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, HostEvent::LinkAnswer { .. })),
        "a scripted emit of the chain's name answers nothing"
    );
}

// --- the embedded core-links plugin (link-hooks Task 8) ---

#[test]
fn the_embedded_plugin_answers_after_every_user_plugin() {
    // A user handler that passes everything: the chain's user
    // pass decides nothing, and the embedded `core-links` answers
    // from the last seat — the open leaves, the chain claims.
    // The user handler's word prints first, the two-pass order's
    // own trace.
    let dir = TempDir::new("core-links-last");
    script(
        &dir,
        "mine.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('mine passed', p.url)\n\
                 end)"
        ),
    );
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "https://example.org/last-seat");
    let (events, answer, stale) = embedded_round(&host, 1);
    assert_eq!(
        answer,
        LinkAnswer::Claimed,
        "the embedded plugin took the link the user passed over"
    );
    assert!(!stale, "the embedded answer rides inside the bound");
    assert_eq!(
        open_urls(&events),
        [("https://example.org/last-seat".to_owned(), true)],
        "the embedded floor's open, hide set"
    );
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert_eq!(
        prints(&lines),
        ["mine passed\thttps://example.org/last-seat".to_owned()],
        "the user handler ran before the embedded answer: the two-pass order"
    );
}

#[test]
fn a_web_link_yields_open_url_then_a_claim() {
    let dir = TempDir::new("core-links-web");
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "https://example.org/page");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(
        answer,
        LinkAnswer::Claimed,
        "the floor claims what it opens"
    );
    assert_eq!(
        open_urls(&events),
        [("https://example.org/page".to_owned(), true)],
        "one open, hide set"
    );
    let open_pos = events
        .iter()
        .position(|event| matches!(event, HostEvent::OpenUrl { .. }))
        .expect("the open");
    let reply_pos = events
        .iter()
        .position(|event| matches!(event, HostEvent::LinkAnswer { token: 1, .. }))
        .expect("the reply");
    assert!(
        open_pos < reply_pos,
        "the open leaves before the chain's claim: {events:?}"
    );
}

#[test]
fn a_foreign_file_link_yields_the_warn() {
    let dir = TempDir::new("core-links-file");
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "file://bigbox/share/report.pdf");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(
        answer,
        LinkAnswer::Warn("That file is on another machine".to_owned()),
        "the foreign host's file is refused with the spec's text"
    );
    assert!(
        open_urls(&events).is_empty(),
        "nothing opens for a foreign file: {events:?}"
    );
}

#[test]
fn a_foreign_namespace_yields_a_pass() {
    let dir = TempDir::new("core-links-foreign");
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    // A web ask first proves the embedded plugin is loaded and
    // answering: the pass below is its `another namespace` branch,
    // never an empty registry's.
    ask_link(&host, 1, 2, "https://example.org/proof");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(answer, LinkAnswer::Claimed, "the floor stands loaded");
    assert_eq!(open_urls(&events).len(), 1, "and it opens");
    ask_link(&host, 2, 2, "dropterm://other.greet");
    let (events, answer, _stale) = embedded_round(&host, 2);
    assert_eq!(
        answer,
        LinkAnswer::Pass,
        "another namespace's owner answers: the floor passes"
    );
    assert!(
        open_urls(&events).is_empty() && row_runs(&events).is_empty(),
        "the pass emits nothing: {events:?}"
    );
}

#[test]
fn a_dropterm_address_in_another_case_yields_a_pass_never_an_open() {
    // A scheme reads the same to the desktop in any case, and the
    // grammar is lowercase only: the address is the scheme's and
    // nobody's to open here, so the embedded plugin passes and the
    // host's floor refuses it. A web ask first proves the plugin
    // stands loaded and answering.
    let dir = TempDir::new("core-links-another-case");
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "https://example.org/proof");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(answer, LinkAnswer::Claimed, "the floor stands loaded");
    assert_eq!(open_urls(&events).len(), 1, "and it opens");
    for (token, url) in [
        (2, "DROPTERM://dropterm.quit"),
        (3, "DROPTERM://other.greet"),
    ] {
        ask_link(&host, token, 2, url);
        let (events, answer, _stale) = embedded_round(&host, token);
        assert_eq!(
            answer,
            LinkAnswer::Pass,
            "{url}: the scheme's in any case and nobody's to open here"
        );
        assert!(
            open_urls(&events).is_empty() && row_runs(&events).is_empty(),
            "the pass emits nothing: {events:?}"
        );
    }
}

#[test]
fn a_file_address_in_another_case_yields_the_warn() {
    // The file scheme's host decides in any case, as in lowercase.
    let dir = TempDir::new("core-links-file-another-case");
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "FILE://bigbox/share/report.pdf");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(
        answer,
        LinkAnswer::Warn("That file is on another machine".to_owned()),
        "the foreign host's file is refused in any case"
    );
    assert!(
        open_urls(&events).is_empty(),
        "nothing opens for a foreign file: {events:?}"
    );
}

#[test]
fn a_link_ask_loads_the_embedded_plugin_in_a_session_with_no_plugins_dir() {
    // The plugins dir does not exist at all: the ask loads the
    // embedded plugin and gets its answer anyway (criterion 10's
    // embedded half).
    let missing = std::env::temp_dir().join(format!(
        "dropterm-no-plugins-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock stands")
            .as_nanos()
    ));
    let host = LuaHost::with_embedded(missing, plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "https://example.org/boot");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(
        answer,
        LinkAnswer::Claimed,
        "the embedded plugin loaded and claimed"
    );
    assert_eq!(
        open_urls(&events),
        [("https://example.org/boot".to_owned(), true)],
        "its open left with the ask's address"
    );
}

// --- the link-hover forward (link-hooks Task 4) ---

/// A link-watch declarer's manifest: the permission plus the
/// startup load, since an event never activates a lazy plugin.
const LINK_WATCHER_MANIFEST: &str =
    r#"{ "permissions": ["link-watch"], "activation": ["on_startup"] }"#;

/// Send one hover: the tagged hit for `url` on `tab`, or the
/// leave when `url` is none.
fn hover(host: &LuaHost, tab: u32, url: Option<&str>) {
    host.send(HostCommand::LinkHover {
        tab,
        link: url.map(|url| LinkHit {
            kind: LinkKind::Tagged,
            url: url.to_owned(),
            text: url.to_owned(),
            path: None,
            line: None,
            col: None,
        }),
    });
}

#[test]
fn a_hover_reaches_a_link_watch_declarer_alone() {
    // The watcher declares and hears; the quiet plugin registers
    // for the same name and never does. The payload is the shared
    // shape with no via: hover has one origin.
    let dir = TempDir::new("link-hover-audience");
    manifest(&dir, "watcher", LINK_WATCHER_MANIFEST);
    script(
        &dir,
        "watcher.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p, ctx)\n\
                   print('hover saw', p.tab, p.url, p.kind, p.via == nil, type(ctx))\n\
                 end)"
        ),
    );
    manifest(&dir, "quiet", r#"{ "activation": ["on_startup"] }"#);
    script(
        &dir,
        "quiet.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p) print('quiet saw', p.url) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    hover(&host, 5, Some("https://example.org"));
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("hover saw")),
        LONG_WAIT,
    );
    let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["hover saw\t5\thttps://example.org\ttagged\ttrue\ttable".to_owned()],
        "the declarer's handler alone, the shared shape minus via: {lines:?}"
    );
}

#[test]
fn a_hover_leave_is_the_tab_alone() {
    // The leave's payload is one key: the tab.
    let dir = TempDir::new("link-hover-leave");
    manifest(&dir, "watcher", LINK_WATCHER_MANIFEST);
    script(
        &dir,
        "watcher.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p)\n\
                   local keys = {{}}\n\
                   for key in pairs(p) do keys[#keys + 1] = key end\n\
                   table.sort(keys)\n\
                   print('leave', table.concat(keys, ' '), p.tab)\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    hover(&host, 7, None);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("leave")),
        LONG_WAIT,
    );
    let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["leave\ttab\t7".to_owned()],
        "the leave carries the tab alone: {lines:?}"
    );
}

#[test]
fn a_hover_handlers_return_is_dropped() {
    // Watch-only: whatever the handler answers, nothing comes
    // back — no LinkAnswer ever leaves the host for a hover.
    let dir = TempDir::new("link-hover-dropped");
    manifest(&dir, "watcher", LINK_WATCHER_MANIFEST);
    script(
        &dir,
        "watcher.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p) return {{ handled = true }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    hover(&host, 5, Some("https://example.org"));
    let events = events_until_quiet(&host);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, HostEvent::LinkAnswer { .. })),
        "a hover's returns are dropped: {events:?}"
    );
}

#[test]
fn a_scripted_emit_of_link_hover_stays_an_ordinary_bus_emit() {
    // The hover's name is not a reserved emit word either: a
    // script emitting it dispatches over the bus.
    let dir = TempDir::new("link-hover-emit");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p) print('bus', p.where) end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!("{PORT}\nd.emit('link-hover', {{ where = 'here' }})"),
    );
    let host = LuaHost::new(&dir.0);
    // One unrelated emit wakes the host, whose first load runs
    // both scripts in dir order: a registers, b emits.
    emit(&host, "unrelated");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["bus\there".to_owned()],
        "the scripted emit dispatches over the bus: {lines:?}"
    );
}
