use super::*;

use crate::band::ChipSeat;
// --- the tab rows round trip (tab-rows spec; R2, R3, R7, R11) ---

use dropterm::core::slots::{PanelChip, PanelItem, PanelRow, Span};

/// One tab's content as the record holds it (tab-rows spec): what
/// the tab rows source answered, `None` for the app's own tab.
fn tab_content(
    cx: &gpui::TestAppContext,
    shell: &Entity<Shell>,
    id: TabId,
) -> Option<dropterm::core::tabs::TabContent> {
    cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.content.clone())
    })
}

/// The fixture's filled content: a chip, then the tab's name.
fn filled_content(name: &str) -> dropterm::core::tabs::TabContent {
    dropterm::core::tabs::TabContent {
        class: None,
        wrap: false,
        rows: Some(vec![
            PanelItem::Chip(PanelChip {
                chip: "host".to_owned(),
                text: Some("⇄".to_owned()),
                spans: None,
                badge: None,
                tip: None,
                class: None,
                copy: None,
                action: None,
            }),
            PanelItem::Row(PanelRow {
                spans: vec![Span {
                    text: name.to_owned(),
                    class: None,
                    id: None,
                    style: Vec::new(),
                }],
                id: None,
                class: None,
                style: Vec::new(),
            }),
        ]),
    }
}

/// How many asks each seat of the tab rows fixture has had, as its
/// handler wrote them to the `asks` channel, each line naming the
/// seat and the size of the list it received.
fn tab_rows_asks(shell: &Shell, seat: &str) -> usize {
    output_lines(shell, "rows", "asks")
        .unwrap_or_default()
        .iter()
        .filter(|line| line.starts_with(seat))
        .count()
}

/// A Shell over one tab rows source on a real host (tab-rows
/// spec). The source fills a tab whose report starts `ssh ` (a
/// chip and its name), asks `wrap` for a tab whose name is long,
/// and leaves every other tab the app's own. It also takes the
/// badge seat, and each seat's handler writes one line to the
/// `asks` channel per ask; every load writes one to `loads`. Three
/// tabs stand when it returns, in order: the plain one (no
/// report), `ssh web-prod`, and one named by hand with more than
/// twenty-four letters.
fn shell_over_a_tab_rows_source(
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, ScratchDir, [TabId; 3]) {
    let dir = ScratchDir::new("tabrows");
    std::fs::create_dir_all(dir.0.join("plugins").join("rows")).expect("plugin dir");
    std::fs::write(
            dir.0.join("plugins").join("rows").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.output('loads'):line('loaded')\n\
             d.tab_rows(function(tabs)\n\
               d.output('asks'):line('rows ' .. #tabs)\n\
               local out = {}\n\
               for _, tab in ipairs(tabs) do\n\
                 if tab.title:match('^ssh ') then\n\
                   out[tab.id] = { rows = { { chip = 'host', text = '⇄' }, { text = tab.name } } }\n\
                 elseif #tab.name > 24 then\n\
                   out[tab.id] = { wrap = true }\n\
                 end\n\
               end\n\
               return out\n\
             end)\n\
             d.tab_chips(function(tabs)\n\
               d.output('asks'):line('chips ' .. #tabs)\n\
               return {}\n\
             end)",
        )
        .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let tabs = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let plain = shell.tabs.spawn(false);
            let remote = shell.tabs.spawn(false);
            let lengthy = shell.tabs.spawn(false);
            assert!(
                shell
                    .tabs
                    .sync_title(remote, Some("ssh web-prod".to_owned()), None)
            );
            assert!(
                shell
                    .tabs
                    .commit_rename(lengthy, "a name with more than twenty-four letters in it")
            );
            Shell::sync_tab_titles(shell, cx);
            [plain, remote, lengthy]
        })
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, tabs[1]).is_some(),
        "the source's arrival asks every tab and its answers land",
    );
    (shell, dir, tabs)
}

/// The tab rows round trip (tab-rows spec): the pump's startup
/// mark wakes the host, its load delivers the source, the arrival
/// asks every tab, and the answer lands on the tabs it names
/// alone: the `ssh` tab is filled with its chip and its name, the
/// long-named tab takes its wrap choice, and the plain tab is the
/// app's own.
#[gpui::test]
fn the_tab_rows_round_trip_fills_the_named_tab_and_leaves_the_other(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [plain, remote, lengthy]) = shell_over_a_tab_rows_source(cx);
    assert_eq!(
        tab_content(cx, &shell, remote),
        Some(filled_content("Terminal 2")),
        "the named tab's record holds its content, the name it was asked with"
    );
    assert_eq!(
        tab_content(cx, &shell, lengthy),
        Some(dropterm::core::tabs::TabContent {
            class: None,
            wrap: true,
            rows: None,
        }),
        "the long-named tab takes its wrap choice and replaces nothing"
    );
    assert_eq!(
        tab_content(cx, &shell, plain),
        None,
        "a tab the answer leaves out holds none"
    );
}

