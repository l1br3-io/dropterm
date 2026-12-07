use super::*;
// --- the strip's decoration source (panel-bands decision 13) ---

/// The chips and rows asks carry the tab's label when it has one
/// (tab-labels), and no `label` key when it has none — an absent
/// fact is an absent key, the `put_tab_facts` rule.
#[test]
fn the_chip_and_row_asks_carry_a_label_when_the_tab_has_one() {
    let dir = TempDir::new("asks-label");
    script(
        &dir,
        "asks.lua",
        &format!(
            "{PORT}\n\
                 local function note(seat, tabs)\n\
                   for _, tab in ipairs(tabs) do\n\
                     local l = tab.label\n\
                     print(seat .. ' ' .. tab.id .. ' '\n\
                       .. (l and (l.text .. '|' .. l.color) or 'none'))\n\
                   end\n\
                 end\n\
                 d.tab_chips(function(tabs) note('chip', tabs) return {{}} end)\n\
                 d.tab_rows(function(tabs) note('row', tabs) return {{}} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    let label = TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    ask_chips(
        &host,
        1,
        &[
            TabChipsAsk {
                tab: 0,
                title: String::new(),
                cwd: None,
                profile: None,
                label: Some(label.clone()),
            },
            chips_row(1, ""),
        ],
    );
    let lines = logs_until(&host, |line| line.contains("chip 1 none"), LONG_WAIT);
    assert!(
        lines.iter().any(|line| line.contains("chip 0 prod|red")),
        "the labelled tab's row carries the pair: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("chip 1 none")),
        "a tab with no label has no key: {lines:?}"
    );
    ask_rows(
        &host,
        2,
        &[
            TabRowsAsk {
                tab: 0,
                title: String::new(),
                name: "Terminal 1".to_owned(),
                cwd: None,
                profile: None,
                label: Some(label),
            },
            rows_row(1, ""),
        ],
    );
    let lines = logs_until(&host, |line| line.contains("row 1 none"), LONG_WAIT);
    assert!(
        lines.iter().any(|line| line.contains("row 0 prod|red")),
        "the rows ask carries the pair too: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("row 1 none")),
        "and an absent label stays absent: {lines:?}"
    );
}

/// A plugin registering the decoration seat again replaces its own
/// entry in place (tab-chips-compose), each registration spending
/// its line with the plugin's id leading, and the source answers per
/// tab (panel-bands decision 13): the tab list crosses as the source
/// reads it (`id`, `title`, the folder, and the profile name, nil
/// when a tab has neither), the three keys cross whole, and a tab
/// the answer leaves out, or gives an empty entry, has no decoration.
#[test]
fn a_plugin_registering_tab_chips_again_replaces_its_entry_in_place() {
    let dir = TempDir::new("tabchips");
    script(
        &dir,
        "chips.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return 'replaced' end)\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ badge = 'remote', class = 'ssh', tip = 'A remote shell' }}\n\
                     elseif tab.title == 'part' then\n\
                       out[tab.id] = {{ tip = 'only a tip' }}\n\
                     elseif tab.title == 'seen' then\n\
                       out[tab.id] = {{ badge = tostring(tab.id) .. '|' .. tab.title\n\
                         .. '|' .. tostring(tab.cwd) .. '|' .. tostring(tab.profile) }}\n\
                     elseif tab.title == 'empty' then\n\
                       out[tab.id] = {{}}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(
        &host,
        3,
        &[
            chips_row(0, "ssh"),
            chips_row(1, "part"),
            TabChipsAsk {
                tab: 2,
                title: "seen".to_owned(),
                cwd: Some("/srv/app".to_owned()),
                profile: Some("ops".to_owned()),
                label: None,
            },
            chips_row(3, "empty"),
            chips_row(4, "vim"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 3, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    assert!(
        lines
            .iter()
            .any(|line| bare(line) == "chips: a tab chips source registered"),
        "the first registration spends its line: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| bare(line) == "chips: the tab chips source was replaced"),
        "the replacement spends its: {lines:?}"
    );
    assert_eq!(
        chips_reports(&events),
        vec![vec![Some("chips".to_owned())]],
        "the load reports the plugin once, its entry replaced in place: {events:?}"
    );
    let Some(HostEvent::TabChips {
        token: 3,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}")
    };
    assert!(!*stale, "a swift trip replies fresh: {events:?}");
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("remote".to_owned()),
                    class: Some("ssh".to_owned()),
                    tip: Some("A remote shell".to_owned()),
                }),
            },
            TabChipValue {
                tab: 1,
                decoration: Some(TabDecoration {
                    badge: None,
                    class: None,
                    tip: Some("only a tip".to_owned()),
                }),
            },
            TabChipValue {
                tab: 2,
                decoration: Some(TabDecoration {
                    badge: Some("2|seen|/srv/app|ops".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
            TabChipValue {
                tab: 3,
                decoration: None,
            },
            TabChipValue {
                tab: 4,
                decoration: None,
            },
        ],
        "each asked tab answers in order: {events:?}"
    );
}

/// A malformed entry costs one line, the source's plugin id
/// leading, and that source sets nothing on the tab (tab-chips-
/// compose): with no other source setting a key there, the tab's
/// value is `None`, so it clears. Its siblings land. A `text` key is
/// refused as any other key is: a tab's label is never the source's.
#[test]
fn a_malformed_tab_chips_entry_costs_one_line_and_clears_its_tab() {
    let dir = TempDir::new("tabchips-refusal");
    script(
        &dir,
        "chips.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'text' then\n\
                       out[tab.id] = {{ text = 'HACKED', badge = 'x' }}\n\
                     elseif tab.title == 'number' then\n\
                       out[tab.id] = {{ badge = 3 }}\n\
                     elseif tab.title == 'string' then\n\
                       out[tab.id] = 'remote'\n\
                     else\n\
                       out[tab.id] = {{ badge = 'ok' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(
        &host,
        1,
        &[
            chips_row(0, "text"),
            chips_row(1, "number"),
            chips_row(2, "string"),
            chips_row(3, "vim"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    let refusals: Vec<String> = lines
        .iter()
        .filter(|line| line.contains("was refused"))
        .map(|line| bare(line).to_owned())
        .collect();
    assert_eq!(
            refusals,
            vec![
                "chips: the tab chips source's entry for tab 0 was refused: unknown key 'text'; the keys are 'badge', 'class', and 'tip'".to_owned(),
                "chips: the tab chips source's entry for tab 1 was refused: the 'badge' key is not a string".to_owned(),
                "chips: the tab chips source's entry for tab 2 was refused: the entry is not a table".to_owned(),
            ],
            "one line per malformed entry, naming the source and its tab: {lines:?}"
        );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: None,
            },
            TabChipValue {
                tab: 1,
                decoration: None,
            },
            TabChipValue {
                tab: 2,
                decoration: None,
            },
            TabChipValue {
                tab: 3,
                decoration: Some(TabDecoration {
                    badge: Some("ok".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
        ],
        "the malformed tabs clear, having no other source, and their sibling lands: {events:?}"
    );
}

/// A raising source costs one line, the source's plugin id leading,
/// and contributes nothing to the round (tab-chips-compose): with
/// no other source setting a key, the asked tabs clear, until the
/// source answers again.
#[test]
fn a_raising_tab_chips_source_costs_one_line_and_contributes_nothing() {
    let dir = TempDir::new("tabchips-raise");
    script(
        &dir,
        "chips.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   error('the source broke')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh"), chips_row(1, "vim")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let raises = log_lines(&events)
        .iter()
        .filter(|line| line.contains("the tab chips source raised"))
        .map(|line| bare(line).to_owned())
        .collect::<Vec<_>>();
    assert_eq!(raises.len(), 1, "one line names the raise: {events:?}");
    assert!(
        raises[0].starts_with("chips: the tab chips source raised: "),
        "the source's plugin id leads the line: {raises:?}"
    );
    let Some(HostEvent::TabChips {
        token: 1,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}")
    };
    assert!(!*stale, "a raise is not a slow trip: {events:?}");
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: None,
            },
            TabChipValue {
                tab: 1,
                decoration: None,
            },
        ],
        "the source sets nothing, so the asked tabs clear: {events:?}"
    );
}

/// A decoration trip past the soft bound replies stale, matched by
/// token, still carries its values (the drain side decides to drop
/// them), and costs exactly one line. The slow source registers
/// first and a swift one after it (tab-chips-compose): the swift
/// trip restarts the frame's clock, so a stale read once after the
/// walk would call the round fresh — the slow trip's stale is
/// carried across the trips instead.
#[test]
fn a_slow_tab_chips_trip_replies_stale_beside_a_swift_source() {
    let dir = TempDir::new("tabchips-stale");
    // The slow source sleeps wall-clock time (os.clock would spin
    // the CPU the parallel suite shares), then spins a few
    // instructions so the debug hook gets its look past the bound.
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{}}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'swift' }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let soft_bound_lines: Vec<&str> = log_lines(&events)
        .iter()
        .filter(|line| line.contains("ran past the soft bound"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        soft_bound_lines,
        ["the tab chips query (a) ran past the soft bound (100ms), going stale"],
        "the slow trip alone costs the stale line: {events:?}"
    );
    let Some(HostEvent::TabChips {
        token: 1,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the stale reply still lands: {events:?}")
    };
    assert!(
        *stale,
        "a trip past the soft bound replies stale, the swift trip after it notwithstanding: {events:?}"
    );
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("swift".to_owned()),
                class: None,
                tip: None,
            }),
        }],
        "the stale reply carries the merged values: {events:?}"
    );
}

