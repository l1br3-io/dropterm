use super::*;
use crate::core::links::{DefaultAction, NO_PLUGIN_HANDLES_THIS_LINK, default_rule};

// --- the core rules and their proof (link-open Task 3) ---

/// What the embedded plugin did with one link, read in the
/// rule's own vocabulary: a claim over its open or its row
/// run, the warn's text — and a pass, which is the plugin
/// leaving the link to the Rust floor, so the floor's answer
/// stands in for it.
fn plugin_answer(events: &[HostEvent], answer: &LinkAnswer, hit: &LinkHit) -> DefaultAction {
    match answer {
        LinkAnswer::Claimed => {
            let opens = open_urls(events);
            let runs = row_runs(events);
            assert!(
                opens.is_empty() || runs.is_empty(),
                "one claim, one act: {events:?}"
            );
            if let [(url, true)] = opens.as_slice() {
                DefaultAction::Open(url.clone())
            } else if let [(_, name, args)] = runs.as_slice() {
                DefaultAction::RunRow {
                    name: name.clone(),
                    args: args.clone(),
                }
            } else {
                panic!("a claim with no act: {events:?}");
            }
        }
        LinkAnswer::Warn(text) => DefaultAction::Verdict(text.clone()),
        LinkAnswer::Pass => {
            assert!(
                open_urls(events).is_empty() && row_runs(events).is_empty(),
                "the pass emits nothing: {events:?}"
            );
            default_rule(hit)
        }
    }
}

/// The parity pin, alone in a module so the chunk's `just test
/// default_rule` reaches it beside the rule's own pins in `links`.
mod default_rule {
    use super::*;

    #[test]
    fn the_core_plugin_and_the_default_rule_agree_on_every_branch() {
        // The embedded `core-links` plugin and the Rust floor
        // answer the same seven links the same way, so the two
        // cannot drift: a later module that adds an address shape
        // extends both, and this pin keeps them equal.
        let dir = TempDir::new("core-links-parity");
        let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
        let links = [
            ("https://example.org/page", "a web link"),
            ("dropterm://dropterm.quit", "a dropterm. action"),
            ("dropterm://other.greet", "a foreign namespace"),
            ("dropterm://", "a malformed dropterm:// address"),
            (
                "file://bigbox/share/report.pdf",
                "a foreign file:// address",
            ),
            (
                "DROPTERM://dropterm.quit",
                "a dropterm. address in another case",
            ),
            (
                "FILE://otherhost/etc/passwd",
                "a foreign file:// address in another case",
            ),
        ];
        for (token, (url, what)) in (1..).zip(links) {
            let hit = LinkHit {
                kind: LinkKind::Tagged,
                url: url.to_owned(),
                text: url.to_owned(),
                path: None,
                line: None,
                col: None,
            };
            ask_link(&host, token, 2, url);
            let (events, answer, stale) = embedded_round(&host, token);
            assert!(!stale, "{what}: the answer rides inside the bound");
            assert_eq!(
                plugin_answer(&events, &answer, &hit),
                default_rule(&hit),
                "{what}: {url}"
            );
        }
    }
}

// --- a dispatch that went stale (link-open Task 4) ---

/// The pins the chunk's `just test stale_call` reaches, alone in a
/// module so the filter selects exactly these.
mod stale_call {
    use super::*;

    /// One `link-open` handler that outlives the soft bound and then
    /// makes the call named: the popen sleep carries it past the
    /// bound, the loop hands the hook the instructions that mark the
    /// frame, and the claim ends the chain.
    fn dawdle_then(call: &str) -> String {
        format!(
            "{PORT}\n\
             d.on('link-open', function()\n\
             io.popen('sleep 0.2'):close()\n\
             local i = 0\n\
             while i < 200000 do i = i + 1 end\n\
             {call}\n\
             return {{ handled = true }}\n\
             end)"
        )
    }