/// A reload that registers the seat again is no arrival (R11):
/// nothing is cleared and nothing is asked. A reload that ends with
/// no source returns every tab to the app's own.
#[gpui::test]
fn a_reload_into_no_tab_rows_source_returns_every_tab_to_the_app_s_own(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, dir, [_plain, remote, lengthy]) = shell_over_a_tab_rows_source(cx);
    let script = dir.0.join("plugins").join("rows").join("plugin.lua");
    let loads = |shell: &Shell| output_lines(shell, "rows", "loads").map(|lines| lines.len());
    // The same script again: the generation is rebuilt and the
    // seat registered afresh, and the standing content stays.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Reload);
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| loads(shell.read(cx)).is_some_and(|count| count >= 2)),
        "the reload loads the script again",
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            (tab_rows_asks(shell, "rows"), tab_rows_asks(shell, "chips")),
            (1, 1),
            "a re-registered seat is no arrival: nobody is asked again"
        );
    });
    assert_eq!(
        tab_content(cx, &shell, remote),
        Some(filled_content("Terminal 2")),
        "the standing content stays across the reload"
    );
    assert!(
        tab_content(cx, &shell, lengthy).is_some(),
        "and so does the wrap choice"
    );
    // The edit drops the registration whole: a reload into a
    // script with no source clears every tab.
    std::fs::write(
        script,
        "local d = require('dropterm')\nd.output('loads'):line('no source')",
    )
    .expect("the sourceless script writes");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Reload);
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, remote).is_none() && tab_content(cx, &shell, lengthy).is_none(),
        "a reload into no tab rows source returns every tab to the app's own",
    );
}

/// A rename re-asks the tab rows source alone (R7): the tab's name
/// is ask material for that seat, and the badge seat, which never
/// sees the name, is not asked again.
#[gpui::test]
fn a_rename_re_asks_the_tab_rows_source_alone(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, remote, _lengthy]) = shell_over_a_tab_rows_source(cx);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            (tab_rows_asks(shell, "rows"), tab_rows_asks(shell, "chips")),
            (1, 1),
            "each seat is asked once on its arrival"
        );
    });
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.commit_rename(remote, "work"));
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, remote) == Some(filled_content("work")),
        "the rename re-asks the source, and the new name lands in its answer",
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            (tab_rows_asks(shell, "rows"), tab_rows_asks(shell, "chips")),
            (2, 1),
            "one more tab rows ask, and no new badge ask"
        );
    });
}

/// Every ask carries the whole tab list (tab-rows spec, R7), as the
/// badge seat's does: the source answers over every tab each time,
/// so a plugin that looks across tabs still sees them all after a
/// rename.
#[gpui::test]
fn a_rename_re_asks_the_tab_rows_source_over_the_whole_list(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, remote, _lengthy]) = shell_over_a_tab_rows_source(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.commit_rename(remote, "work"));
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, remote) == Some(filled_content("work")),
        "the rename re-asks the source, and the new name lands in its answer",
    );
    cx.update(|cx| {
        let lines = output_lines(shell.read(cx), "rows", "asks").expect("the asks stand");
        let rows_asks: Vec<&str> = lines
            .iter()
            .map(String::as_str)
            .filter(|line| line.starts_with("rows "))
            .collect();
        assert_eq!(
            rows_asks,
            ["rows 3", "rows 3"],
            "every ask carries the whole tab list: {lines:?}"
        );
    });
}

/// A filled tab paints through the shell (tab-rows spec): the
/// record's content lays inside its row, its chip through the
/// band's own chip painter, and the row lays no label.
#[gpui::test]
fn a_filled_tab_paints_through_the_shell(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, _remote, _lengthy]) = shell_over_a_tab_rows_source(cx);
    let mut visual = draw_band_probe(&shell, None, cx);
    let chip = visual
        .debug_bounds("tab-chip-1-host")
        .expect("the filled tab lays its chip");
    let row = visual.debug_bounds("tab-row-1").expect("the row lays");
    assert!(
        row.origin.x <= chip.origin.x
            && chip.origin.x + chip.size.width <= row.origin.x + row.size.width,
        "the chip lays inside its row: {chip:?} in {row:?}"
    );
    assert!(
        visual.debug_bounds("tab-text-1-0").is_some(),
        "and its text row lays"
    );
    assert!(
        visual.debug_bounds("tab-label-1").is_none(),
        "and the row lays no label"
    );
    assert!(
        visual.debug_bounds("tab-label-0").is_some(),
        "while a tab the source left out keeps its own"
    );
}

