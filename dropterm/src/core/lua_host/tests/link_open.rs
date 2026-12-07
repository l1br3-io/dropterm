use super::*;
// --- the core rules and their proof (link-open Task 3) ---

/// The parity pin, alone in a module so the chunk's `just test
/// default_rule` reaches it beside the rule's own pins in `links`.
mod default_rule {
    use super::*;
    use crate::core::links::{DefaultAction, default_rule};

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

    #[test]
    fn the_core_plugin_and_the_default_rule_agree_on_every_branch() {
        // The embedded `core-links` plugin and the Rust floor
        // answer the same five links the same way, so the two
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
        };
        assert!(
            !host.try_send(HostCommand::Reload),
            "a gone host refuses the command"
        );
        assert!(host.try_event().is_none(), "and has nothing to read");
        assert!(host.spawned(), "nothing is left for a first send to spawn");
    }
}
