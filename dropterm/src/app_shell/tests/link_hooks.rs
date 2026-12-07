use super::*;
// --- link-hooks task 6: the palette row by id, and the verdict seat ---

/// The drain has no window and the run needs one, so
/// `run_palette_row` parks and the render's window point applies
/// it (link-hooks task 6): the test calls the same
/// `mount_pending_dialog` point with a real window. The registry
/// row routes through the palette's own landing — the chips band's
/// toggle flips, and a second run flips it back, the two calls one
/// landing.
#[gpui::test]
fn run_palette_row_routes_a_registry_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-registry", 1);
    let run_and_read = |cx: &mut gpui::TestAppContext| -> bool {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                let tab = shell.tabs.active_id().expect("a tab stands");
                shell.run_palette_row(tab, "toggle_panel_rail", &[], cx);
            });
        });
        let window = cx
            .update(|cx| {
                cx.open_window(
                    gpui::WindowOptions {
                        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                            origin: gpui::Point::default(),
                            size: gpui::size(px(1000.), px(800.)),
                        })),
                        ..Default::default()
                    },
                    |window, cx| {
                        shell.update(cx, |shell, cx| shell.mount_pending_dialog(window, cx));
                        shell.clone()
                    },
                )
                .expect("the window opens")
            })
            .into();
        let mut visual = gpui::VisualTestContext::from_window(window, cx);
        draw_a_frame(&mut visual);
        close_probe(visual);
        cx.update(|cx| shell.read(cx).config.panel_rail_enabled)
    };
    let first = run_and_read(cx);
    let second = run_and_read(cx);
    assert_ne!(
        first, second,
        "the registry row ran through the palette's own landing: the toggle flipped"
    );
    assert!(
        cx.update(|cx| shell.read(cx).pending_row_run.is_none()),
        "the parked run is spent at the window point"
    );
}

/// A settings row opens the drawer at the named page: the
/// application point runs the palette's own `OpenSettings` route,
/// whose defer lands in the same effect cycle.
#[gpui::test]
fn run_palette_row_routes_a_settings_page(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-settings", 1);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let tab = shell.tabs.active_id().expect("a tab stands");
            shell.run_palette_row(tab, "settings:keybindings", &[], cx);
        });
    });
    let window = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    shell.update(cx, |shell, cx| shell.mount_pending_dialog(window, cx));
                    shell.clone()
                },
            )
            .expect("the window opens")
        })
        .into();
    let mut visual = gpui::VisualTestContext::from_window(window, cx);
    draw_a_frame(&mut visual);
    close_probe(visual);
    let (open, page) = cx.update(|cx| {
        let shell = shell.read(cx);
        (shell.settings.open, shell.settings.page)
    });
    assert!(open, "the render ran the row: the drawer stands");
    assert_eq!(
        page,
        dropterm::core::settings::SettingsPage::Keybindings,
        "at the row's own page"
    );
}

/// A tab row activates the row's tab: `go-to-tab:2` puts the
/// second tab forward.
#[gpui::test]
fn run_palette_row_routes_a_tab_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-tab", 2);
    let first = cx.update(|cx| shell.read(cx).tabs.records()[0].id);
    let second = cx.update(|cx| shell.read(cx).tabs.records()[1].id);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.select(first);
            assert_eq!(
                shell.tabs.active_id(),
                Some(first),
                "the first tab stands active"
            );
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let tab = shell.tabs.active_id().expect("a tab stands");
            shell.run_palette_row(tab, "go-to-tab:2", &[], cx);
        });
    });
    let window = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    shell.update(cx, |shell, cx| shell.mount_pending_dialog(window, cx));
                    shell.clone()
                },
            )
            .expect("the window opens")
        })
        .into();
    let mut visual = gpui::VisualTestContext::from_window(window, cx);
    draw_a_frame(&mut visual);
    close_probe(visual);
    let active = cx.update(|cx| shell.read(cx).tabs.active_id());
    assert_eq!(
        active,
        Some(second),
        "the tab row ran: the second tab is forward"
    );
    assert_ne!(active, Some(first), "the first tab stepped back");
}

/// The row runs on the tab it was given, not the active one: the
/// tab-menu pick's precedent. `close-others` keyed on the second
/// tab sweeps the active first tab away and leaves the named one
/// standing — the active tab would have survived the other way.
#[gpui::test]
fn run_palette_row_routes_on_the_named_tab_not_the_active_one(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-named-tab", 2);
    let (first, second) = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let first = shell.tabs.records()[0].id;
            let second = shell.tabs.records()[1].id;
            shell.tabs.select(first);
            (first, second)
        })
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            assert_eq!(
                shell.tabs.active_id(),
                Some(first),
                "the first tab stands active"
            );
            shell.run_palette_row(second, "close-others", &[], cx);
        });
    });
    let window = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    shell.update(cx, |shell, cx| shell.mount_pending_dialog(window, cx));
                    shell.clone()
                },
            )
            .expect("the window opens")
        })
        .into();
    let mut visual = gpui::VisualTestContext::from_window(window, cx);
    draw_a_frame(&mut visual);
    close_probe(visual);
    let records = cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .map(|tab| tab.id)
            .collect::<Vec<_>>()
    });
    assert_eq!(
        records,
        vec![second],
        "close-others ran on the named tab: the active first tab died, the named one stands"
    );
    assert_ne!(first, second, "the sweep's target and the survivor differ");
}