/// Two plugins register the decoration seat, and one round's reply
/// carries both answers (tab-chips-compose, SC 1): the keys each set
/// land where it set them, a tab only one decorated wears that one's,
/// and a tab neither set a key on takes `None`.
#[test]
fn two_tab_chips_sources_both_land_in_one_reply() {
    let dir = TempDir::new("tabchips-two");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ badge = 'remote', tip = 'A remote shell' }}\n\
                     elseif tab.title == 'part' then\n\
                       out[tab.id] = {{ tip = 'only a tip' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ class = 'ssh' }}\n\
                     elseif tab.title == 'vim' then\n\
                       out[tab.id] = {{ badge = 'edit' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(
        &host,
        1,
        &[
            chips_row(0, "ssh"),
            chips_row(1, "vim"),
            chips_row(2, "part"),
            chips_row(3, "plain"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    let registered: Vec<&str> = lines
        .iter()
        .filter(|line| bare(line).ends_with("a tab chips source registered"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        registered,
        [
            "a: a tab chips source registered",
            "b: a tab chips source registered"
        ],
        "each registration spends its line, the plugin's id leading, in registration order: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("stands over")),
        "no key is set twice, so no clash line: {lines:?}"
    );
    let Some(HostEvent::TabChips {
        token: 1,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}")
    };
    assert!(!*stale, "two swift trips reply fresh: {events:?}");
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("remote".to_owned()),
                    class: Some("ssh".to_owned()),
                    tip: Some("A remote shell".to_owned()),
                }),
            },
            TabChipValue {
                tab: 1,
                decoration: Some(TabDecoration {
                    badge: Some("edit".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
            TabChipValue {
                tab: 2,
                decoration: Some(TabDecoration {
                    badge: None,
                    class: None,
                    tip: Some("only a tip".to_owned()),
                }),
            },
            TabChipValue {
                tab: 3,
                decoration: None,
            },
        ],
        "both sources land, merged per tab, in the ask's order: {events:?}"
    );
}

/// On a key two sources both set, the later registration's value
/// stands and exactly one line names both sources (tab-chips-compose,
/// SC 2); a key the later source leaves alone keeps the earlier's.
#[test]
fn a_later_tab_chips_source_wins_a_clashed_key_at_one_line() {
    let dir = TempDir::new("tabchips-clash");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'one', class = 'first', tip = 'a tip' }} }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'two', tip = 'b tip' }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let clashes: Vec<&str> = log_lines(&events)
        .iter()
        .filter(|line| line.contains("stands over"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        clashes,
        [
            "b: the tab chips source's 'badge' for tab 0 stands over a's",
            "b: the tab chips source's 'tip' for tab 0 stands over a's",
        ],
        "one line per clashed key, naming both sources, and none for the key b left alone: {events:?}"
    );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("two".to_owned()),
                class: Some("first".to_owned()),
                tip: Some("b tip".to_owned()),
            }),
        }],
        "the later source's values stand on the clashed keys: {events:?}"
    );
}