/// The close glyph still closes a replaced tab (TR5): the row's
/// frame is the app's, whatever the tab shows inside it.
#[gpui::test]
fn the_close_glyph_still_closes_a_replaced_tab(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, _remote, _lengthy]) = shell_over_a_tab_rows_source(cx);
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("tab-chip-1-host").is_some(),
        "the tab is replaced: its chip lays"
    );
    click_selector(&mut visual, "tab-close-1");
    cx.update(|cx| {
        assert_eq!(shell.read(cx).tabs.records().len(), 2, "one tab fewer");
    });
}

/// A tab asked to wrap lays the lines the row has room for (TR12,
/// R12): one line in the default strip, and two once the strip is
/// dragged tall enough, the app's own title and a filled tab's text
/// row alike. Each height is read against a short label's line,
/// never a pixel count.
#[gpui::test]
fn a_wrapped_title_lays_the_lines_the_row_has_room_for(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("tabrows-wrap");
    std::fs::create_dir_all(dir.0.join("plugins").join("rows")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("rows").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.tab_rows(function(tabs)\n\
               local out = {}\n\
               for _, tab in ipairs(tabs) do\n\
                 if tab.title:match('^ssh ') then\n\
                   out[tab.id] = { wrap = true, rows = { { text = tab.name } } }\n\
                 elseif #tab.name > 24 then\n\
                   out[tab.id] = { wrap = true }\n\
                 end\n\
               end\n\
               return out\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let [wrapping, filled] = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let wrapping = shell.tabs.spawn(false);
            let filled = shell.tabs.spawn(false);
            let _plain = shell.tabs.spawn(false);
            let long = "a name with more than twenty-four letters in it";
            assert!(shell.tabs.commit_rename(wrapping, long));
            assert!(shell.tabs.commit_rename(filled, long));
            assert!(
                shell
                    .tabs
                    .sync_title(filled, Some("ssh box".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
            [wrapping, filled]
        })
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, wrapping).is_some() && tab_content(cx, &shell, filled).is_some(),
        "the source's wrap choice lands on both tabs",
    );
    for (band, lines) in [(48., 1.), (70., 2.)] {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| shell.band_resized(SHELL_BAND_ID, band, cx));
        });
        let mut visual = draw_band_probe(&shell, None, cx);
        let short = visual
            .debug_bounds("tab-label-2")
            .expect("the short tab's label lays")
            .size
            .height;
        let title = visual
            .debug_bounds("tab-label-0")
            .expect("the wrapping tab's label lays")
            .size
            .height;
        let text = visual
            .debug_bounds("tab-text-1-0")
            .expect("the filled tab's text row lays")
            .size
            .height;
        assert_eq!(
            (title, text),
            (short * lines, short * lines),
            "a {band}px strip gives a wrapping tab {lines} line(s), its own title or its text row alike: {title:?} and {text:?} against one of {short:?}"
        );
    }
}

// --- a tab chip's click (tab-rows spec; R5, R6, TR15) ---

/// A Shell over one tab rows source whose filled tab wears three
/// buttons (tab-rows spec): `run`, which reports its press to the
/// plugin; `copy`; and `jump`, the one host word. The filled tab is
/// the first tab (`ssh act`); the second is the plain, active one.
/// The plugin echoes every `slot-event` it sees into `saw`.
fn shell_over_tab_chip_actions(
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, ScratchDir, [TabId; 2]) {
    let dir = ScratchDir::new("tabrows-chips");
    std::fs::create_dir_all(dir.0.join("plugins").join("rows")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("rows").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('slot-event', function(p)\n\
               d.output('saw'):line(p.surface .. ' ' .. p.element_id .. ' ' .. tostring(p.slot))\n\
             end)\n\
             d.tab_rows(function(tabs)\n\
               local out = {}\n\
               for _, tab in ipairs(tabs) do\n\
                 if tab.title:match('^ssh ') then\n\
                   out[tab.id] = { rows = {\n\
                     { chip = 'run', text = '▶' },\n\
                     { chip = 'copy', text = '⧉', copy = 'copied from a tab' },\n\
                     { chip = 'jump', text = '↓', action = 'scroll_to_bottom' },\n\
                   } }\n\
                 end\n\
               end\n\
               return out\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let tabs = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let filled = shell.tabs.spawn(false);
            let plain = shell.tabs.spawn(false);
            assert!(
                shell
                    .tabs
                    .sync_title(filled, Some("ssh act".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
            [filled, plain]
        })
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, tabs[0]).is_some(),
        "the source's answer lands on the filled tab",
    );
    (shell, dir, tabs)
}

/// A press on a tab chip selects no tab and reaches the plugin
/// (tab-rows spec, R5, R6): the chip stops the row's own press, and
/// the click lands as `chip:press` naming the tab.
#[gpui::test]
fn a_press_on_a_tab_chip_selects_no_tab_and_reaches_the_plugin(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_filled, plain]) = shell_over_tab_chip_actions(cx);
    cx.update(|cx| {
        assert_eq!(
            shell.read(cx).tabs.active_id(),
            Some(plain),
            "the plain tab is the active one"
        );
    });
    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "tab-chip-0-run");
    cx.update(|cx| {
        assert_eq!(
            shell.read(cx).tabs.active_id(),
            Some(plain),
            "the press selects no tab"
        );
    });
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| output_lines(shell.read(cx), "rows", "saw").is_some()),
        "the plugin's handler saw the press",
    );
    cx.update(|cx| {
        assert_eq!(
            output_lines(shell.read(cx), "rows", "saw"),
            Some(vec!["tab run 0".to_owned()]),
            "the event names the tab surface and the tab's id"
        );
    });
}