/// No row with that id: the verdict names it, one seat, and
/// nothing is parked — nothing runs.
#[gpui::test]
fn run_palette_row_names_an_unknown_id_in_the_verdict(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-unknown", 1);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let tab = shell.tabs.active_id().expect("a tab stands");
            shell.run_palette_row(tab, "no-such-row", &[], cx);
        });
    });
    let (text, until) = cx
        .update(|cx| shell.read(cx).link_verdict.clone())
        .expect("the verdict stands");
    assert_eq!(
        text, "There is no action named no-such-row",
        "the verdict names the row"
    );
    assert!(
        until > Instant::now(),
        "the verdict carries its full window"
    );
    assert!(
        cx.update(|cx| shell.read(cx).pending_row_run.is_none()),
        "nothing is sent: no row, no run"
    );
}

/// The verdict chip is the shell's own (link-hooks task 6): it
/// stands on the chips band behind the refusal chip and before the
/// plugin chips, and one refresh past its window retires it.
#[gpui::test]
fn a_verdict_chip_shows_and_retires_after_the_flash(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.paste_refusal = Some((
                dropterm::core::status::PasteRefusal::OverCap,
                Instant::now() + STATUS_REFUSAL_FLASH,
            ));
            shell.show_link_verdict("There is no action named ghost");
        });
    });
    assert_eq!(
        cx.update(|cx| {
            standing_bands(shell.read(cx), Edge::Top)
                .into_iter()
                .map(|(id, _, _)| id)
                .collect::<Vec<_>>()
        }),
        ["chips"],
        "the verdict alone would stand the band"
    );
    let mut visual = draw_band_probe(&shell, Some(2000.0), cx);
    let refusal = visual
        .debug_bounds("band-chip-shell-refusal")
        .expect("the refusal chip paints");
    let verdict = visual
        .debug_bounds("band-chip-shell-link-verdict")
        .expect("the verdict chip paints");
    let first = visual
        .debug_bounds("band-chip-chips-cwd")
        .expect("the first plugin chip");
    assert!(
        refusal.origin.x + refusal.size.width <= verdict.origin.x
            && verdict.origin.x + verdict.size.width <= first.origin.x,
        "the refusal leads, the verdict follows it, the plugin chips last:
             {refusal:?} {verdict:?} {first:?}"
    );
    // The window passes: one refresh retires the verdict, and the
    // refusal chip stays.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            if let Some((_, until)) = shell.link_verdict.as_mut() {
                *until = Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .expect("a second ago stands");
            }
        });
    });
    cx.update(|cx| shell.update(cx, Shell::refresh_status_band));
    draw_a_frame(&mut visual);
    assert!(
        visual
            .debug_bounds("band-chip-shell-link-verdict")
            .is_none(),
        "past its window the verdict chip is gone"
    );
    assert!(
        visual.debug_bounds("band-chip-shell-refusal").is_some(),
        "and the refusal chip stays"
    );
    close_probe(visual);
}

/// A newer verdict replaces the older: one seat, the newer text,
/// its own full window.
#[gpui::test]
fn a_newer_verdict_replaces_the_older(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "verdict-newer", 1);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.show_link_verdict("first");
            shell.show_link_verdict("second");
        });
    });
    let verdict = cx.update(|cx| shell.read(cx).link_verdict.clone());
    assert_eq!(
        verdict.as_ref().map(|(text, _)| text.as_str()),
        Some("second"),
        "the newer verdict replaced the older: {verdict:?}"
    );
    assert!(
        verdict.is_some_and(|(_, until)| until > Instant::now()),
        "the newer verdict carries its own full window"
    );
}

// --- link-hooks task 7: the drain of the three calls ---

/// The opener's recording double: every address it is handed, in
/// order, and every open a success. The link-open settles borrow it.
pub(super) fn recording_opener() -> (OpenUrlOpener, std::rc::Rc<std::cell::RefCell<Vec<String>>>) {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let for_closure = std::rc::Rc::clone(&seen);
    let opener: OpenUrlOpener = std::rc::Rc::new(move |address: &str| {
        for_closure.borrow_mut().push(address.to_owned());
        Ok(())
    });
    (opener, seen)
}

/// The opener's refusing double: it records the hand too, then
/// refuses — the refusal's own trace, the funnel's absence the
/// test reads beside it.
pub(super) fn refusing_opener(
    reason: &'static str,
) -> (OpenUrlOpener, std::rc::Rc<std::cell::RefCell<Vec<String>>>) {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let for_closure = std::rc::Rc::clone(&seen);
    let opener: OpenUrlOpener = std::rc::Rc::new(move |address: &str| {
        for_closure.borrow_mut().push(address.to_owned());
        Err(reason.to_owned())
    });
    (opener, seen)
}

/// One plugin whose commands make the three calls, the fixture
/// every drain test dispatches through.
fn three_calls_fixture(dir: &ScratchDir) {
    let plugin = dir.0.join("plugins").join("calls");
    std::fs::create_dir_all(&plugin).expect("plugin dir");
    std::fs::write(
            plugin.join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.command('land', 'Land', function() d.open_url('https://example.org/land', { hide = true }) end)\n\
             d.command('stay', 'Stay', function() d.open_url('https://example.org/stay') end)\n\
             d.command('away', 'Away', function() d.hide() end)\n\
             d.command('rerun', 'Rerun', function() d.run('close-others') end)",
        )
        .expect("fixture script");
}