/// A plugin registering again keeps its precedence (tab-chips-compose,
/// SC 4): its entry is replaced where it stands, between the plugin
/// before it and the one after, so the later one still stands over
/// its key and it still stands over the earlier one's.
#[test]
fn a_plugin_registering_tab_chips_again_keeps_its_precedence() {
    let dir = TempDir::new("tabchips-in-place");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'a' }} }} end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b-old' }} }} end)\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b' }} }} end)"
        ),
    );
    script(
        &dir,
        "c.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'c' }} }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    let replaced: Vec<&str> = lines
        .iter()
        .filter(|line| bare(line).contains("was replaced"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        replaced,
        ["b: the tab chips source was replaced"],
        "the second registration spends its line, once: {lines:?}"
    );
    let clashes: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("stands over"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        clashes,
        [
            "b: the tab chips source's 'badge' for tab 0 stands over a's",
            "c: the tab chips source's 'badge' for tab 0 stands over b's",
        ],
        "b stands where it registered, after a and before c: {lines:?}"
    );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("c".to_owned()),
                class: None,
                tip: None,
            }),
        }],
        "the last registration's value stands: {events:?}"
    );
}

/// A malformed entry from one source costs one line naming the
/// source and drops that entry alone (tab-chips-compose, SC 5): the
/// other sources' entries for that tab land, and the source's own
/// good entries on other tabs land with them.
#[test]
fn a_malformed_entry_from_one_tab_chips_source_costs_that_entry_alone() {
    let dir = TempDir::new("tabchips-refusal-two");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'a' }}, [1] = {{ badge = 'a' }} }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ text = 'HACKED' }}, [1] = {{ tip = 'b' }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh"), chips_row(1, "vim")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    let refusals: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("was refused"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        refusals,
        [
            "b: the tab chips source's entry for tab 0 was refused: unknown key 'text'; the keys are 'badge', 'class', and 'tip'"
        ],
        "one line names the source and the entry it refused: {lines:?}"
    );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("a".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
            TabChipValue {
                tab: 1,
                decoration: Some(TabDecoration {
                    badge: Some("a".to_owned()),
                    class: None,
                    tip: Some("b".to_owned()),
                }),
            },
        ],
        "the refused entry alone is dropped; its sibling entry and the other source's land: {events:?}"
    );
}