/// A `copy` chip in a tab copies its value and flashes (tab-rows
/// spec, R6): the clipboard holds the value, the flash names the
/// tab's chip, and nothing reached Lua.
#[gpui::test]
fn a_copy_chip_in_a_tab_copies_and_flashes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, tabs) = shell_over_tab_chip_actions(cx);
    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "tab-chip-0-copy");
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard())
            .and_then(|copied| copied.text()),
        Some("copied from a tab".to_owned()),
        "the chip wrote its value"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell
                .chip_copied
                .as_ref()
                .map(|(key, _)| (key.seat.clone(), key.chip.clone())),
            Some((ChipSeat::Tab(tabs[0].0), "copy".to_owned())),
            "the tab's chip flashes"
        );
        assert_eq!(
            output_lines(shell, "rows", "saw"),
            None,
            "nothing reached Lua"
        );
    });
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("tab-chip-0-copy").is_some(),
        "the flashing chip still lays"
    );
}

/// A tab chip's `action` scrolls its own tab to the bottom, active
/// or not, and keeps a background tab's missed-activity mark
/// (tab-rows spec, R6; TR15): the jump is not a look at the tab.
#[gpui::test]
fn a_tab_chip_s_action_scrolls_its_own_tab_to_bottom_and_keeps_its_mark(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _dir, tabs @ [_filled, _plain]) = shell_over_tab_chip_actions(cx);
    // Two live panes, one per tab. The panes are real I/O, a PTY
    // and the engine's threads, so the boot owes gpui's
    // `allow_parking`.
    cx.update(|cx| cx.background_executor().allow_parking());
    let config = cx.update(|cx| shell.read(cx).config.clone());
    let engines: Vec<Arc<Mutex<dropterm::core::terminal::Terminal>>> = tabs
        .iter()
        .map(|tab| {
            let (engine, pane) = cx.update(|cx| {
                let request = view::PaneRequest::for_command(
                    &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
                    None,
                    &config,
                    &[],
                );
                view::boot_pane(cx, &config, request, None, *tab, None).expect("the pane boots")
            });
            cx.update(|cx| {
                shell.update(cx, |shell, _| {
                    shell.panes.insert(*tab, pane);
                });
            });
            engine
        })
        .collect();
    let engine = |tab: usize| engines[tab].clone();
    // Both shells print more lines than a pane shows, then both
    // viewports scroll to the top of what they printed.
    for pane in &engines {
        pane.lock()
            .expect("engine lock")
            .input_no_scroll(b"printf 'line %s\\n' $(seq 1 120)\n".to_vec());
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while engines
        .iter()
        .any(|pane| pane.lock().expect("engine lock").scrollbar().is_none())
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    for pane in &engines {
        assert!(
            pane.lock().expect("engine lock").scrollbar().is_some(),
            "the shell printed its lines"
        );
        pane.lock()
            .expect("engine lock")
            .scroll(dropterm::core::terminal::TerminalScroll::Top);
    }
    let scrolled: Vec<u16> = engines
        .iter()
        .map(|pane| pane.lock().expect("engine lock").scrolled_back_lines())
        .collect();
    assert!(
        scrolled.iter().all(|lines| *lines > 0),
        "both viewports stand scrolled back: {scrolled:?}"
    );
    engine(0)
        .lock()
        .expect("engine lock")
        .note_missed_activity();

    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "tab-chip-0-jump");

    assert_eq!(
        engine(0).lock().expect("engine lock").scrolled_back_lines(),
        0,
        "the chip's own tab, not the active one, is at the bottom"
    );
    assert_eq!(
        engine(1).lock().expect("engine lock").scrolled_back_lines(),
        scrolled[1],
        "the active tab's viewport is where it was"
    );
    assert!(
        engine(0).lock().expect("engine lock").missed_activity(),
        "and the background tab keeps its mark"
    );
}