/// Dispatch one of the fixture's commands on the tab given and
/// drain until `seen` holds, the lua-host tests' wait rule: no
/// silence heuristic, the deadline bounds the loop. Whether it
/// ever held is the caller's first assert — a timed-out wait is a
/// red, never a vacuous pass.
fn run_and_drain_until(
    shell: &Entity<Shell>,
    name: &str,
    tab: u32,
    cx: &mut gpui::TestAppContext,
    seen: impl Fn(&Shell) -> bool,
) -> bool {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::RunCommand {
                    name: name.to_owned(),
                    tab,
                });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let done = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                seen(shell)
            })
        });
        if done || Instant::now() >= deadline {
            return done;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The `open_url` request's landing (link-hooks task 7): the
/// opener seam runs with the address, and a landed open with
/// `hide` set rides the images panel's own funnel — the Hide
/// signal the tick decides.
#[gpui::test]
fn an_open_url_event_opens_through_the_opener_and_lands_when_hide_is_set(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-open-land");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    let (opener, seen) = recording_opener();
    cx.update(|cx| shell.update(cx, |shell, _| shell.open_url_opener = opener));
    run_and_drain_until(&shell, "land", 3, cx, |_shell| !seen.borrow().is_empty());
    assert_eq!(
        seen.borrow().as_slice(),
        ["https://example.org/land"],
        "the opener ran once, with the address verbatim"
    );
    assert!(
        matches!(
            cx.update(|cx| shell.read(cx).pane_signals.try_recv()),
            Ok(view::PaneSignal::Hide)
        ),
        "the landed open hides: the funnel's signal stands"
    );
}

/// Without `hide` the open lands and the terminal stays: the
/// opener ran, no hide signal follows.
#[gpui::test]
fn an_open_url_event_without_hide_opens_and_stays(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-open-stay");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    let (opener, seen) = recording_opener();
    cx.update(|cx| shell.update(cx, |shell, _| shell.open_url_opener = opener));
    run_and_drain_until(&shell, "stay", 3, cx, |_shell| !seen.borrow().is_empty());
    assert_eq!(
        seen.borrow().as_slice(),
        ["https://example.org/stay"],
        "the opener ran once"
    );
    assert!(
        cx.update(|cx| shell.read(cx).pane_signals.try_recv())
            .is_err(),
        "no hide rides a quiet open"
    );
}

/// A refused open costs the funnel nothing: the opener was asked,
/// refused, and no hide follows — the one `dropterm:` line naming
/// the address and the error is the drain's own println, pinned
/// at the source below.
#[gpui::test]
fn a_refused_open_url_costs_one_line(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-open-refused");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    let (opener, seen) = refusing_opener("no handler for this kind");
    cx.update(|cx| shell.update(cx, |shell, _| shell.open_url_opener = opener));
    run_and_drain_until(&shell, "stay", 3, cx, |_shell| !seen.borrow().is_empty());
    assert_eq!(seen.borrow().len(), 1, "the opener was asked once");
    assert!(
        cx.update(|cx| shell.read(cx).pane_signals.try_recv())
            .is_err(),
        "a refused open lands nothing: no hide follows"
    );
    // The refusal's line, pinned at the source: the drain names
    // the address and the error in one `dropterm:` line.
    let production = module_text();
    let arm = production
        .split("HostEvent::OpenUrl { url, hide } =>")
        .nth(1)
        .expect("the drain's open_url arm")
        .split("HostEvent::Hide")
        .next()
        .expect("the arm's body");
    assert!(
        arm.contains("open_url refused '{url}': {err}"),
        "the refusal names the address and the error in one line: {arm}"
    );
}

/// The `hide` request rides the hide funnel the user's own hide
/// takes: one Hide signal on the wire the tick decides.
#[gpui::test]
fn a_hide_event_rides_the_hide_funnel(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-hide");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    let landed = run_and_drain_until(&shell, "away", 3, cx, |shell| {
        shell.pane_signals.try_recv().is_ok()
    });
    assert!(landed, "the hide landed on the wire");
    // The loop consumed the one signal to see it: the wire held
    // exactly the hide, and nothing queues behind it.
    assert!(
        cx.update(|cx| shell.read(cx).pane_signals.try_recv())
            .is_err(),
        "one hide alone"
    );
}

/// The `run` request's landing: the row runs by id on the event's
/// own tab — the ask parks at the drain and lands at the render's
/// window point, `run_palette_row`'s one road.
#[gpui::test]
fn a_run_row_event_runs_the_row_on_its_tab(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-run-row");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    run_and_drain_until(&shell, "rerun", 7, cx, |shell| {
        shell.pending_row_run.is_some()
    });
    let parked = cx.update(|cx| shell.read(cx).pending_row_run.clone());
    let (tab, command) = parked.expect("the row run parked");
    assert_eq!(tab, TabId(7), "the event's own tab, the dispatch's ctx");
    assert_eq!(
        command.id, "close-others",
        "the row found in the live catalog by id"
    );
}