/// A raising source costs one line and contributes nothing while
/// the other source lands (tab-chips-compose, SC 6): one plugin's
/// raise never costs a sibling its paint.
#[test]
fn a_raising_tab_chips_source_costs_one_line_beside_a_landing_one() {
    let dir = TempDir::new("tabchips-raise-two");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() error('the source broke') end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b' }} }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh"), chips_row(1, "vim")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let raises: Vec<&str> = log_lines(&events)
        .iter()
        .filter(|line| line.contains("the tab chips source raised"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(raises.len(), 1, "one line names the raise: {events:?}");
    assert!(
        raises[0].starts_with("a: the tab chips source raised: "),
        "the raising source's plugin id leads the line: {raises:?}"
    );
    let Some(HostEvent::TabChips { stale, values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert!(
        !*stale,
        "a raise beside a swift trip is not stale: {events:?}"
    );
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("b".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
            TabChipValue {
                tab: 1,
                decoration: None,
            },
        ],
        "the raising source sets nothing and its sibling lands: {events:?}"
    );
}

/// A source answering without a table costs one line naming the
/// source and sets nothing (tab-chips-compose): the other source
/// lands, as it does beside a raise.
#[test]
fn a_tab_chips_source_answering_without_a_table_costs_one_line_and_sets_nothing() {
    let dir = TempDir::new("tabchips-no-table");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return 'remote' end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b' }} }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let refusals: Vec<&str> = log_lines(&events)
        .iter()
        .filter(|line| line.contains("answered without a table"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        refusals,
        ["a: the tab chips source answered without a table: nothing lands"],
        "one line names the source: {events:?}"
    );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("b".to_owned()),
                class: None,
                tip: None,
            }),
        }],
        "the source sets nothing and its sibling lands: {events:?}"
    );
}

/// A hard-cap abort on any trip sends no reply and begins no
/// further unit (tab-chips-compose, SC 7): the sources behind the
/// runaway one are never asked, the flag the host loop reads stands
/// (the interpreter is recreated), and once the source answers
/// again the round lands.
#[test]
fn a_hard_cap_abort_on_a_tab_chips_trip_sends_no_reply_and_asks_no_further_source() {
    let dir = TempDir::new("tabchips-hard-cap");
    let marker = marker(&dir);
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 local recovered = io.open('{}', 'r')\n\
                 d.tab_chips(function()\n\
                   if not recovered then while true do end end\n\
                   return {{ [0] = {{ badge = 'a' }} }}\n\
                 end)",
            marker.display(),
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   print('b', 'asked')\n\
                   return {{ [0] = {{ tip = 'b' }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    // The phase's last line ends the wait: the quiet-window drain
    // cannot bridge the silence between the two bounds.
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("ran past the hard cap")),
        LONG_WAIT,
    );
    let mut events = first;
    events.extend(events_until_quiet(&host));
    assert!(
            events.iter().any(|event| matches!(event, HostEvent::Log(line)
                if bare(line) == "the tab chips query (a) ran past the hard cap (1s), reloading the interpreter")),
            "the runaway trip is named by its source: {events:?}"
        );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, HostEvent::TabChips { token: 1, .. })),
        "a hard-cap abort sends no reply: {events:?}"
    );
    assert!(
        !log_lines(&events)
            .iter()
            .any(|line| bare(line).starts_with("b\t")),
        "the source behind the runaway one is never asked: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, HostEvent::StylesReset)),
        "the host loop read the flag and recreated the interpreter: {events:?}"
    );
    // The escape hatch: with the runaway paid for, the next ask
    // loads the scripts again, and the recovered source answers.
    fs::write(&marker, "").expect("write recovery marker");
    ask_chips(&host, 2, &[chips_row(0, "ssh")]);
    let after = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 2, .. }),
        LONG_WAIT,
    );
    let Some(HostEvent::TabChips { values, .. }) = after.last() else {
        panic!("the recovered round's reply lands: {after:?}")
    };
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("a".to_owned()),
                class: None,
                tip: Some("b".to_owned()),
            }),
        }],
        "both sources answer on the rebuilt interpreter: {after:?}"
    );
}

/// The decoration seat's reports among `events` (tab-chips-compose):
/// each report's owners, in registration order, as the seat named
/// them.
fn chips_reports(events: &[HostEvent]) -> Vec<Vec<Option<String>>> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::TabChipsProvider { sources } => Some(sources.clone()),
            _ => None,
        })
        .collect()
}

/// The decoration seat reports its owners at every load/reload
/// (tab-chips-compose): the sources in registration order, the same
/// list again after a reload into the same set, and empty after a
/// reload into none — and with no source standing, a round sends no
/// reply.
#[test]
fn the_decoration_seat_reports_its_owners_across_a_reload() {
    let dir = TempDir::new("tabchips-reload");
    let source = |id: &str| {
        script(
            &dir,
            id,
            &format!("{PORT}\nd.tab_chips(function() return {{}} end)"),
        );
    };
    source("a.lua");
    source("b.lua");
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "vim")]);
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let owners = vec![Some("a".to_owned()), Some("b".to_owned())];
    assert_eq!(
        chips_reports(&first),
        vec![owners.clone()],
        "the load reports the owners in registration order: {first:?}"
    );
    // The same set again: the reload registers both sources afresh,
    // and the report names the same owners.
    host.send(HostCommand::Reload);
    let same = events_until_quiet(&host);
    assert_eq!(
        chips_reports(&same),
        vec![owners],
        "a reload into the same set reports the same list: {same:?}"
    );
    // The edits drop the registrations whole: a reload into scripts
    // with no source clears the seat, the empty report included.
    let gone = |id: &str| script(&dir, id, &format!("{PORT}\nprint('no source')"));
    gone("a.lua");
    gone("b.lua");
    host.send(HostCommand::Reload);
    let reloaded = events_until_quiet(&host);
    assert_eq!(
        chips_reports(&reloaded),
        vec![Vec::new()],
        "the reload reports the cleared seat: {reloaded:?}"
    );
    ask_chips(&host, 2, &[chips_row(0, "vim")]);
    let after = events_until_quiet(&host);
    assert!(
        !after
            .iter()
            .any(|event| matches!(event, HostEvent::TabChips { token: 2, .. })),
        "no source, no reply: {after:?}"
    );
}

