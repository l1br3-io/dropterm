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