/// The old status band's selector stands in no source file
/// (panel-bands ruling 2). A real frame needs a live pane, so the
/// painted half of the clause is a walk row.
#[test]
fn no_status_band_selector_stands_in_the_source() {
    fn visit(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("the source dir reads") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                visit(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && std::fs::read_to_string(&path)
                    .expect("a source file reads")
                    .contains("\"status-band\"")
            {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    visit(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(
        found.is_empty(),
        "the old status band's selector stands in: {found:?}"
    );
}

/// The tab-title round trip, end to end over the real host
/// (panel-bands ruling 33 and ruling 14): out of the box no
/// program renames a tab; the pump's startup mark wakes the host,
/// its load delivers the provider, the provider's arrival asks
/// every tab once, and the answers land on the records. No mode
/// is set anywhere: there is none.
#[gpui::test]
fn the_tab_title_round_trip_lands_script_answers_on_the_records(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("tabtitles");
    std::fs::create_dir_all(dir.0.join("plugins").join("titles")).expect("plugin dir");
    // The spec's own success criterion as the fixture: an OSC
    // title shows through the provider, an empty one reads 'shell'.
    std::fs::write(
        dir.0.join("plugins").join("titles").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.tab_title(function(p)\n\
               return (p.title ~= '' and p.title) or 'shell'\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    // Two tab records (the paneless floor carries no panes; the
    // records and the drain are the session's own), the second
    // carrying an OSC report landed through the poll's own write
    // path.
    let (first, second) = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let first = shell.tabs.spawn(false);
            let second = shell.tabs.spawn(false);
            assert!(
                shell
                    .tabs
                    .sync_title(second, Some("vim main.rs".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
            (first, second)
        })
    });
    let title_of = |id: TabId| {
        cx.update(|cx| {
            shell
                .read(cx)
                .tabs
                .records()
                .iter()
                .find(|tab| tab.id == id)
                .map(|tab| (tab.title.clone(), tab.script_title.clone()))
        })
    };
    // No provider is known: nobody is asked, and the tab whose
    // shell reported a title still reads `Terminal N`.
    assert_eq!(
        title_of(second),
        Some(("Terminal 2".to_owned(), None)),
        "out of the box no program renames a tab"
    );
    assert_eq!(title_of(first), Some(("Terminal 1".to_owned(), None)));

    // The pump's startup mark is the host's first work item
    // (panel-bands decision 11): its load delivers the provider
    // sync, whose arrival asks both tabs in one batched dispatch.
    cx.update(|cx| shell.update(cx, Shell::pump));
    let deadline = Instant::now() + Duration::from_secs(5);
    let answered = loop {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                Shell::sync_tab_titles(shell, cx);
            });
        });
        let landed = title_of(first).is_some_and(|(_, answer)| answer.is_some())
            && title_of(second).is_some_and(|(_, answer)| answer.is_some());
        if landed || Instant::now() >= deadline {
            break landed;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(answered, "the arrival asks both tabs and the answers land");
    assert_eq!(
        title_of(first),
        Some(("shell".to_owned(), Some("shell".to_owned()))),
        "the reportless tab renders the provider's fallback, its answer latched"
    );
    assert_eq!(
        title_of(second),
        Some(("vim main.rs".to_owned(), Some("vim main.rs".to_owned()))),
        "the OSC title shows through the provider, its answer latched"
    );
    // The rename stays authoritative against the landed answers:
    // a commit after the answers keeps winning (core-pinned in
    // the unit suite; here the live write path agrees).
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.commit_rename(first, "work"));
        });
    });
    assert_eq!(
        title_of(first).map(|(title, _)| title),
        Some("work".to_owned()),
        "a manual rename after an answer still wins"
    );
}

/// The title ask rows carry each tab's folder and profile name
/// (panel-bands decision 14): a provider reads both in its ctx,
/// and a tab with neither reads nil for both.
#[gpui::test]
fn the_title_ask_rows_carry_each_tab_s_folder_and_profile_name(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("titlerows");
    std::fs::create_dir_all(dir.0.join("plugins").join("rows")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("rows").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.tab_title(function(p)\n\
               return (p.profile or 'none') .. '@' .. (p.cwd or 'none')\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let (plain, profiled) = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let plain = shell.tabs.spawn(false);
            let profiled = shell.tabs.spawn(false);
            assert!(shell.tabs.sync_title(
                profiled,
                None,
                Some(std::path::PathBuf::from("/tmp/rows"))
            ));
            shell
                .tabs
                .note_spawn_facts(profiled, Some("work".to_owned()), false);
            Shell::sync_tab_titles(shell, cx);
            (plain, profiled)
        })
    });
    let title_of = |id: TabId| {
        cx.update(|cx| {
            shell
                .read(cx)
                .tabs
                .records()
                .iter()
                .find(|tab| tab.id == id)
                .map(|tab| (tab.title.clone(), tab.script_title.clone()))
        })
    };
    cx.update(|cx| shell.update(cx, Shell::pump));
    let deadline = Instant::now() + Duration::from_secs(5);
    let answered = loop {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                Shell::sync_tab_titles(shell, cx);
            });
        });
        let landed = title_of(plain).is_some_and(|(_, answer)| answer.is_some())
            && title_of(profiled).is_some_and(|(_, answer)| answer.is_some());
        if landed || Instant::now() >= deadline {
            break landed;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(
        answered,
        "the provider's arrival asks both tabs and the answers land"
    );
    assert_eq!(
        title_of(plain),
        Some(("none@none".to_owned(), Some("none@none".to_owned()))),
        "a plain tab carries neither, and the provider reads nil for both"
    );
    assert_eq!(
        title_of(profiled),
        Some((
            "work@/tmp/rows".to_owned(),
            Some("work@/tmp/rows".to_owned())
        )),
        "the folder and the profile name ride the tab's row"
    );
}