// --- the tab verbs (panel-bands decision 16) ---

/// The `TabVerb` events of a collected run, in arrival order.
fn tab_verbs_of(events: &[HostEvent]) -> Vec<TabVerb> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::TabVerb(verb) => Some(verb.clone()),
            _ => None,
        })
        .collect()
}

/// The seven verbs answer `true` for a good call and each rides
/// its event, in call order. The mirror's push is passive: the
/// first work item loads nothing.
#[test]
fn the_seven_tabs_verbs_answer_true_and_ride_their_events() {
    let dir = TempDir::new("tabs-verbs");
    script(
        &dir,
        "tabs.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('seven', d.tabs.new(), d.tabs.select(1), d.tabs.close(2),\n\
                     d.tabs.rename(0, 'work'), d.tabs.duplicate(1), d.tabs.move(0, 3), d.tabs.pin(1))\n\
                   print('profile', d.tabs.new('work'))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let passive = events_until_quiet(&host);
    assert!(
        line_with(&passive, "host thread up").is_some(),
        "the first work item spawns the host: {passive:?}"
    );
    assert!(
        line_with(&passive, "loaded tabs").is_none(),
        "no load rides the push: {passive:?}"
    );
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "seven"),
        Some("seven\ttrue\ttrue\ttrue\ttrue\ttrue\ttrue\ttrue"),
        "each good call answers true: {events:?}"
    );
    assert_eq!(
        line_with(&events, "profile"),
        Some("profile\ttrue"),
        "a named profile is a good call: {events:?}"
    );
    assert_eq!(
        tab_verbs_of(&events),
        vec![
            TabVerb::New {
                profile: None,
                cwd: None,
            },
            TabVerb::Select { tab: 1 },
            TabVerb::Close { tab: 2 },
            TabVerb::Rename {
                tab: 0,
                title: "work".to_owned(),
            },
            TabVerb::Duplicate { tab: 1 },
            TabVerb::Move { tab: 0, to: 2 },
            TabVerb::Pin { tab: 1 },
            TabVerb::New {
                profile: Some("work".to_owned()),
                cwd: None,
            },
        ],
        "each good call rides its event, in call order: {events:?}"
    );
}

/// A bad call answers `false` with one line naming the verb and
/// the reason, and nothing raises: the handler runs on to its
/// print. No event rides a refusal.
#[test]
fn a_bad_tabs_call_answers_false_with_one_line_and_nothing_raises() {
    let dir = TempDir::new("tabs-bad");
    script(
        &dir,
        "tabs.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('bad', d.tabs.select(9), d.tabs.move(0, 4), d.tabs.move(0, 0),\n\
                     d.tabs.rename('x', 't'), d.tabs.rename(0, 7), d.tabs.pin(),\n\
                     d.tabs.close({{}}, nil), d.tabs.move(0, 'two'), d.tabs.new(7))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "bad"),
        Some("bad\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse"),
        "each bad call answers false, and the handler runs on: {events:?}"
    );
    let refusals: Vec<&str> = log_lines(&events)
        .into_iter()
        .map(|line| bare(line))
        .filter(|line| line.starts_with("dropterm.tabs."))
        .collect();
    assert_eq!(
        refusals,
        vec![
            "dropterm.tabs.select dropped: no tab has the id 9",
            "dropterm.tabs.move dropped: tab 0 cannot move to index 4 of 3",
            "dropterm.tabs.move dropped: tab 0 cannot move to index 0 of 3",
            "dropterm.tabs.rename rejected: the tab id must be a whole number",
            "dropterm.tabs.rename rejected: the title must be a string",
            "dropterm.tabs.pin rejected: the tab id must be a whole number",
            "dropterm.tabs.close rejected: the tab id must be a whole number",
            "dropterm.tabs.move rejected: the index must be a whole number",
            "dropterm.tabs.new rejected: the profile must be a name or nil",
        ],
        "one line per refusal, naming the verb and the reason: {events:?}"
    );
    assert!(
        tab_verbs_of(&events).is_empty(),
        "no event rides a refusal: {events:?}"
    );
}

