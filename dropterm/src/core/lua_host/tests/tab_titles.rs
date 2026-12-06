use super::*;
// --- script tab titles (tab-titles spec, task TT2) ---

#[test]
fn a_tab_title_provider_registers_syncs_and_answers_a_batch() {
    let dir = TempDir::new("tabtitle");
    script(
        &dir,
        "titles.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function(p)\n\
                   return 'tab ' .. p.tab .. ': ' .. p.title\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 3, &[(0, "vim"), (1, "")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 3, .. }),
        LONG_WAIT,
    );
    // The load reports the provider seat — SG1's registry-sync
    // shape instantiated for one provider.
    assert!(
        events
            .iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
        "the load must report a present provider: {events:?}"
    );
    let values = events
        .iter()
        .find_map(|event| match event {
            HostEvent::TabTitles {
                token: 3,
                stale,
                values,
            } => Some((*stale, values.clone())),
            _ => None,
        })
        .expect("the reply lands");
    assert!(!values.0, "a swift trip replies fresh: {events:?}");
    assert_eq!(
        values.1,
        vec![
            TabTitleValue {
                tab: 0,
                title: Some("tab 0: vim".to_owned()),
            },
            TabTitleValue {
                tab: 1,
                title: Some("tab 1: ".to_owned()),
            },
        ],
        "one trip answers every entry, matched by tab, the ctx crossed: {events:?}"
    );
}

#[test]
fn nil_answers_default_empty_strings_honor_verbatim_and_raises_omit() {
    let dir = TempDir::new("tabtitle-answers");
    script(
        &dir,
        "answers.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function(p)\n\
                   if p.tab == 0 then return nil end\n\
                   if p.tab == 1 then return '' end\n\
                   if p.tab == 2 then return 'named' end\n\
                   error('kaboom')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 1, &[(0, "a"), (1, "b"), (2, "c"), (3, "d")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
        LONG_WAIT,
    );
    let values = events
        .iter()
        .find_map(|event| match event {
            HostEvent::TabTitles {
                token: 1, values, ..
            } => Some(values.clone()),
            _ => None,
        })
        .expect("the reply lands");
    assert_eq!(
        values,
        vec![
            TabTitleValue {
                tab: 0,
                title: None,
            },
            TabTitleValue {
                tab: 1,
                title: Some(String::new()),
            },
            TabTitleValue {
                tab: 2,
                title: Some("named".to_owned()),
            },
        ],
        "nil maps to None, the empty string honors verbatim, the raising tab omits: {events:?}"
    );
    // The raise costs exactly one line for the whole trip — not
    // one per tab.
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
            .filter(|line| line.contains("raised") && line.contains("tab title"))
            .count(),
        1,
        "the raising provider costs exactly one line per trip: {lines:?}"
    );
    // The host answers again after the raise.
    ask_titles(&host, 2, &[(2, "c")]);
    let second = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 2, .. }),
        LONG_WAIT,
    );
    assert!(
        second.iter().any(|event| matches!(
            event,
            HostEvent::TabTitles { values, .. }
                if values == &[TabTitleValue {
                    tab: 2,
                    title: Some("named".to_owned()),
                }]
        )),
        "the host still answers after the raise: {second:?}"
    );
}

#[test]
fn a_later_tab_title_registration_replaces_with_one_line() {
    let dir = TempDir::new("tabtitle-replace");
    script(
        &dir,
        "seat.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function() return 'first' end)\n\
                 d.tab_title(function() return 'second' end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 1, &[(0, "x")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
        LONG_WAIT,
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
            .filter(|line| line.contains("tab title provider"))
            .count(),
        2,
        "the first registration and the replacement each spend one line: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("replaced"))
            .count(),
        1,
        "the replacement is named as such: {lines:?}"
    );
    let values = events
        .iter()
        .find_map(|event| match event {
            HostEvent::TabTitles {
                token: 1, values, ..
            } => Some(values.clone()),
            _ => None,
        })
        .expect("the reply lands");
    assert_eq!(
        values,
        vec![TabTitleValue {
            tab: 0,
            title: Some("second".to_owned()),
        }],
        "the last registration wins: {events:?}"
    );
}

#[test]
fn a_reload_clears_the_provider_seat_and_reregistration_resumes() {
    let dir = TempDir::new("tabtitle-reload");
    script(
        &dir,
        "titles.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function() return 'v1' end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 1, &[(0, "x")]);
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
        LONG_WAIT,
    );
    assert!(
        first
            .iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
        "the first load reports the provider: {first:?}"
    );
    // The edit drops the registration whole: a reload into a
    // script with no provider clears the seat — the empty
    // report included, exactly the registry-sync rule.
    script(&dir, "titles.lua", &format!("{PORT}\nprint('no provider')"));
    host.send(HostCommand::Reload);
    let reloaded = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitleProvider { present: false }),
        LONG_WAIT,
    );
    assert!(
        reloaded
            .iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: false })),
        "the reload reports the cleared seat: {reloaded:?}"
    );
    // Re-registration (the script's next run) resumes service.
    script(
        &dir,
        "titles.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function() return 'v2' end)"
        ),
    );
    host.send(HostCommand::Reload);
    let second = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitleProvider { present: true }),
        LONG_WAIT,
    );
    assert!(
        second
            .iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
        "the re-registered provider reports present: {second:?}"
    );
    ask_titles(&host, 2, &[(0, "x")]);
    let third = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 2, .. }),
        LONG_WAIT,
    );
    assert!(
        third.iter().any(|event| matches!(
            event,
            HostEvent::TabTitles { values, .. }
                if values == &[TabTitleValue {
                    tab: 0,
                    title: Some("v2".to_owned()),
                }]
        )),
        "the re-registered provider answers: {third:?}"
    );
}

#[test]
fn a_query_without_a_provider_sends_no_reply() {
    let dir = TempDir::new("tabtitle-absent");
    script(
        &dir,
        "plain.lua",
        &format!("{PORT}\nprint('no provider here')"),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 1, &[(0, "x")]);
    let all = events_until_quiet(&host);
    assert!(
        !all.iter()
            .any(|event| matches!(event, HostEvent::TabTitles { .. })),
        "no provider, no reply — the asking side keeps its priors: {all:?}"
    );
    assert!(
        !all.iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
        "the sync reports the seat honestly absent: {all:?}"
    );
}