/// The strip's decoration round trip (panel-bands decision 13):
/// the pump's startup mark wakes the host, its load delivers the
/// source, the arrival asks every tab, and the answer lands on the
/// tabs it names alone. No title provider stands: the two seats
/// gate apart. The label is the record's title whatever the source
/// returned.
#[gpui::test]
fn the_tab_chips_round_trip_decorates_the_named_tab_and_never_a_label(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    let decoration = dropterm::core::tabs::TabDecoration {
        badge: Some("remote".to_owned()),
        class: Some("ssh".to_owned()),
        tip: Some("A remote shell".to_owned()),
    };
    assert_eq!(
        tab_state(cx, &shell, remote),
        Some(("Terminal 2".to_owned(), Some(decoration.clone()))),
        "the named tab wears its decoration, and its label is the record's title"
    );
    assert_eq!(
        tab_state(cx, &shell, flips),
        Some(("Terminal 3".to_owned(), Some(decoration.clone()))),
        "a second named tab wears the same"
    );
    assert_eq!(
        tab_state(cx, &shell, plain),
        Some(("Terminal 1".to_owned(), None)),
        "a tab the answer leaves out has none"
    );
}

/// A later answer rewrites what it covers (panel-bands decision 13;
/// tab-chips-compose): a moved report re-asks, a tab the new answer
/// leaves out loses its decoration, and a refused entry clears its
/// tab too — the source sets nothing on it, and no other source
/// stands — while no label moves whatever the source returned.
#[gpui::test]
fn a_later_tab_chips_answer_clears_a_left_out_tab_and_a_refused_entry(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    let decoration = dropterm::core::tabs::TabDecoration {
        badge: Some("remote".to_owned()),
        class: Some("ssh".to_owned()),
        tip: Some("A remote shell".to_owned()),
    };
    assert_eq!(
        tab_state(cx, &shell, flips),
        Some(("Terminal 3".to_owned(), Some(decoration.clone()))),
        "the tab wears its decoration before its entry turns refused"
    );
    // The reports move: one tab stops matching, so the answer
    // leaves it out; the other's entry turns malformed, which is
    // refused.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            assert!(
                shell
                    .tabs
                    .sync_title(remote, Some("vim main.rs".to_owned()), None)
            );
            assert!(
                shell
                    .tabs
                    .sync_title(flips, Some("bad news".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_state(cx, &shell, remote).is_some_and(|(_, decoration)| decoration.is_none()),
        "a moved report re-asks, and the new answer lands",
    );
    assert_eq!(
        tab_state(cx, &shell, remote),
        Some(("Terminal 2".to_owned(), None)),
        "a tab the new answer leaves out loses its decoration"
    );
    assert_eq!(
        tab_state(cx, &shell, flips),
        Some(("Terminal 3".to_owned(), None)),
        "a refused entry clears its tab: the source set nothing on it"
    );
    for (id, title) in [
        (plain, "Terminal 1"),
        (remote, "Terminal 2"),
        (flips, "Terminal 3"),
    ] {
        assert_eq!(
            tab_state(cx, &shell, id).map(|(title, _)| title),
            Some(title.to_owned()),
            "the label is the record's title whatever the source returned"
        );
    }
}

// --- the hover forward (link-hooks Task 4) ---

/// The tagged hit the hover tests carry.
fn a_tagged_hit(url: &str) -> dropterm::core::links::LinkHit {
    dropterm::core::links::LinkHit {
        kind: dropterm::core::links::LinkKind::Tagged,
        url: url.to_owned(),
        text: url.to_owned(),
        path: None,
        line: None,
        col: None,
    }
}

/// Apply one pane signal through the shell's own arm, the way the
/// pump's drain does.
fn apply_hover(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, signal: view::PaneSignal) {
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let mut actions = Vec::new();
            let mut exited = Vec::new();
            shell.apply_pane_signal(signal, cx, &mut actions, &mut exited);
        });
    });
}