/// The eighth verb: `tabs.label` answers `true` and rides one
/// `TabVerb::Label`, a nil color is `accent`, and an empty text
/// clears. The other seven keep their own pins beside it.
#[test]
fn the_label_verb_answers_true_and_rides_its_event() {
    let dir = TempDir::new("tabs-label");
    script(
        &dir,
        "label.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('label', d.tabs.label(0, 'prod', 'red'),\n\
                     d.tabs.label(1, 'solo'), d.tabs.label(2, ''))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "label\t"),
        Some("label\ttrue\ttrue\ttrue"),
        "each good call answers true: {events:?}"
    );
    assert_eq!(
        tab_verbs_of(&events),
        vec![
            TabVerb::Label {
                tab: 0,
                label: Some(TabLabel {
                    text: "prod".to_owned(),
                    color: "red".to_owned(),
                }),
            },
            TabVerb::Label {
                tab: 1,
                label: Some(TabLabel {
                    text: "solo".to_owned(),
                    color: "accent".to_owned(),
                }),
            },
            TabVerb::Label {
                tab: 2,
                label: None,
            },
        ],
        "each call rides one event, nil as accent and empty as a clear: {events:?}"
    );
}

/// Every documented `tabs.label` refusal answers `false` at
/// exactly one line, after the verb's name, and rides no event.
#[test]
fn a_bad_label_call_answers_false_with_one_line_and_nothing_raises() {
    let dir = TempDir::new("tabs-label-bad");
    script(
        &dir,
        "label.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('bad', d.tabs.label(9, 'x'), d.tabs.label('a', 'x'),\n\
                     d.tabs.label(0, 5), d.tabs.label(0, string.rep('x', 33)),\n\
                     d.tabs.label(0, 'a\\nb'), d.tabs.label(0, 'x', 'orange'),\n\
                     d.tabs.label(0, 'x', 5))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "bad"),
        Some("bad\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse"),
        "each bad call answers false, and the handler runs on: {events:?}"
    );
    let refusals: Vec<&str> = log_lines(&events)
        .into_iter()
        .map(|line| bare(line))
        .filter(|line| line.starts_with("dropterm.tabs.label "))
        .collect();
    assert_eq!(
        refusals,
        vec![
            "dropterm.tabs.label dropped: no tab has the id 9",
            "dropterm.tabs.label rejected: the tab id must be a whole number",
            "dropterm.tabs.label rejected: the text must be a string",
            "dropterm.tabs.label rejected: the text is longer than 32 characters",
            "dropterm.tabs.label rejected: the text must be one line",
            "dropterm.tabs.label rejected: the color must be a palette word or nil",
            "dropterm.tabs.label rejected: the color must be a palette word or nil",
        ],
        "one line per refusal, naming the verb and the reason: {events:?}"
    );
    assert!(
        tab_verbs_of(&events).is_empty(),
        "no event rides a refusal: {events:?}"
    );
}

/// `tabs.new` takes a directory (tab-verbs): the four calls of the
/// contract's table each answer `true` and send the matching
/// `TabVerb::New`, and the two that stood before the argument send
/// no directory.
#[test]
fn the_new_verb_takes_a_directory() {
    let dir = TempDir::new("tabs-new-cwd");
    let work = TempDir::new("tabs-new-work");
    let work = work
        .0
        .to_str()
        .expect("a UTF-8 scratch path")
        .replace('\\', "/");
    script(
        &dir,
        "new.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('four', d.tabs.new(), d.tabs.new('work'),\n\
                     d.tabs.new(nil, '{work}'), d.tabs.new('work', '{work}'))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "four"),
        Some("four\ttrue\ttrue\ttrue\ttrue"),
        "each call of the table answers true: {events:?}"
    );
    let work = std::path::PathBuf::from(work);
    assert_eq!(
        tab_verbs_of(&events),
        vec![
            TabVerb::New {
                profile: None,
                cwd: None,
            },
            TabVerb::New {
                profile: Some("work".to_owned()),
                cwd: None,
            },
            TabVerb::New {
                profile: None,
                cwd: Some(work.clone()),
            },
            TabVerb::New {
                profile: Some("work".to_owned()),
                cwd: Some(work),
            },
        ],
        "each call sends its own verb, in call order: {events:?}"
    );
}