    /// Ask a link on a host whose only plugin dawdles before `call`:
    /// the whole round, its reply and its stale mark.
    fn stale_round(tag: &str, call: &str) -> (Vec<HostEvent>, LinkAnswer, bool) {
        let dir = TempDir::new(tag);
        script(&dir, "dawdle.lua", &dawdle_then(call));
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 21, 4, "https://example.org");
        embedded_round(&host, 21)
    }

    /// The round every stale-call pin shares: the handler ran to its
    /// claim past the bound, the stale line fired once, and the call
    /// cost exactly the one line `dropped` names.
    fn assert_the_round(tag: &str, call: &str, dropped: &str) -> Vec<HostEvent> {
        let (events, answer, stale) = stale_round(tag, call);
        assert_eq!(answer, LinkAnswer::Claimed, "the handler ran to its claim");
        assert!(stale, "a unit past the soft bound replies stale");
        let lines = bare_lines(log_lines(&events));
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("going stale"))
                .count(),
            1,
            "the stale line fires once: {lines:?}"
        );
        let drops: Vec<&str> = lines
            .iter()
            .filter(|line| line.contains("dropped"))
            .copied()
            .collect();
        assert_eq!(
            drops,
            [dropped],
            "the call costs exactly one line: {lines:?}"
        );
        events
    }

    #[test]
    fn an_open_url_from_a_stale_dispatch_is_dropped_with_one_line() {
        let events = assert_the_round(
            "stale-open-url",
            "d.open_url('https://example.org/late', { hide = true })",
            "open_url dropped: the dispatch went stale",
        );
        assert!(
            open_urls(&events).is_empty(),
            "no open crossed to the shell: {events:?}"
        );
    }

    #[test]
    fn a_hide_from_a_stale_dispatch_is_dropped_with_one_line() {
        let events = assert_the_round(
            "stale-hide",
            "d.hide()",
            "hide dropped: the dispatch went stale",
        );
        assert!(
            !events.iter().any(|event| matches!(event, HostEvent::Hide)),
            "no hide crossed to the shell: {events:?}"
        );
    }

    #[test]
    fn a_run_from_a_stale_dispatch_is_dropped_with_one_line() {
        let events = assert_the_round(
            "stale-run",
            "d.run('new-tab')",
            "run dropped: the dispatch went stale",
        );
        assert!(
            row_runs(&events).is_empty(),
            "no row run crossed to the shell: {events:?}"
        );
    }

    /// One `link-open` handler that blocks inside a C call past the
    /// bound and then makes the call named, and nothing else: a
    /// handful of VM instructions after the block, fewer than the
    /// hook counts between its looks, so no hook marks the frame and
    /// only the clock can.
    fn block_then(call: &str) -> String {
        format!(
            "{PORT}\n\
             d.on('link-open', function()\n\
             io.popen('sleep 0.2'):close()\n\
             {call}\n\
             return {{ handled = true }}\n\
             end)"
        )
    }

    #[test]
    fn a_call_after_a_block_past_the_bound_is_dropped_with_one_line() {
        // The port's gate read the hook's mark alone, and a handler
        // blocked inside a C call never ran the instructions that
        // hand the hook a look: its `open_url`, `hide` or `run`
        // crossed after the shell's floor had already acted. The gate
        // reads the clock against the unit's bound now. (On the code
        // before the fix the hook's count lands inside those few
        // instructions about once in a hundred runs, and the pin
        // passes there by that chance alone.)
        for (tag, call, dropped) in [
            (
                "block-open-url",
                "d.open_url('https://example.org/late', { hide = true })",
                "open_url dropped: the dispatch went stale",
            ),
            (
                "block-hide",
                "d.hide()",
                "hide dropped: the dispatch went stale",
            ),
            (
                "block-run",
                "d.run('new-tab')",
                "run dropped: the dispatch went stale",
            ),
        ] {
            let dir = TempDir::new(tag);
            script(&dir, "block.lua", &block_then(call));
            let host = LuaHost::new(&dir.0);
            ask_link(&host, 31, 4, "https://example.org");
            let (events, answer, stale) = embedded_round(&host, 31);

            assert_eq!(
                answer,
                LinkAnswer::Claimed,
                "{tag}: the handler ran to its claim"
            );
            assert!(stale, "{tag}: a unit past the soft bound replies stale");
            let lines = bare_lines(log_lines(&events));
            let drops: Vec<&str> = lines
                .iter()
                .filter(|line| line.contains("dropped"))
                .copied()
                .collect();
            assert_eq!(
                drops,
                [dropped],
                "{tag}: the call costs exactly one line: {lines:?}"
            );
            assert!(
                open_urls(&events).is_empty()
                    && !events.iter().any(|event| matches!(event, HostEvent::Hide))
                    && row_runs(&events).is_empty(),
                "{tag}: nothing crossed to the shell: {events:?}"
            );
        }
    }

    #[test]
    fn an_ask_the_host_reaches_past_its_bound_is_stale_before_anyone_is_asked() {
        // One clock for an open: the shell's timer starts at the
        // send, and the ask carries its end. The first ask blocks
        // the host inside a C call for 300 ms; the second, sent
        // right behind it, is reached with its bound spent, since
        // the host serves asks one at a time. Nobody is asked for it
        // (the handler's line never prints), and its reply is stale,
        // so the shell drops it: the floor, which ran at the bound,
        // is the one act.
        let dir = TempDir::new("queued-past-bound");
        script(
            &dir,
            "queue.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                 if p.url == 'https://example.org/slow' then\n\
                 io.popen('sleep 0.3'):close()\n\
                 else\n\
                 print('asked', p.url)\n\
                 end\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 41, 4, "https://example.org/slow");
        ask_link(&host, 42, 4, "https://example.org/fast");
        let events = events_until(
            &host,
            |event| matches!(event, HostEvent::LinkAnswer { token: 42, .. }),
            LONG_WAIT,
        );

        let answer = |token: u64| {
            events.iter().find_map(|event| match event {
                HostEvent::LinkAnswer {
                    token: seen,
                    answer,
                    stale,
                } if *seen == token => Some((answer.clone(), *stale)),
                _ => None,
            })
        };
        assert_eq!(
            answer(41),
            Some((LinkAnswer::Pass, true)),
            "the blocked ask outlives its bound: stale"
        );
        assert_eq!(
            answer(42),
            Some((LinkAnswer::Pass, true)),
            "the ask reached past its bound: a pass nobody decided, stale"
        );
        let lines = bare_lines(log_lines(&events));
        assert!(
            !lines.iter().any(|line| line.contains("asked\thttps://")),
            "nobody is asked for an ask reached past its bound: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("reached the host past its bound"))
                .count(),
            1,
            "the late ask costs one line: {lines:?}"
        );
    }

    #[test]
    fn an_ask_whose_bound_is_already_spent_is_stale_before_anyone_is_asked() {
        // The same contract read straight: an ask sent with its
        // deadline in the past is never walked. A live ask first
        // proves the plugin stands loaded and that its handler is
        // asked for an ask inside its bound.
        let dir = TempDir::new("spent-bound");
        script(
            &dir,
            "spent.lua",
            &format!(
                "{PORT}\n\
                 d.on('link-open', function(p)\n\
                 print('asked', p.url)\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        ask_link(&host, 51, 4, "https://example.org/live");
        let (events, answer, stale) = embedded_round(&host, 51);
        assert_eq!(answer, LinkAnswer::Pass, "nobody decides: a pass");
        assert!(!stale, "a live ask answers inside its bound");
        assert!(
            bare_lines(log_lines(&events))
                .iter()
                .any(|line| line.contains("asked\thttps://")),
            "the handler is asked for the live ask: {events:?}"
        );

        // The deadline taken before the send: spent by the time the
        // host reads the ask, the clock never running backwards.
        let spent = Instant::now();
        ask_link_by(&host, 52, 4, "https://example.org/late", spent);
        let (events, answer, stale) = embedded_round(&host, 52);
        assert_eq!(answer, LinkAnswer::Pass, "a pass nobody decided");
        assert!(stale, "the ask's bound was spent before the host read it");
        let lines = bare_lines(log_lines(&events));
        assert!(
            !lines.iter().any(|line| line.contains("asked\thttps://")),
            "nobody is asked: {lines:?}"
        );
    }

    #[test]
    fn try_send_answers_false_once_the_host_thread_is_gone() {
        // A live host takes the command, the channel open and the
        // thread its far end.
        let dir = TempDir::new("try-send-live");
        let live = LuaHost::new(&dir.0);
        assert!(
            live.try_send(HostCommand::Reload),
            "a live host takes the command"
        );

        // A host whose thread took its halves with it: the gate reads
        // as spent and the inlet is closed, so every send is refused
        // and nothing is ever there to read.
        let host = LuaHost {
            plugins_dir: PathBuf::new(),
            embedded: &[],
            dormant: Arc::new(Mutex::new(None)),
            commands: Mutex::new(mpsc::channel().0),
            events: mpsc::channel().1,
            panel_inputs: Arc::new(Mutex::new(InputSlots::new())),
            clipboard: None,
            jobs: JobRegistry::default(),
        };
        assert!(
            !host.try_send(HostCommand::Reload),
            "a gone host refuses the command"
        );
        assert!(host.try_event().is_none(), "and has nothing to read");
        assert!(host.spawned(), "nothing is left for a first send to spawn");
    }
}

/// The scheme's parity pins (dropterm-scheme Task 6), alone in a
/// module so the chunk's `just test parity` reaches them: the
/// embedded plugin's Lua mirror of the grammar and the Rust floor
/// answer the same links the same way, so the two cannot drift.
mod parity {
    use super::*;

    /// A row run's arguments as a set: they cross `d.run` as a
    /// table, which carries no order, so the link's order is the
    /// floor's own and the plugin's is Lua's.
    fn unordered(action: DefaultAction) -> DefaultAction {
        match action {
            DefaultAction::RunRow { name, mut args } => {
                args.sort();
                DefaultAction::RunRow { name, args }
            }
            other => other,
        }
    }

    /// A tagged link's hit, the address as the hover's payload
    /// carries it: read by the parser, never spotted.
    fn tagged(url: &str) -> LinkHit {
        LinkHit {
            kind: LinkKind::Tagged,
            url: url.to_owned(),
            text: url.to_owned(),
            path: None,
            line: None,
            col: None,
        }
    }

    #[test]
    fn the_core_plugin_and_default_rule_agree_on_the_same_links() {
        let dir = TempDir::new("core-links-scheme-parity");
        let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
        let run = |name: &str, args: &[(&str, &str)]| DefaultAction::RunRow {
            name: name.to_owned(),
            args: args
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        };
        let verdict = || DefaultAction::Verdict(NO_PLUGIN_HANDLES_THIS_LINK.to_owned());
        let links = [
            (
                "https://example.org/page",
                "a web link",
                DefaultAction::Open("https://example.org/page".to_owned()),
                LinkAnswer::Claimed,
            ),
            (
                "dropterm://dropterm.quit",
                "a dropterm. action with no query",
                run("quit", &[]),
                LinkAnswer::Claimed,
            ),
            (
                "dropterm://dropterm.deploy?env=prod&zone=eu",
                "a dropterm. action with a query",
                run("deploy", &[("env", "prod"), ("zone", "eu")]),
                LinkAnswer::Claimed,
            ),
            (
                "dropterm://dropterm.Solarized%20(dark)",
                "a dropterm. action whose name is percent-encoded",
                run("Solarized (dark)", &[]),
                LinkAnswer::Claimed,
            ),
            (
                "dropterm://dropterm.deploy?note=a+b&when=late%20night",
                "a query whose values hold a plus and an escape",
                run("deploy", &[("note", "a+b"), ("when", "late night")]),
                LinkAnswer::Claimed,
            ),
            (
                "dropterm://dropterm.deploy?env=prod&env=stage",
                "a query whose key comes again, the later value taken",
                run("deploy", &[("env", "stage")]),
                LinkAnswer::Claimed,
            ),
            (
                "dropterm://dropterm.toggle_status_bar?env=prod",
                "a registry row handed a query: the row runner refuses it (Task 5)",
                run("toggle_status_bar", &[("env", "prod")]),
                LinkAnswer::Claimed,
            ),
            (
                "dropterm://dropterm.toggle_tab_strip",
                "a tagged link's address as written",
                run("toggle_tab_strip", &[]),
                LinkAnswer::Claimed,
            ),
            (
                "dropterm://agent.review",
                "a foreign namespace",
                verdict(),
                LinkAnswer::Pass,
            ),
            (
                "dropterm://agent.diff/a/b",
                "a foreign namespace with a path",
                verdict(),
                LinkAnswer::Pass,
            ),
            (
                "dropterm://x",
                "a malformed address, no dot",
                verdict(),
                LinkAnswer::Pass,
            ),
        ];
        for (token, (url, what, expected, claim)) in (100..).zip(links) {
            let hit = tagged(url);
            ask_link(&host, token, 2, url);
            let (events, answer, stale) = embedded_round(&host, token);
            assert!(!stale, "{what}: the answer rides inside the bound");
            assert_eq!(answer, claim, "{what}: {url}: {events:?}");
            let plugin = unordered(plugin_answer(&events, &answer, &hit));
            let floor = unordered(default_rule(&hit));
            assert_eq!(plugin, floor, "{what}: the two mirrors disagree on {url}");
            assert_eq!(
                floor,
                unordered(expected),
                "{what}: both answer the spec's action, {url}"
            );
        }
    }

    /// The mirror restates the caps and the malformed shapes, and a
    /// link breaking one is refused before anything runs: the plugin
    /// passes it silently, emitting nothing, and the floor answers
    /// the verdict.
    #[test]
    fn a_dropterm_link_the_mirror_refuses_runs_nothing() {
        let dir = TempDir::new("core-links-scheme-refused");
        let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
        // A web ask first proves the embedded plugin is loaded and
        // answering: each pass below is its own branch's word, never
        // an empty registry's.
        ask_link(&host, 1, 2, "https://example.org/proof");
        let (events, answer, _stale) = embedded_round(&host, 1);
        assert_eq!(answer, LinkAnswer::Claimed, "the floor stands loaded");
        assert_eq!(open_urls(&events).len(), 1, "and it opens");
        let seats = (1..=17)
            .map(|seat| format!("k{seat}=v"))
            .collect::<Vec<_>>()
            .join("&");
        let links = [
            format!("dropterm://dropterm.deploy?{seats}"),
            format!("dropterm://dropterm.deploy?k={}", "v".repeat(257)),
            "dropterm://dropterm.deploy?broken".to_owned(),
            "dropterm://dropterm.deploy?k=%zz".to_owned(),
            "dropterm://dropterm.deploy?k=%ff".to_owned(),
            "dropterm://dropterm.deploy?=1".to_owned(),
            "dropterm://dropterm.deploy?".to_owned(),
            "dropterm://dropterm.deploy?a=1&".to_owned(),
            "dropterm://dropterm.".to_owned(),
            "dropterm://Dropterm.deploy".to_owned(),
        ];
        for (token, url) in (200..).zip(links) {
            ask_link(&host, token, 2, &url);
            let (events, answer, _stale) = embedded_round(&host, token);
            assert_eq!(
                answer,
                LinkAnswer::Pass,
                "{url}: the plugin passes what its mirror refuses"
            );
            assert!(
                row_runs(&events).is_empty() && open_urls(&events).is_empty(),
                "{url}: nothing runs and nothing opens: {events:?}"
            );
            // A silent pass: a handler that raised would look the
            // same to the chain and cost its error line.
            assert!(
                log_lines(&events).is_empty(),
                "{url}: the refusal costs no line: {events:?}"
            );
            assert_eq!(
                default_rule(&tagged(&url)),
                DefaultAction::Verdict(NO_PLUGIN_HANDLES_THIS_LINK.to_owned()),
                "{url}: the floor's verdict"
            );
        }
    }
}