/// The host's log lines, drained off the shell's own host with a
/// deadline: the thread works off its own clock.
fn host_log_lines(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut lines = Vec::new();
    while Instant::now() < deadline {
        let more = cx.update(|cx| {
            shell.update(cx, |shell, _| {
                let mut more = Vec::new();
                while let Some(event) = shell.lua_host.try_event() {
                    if let dropterm::core::lua_host::HostEvent::Log(line) = event {
                        more.push(line);
                    }
                }
                more
            })
        });
        let saw_hover = more.iter().any(|line| line.contains("hover saw"));
        lines.extend(more);
        if saw_hover {
            return lines;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    lines
}

#[gpui::test]
fn the_shell_forwards_a_hover_only_when_a_plugin_watches_links(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("link-hover-forward");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    std::fs::create_dir_all(plugins.join("watcher")).expect("plugin dir");
    std::fs::write(
        plugins.join("watcher").join("plugin.json"),
        r#"{ "permissions": ["link-watch"], "activation": ["on_startup"] }"#,
    )
    .expect("fixture manifest");
    std::fs::write(
        plugins.join("watcher").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('link-hover', function(p) print('hover saw', p.url, p.tab) end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(plugins, cx);
    apply_hover(
        &shell,
        cx,
        view::PaneSignal::LinkHover(TabId(3), Some(a_tagged_hit("https://example.org"))),
    );
    let lines = host_log_lines(&shell, cx);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("hover saw\thttps://example.org\t3")),
        "the declarer's handler heard the forwarded hover: {lines:?}"
    );
}

#[gpui::test]
fn a_hover_without_a_watcher_leaves_a_dormant_host_asleep(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("link-hover-dormant");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    // A hit hover, then a leave: neither may wake the host or log.
    apply_hover(
        &shell,
        cx,
        view::PaneSignal::LinkHover(TabId(9), Some(a_tagged_hit("https://example.org"))),
    );
    apply_hover(&shell, cx, view::PaneSignal::LinkHover(TabId(9), None));
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                !shell.lua_host.spawned(),
                "a hover over a no-watcher session spawns nothing"
            );
            assert!(
                shell.lua_host.try_event().is_none(),
                "a hover over a no-watcher session logs nothing"
            );
        });
    });
}

// --- the argument rule in the palette row by id (dropterm-scheme
// spec, criteria 4 to 6) ---
//
// The module is named for the chunk's filter (`just test
// run_palette_row`), which the link-hooks pins above answer too.

/// `run_palette_row` with arguments: an opted-in script row's run
/// goes straight to the host, and anything else answers the refusal.
mod run_palette_row {
    use super::*;

    /// The fixture plugin `deploys`: its `wake` handler opens a
    /// channel named for the event's `n` (the sentinel the pins wait
    /// on), and its one command opens the address its ctx says: what
    /// `args` is, what `args.env` holds, and the tab it ran on.
    fn fixture_script(options: &str) -> String {
        format!(
            "local d = require('dropterm')\n\
             d.on('wake', function(p) d.output('probe-' .. tostring(p.n)) end)\n\
             d.command('deploy', 'Deploy', function(p)\n\
               d.open_url('https://example.org/args-' .. type(p.args) .. '-' .. tostring(p.args and p.args.env) .. '-tab' .. tostring(p.tab))\n\
             end, {options})"
        )
    }