/// A directory the port refuses (tab-verbs): one that is not a
/// string, is empty, is not UTF-8, is not absolute, or does not
/// stand. Each answers `false` at one line, nothing raises, and no
/// event rides; a good call after them still delivers.
#[test]
fn a_bad_directory_on_the_new_verb_answers_false_with_one_line() {
    let dir = TempDir::new("tabs-new-bad");
    let gone = TempDir::new("tabs-new-gone");
    let gone = gone
        .0
        .join("gone")
        .to_str()
        .expect("a UTF-8 scratch path")
        .replace('\\', "/");
    let alive = dir
        .0
        .to_str()
        .expect("a UTF-8 scratch path")
        .replace('\\', "/");
    script(
        &dir,
        "new.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('bad', d.tabs.new(nil, 7), d.tabs.new(nil, ''),\n\
                     d.tabs.new(nil, '\\xff'), d.tabs.new(nil, 'src/app'),\n\
                     d.tabs.new(nil, '{gone}'), d.tabs.new('work', true),\n\
                     d.tabs.new(nil, '{alive}'))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "bad"),
        Some("bad\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\ttrue"),
        "each bad call answers false, the good one after them true, and the handler runs on: {events:?}"
    );
    let refusals: Vec<&str> = log_lines(&events)
        .into_iter()
        .map(|line| bare(line))
        .filter(|line| line.starts_with("dropterm.tabs.new "))
        .collect();
    assert_eq!(refusals.len(), 6, "one line per refusal: {refusals:?}");
    assert_eq!(
        refusals[0],
        "dropterm.tabs.new rejected: the directory must be a string or nil"
    );
    assert_eq!(
        refusals[1],
        "dropterm.tabs.new rejected: the directory must not be empty"
    );
    assert!(
        refusals[2].starts_with("dropterm.tabs.new rejected: the directory is not UTF-8: "),
        "the non-UTF-8 directory names its reason: {:?}",
        refusals[2]
    );
    assert_eq!(
        refusals[3],
        "dropterm.tabs.new rejected: the directory must be an absolute path"
    );
    assert_eq!(
        refusals[4],
        format!("dropterm.tabs.new dropped: {gone} is not a directory")
    );
    assert_eq!(
        refusals[5],
        "dropterm.tabs.new rejected: the directory must be a string or nil"
    );
    assert_eq!(
        tab_verbs_of(&events),
        vec![TabVerb::New {
            profile: None,
            cwd: Some(dir.0.clone()),
        }],
        "one event rides, the good call's: {events:?}"
    );
}