    /// A shell over the fixture with the two tab records, the first
    /// active; its host woken and its rows landed, `deploy` standing
    /// with `flag`.
    fn shell_over_fixture(
        cx: &mut gpui::TestAppContext,
        tag: &str,
        options: &str,
        flag: bool,
    ) -> Entity<Shell> {
        let dir = ScratchDir::new(tag);
        let plugin = dir.0.join("plugins").join("deploys");
        std::fs::create_dir_all(&plugin).expect("plugin dir");
        std::fs::write(plugin.join("plugin.lua"), fixture_script(options)).expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        keep_scratch(dir);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                for _ in 0..2 {
                    shell.tabs.spawn(false);
                }
            });
        });
        cx.update(|cx| wake_host(cx, &shell));
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .script_commands
                    .iter()
                    .any(|row| row.name == "deploy" && row.link_args == flag)
            }),
            "the runtime row lands, its flag {flag}"
        );
        shell
    }

    /// The two tab records' ids in record order: `spawn` activates
    /// the tab it adds, so the second stands active and the first is
    /// the one a run can name without the active tab's help.
    fn tab_ids(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> (TabId, TabId) {
        cx.update(|cx| {
            let shell = shell.read(cx);
            let [first, second] = std::array::from_fn(|index| shell.tabs.records()[index].id);
            assert_eq!(
                shell.tabs.active_id(),
                Some(second),
                "the tab spawned last stands active"
            );
            (first, second)
        })
    }

    /// The tab standing active.
    fn active_tab(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> Option<TabId> {
        cx.update(|cx| shell.read(cx).tabs.active_id())
    }

    /// The verdict standing, if one stands.
    fn verdict(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> Option<String> {
        cx.update(|cx| shell.read(cx).link_verdict.clone())
            .map(|(text, _)| text)
    }

    /// Whether a row run parks for the render's window point.
    fn parked(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> bool {
        cx.update(|cx| shell.read(cx).pending_row_run.is_some())
    }

    /// Queue a wake behind whatever the test just ran and drain until
    /// its channel stands: the host is serial, so everything queued
    /// before it was served.
    fn probe(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>, n: u32) -> bool {
        wake_the_host(shell, cx, n);
        drain_until(cx, shell, |shell| {
            channel_stands(shell, "deploys", &format!("probe-{n}"))
        })
    }

    /// The opener's recording double on the shell: the addresses it
    /// is handed.
    fn record_opens(
        cx: &mut gpui::TestAppContext,
        shell: &Entity<Shell>,
    ) -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
        let (opener, seen) = recording_opener();
        cx.update(|cx| shell.update(cx, |shell, _| shell.open_url_opener = opener));
        seen
    }

    /// Run `id` on `tab` with `args`, the drain's own call.
    fn run_row(
        cx: &mut gpui::TestAppContext,
        shell: &Entity<Shell>,
        tab: TabId,
        id: &str,
        args: &[(&str, &str)],
    ) {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                let args: Vec<(String, String)> = args
                    .iter()
                    .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                    .collect();
                shell.run_palette_row(tab, id, &args, cx);
            });
        });
    }

    /// Apply a parked run the way the render's window point does
    /// (`mount_pending_dialog`, the existing row pins' own rig).
    fn apply_parked(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) {
        let window = cx
            .update(|cx| {
                cx.open_window(
                    gpui::WindowOptions {
                        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                            origin: gpui::Point::default(),
                            size: gpui::size(px(1000.), px(800.)),
                        })),
                        ..Default::default()
                    },
                    |window, cx| {
                        shell.update(cx, |shell, cx| shell.mount_pending_dialog(window, cx));
                        shell.clone()
                    },
                )
                .expect("the window opens")
            })
            .into();
        let mut visual = gpui::VisualTestContext::from_window(window, cx);
        draw_a_frame(&mut visual);
        close_probe(visual);
    }

    /// Criterion 2: an opted-in row run with arguments sends
    /// `RunLinkCommand`, the handler sees them, and no tab is
    /// activated.
    #[gpui::test]
    fn a_query_reaches_an_opted_in_command_s_handler(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_fixture(cx, "row-run-args", "{ link_args = true }", true);
        let seen = record_opens(cx, &shell);
        let (first, second) = tab_ids(cx, &shell);
        run_row(cx, &shell, first, "script/deploy", &[("env", "prod")]);
        assert!(
            drain_until(cx, &shell, |_| !seen.borrow().is_empty()),
            "the handler ran: the run went straight to the host"
        );
        assert_eq!(
            seen.borrow().as_slice(),
            ["https://example.org/args-table-prod-tab0"],
            "the link run's ctx on the named tab: args a table holding the query"
        );
        assert!(
            !parked(cx, &shell),
            "nothing parks: the dispatch needed no window"
        );
        assert_eq!(verdict(cx, &shell), None, "no verdict: the run went on");
        assert_eq!(
            active_tab(cx, &shell),
            Some(second),
            "the named tab is not activated"
        );
    }

    /// Criterion 3: the same run against a row without the flag
    /// shows the refusal and sends nothing.
    #[gpui::test]
    fn a_query_on_a_command_that_opted_out_shows_the_verdict_and_sends_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_fixture(cx, "row-run-opted-out", "{}", false);
        let seen = record_opens(cx, &shell);
        let (_, second) = tab_ids(cx, &shell);
        run_row(cx, &shell, second, "script/deploy", &[("env", "prod")]);
        let (text, until) = cx
            .update(|cx| shell.read(cx).link_verdict.clone())
            .expect("the verdict stands");
        assert_eq!(
            text,
            "This action takes no arguments",
            "the spec's wording, the one constant: {}",
            dropterm::core::links::THIS_ACTION_TAKES_NO_ARGUMENTS
        );
        // The paste refusal's own seat and flash: the same writer.
        let left = until.saturating_duration_since(Instant::now());
        assert!(
            left <= STATUS_REFUSAL_FLASH && left > STATUS_REFUSAL_FLASH / 2,
            "the verdict carries the paste refusal's flash: {left:?}"
        );
        assert!(!parked(cx, &shell), "nothing parks");
        assert!(probe(cx, &shell, 1), "the host served what was queued");
        assert!(
            seen.borrow().is_empty(),
            "the handler never ran: {:?}",
            seen.borrow()
        );
    }

    /// Criterion 4: arguments on a registry row show the refusal and
    /// send nothing: the toggle does not flip.
    #[gpui::test]
    fn a_query_on_a_registry_row_shows_the_verdict_and_sends_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_fixture(cx, "row-run-registry", "{ link_args = true }", true);
        let seen = record_opens(cx, &shell);
        let (first, _) = tab_ids(cx, &shell);
        let before = cx.update(|cx| shell.read(cx).config.panel_rail_enabled);
        run_row(cx, &shell, first, "toggle_panel_rail", &[("env", "prod")]);
        assert_eq!(
            verdict(cx, &shell).as_deref(),
            Some("This action takes no arguments")
        );
        assert!(!parked(cx, &shell), "nothing parks");
        apply_parked(cx, &shell);
        assert_eq!(
            cx.update(|cx| shell.read(cx).config.panel_rail_enabled),
            before,
            "the registry row did not run"
        );
        assert!(probe(cx, &shell, 1));
        assert!(seen.borrow().is_empty());
    }

    /// Criterion 4's other three kinds: a settings page, a scheme and
    /// a tab row each answer the refusal, and none of them runs.
    #[gpui::test]
    fn a_query_on_a_settings_scheme_or_tab_row_shows_the_verdict_and_sends_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_fixture(cx, "row-run-other-rows", "{ link_args = true }", true);
        let (_, second) = tab_ids(cx, &shell);
        let scheme = cx.update(|cx| {
            shell
                .read(cx)
                .palette_catalog()
                .into_iter()
                .find(|row| row.id.starts_with("scheme:"))
                .expect("a scheme row stands in the catalog")
                .id
        });
        for id in ["settings:keybindings", scheme.as_str(), "go-to-tab:1"] {
            run_row(cx, &shell, second, id, &[("env", "prod")]);
            assert_eq!(
                verdict(cx, &shell).as_deref(),
                Some("This action takes no arguments"),
                "{id}: the refusal"
            );
            assert!(!parked(cx, &shell), "{id}: nothing parks");
        }
        apply_parked(cx, &shell);
        assert!(
            !cx.update(|cx| shell.read(cx).settings.open),
            "the drawer stays closed"
        );
        assert_eq!(
            active_tab(cx, &shell),
            Some(second),
            "the tab row did not switch"
        );
    }

    /// Criterion 5: no arguments keep the palette pick's own road:
    /// the run parks for the window point and lands as a
    /// `RunCommand`, its ctx without `args`.
    #[gpui::test]
    fn a_run_without_args_keeps_the_run_command_dispatch(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_fixture(cx, "row-run-plain", "{ link_args = true }", true);
        let seen = record_opens(cx, &shell);
        let (first, _) = tab_ids(cx, &shell);
        run_row(cx, &shell, first, "script/deploy", &[]);
        assert!(
            parked(cx, &shell),
            "the run parks for the render's window point"
        );
        assert_eq!(verdict(cx, &shell), None, "no verdict");
        apply_parked(cx, &shell);
        assert!(
            drain_until(cx, &shell, |_| !seen.borrow().is_empty()),
            "the parked run landed"
        );
        assert_eq!(
            seen.borrow().as_slice(),
            ["https://example.org/args-nil-nil-tab0"],
            "the chord run's ctx on the named tab: no args key"
        );
        assert!(!parked(cx, &shell), "the parked run is spent");
    }

    /// Criterion 6: an id no catalog row holds answers the
    /// unknown-name verdict, arguments or not, and sends nothing.
    #[gpui::test]
    fn an_unknown_action_name_shows_the_verdict_and_sends_nothing(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_fixture(cx, "row-run-ghost", "{ link_args = true }", true);
        let seen = record_opens(cx, &shell);
        let (_, second) = tab_ids(cx, &shell);
        run_row(cx, &shell, second, "script/ghost", &[("env", "prod")]);
        assert_eq!(
            verdict(cx, &shell).as_deref(),
            Some("There is no action named script/ghost")
        );
        assert!(!parked(cx, &shell), "nothing parks");
        assert!(probe(cx, &shell, 1));
        assert!(seen.borrow().is_empty());
    }

    /// Criterion 5's scope rule: a command the named tab's profile
    /// leaves out does nothing, arguments or not. The catalog reads
    /// the active tab's scope, so the wide tab is the active one and
    /// the row stands, and the host's own gate is what stops the
    /// narrow tab's run.
    #[gpui::test]
    fn a_command_the_tab_s_profile_leaves_out_does_nothing_arguments_or_not(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("row-run-scope");
        let plugin = dir.0.join("plugins").join("deploys");
        std::fs::create_dir_all(&plugin).expect("plugin dir");
        std::fs::write(
            plugin.join("plugin.lua"),
            fixture_script("{ link_args = true }"),
        )
        .expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        keep_scratch(dir);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.profiles = vec![
                    plugin_profile("narrow", "ssh web-prod", &["someone-else"]),
                    plugin_profile("wide", "top", &[]),
                ];
                for profile in ["narrow", "wide"] {
                    let id = shell.tabs.spawn(false);
                    shell
                        .tabs
                        .note_spawn_facts(id, Some(profile.to_owned()), false);
                }
                shell.sync_tab_scopes();
            });
        });
        let seen = record_opens(cx, &shell);
        let (narrow, wide) = tab_ids(cx, &shell);
        cx.update(|cx| wake_host(cx, &shell));
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .script_commands
                    .iter()
                    .any(|row| row.name == "deploy" && row.link_args)
            }),
            "the active, wide tab's catalog holds the row"
        );
        // With arguments: sent on, and the host's scope gate drops it.
        run_row(cx, &shell, narrow, "script/deploy", &[("env", "prod")]);
        assert!(!parked(cx, &shell), "sent on, not parked");
        assert_eq!(
            verdict(cx, &shell),
            None,
            "no verdict: the gate's word is a log line"
        );
        assert!(probe(cx, &shell, 1));
        assert!(
            seen.borrow().is_empty(),
            "the scoped tab's link run never reaches the handler"
        );
        // Without: parked, landed, and dropped the same way.
        run_row(cx, &shell, narrow, "script/deploy", &[]);
        assert!(parked(cx, &shell), "the chord run parks as ever");
        apply_parked(cx, &shell);
        assert!(!parked(cx, &shell), "the parked run is spent: it was sent");
        assert!(probe(cx, &shell, 2));
        assert!(
            seen.borrow().is_empty(),
            "the scoped tab's chord run never reaches the handler"
        );
        // The control: the wide tab's link run carries its arguments.
        run_row(cx, &shell, wide, "script/deploy", &[("env", "prod")]);
        assert!(drain_until(cx, &shell, |_| !seen.borrow().is_empty()));
        assert_eq!(
            seen.borrow().as_slice(),
            ["https://example.org/args-table-prod-tab1"],
            "the admitted tab's run reaches the handler with the query"
        );
    }
}