/// The mirror is the pushed list, in order, and each push
/// replaces it: an id it holds answers however the ids run, a
/// `move` index counts from 1 over the pushed row, and an id the
/// last push left out is refused.
#[test]
fn the_tabs_mirror_is_the_pushed_list_in_order() {
    let dir = TempDir::new("tabs-mirror");
    script(
        &dir,
        "tabs.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('mirror', d.tabs.select(7), d.tabs.select(0), d.tabs.move(2, 3), d.tabs.move(2, 4))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![4, 2, 7],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let first = events_until_quiet(&host);
    assert_eq!(
        line_with(&first, "mirror"),
        Some("mirror\ttrue\tfalse\ttrue\tfalse"),
        "the pushed ids, as they run: {first:?}"
    );
    assert_eq!(
        tab_verbs_of(&first),
        vec![TabVerb::Select { tab: 7 }, TabVerb::Move { tab: 2, to: 2 }],
        "the third row of the pushed list is index 3, the 0-based row 2: {first:?}"
    );
    host.send(HostCommand::TabsSync { tabs: vec![4] });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let second = events_until_quiet(&host);
    assert_eq!(
        line_with(&second, "mirror"),
        Some("mirror\tfalse\tfalse\tfalse\tfalse"),
        "the carry replaces: the ids the last push left out are refused: {second:?}"
    );
}

/// A push riding a reload burst is held, as the settings push is,
/// and served on the reloaded generation: the mirror is the
/// pushed list once the burst is over.
#[test]
fn a_tabs_push_riding_a_reload_burst_is_held() {
    let dir = TempDir::new("tabs-reload");
    script(
        &dir,
        "tabs.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function() print('five', d.tabs.select(5)) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync { tabs: vec![0] });
    emit(&host, "go");
    let first = events_until_quiet(&host);
    assert_eq!(
        line_with(&first, "five"),
        Some("five\tfalse"),
        "the mirror holds one tab, and the generation is live: {first:?}"
    );
    // The burst: the reload, then the push right behind it.
    host.send(HostCommand::Reload);
    host.send(HostCommand::TabsSync { tabs: vec![0, 5] });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let after = events_until_quiet(&host);
    assert_eq!(
        line_with(&after, "five"),
        Some("five\ttrue"),
        "the push behind the reload lands on the reloaded generation: {after:?}"
    );
}

// --- the tab snapshot and `tabs.list()` (tab-verbs) ---

/// A fixture whose handlers call `show(tag)`: one print per
/// `tabs.list()` read, the row count then each row as its sorted keys
/// and `id|title|name|cwd|profile|label`. A fact the tab lacks reads
/// as an absent key, the way the `tab_rows` rows carry it.
fn list_reader(handlers: &str) -> String {
    format!(
        "{PORT}\n\
         local function show(tag)\n\
           local out = {{}}\n\
           for i, row in ipairs(d.tabs.list()) do\n\
             local keys = {{}}\n\
             for key in pairs(row) do keys[#keys + 1] = key end\n\
             table.sort(keys)\n\
             local label = row.label\n\
             out[i] = table.concat(keys, ',') .. ' ' .. row.id .. '|' .. row.title .. '|' .. row.name\n\
               .. '|' .. tostring(row.cwd) .. '|' .. tostring(row.profile)\n\
               .. '|' .. (label and (label.text .. '/' .. label.color) or 'none')\n\
           end\n\
           print(tag, #out, table.concat(out, ' ; '))\n\
         end\n\
         {handlers}"
    )
}

/// What a `show(tag)` read printed after its tag.
fn shown(events: &[HostEvent], tag: &str) -> Option<String> {
    let marker = format!("{tag}\t");
    log_lines(events)
        .into_iter()
        .map(|line| bare(line))
        .find_map(|line| Some(line.strip_prefix(&marker)?.to_owned()))
}

/// Three tabs in strip order, the first carrying every optional fact.
fn fleet() -> Vec<TabRowsAsk> {
    vec![
        TabRowsAsk {
            tab: 0,
            title: "ssh".to_owned(),
            name: "ops".to_owned(),
            cwd: Some("/srv/app".to_owned()),
            profile: Some("ops".to_owned()),
            label: Some(TabLabel {
                text: "prod".to_owned(),
                color: "red".to_owned(),
            }),
        },
        rows_row(1, ""),
        TabRowsAsk {
            tab: 2,
            title: "vim".to_owned(),
            name: "Terminal 3".to_owned(),
            cwd: Some("/tmp".to_owned()),
            profile: None,
            label: None,
        },
    ]
}

/// `tabs.list()` answers the pushed rows in strip order, each key as
/// the `tab_rows` rows carry it: every fact the tab has, and only one
/// it has. The push is passive: the first work item loads nothing.
#[test]
fn tabs_list_answers_the_pushed_rows_in_strip_order() {
    let dir = TempDir::new("tabs-list");
    script(
        &dir,
        "tabs.lua",
        &list_reader("d.on('go', function() show('fleet') end)"),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSnapshot { tabs: fleet() });
    let passive = events_until_quiet(&host);
    assert!(
        line_with(&passive, "host thread up").is_some(),
        "the first work item spawns the host: {passive:?}"
    );
    assert!(
        line_with(&passive, "loaded tabs").is_none(),
        "no load rides the push: {passive:?}"
    );
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        shown(&events, "fleet"),
        Some(
            "3\tcwd,id,label,name,profile,title 0|ssh|ops|/srv/app|ops|prod/red \
             ; id,name,title 1||Terminal 2|nil|nil|none \
             ; cwd,id,name,title 2|vim|Terminal 3|/tmp|nil|none"
                .to_owned()
        ),
        "the pushed rows, in strip order, each key as the tab_rows rows carry it: {events:?}"
    );
}

/// No push, no rows: before the first snapshot crosses, `tabs.list()`
/// answers the empty table.
#[test]
fn tabs_list_is_empty_before_a_push() {
    let dir = TempDir::new("tabs-list-empty");
    script(
        &dir,
        "tabs.lua",
        &list_reader("d.on('go', function() show('unpushed') end)"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        shown(&events, "unpushed"),
        Some("0\t".to_owned()),
        "the empty table: {events:?}"
    );
}

/// Each push replaces the rows: a read after a later push answers
/// that push alone.
#[test]
fn a_later_tabs_snapshot_push_replaces_the_rows() {
    let dir = TempDir::new("tabs-list-replaced");
    script(
        &dir,
        "tabs.lua",
        &list_reader(
            "d.on('go', function() show('first') end)\n\
             d.on('again', function() show('second') end)",
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSnapshot { tabs: fleet() });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let first = events_until_quiet(&host);
    assert!(
        shown(&first, "first").is_some_and(|line| line.starts_with("3\t")),
        "the first push stands: {first:?}"
    );
    host.send(HostCommand::TabsSnapshot {
        tabs: vec![TabRowsAsk {
            tab: 9,
            title: "vim".to_owned(),
            name: "Terminal 10".to_owned(),
            cwd: Some("/tmp".to_owned()),
            profile: None,
            label: None,
        }],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "again");
    let second = events_until_quiet(&host);
    assert_eq!(
        shown(&second, "second"),
        Some("1\tcwd,id,name,title 9|vim|Terminal 10|/tmp|nil|none".to_owned()),
        "the carry replaces: the rows the last push left out are gone: {second:?}"
    );
}

/// A snapshot push riding a reload burst is held, as the tab mirror's
/// is, and served on the reloaded generation: the rows are the pushed
/// ones once the burst is over.
#[test]
fn a_tabs_snapshot_push_riding_a_reload_burst_is_held() {
    let dir = TempDir::new("tabs-list-reload");
    script(
        &dir,
        "tabs.lua",
        &list_reader("d.on('go', function() show('first') end)"),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSnapshot {
        tabs: vec![rows_row(0, "")],
    });
    emit(&host, "go");
    let first = events_until_quiet(&host);
    assert_eq!(
        shown(&first, "first"),
        Some("1\tid,name,title 0||Terminal 1|nil|nil|none".to_owned()),
        "the snapshot holds one tab, and the generation is live: {first:?}"
    );
    // The burst: the reload, then the push right behind it.
    host.send(HostCommand::Reload);
    host.send(HostCommand::TabsSnapshot {
        tabs: vec![rows_row(0, ""), rows_row(5, "")],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let after = events_until_quiet(&host);
    assert_eq!(
        shown(&after, "first"),
        Some(
            "2\tid,name,title 0||Terminal 1|nil|nil|none \
             ; id,name,title 5||Terminal 6|nil|nil|none"
                .to_owned()
        ),
        "the push behind the reload lands on the reloaded generation: {after:?}"
    );
}
