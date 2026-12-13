use super::*;

use crate::app_shell::bands::BANDS_WRITE_DEBOUNCE;
use crate::band::{BandMenuPick, ChipSeat};
// --- the ask's two inputs in the shell (panel-bands, PB5) ---

/// A Shell over one plugin that declares the band `chips`, seats
/// in it a view answering the mirror's `scrolled_back`, counts
/// the asks in a rail view, and opens a channel on each `wake`;
/// drained to the registry's report, the first ask the test's.
fn shell_over_a_mirror_view(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let dir = ScratchDir::new("mirror-view");
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    )
    .expect("the manifest");
    let script = [
        "local d = require('dropterm')",
        "local asks = 0",
        "d.panel_view('chips', { container = 'chips', title = 'Chips' }, function(ctx)",
        "  return { rows = { { text = 'scrolled ' .. tostring(ctx.scrolled_back) } } }",
        "end)",
        "d.panel_view('rail', { container = 'right-rail', title = 'Rail' }, function()",
        "  asks = asks + 1",
        "  return { rows = { { text = 'ask ' .. asks } } }",
        "end)",
        "d.on('wake', function(p) d.output('woke-' .. tostring(p.n)) end)",
    ]
    .join("\n")
        + &format!("\nd.output('{OUTPUT_SENTINEL}')");
    std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 2),
        "the registry's report lands: two views"
    );
    shell
}

/// The ask carries the mirror the shell holds (panel-bands): a
/// band view's answer reads it, a rail view's does not, and a
/// refresh with no pane empties it.
#[gpui::test]
fn the_ask_carries_the_mirror_the_shell_holds(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_mirror_view(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.status_mirror = serde_json::json!({ "scrolled_back": 7 });
            shell.panel_ask_tick();
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_rail.has_content("chips") && shell.panel_rail.has_content("rail")
        }),
        "both views answer the ask"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            view_text(shell, "chips").as_deref(),
            Some("scrolled 7"),
            "the band view reads the mirror"
        );
        assert_eq!(view_text(shell, "rail").as_deref(), Some("ask 1"));
    });
    cx.update(|cx| shell.update(cx, Shell::refresh_status_band));
    cx.update(|cx| {
        assert_eq!(
            shell.read(cx).status_mirror,
            serde_json::Value::Null,
            "no pane, no facts: the mirror empties"
        );
    });
}

/// While the drop-down is hidden a pull asks nothing, and the
/// hidden-to-shown turn arms one ask, which spends (panel-bands
/// ruling 20).
#[gpui::test]
fn hidden_a_pull_asks_nothing_and_the_show_arms_one_ask(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_mirror_view(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            view_text(shell, "rail").as_deref() == Some("ask 1")
        }),
        "the boot ask lands"
    );

    // Hidden: the pull in front of the wake sends no ask, so the
    // serial host serves the wake with the counter unmoved.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panel_rail.note_dirty();
            shell.panel_ask_tick();
        });
    });
    wake_the_host(&shell, cx, 1);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "toolkit", "woke-1"
        )),
        "the wake behind the pull is served"
    );
    cx.update(|cx| {
        assert_eq!(
            view_text(shell.read(cx), "rail").as_deref(),
            Some("ask 1"),
            "hidden, the pull asked nothing"
        );
    });

    // The show: one ask, and then no second.
    show_the_surface(&shell, cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            view_text(shell, "rail").as_deref() == Some("ask 2")
        }),
        "the show's ask lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    wake_the_host(&shell, cx, 2);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "toolkit", "woke-2"
        )),
        "the wake behind the spent ask is served"
    );
    cx.update(|cx| {
        assert_eq!(
            view_text(shell.read(cx), "rail").as_deref(),
            Some("ask 2"),
            "the show armed one ask, and it spent"
        );
    });
}

// --- the band in the shell (panel-bands, PB6) ---

/// Three press chips too wide for a 150 px column.
const WIDE_PRESS_CHIPS: &str = "    { chip = 'alpha', text = 'aaaaaaaaaaaaaaaaaaaa' },\n    \
         { chip = 'bravo', text = 'bbbbbbbbbbbbbbbbbbbb' },\n    \
         { chip = 'charlie', text = 'cccccccccccccccccccc' },";

/// Ask the views again through the tick, as the pump would on a
/// shown surface.
fn re_ask(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panel_rail.note_dirty();
            shell.panel_ask_tick();
        });
    });
}

/// The view's own account of the chip presses it has seen, read
/// after the wake `n` behind the re-ask is served.
fn saw_after(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, n: u32) -> String {
    re_ask(shell, cx);
    wake_the_host(shell, cx, n);
    assert!(
        drain_until(cx, shell, |shell| channel_stands(
            shell,
            "toolkit",
            &format!("woke-{n}")
        )),
        "the wake behind the ask is served"
    );
    cx.update(|cx| view_text(shell.read(cx), "chips").expect("the view answers"))
}

/// A band's chips lay in registration order under their own
/// selectors, inside the band at its default height (panel-bands).
#[gpui::test]
fn a_bands_chips_lay_in_registration_order_under_their_own_selectors(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    let mut visual = draw_band_probe(&shell, None, cx);
    let band = visual.debug_bounds("band-chips").expect("the band painted");
    assert_eq!(band.size.height, px(28.0), "one row at the default height");
    let chips = [
        "band-chip-chips-cwd",
        "band-chip-chips-jump",
        "band-chip-chips-state",
    ]
    .map(|selector| {
        let bounds = visual
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted"));
        assert!(
            bounds.origin.x >= band.origin.x
                && bounds.origin.x + bounds.size.width <= band.origin.x + band.size.width
                && bounds.origin.y >= band.origin.y
                && bounds.origin.y + bounds.size.height <= band.origin.y + band.size.height,
            "{selector} paints inside the band: {bounds:?} in {band:?}"
        );
        bounds
    });
    assert!(
        chips[0].origin.x < chips[1].origin.x && chips[1].origin.x < chips[2].origin.x,
        "registration order, left to right"
    );
}

/// A `copy` chip's click writes the clipboard and flashes the
/// chip; an `action` chip's click copies nothing; neither sends
/// anything to Lua (panel-bands decision 7).
#[gpui::test]
fn a_copy_chip_click_writes_the_clipboard_and_an_action_chip_sends_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "band-chip-chips-cwd");
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard())
            .and_then(|copied| copied.text()),
        Some("/home/u/src".to_owned()),
        "the copy chip wrote its value"
    );
    let flashing = |cx: &mut gpui::TestAppContext| {
        cx.update(|cx| {
            shell
                .read(cx)
                .chip_copied
                .as_ref()
                .map(|(key, _)| (key.seat.clone(), key.chip.clone()))
        })
    };
    assert_eq!(
        flashing(cx),
        Some((ChipSeat::View("chips".to_owned()), "cwd".to_owned())),
        "the chip flashes"
    );
    // The flashing chip still lays, its `✓` measured in the fit.
    draw_a_frame(&mut visual);
    assert!(visual.debug_bounds("band-chip-chips-cwd").is_some());

    click_selector(&mut visual, "band-chip-chips-jump");
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard())
            .and_then(|copied| copied.text()),
        Some("/home/u/src".to_owned()),
        "the action chip copied nothing"
    );
    assert_eq!(
        saw_after(&shell, cx, 1),
        "saw ",
        "neither click reached Lua"
    );
    cx.update(|cx| {
        assert!(
            output_seats(shell.read(cx))
                .iter()
                .all(|(_, name)| !name.starts_with("neighbor-saw")),
            "the neighbor heard nothing: {:?}",
            output_seats(shell.read(cx))
        );
    });
}

/// A chip with neither `copy` nor `action` reaches its view's
/// owning plugin alone (panel-bands decision 7): the owner's
/// handler sees `chip:press`, the neighbor hears nothing.
#[gpui::test]
fn a_press_chip_click_reaches_the_owner_alone(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "band-chip-chips-state");
    assert_eq!(
        saw_after(&shell, cx, 1),
        "saw state",
        "the owner saw the press"
    );
    cx.update(|cx| {
        assert!(
            output_seats(shell.read(cx))
                .iter()
                .all(|(_, name)| !name.starts_with("neighbor-saw")),
            "the neighbor heard nothing: {:?}",
            output_seats(shell.read(cx))
        );
    });
}

/// With the column narrower than the window, the shape the side
/// rail gives, the band fits against its own laid width: the chips
/// past what one row holds wrap onto a further row inside the
/// band, the first ends inside the band, and a click lands on the
/// chip under the pointer (the spec's success criterion 12).
#[gpui::test]
fn a_narrow_column_fits_the_band_to_its_own_width_and_a_click_lands_on_the_chip_under_the_pointer(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, WIDE_PRESS_CHIPS);
    let mut visual = draw_band_probe(&shell, Some(150.0), cx);
    let band = visual.debug_bounds("band-chips").expect("the band painted");
    assert_eq!(
        band.size.width,
        px(150.0),
        "the band is its column's width, not the window's"
    );
    let bravo = visual
        .debug_bounds("band-chip-chips-bravo")
        .expect("the chips past one row wrap onto a further one");
    assert!(
        bravo.origin.y >= px(28.0) && bravo.origin.y < band.origin.y + band.size.height,
        "on a further row, inside the band: {bravo:?} in {band:?}"
    );
    let alpha = visual
        .debug_bounds("band-chip-chips-alpha")
        .expect("the first chip elides into the row");
    assert!(
        alpha.origin.x + alpha.size.width <= band.origin.x + band.size.width,
        "the last chip ends inside the band: {alpha:?} in {band:?}"
    );
    click_selector(&mut visual, "band-chip-chips-alpha");
    assert_eq!(
        saw_after(&shell, cx, 1),
        "saw alpha",
        "the click landed on the chip under the pointer"
    );
}

// --- the boot in every session (panel-bands, PB7) ---

/// A plugins dir no test creates.
fn absent_plugins_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("dropterm-plugins-absent-{}", std::process::id()))
}

/// The core chips' selectors, in the script's order. The activity
/// chip stands only on a missed-activity mark.
const CORE_CHIP_SELECTORS: [&str; 6] = [
    "band-chip-process-process",
    "band-chip-cwd-cwd",
    "band-chip-branch-branch",
    "band-chip-command-command",
    "band-chip-scrolled-scrolled",
    "band-chip-clock-clock",
];

/// Over the host `boot` builds: the core views report, and the
/// chips answer one ask carrying a mirror a live pane would
/// gather (the paneless probe has none).
fn shell_over_the_reported_core_views(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let shell = shell_over_the_boot_host(absent_plugins_dir(), cx);
    wake_the_host(&shell, cx, 0);
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 8),
        "the core views report"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.status_mirror = serde_json::json!({
                "shell": "/bin/bash",
                "home": "/home/u",
                "hostname": "box",
                "cwd": "/home/u/src/proj",
                "branch": "main",
                "clock": "12:30",
                "foreground": "cargo",
                "running_elapsed": 161.0,
                "scrolled_back": 12,
                "missed_activity": false,
            });
            shell.panel_ask_tick();
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            ["process", "cwd", "branch", "command", "scrolled", "clock"]
                .iter()
                .all(|id| shell.panel_rail.has_content(id))
        }),
        "the chips answer off the mirror"
    );
    shell
}

/// Every session stands the bus and merges the embedded plugin
/// into the boot scan, with no plugins dir at all. Construction
/// still spawns nothing; the first pump's startup mark is the work
/// item that loads the core plugin; and hidden, the boot ask lands
/// its chips (panel-bands rulings 17, 18, and 20).
#[gpui::test]
fn every_session_stands_the_bus_sends_the_startup_mark_and_asks_once_while_hidden(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_the_boot_host(absent_plugins_dir(), cx);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            shell.lua_bus.is_some(),
            "the bus stands with no plugins dir"
        );
        assert!(!shell.startup_marked, "the mark waits for the first pump");
        let ids: Vec<&str> = shell
            .plugin_manifests
            .iter()
            .map(|plugin| plugin.id.as_str())
            .collect();
        assert_eq!(
            ids,
            ["core-chips", "core-labels", "core-links"],
            "the boot scan merges the embedded plugins"
        );
        assert!(
            !shell.lua_host.spawned(),
            "still lazy: construction spawns nothing"
        );
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pump(cx);
        });
    });
    assert!(
        cx.update(|cx| shell.read(cx).startup_marked),
        "the first pump sent the mark"
    );
    assert!(
        cx.update(|cx| shell.read(cx).lua_host.spawned()),
        "the mark is the host's first work item"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 8),
        "the core views report"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("process")),
        "hidden, the boot ask lands the chips"
    );
}

/// A first launch, headless (panel-bands, the spec's success
/// criterion 2): over the boot host the chips band stands at the
/// free edge with the core chips under their own selectors in the
/// script's order, the strip band stands at its own top edge at one
/// tab with its row and corner, the activity chip is absent without a
/// mark, and a fresh tab reads `Terminal 1`.
#[gpui::test]
fn the_chips_band_stands_at_the_free_edge_with_the_core_chips(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_the_reported_core_views(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
        });
    });
    let standing: Vec<(String, crate::panels::BandEdge)> = cx
        .update(|cx| standing_bands(shell.read(cx), Edge::Top))
        .into_iter()
        .map(|(id, edge, _)| (id, edge))
        .collect();
    assert_eq!(
        standing,
        [
            ("tab-strip".to_owned(), crate::panels::BandEdge::Top),
            ("chips".to_owned(), crate::panels::BandEdge::Bottom)
        ],
        "the chips at the free edge of a top-anchored drawer, the strip above the pane at one tab"
    );
    assert_eq!(
        cx.update(|cx| { shell.read(cx).tabs.records()[0].title.clone() }),
        "Terminal 1",
        "a tab no plugin has named"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    for selector in [
        "band-tab-strip",
        "strip-section",
        "tab-row-0",
        "strip-plus",
        "strip-gear",
    ] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "one tab: the strip band, its row, and its corner paint: {selector}"
        );
    }
    let band = visual.debug_bounds("band-chips").expect("the band painted");
    let mut right_edge = band.origin.x;
    for selector in CORE_CHIP_SELECTORS {
        let bounds = visual
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted"));
        assert!(
            bounds.origin.x >= right_edge
                && bounds.origin.x + bounds.size.width <= band.origin.x + band.size.width,
            "{selector} follows the last and ends inside the band: {bounds:?} in {band:?}"
        );
        right_edge = bounds.origin.x + bounds.size.width;
    }
    assert!(
        visual.debug_bounds("band-chip-activity-activity").is_none(),
        "no mark, no activity chip"
    );
}

/// `boot` builds the app's host through the embedded constructor,
/// and nothing else in production does (panel-bands decision 11).
#[test]
fn boot_builds_its_host_with_the_embedded_list() {
    let production = module_text();
    assert_eq!(
        production.matches("LuaHost::with_embedded(").count(),
        1,
        "one construction, and it is boot's"
    );
    let boot = production
        .split("pub(crate) fn boot(")
        .nth(1)
        .expect("boot stands")
        .split("\n}\n")
        .next()
        .expect("boot's body");
    assert!(
        boot.contains("LuaHost::with_embedded(")
            && boot.contains("config_dir.join(\"plugins\")")
            && boot.contains("dropterm::core::plugins_manifest::core_plugins()"),
        "boot builds the host over the dir and the binary's plugins"
    );
    assert!(!boot.contains("LuaHost::new("), "never over the dir alone");
}

/// The tick pumps the band state file's pending write, on the
/// session save's own apply point: no test calls `boot`, and a
/// tick without it would leave every change to a band unwritten.
#[test]
fn the_tick_pumps_the_band_state_file_s_write() {
    let production = module_text();
    let call = "shell.update(cx, |shell, _| shell.pump_panels_save());";
    assert_eq!(
        production.matches(call).count(),
        1,
        "one call, and it is the tick's"
    );
    let boot = production
        .split("pub(crate) fn boot(")
        .nth(1)
        .expect("boot stands")
        .split("\n}\n")
        .next()
        .expect("boot's body");
    let session = "shell.update(cx, Shell::pump_session_save);";
    let session_end = boot.find(session).expect("the session save's pump") + session.len();
    let call_at = boot.find(call).expect("the band state file's");
    let between = &boot[session_end..call_at];
    assert!(
        between
            .lines()
            .all(|line| line.trim().is_empty() || line.trim_start().starts_with("//")),
        "right after the session save's pump, comments alone between: {between:?}"
    );
}

// --- a band hides, moves, resizes, and remembers (panel-bands, PB8) ---

use dropterm::core::plugins_manifest::DeclaredEdge;

/// A move of the chips band's handle that asks for `height`.
fn resize(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, height: f32) {
    cx.update(|cx| shell.update(cx, |shell, cx| shell.band_resized("chips", height, cx)));
}

fn pick(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, pick: BandMenuPick) {
    cx.update(|cx| Shell::band_menu_pick(shell, "chips", pick, cx));
}

#[gpui::test]
fn hide_move_and_resize_each_write_the_file_at_the_shells_path(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-writes");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    assert!(!state.exists(), "nothing is written before a change");

    // Resize through the handle's road: the heights its reports
    // ask for, unclamped, land in the clamp. A column 200 px
    // tall: half of it is the cap.
    column_height(&shell, cx, 200.);
    resize(&shell, cx, 172.);
    assert_eq!(
        read_chips_band(&shell, cx).2,
        100,
        "the cap: half the column"
    );
    resize(&shell, cx, -72.);
    assert_eq!(
        read_chips_band(&shell, cx).2,
        20,
        "the floor: a pointer dragged past the far edge"
    );
    column_height(&shell, cx, 2000.);
    resize(&shell, cx, 55.6);
    assert_eq!(read_chips_band(&shell, cx).2, 56, "rounded to the px");
    pump_panels(&shell, cx);
    assert!(!state.exists(), "a drag's moves wait for the debounce");

    // Hide and move: discrete changes, written at the tick's
    // apply point. The hide lands inside the drag's debounce and
    // is written at once anyway, carrying the drag's height: no
    // change waits on a drag's debounce.
    pick(&shell, cx, BandMenuPick::Hide);
    assert!(
        !written(&state, |entry| entry.hidden),
        "the write waits for the tick's apply point"
    );
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state),
        Some(crate::panels::BandState {
            edge: DeclaredEdge::Free,
            hidden: true,
            height_px: 56,
        }),
        "the hide is written at once, and the drag's height with it"
    );
    pick(&shell, cx, BandMenuPick::MoveToTop);
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state),
        Some(crate::panels::BandState {
            edge: DeclaredEdge::Top,
            hidden: true,
            height_px: 56,
        }),
        "the move is written beside the rest"
    );
}

#[gpui::test]
fn a_fresh_shell_over_the_file_stands_the_band_as_it_was_left(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-remember");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let band = shell.bands.get_mut("chips").expect("the band");
            band.resize(44, 800);
            band.move_to(crate::panels::BandEdge::Top);
            shell.bands_changed(Duration::ZERO);
        });
    });
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state),
        Some(crate::panels::BandState {
            edge: DeclaredEdge::Top,
            hidden: false,
            height_px: 44,
        })
    );
    // A fresh shell over the same plugins and the same file.
    let fresh = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    assert_eq!(
        read_chips_band(&fresh, cx),
        (DeclaredEdge::Top, false, 44),
        "moved, taller, and shown: as it was left"
    );
    let standing: Vec<String> = cx
        .update(|cx| standing_bands(fresh.read(cx), Edge::Top))
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    assert_eq!(standing, ["chips"], "a band at the top edge still stands");
}

#[gpui::test]
fn a_drag_of_many_moves_costs_one_write_after_the_debounce(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-debounce");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    // Five moves up the handle, a pump inside the debounce after
    // each: the file stays unwritten, and each move lands in the
    // set.
    let mut heights = Vec::new();
    for asked in [40.0_f32, 48.0, 56.0, 64.0, 72.0] {
        resize(&shell, cx, asked);
        pump_panels(&shell, cx);
        heights.push(read_chips_band(&shell, cx).2);
    }
    assert_eq!(heights, [40, 48, 56, 64, 72], "each move lands in the set");
    assert!(
        !state.exists(),
        "five moves, five pumps inside the debounce: no write"
    );
    std::thread::sleep(BANDS_WRITE_DEBOUNCE * 2);
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state).map(|entry| entry.height_px),
        Some(72),
        "one write after the debounce, the last move's height"
    );
    let first = modified(&state);
    pump_panels(&shell, cx);
    pump_panels(&shell, cx);
    assert_eq!(
        modified(&state),
        first,
        "and nothing pending after it: no second write"
    );
}

/// The whole road, end to end: the handle a standing band paints
/// takes a press, and each move of the drag reaches the shell and
/// resizes the band there. The move that begins the drag has no
/// travel, so 60 px of pointer grow the band by the 30 px after it.
/// No write lands inside the debounce.
#[gpui::test]
fn a_drag_on_a_standing_band_s_handle_resizes_it_in_the_shell(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-drag");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let mut visual = draw_band_probe(&shell, None, cx);
    let band = visual.debug_bounds("band-chips").expect("the band painted");
    let standing = cx.update(|cx| standing_bands(shell.read(cx), Edge::Top));
    let (_, edge, height) = standing[0];
    // The handle hugs the band's pane-facing edge: its top for a
    // band at the column's bottom, its bottom for one at the top,
    // and the pointer grows the band by travelling away from it.
    let at_bottom = edge == crate::panels::BandEdge::Top;
    let y = if at_bottom {
        band.origin.y + band.size.height - px(2.)
    } else {
        band.origin.y + px(2.)
    };
    let press = gpui::Point {
        x: band.origin.x + px(100.),
        y,
    };
    let way = if at_bottom { 1.0_f32 } else { -1.0 };
    visual.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    for travel in [30.0_f32, 60.0] {
        let to = gpui::Point {
            x: press.x,
            y: press.y + px(way * travel),
        };
        visual.simulate_mouse_move(
            to,
            Some(gpui::MouseButton::Left),
            gpui::Modifiers::default(),
        );
        draw_a_frame(&mut visual);
    }
    visual.simulate_mouse_up(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    assert_eq!(
        read_chips_band(&shell, cx).2,
        height + 30,
        "the band's height grown by the travel past the move that began the drag"
    );
    assert!(!state.exists(), "a drag's moves wait for the debounce");
}
/// The chips band wraps by itself (the owner's ruling of
/// 2026-12-03, which retires the band's fixed height): at one
/// row's height a narrow column seats the last chip on a further
/// row instead of dropping it, and the band grows no further than
/// half the column, the drag's own cap: past it the chip drops as
/// it did. Each probe window closes before the next opens, since
/// two painting one shell's bands fight over one recorder cell.
#[gpui::test]
fn the_chips_band_wraps_by_itself_up_to_half_the_column(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, WIDE_PRESS_CHIPS);
    let mut grown = draw_band_probe(&shell, Some(150.0), cx);
    let band = grown.debug_bounds("band-chips").expect("the band painted");
    assert!(
        band.size.height > px(28.0),
        "no drag, and the band grew past one row: {band:?}"
    );
    let bravo = grown
        .debug_bounds("band-chip-chips-bravo")
        .expect("a further row seats the last chip");
    assert!(bravo.origin.y >= px(28.0), "on a further row: {bravo:?}");
    grown.update(|window, _| window.remove_window());
    cx.run_until_parked();

    // Half the column is the cap: a column 84 px tall lays one row,
    // and one 112 px tall two.
    column_height(&shell, cx, 84.);
    let mut capped = draw_band_probe(&shell, Some(150.0), cx);
    let band = capped.debug_bounds("band-chips").expect("the band painted");
    assert_eq!(
        band.size.height,
        px(28.0),
        "half of 84 px lays one row: {band:?}"
    );
    assert!(
        capped.debug_bounds("band-chip-chips-bravo").is_none(),
        "past the cap the last chip drops"
    );
    capped.update(|window, _| window.remove_window());
    cx.run_until_parked();
    column_height(&shell, cx, 112.);
    let mut visual = draw_band_probe(&shell, Some(150.0), cx);
    assert_eq!(
        visual
            .debug_bounds("band-chips")
            .expect("the band painted")
            .size
            .height,
        px(56.0),
        "half of 112 px lays two rows"
    );
    assert!(
        visual.debug_bounds("band-chip-chips-bravo").is_some(),
        "the second row seats it under the cap"
    );
}

#[gpui::test]
fn each_menu_pick_lands_in_its_funnel(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-picks");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    pick(&shell, cx, BandMenuPick::PastedImages);
    assert!(
        cx.update(|cx| shell.read(cx).images_panel.is_open()),
        "Pasted Images… is the images panel's door"
    );
    assert!(!state.exists(), "a strip door writes no band state");
    cx.update(|cx| shell.update(cx, Shell::close_images_panel));

    pick(&shell, cx, BandMenuPick::Settings);
    assert!(
        cx.update(|cx| shell.read(cx).settings.open),
        "Settings… is the gear's door"
    );

    assert_eq!(
        read_chips_band(&shell, cx).0,
        DeclaredEdge::Free,
        "the strip doors moved nothing"
    );
    pick(&shell, cx, BandMenuPick::MoveToTop);
    assert_eq!(read_chips_band(&shell, cx).0, DeclaredEdge::Top);
    pick(&shell, cx, BandMenuPick::MoveToBottom);
    assert_eq!(read_chips_band(&shell, cx).0, DeclaredEdge::Bottom);
    assert!(!state.exists(), "the moves wait for the tick");
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state).map(|entry| entry.edge),
        Some(DeclaredEdge::Bottom)
    );
}

/// The routing `just check` can hold for the New Tab row, and
/// only as a source pin: the row takes the strip's own door, the
/// tab menu's arm, since no headless test can spawn a tab.
#[test]
fn the_bands_new_tab_row_takes_the_strip_s_own_door() {
    let production = module_text();
    assert!(
        production.contains("TabMenuPick::NewTab => self.new_tab(cx),")
            && production.contains("BandMenuPick::NewTab => self.new_tab(cx),"),
        "the band menu's row and the tab menu's row are one door"
    );
}

/// New Tab is the strip's `+` door: the pick spawns a tab, which
/// boots a real pane under the pump hand-off (pty-gate-harness):
/// no pump task, so the reader's wakes never reach the test
/// scheduler's thread-affinity gate.
#[gpui::test]
fn a_menu_pick_new_tab_spawns_a_tab_through_the_strip_s_door(cx: &mut gpui::TestAppContext) {
    // The strip menu's New Tab row is the tab spawn's third door
    // (the verb, the palette's, this one), and the spawn boots a
    // real pane — the pump hand-off (pty-gate-harness) stands the
    // boot's pump down, so no foreign reader wake can trip the
    // test scheduler's gate; the trayed receiver dies at the close.
    let _handoff = view::PanePumpHandoff::arm();
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-pick-new-tab");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let tabs = cx.update(|cx| shell.read(cx).tabs.records().len());
    pick(&shell, cx, BandMenuPick::NewTab);
    assert_eq!(
        cx.update(|cx| shell.read(cx).tabs.records().len()),
        tabs + 1,
        "New Tab is the strip's own door"
    );
    assert!(!state.exists(), "a strip door writes no band state");
    drop(view::take_deferred_pane_events());
}

#[gpui::test]
fn a_bands_toggle_flips_its_flag_and_writes_the_state_file_never_the_config(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-toggle");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let config = cx.update(|cx| shell.read(cx).config.clone());
    cx.update(|cx| shell.update(cx, |shell, cx| shell.toggle_band("chips", cx)));
    assert!(read_chips_band(&shell, cx).1, "hidden");
    pump_panels(&shell, cx);
    assert!(written(&state, |entry| entry.hidden));
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chips").is_none(),
        "a hidden band lays nothing"
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.toggle_band("chips", cx)));
    pump_panels(&shell, cx);
    assert!(
        written(&state, |entry| !entry.hidden),
        "shown again, and written"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        config,
        "config.ron's keys are not touched: the arrangement is host state"
    );
}

// --- the palette's `Bands` rows and the chord (panel-bands, PB9) ---

use dropterm::core::plugins_manifest::SHELL_BAND_ID;
// --- the strip band in the shell (panel-bands, PB12) ---

/// A Shell over one plugin that seats in the strip band the view
/// `docked`, whose answer is one plain press chip: a plugin's
/// view docked beside the tab rows (panel-bands decision 12).
/// Drained until the view's answer lands.
fn shell_with_a_docked_view(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    let dir = ScratchDir::new(tag);
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "activation": ["on_startup"] }"#,
    )
    .expect("the manifest");
    let script = [
        "local d = require('dropterm')",
        "d.panel_view('docked', { container = 'tab-strip', title = 'Docked' }, function()",
        "  return { rows = { { chip = 'doc', text = 'main.rs', tip = 'The docked view' } } }",
        "end)",
    ]
    .join("\n")
        + &format!("\nd.output('{OUTPUT_SENTINEL}')");
    std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 1),
        "the registry's report lands: the docked view"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("docked")),
        "the view answers the ask"
    );
    shell
}

/// Set the drawer's anchor the column resolves its edges
/// against.
fn set_anchor(shell: &Entity<Shell>, anchor: Edge, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.inputs.geometry.edge = anchor);
    });
}

/// The column the shell would lay at `anchor`, top to bottom:
/// each row's name, `strip` for the strip band, and `pane` where
/// the pane stands.
fn column_of(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, anchor: Edge) -> Vec<String> {
    cx.update(|cx| {
        let rows = crate::panels::column_rows(&shell.read(cx).standing(anchor));
        let name = |row: &crate::panels::ColumnRow| match row {
            crate::panels::ColumnRow::Strip => "strip".to_owned(),
            crate::panels::ColumnRow::Band(id) => id.clone(),
        };
        let mut names: Vec<String> = rows.top.iter().map(name).collect();
        names.push("pane".to_owned());
        names.extend(rows.bottom.iter().map(name));
        names
    })
}

/// The strip band's stand rule in the shell (panel-bands decision
/// 2 and ruling 23, both superseded 2026-12-02 at the owner's
/// call): one tab stands the band with its row, the `+`, and the
/// gear; the second tab adds only its row, at the same height;
/// closing back to one tab keeps the band and drops only the row.
#[gpui::test]
fn one_tab_stands_the_strip_band_and_the_second_tab_adds_its_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "strip-stand", 1);
    assert_eq!(
        cx.update(|cx| standing_bands(shell.read(cx), Edge::Top)),
        [(
            "tab-strip".to_owned(),
            crate::panels::BandEdge::Top,
            crate::panels::STRIP_BAND_HEIGHT
        )],
        "one tab stands the strip band at its own top edge, at its default height"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    for selector in [
        "band-tab-strip",
        "strip-section",
        "tab-row-0",
        "strip-plus",
        "strip-gear",
    ] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "one tab: {selector} paints"
        );
    }
    close_probe(visual);

    // The second tab.
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    assert_eq!(
        cx.update(|cx| standing_bands(shell.read(cx), Edge::Top)),
        [(
            "tab-strip".to_owned(),
            crate::panels::BandEdge::Top,
            crate::panels::STRIP_BAND_HEIGHT
        )],
        "the second tab adds only a row: the band keeps its height and its edge"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    for selector in [
        "band-tab-strip",
        "strip-section",
        "tab-row-0",
        "tab-row-1",
        "strip-plus",
        "strip-gear",
    ] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "two tabs: {selector} paints"
        );
    }
    close_probe(visual);

    // Back to one tab.
    let first = cx.update(|cx| shell.read(cx).tabs.records()[0].id);
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.close(first)));
    let mut visual = draw_band_probe(&shell, None, cx);
    for selector in [
        "band-tab-strip",
        "strip-section",
        "strip-plus",
        "strip-gear",
    ] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "back at one tab: {selector} still paints"
        );
    }
    assert!(
        visual.debug_bounds("tab-row-1").is_some(),
        "the surviving tab's row paints"
    );
    assert!(
        visual.debug_bounds("tab-row-0").is_none(),
        "the closed tab's row is gone"
    );
}

/// One tab and a docked view stand the strip band together
/// (panel-bands decision 12; ruling 23 superseded 2026-12-02 at
/// the owner's call): the view's chip lays after the tab row, and
/// the row, `+`, and gear lay beside it.
#[gpui::test]
fn one_tab_and_a_docked_view_stand_the_strip_band_together(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_docked_view(cx, "strip-docked-one");
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    assert_eq!(
        cx.update(|cx| standing_bands(shell.read(cx), Edge::Top)),
        [(
            "tab-strip".to_owned(),
            crate::panels::BandEdge::Top,
            crate::panels::STRIP_BAND_HEIGHT
        )],
        "a docked view stands the band at one tab"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-tab-strip").is_some(),
        "the strip band paints"
    );
    assert!(
        visual.debug_bounds("strip-section").is_some(),
        "in the strip's own section, not a chips band under its id"
    );
    assert!(
        visual.debug_bounds("strip-docked").is_some(),
        "the section's slot for the docked views stands"
    );
    assert!(
        visual.debug_bounds("band-chip-docked-doc").is_some(),
        "the docked view's chip stands in the band"
    );
    for selector in ["tab-row-0", "strip-plus", "strip-gear"] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "the view lays beside the strip's chrome: {selector}"
        );
    }
}

/// A docked view's chip lays after the last tab row and before
/// the `+` beside two tabs (panel-bands open question 14).
#[gpui::test]
fn a_docked_view_s_chip_lays_after_the_last_tab_row_and_before_the_plus(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_docked_view(cx, "strip-docked-two");
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    let mut visual = draw_band_probe(&shell, None, cx);
    let row = bounds_of(&mut visual, "tab-row-1");
    let chip = bounds_of(&mut visual, "band-chip-docked-doc");
    let plus = bounds_of(&mut visual, "strip-plus");
    assert!(
        row.origin.x + row.size.width <= chip.origin.x
            && chip.origin.x + chip.size.width <= plus.origin.x,
        "the last row, then the docked chip, then the `+`: {row:?} {chip:?} {plus:?}"
    );
}

/// With the key on (close-button R1, R3) the shell's strip carries
/// the hide button between the `+` and the gear, and one press on
/// it rides the chord's own wire: one hide, the tabs intact.
#[gpui::test]
fn the_key_on_hands_the_shell_s_strip_its_hide_button(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "strip-hide-on", 2);
    let mut visual = draw_band_probe(&shell, None, cx);
    let plus = bounds_of(&mut visual, "strip-plus");
    let hide = bounds_of(&mut visual, "strip-hide");
    let gear = bounds_of(&mut visual, "strip-gear");
    assert!(
        plus.origin.x < hide.origin.x && hide.origin.x < gear.origin.x,
        "`+`, then the hide button, then the gear: {plus:?} {hide:?} {gear:?}"
    );
    click_selector(&mut visual, "strip-hide");
    close_probe(visual);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            matches!(shell.pane_signals.try_recv(), Ok(view::PaneSignal::Hide)),
            "the press rides the chord's wire"
        );
        assert!(
            shell.pane_signals.try_recv().is_err(),
            "and sends one hide alone"
        );
        assert_eq!(shell.tabs.records().len(), 2, "the tabs stand");
    });
}

/// With the key off (close-button R3) the shell hands the strip no
/// hide button, and the corner keeps its `+` and gear.
#[gpui::test]
fn the_key_off_hands_the_shell_s_strip_no_hide_button(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "strip-hide-off", 2);
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.config.hide_button_enabled = false);
    });
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("strip-hide").is_none(),
        "the key off: no hide button"
    );
    assert!(
        visual.debug_bounds("strip-plus").is_some() && visual.debug_bounds("strip-gear").is_some(),
        "the corner keeps its `+` and gear"
    );
    close_probe(visual);
}

/// The shell shapes the hide button by the key, the edge, and the
/// chord (close-button R1 to R3): on by default, the arrow up on
/// a top-edge terminal, the default chord in the tip; a rebound
/// `hide` is the chord named; a bottom-edge terminal points the
/// arrow down; the key off hands the strip nothing.
#[gpui::test]
fn the_shell_shapes_the_hide_button_by_the_key_the_edge_and_the_chord(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "hide-button-shape", 1);
    let shaped = |cx: &mut gpui::TestAppContext| cx.update(|cx| shell.read(cx).hide_button());
    assert_eq!(
        shaped(cx),
        Some(tab_bar::HideButton {
            icon: gpui_kit_assets::IconName::ChevronUp,
            tip: "Hide DropTerm (Ctrl + Shift + Q)".into(),
        }),
        "the default: on, the arrow up, the default chord"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.custom_key_binds.insert(
                "hide".to_owned(),
                dropterm::core::keybinds::Binding {
                    modifiers: vec![
                        dropterm::core::keybinds::ModifierName::Ctrl,
                        dropterm::core::keybinds::ModifierName::Shift,
                    ],
                    key: "Y".to_owned(),
                },
            );
        });
    });
    assert_eq!(
        shaped(cx).map(|hide| hide.tip),
        Some("Hide DropTerm (Ctrl + Shift + Y)".into()),
        "a rebound `hide` is the chord the tip names"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.inputs.geometry.edge = Edge::Bottom);
    });
    assert_eq!(
        shaped(cx).map(|hide| hide.icon),
        Some(gpui_kit_assets::IconName::ChevronDown),
        "a bottom-edge terminal points the arrow down"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.config.hide_button_enabled = false);
    });
    assert_eq!(shaped(cx), None, "the key off hands the strip nothing");
}

/// A cleared `hide` leaves the tip its bare label (keybind-clear KD7):
/// the bracket names a chord, and a cleared row has none, so the tip
/// reads `Hide DropTerm` where the display form would say `(None)`.
#[gpui::test]
fn the_hide_button_s_tip_drops_its_chord_when_hide_is_cleared(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "hide-button-cleared", 1);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.custom_key_binds.insert(
                "hide".to_owned(),
                dropterm::core::keybinds::Binding::cleared(),
            );
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).hide_button())
            .map(|hide| hide.tip),
        Some("Hide DropTerm".into()),
        "a cleared `hide` names no chord"
    );
}

/// The shell passes the corner its two tips (close-button R5): in
/// the real strip the pointer resting on the gear or on the hide
/// button stands that button's tip.
#[gpui::test]
fn the_shell_passes_the_corner_its_tips(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "strip-corner-tips", 2);
    let mut visual = draw_band_probe(&shell, None, cx);
    for (button, tip) in [
        ("strip-gear", "strip-gear-tip"),
        ("strip-hide", "strip-hide-tip"),
    ] {
        let at = bounds_of(&mut visual, button).center();
        visual.simulate_mouse_move(at, None, gpui::Modifiers::default());
        visual
            .executor()
            .advance_clock(std::time::Duration::from_secs(1));
        visual.run_until_parked();
        draw_a_frame(&mut visual);
        assert!(
            visual.debug_bounds(tip).is_some(),
            "{tip} stands over {button}"
        );
    }
    close_probe(visual);
}

/// The shell's column lays its rows in order on both anchors and
/// both band edges (panel-bands decision 4), read through the
/// shell's own stand rule: from one tab the strip lays its row at
/// its own top edge, above the pane; a free band takes the edge
/// opposite the anchor, below the pane on a top anchor and above
/// the strip on a bottom one; a band the user moved keeps its edge
/// over the anchor's; and a hidden strip lays no row.
#[gpui::test]
fn the_shell_s_column_keeps_today_s_order_on_both_anchors_and_band_edges(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let free = shell_over_a_chipped_band(cx, THREE_CHIPS);
    let (_dir, state) = band_state_scratch("strip-column");
    std::fs::write(
        &state,
        crate::panels::PanelsFile {
            version: crate::panels::PANELS_VERSION,
            panels: std::collections::BTreeMap::new(),
            bands: std::collections::BTreeMap::from([(
                "chips".to_owned(),
                crate::panels::BandState {
                    edge: DeclaredEdge::Top,
                    hidden: false,
                    height_px: 28,
                },
            )]),
        }
        .encode(),
    )
    .expect("the state file");
    let pinned = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    for shell in [&free, &pinned] {
        cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    }
    // One tab stands the strip row like two tabs do (ruling 23
    // superseded 2026-12-02 at the owner's call).
    assert_eq!(
        column_of(&free, cx, Edge::Top),
        ["strip", "pane", "chips"],
        "one tab: the strip above the pane at its own edge, the free band below"
    );
    assert_eq!(
        column_of(&pinned, cx, Edge::Top),
        ["chips", "strip", "pane"],
        "one tab: a moved band keeps its edge, above the strip at its own"
    );
    for shell in [&free, &pinned] {
        cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    }
    assert_eq!(
        column_of(&free, cx, Edge::Top),
        ["strip", "pane", "chips"],
        "(Top, Auto): two tabs lay the same rows, the strip above the pane"
    );
    set_anchor(&free, Edge::Bottom, cx);
    assert_eq!(
        column_of(&free, cx, Edge::Bottom),
        ["chips", "strip", "pane"],
        "(Bottom, Auto): the free band follows the anchor, the strip keeps its edge"
    );
    // The chips band moved to the top edge: it keeps it on a bottom
    // anchor too, above the strip.
    set_anchor(&pinned, Edge::Bottom, cx);
    assert_eq!(
        column_of(&pinned, cx, Edge::Bottom),
        ["chips", "strip", "pane"],
        "a moved band keeps its edge on a bottom anchor"
    );
    set_anchor(&pinned, Edge::Top, cx);
    cx.update(|cx| {
        pinned.update(cx, |shell, _| {
            shell
                .bands
                .get_mut(SHELL_BAND_ID)
                .expect("the strip band")
                .move_to(crate::panels::BandEdge::Bottom);
        });
    });
    assert_eq!(
        column_of(&pinned, cx, Edge::Top),
        ["chips", "pane", "strip"],
        "the strip moved to the bottom edge lays below the pane, nearest it"
    );
    // The strip hidden: no row, and the other band keeps its slot.
    cx.update(|cx| {
        pinned.update(cx, |shell, _| {
            shell
                .bands
                .get_mut(SHELL_BAND_ID)
                .expect("the strip band")
                .hide();
        });
    });
    assert_eq!(
        column_of(&pinned, cx, Edge::Top),
        ["chips", "pane"],
        "a hidden strip lays no row"
    );
}

// --- the tab verbs through the shell (panel-bands decision 16) ---

/// A Shell over one plugin whose `go` handler runs `body`, with
/// the pump's startup mark sent: the host's load delivers the
/// handler.
fn shell_over_a_tab_verbs_plugin(
    cx: &mut gpui::TestAppContext,
    tag: &str,
    body: &str,
) -> (Entity<Shell>, ScratchDir) {
    let dir = ScratchDir::new(tag);
    std::fs::create_dir_all(dir.0.join("plugins").join("tabs")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("tabs").join("plugin.lua"),
        format!("local d = require('dropterm')\nd.on('go', function() {body} end)"),
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| shell.update(cx, Shell::pump));
    (shell, dir)
}

/// Three tabs on the shell, then the mirror's push: the tick's own
/// order, by hand.
fn three_tabs_and_the_mirror(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> [TabId; 3] {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let tabs = [
                shell.tabs.spawn(false),
                shell.tabs.spawn(false),
                shell.tabs.spawn(false),
            ];
            Shell::push_tabs_mirror(shell);
            tabs
        })
    })
}

/// The ids of the shell's tabs, in strip order.
fn tab_ids(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<TabId> {
    cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .map(|tab| tab.id)
            .collect()
    })
}

/// The tab verbs leave the list as the strip's own callbacks do
/// (panel-bands decision 16): select, rename, move, and pin over
/// a real host land the same records as `select_tab`, the rename
/// commit, `tab_moved`, and the pin toggle called by hand.
#[gpui::test]
fn the_tab_verbs_leave_the_list_as_the_strip_s_callbacks_do(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (verbs, _dir) = shell_over_a_tab_verbs_plugin(
        cx,
        "tab-verbs",
        "d.tabs.select(1); d.tabs.rename(0, 'work'); d.tabs.move(1, 1); d.tabs.pin(2)",
    );
    three_tabs_and_the_mirror(&verbs, cx);
    run_go(&verbs, cx);
    assert!(
        drain_until(cx, &verbs, |shell| {
            shell.tabs.records().iter().any(|tab| tab.pinned)
        }),
        "the verbs land, the pin among them"
    );
    let by_verb = cx.update(|cx| verbs.read(cx).tabs.records().to_vec());

    let (plain, _plain_dir) = shell_over_a_tab_verbs_plugin(cx, "tab-callbacks", "unused");
    cx.update(|cx| {
        plain.update(cx, |shell, cx| {
            for _ in 0..3 {
                shell.tabs.spawn(false);
            }
            shell.select_tab(TabId(1), cx);
            assert!(shell.tabs.commit_rename(TabId(0), "work"));
            shell.tab_moved(TabId(1), 0, cx);
            assert!(shell.tabs.toggle_pin(TabId(2)));
        });
    });
    let by_hand = cx.update(|cx| plain.read(cx).tabs.records().to_vec());
    assert_eq!(
        by_verb, by_hand,
        "the verbs and the callbacks leave one list"
    );
    assert_eq!(
        by_verb.iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![TabId(1), TabId(0), TabId(2)],
        "tab 1 moved to the first row, as the 1-based index 1 says"
    );
    assert_eq!(by_verb[1].title, "work", "the rename is the user rename");
    assert!(by_verb[2].pinned, "the pin toggled");
    assert_eq!(
        cx.update(|cx| verbs.read(cx).tabs.active_id()),
        Some(TabId(1)),
        "the select landed"
    );
}

/// The label verb writes the record on the named tab alone and
/// never moves a title (tab-labels): the shell's arm is
/// `set_label`, and the mirror's push carries the new pair.
#[gpui::test]
fn the_label_verb_writes_the_record_and_never_the_title(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (verbs, _dir) =
        shell_over_a_tab_verbs_plugin(cx, "tab-label-verb", "d.tabs.label(1, 'prod', 'red')");
    let ids = three_tabs_and_the_mirror(&verbs, cx);
    let titles_before = cx.update(|cx| {
        verbs
            .read(cx)
            .tabs
            .records()
            .iter()
            .map(|tab| tab.title.clone())
            .collect::<Vec<_>>()
    });
    run_go(&verbs, cx);
    assert!(
        drain_until(cx, &verbs, |shell| {
            shell.tabs.records()[1].label.is_some()
        }),
        "the label lands"
    );
    let label = dropterm::core::tabs::TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    let records = cx.update(|cx| verbs.read(cx).tabs.records().to_vec());
    assert_eq!(records[1].label.as_ref(), Some(&label));
    assert_eq!(records[0].label, None, "the neighbor stays plain");
    assert_eq!(records[2].label, None, "the neighbor stays plain");
    assert_eq!(
        records
            .iter()
            .map(|tab| tab.title.clone())
            .collect::<Vec<_>>(),
        titles_before,
        "the label never moves a title"
    );
    cx.update(|cx| verbs.update(cx, |shell, _| shell.push_tab_labels()));
    assert_eq!(
        cx.update(|cx| verbs.read(cx).tab_labels.clone()),
        vec![(ids[1].0, label)],
        "the mirror carries the new pair"
    );
}

/// A pinned tab's move costs one line and moves nothing, and a
/// verb for a tab that closed since the mirror's last push costs
/// one line and nothing else: the order and the active tab stand.
/// The handler's last verb is the sentinel that the two before it
/// were judged.
#[gpui::test]
fn a_pinned_tab_s_move_and_a_closed_tab_s_verb_move_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir) = shell_over_a_tab_verbs_plugin(
        cx,
        "tab-refused",
        "d.tabs.pin(1); d.tabs.move(1, 0); d.tabs.select(2); d.tabs.pin(0)",
    );
    three_tabs_and_the_mirror(&shell, cx);
    // The tab closes with no push behind it: the mirror still
    // holds it.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.close(TabId(2)).is_some());
        });
    });
    // The active tab as the verbs find it: the select that lands
    // nowhere must leave it standing.
    let active = cx.update(|cx| shell.read(cx).tabs.active_id());
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .tabs
                .records()
                .iter()
                .any(|tab| tab.id == TabId(0) && tab.pinned)
        }),
        "the handler ran through: its last verb landed"
    );
    let state = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell
                .tabs
                .records()
                .iter()
                .map(|tab| tab.id)
                .collect::<Vec<_>>(),
            shell.tabs.active_id(),
            shell.tabs.records()[1].pinned,
        )
    });
    assert_eq!(
        state,
        (vec![TabId(0), TabId(1)], active, true),
        "the pinned tab did not move and the closed tab's select landed nowhere"
    );
}

/// `close` rides the close gate (panel-bands decision 16), as the
/// strip's own close glyph does: an unpinned tab closes, and a
/// pinned one is refused.
#[gpui::test]
fn a_tab_verb_s_close_rides_the_close_gate(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir) = shell_over_a_tab_verbs_plugin(
        cx,
        "tab-close",
        "d.tabs.close(2); d.tabs.pin(1); d.tabs.close(1)",
    );
    three_tabs_and_the_mirror(&shell, cx);
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.tabs.records().iter().any(|tab| tab.pinned)
        }),
        "the handler ran through: its pin landed"
    );
    assert_eq!(
        tab_ids(&shell, cx),
        vec![TabId(0), TabId(1)],
        "the unpinned tab closed and the pinned one was refused"
    );
}

/// The routing `just check` can hold for the two verbs that boot
/// a pane, and only as a source pin: `new` takes the `+`'s door
/// and `duplicate` the menu row's, since no headless test can
/// spawn a tab. A directory on `new` rides the same two doors, the
/// spawn each has for a directory of its own.
#[test]
fn the_new_and_duplicate_verb_arms_take_the_strip_s_own_doors() {
    let production = module_text();
    assert!(
        production.contains("None => self.new_tab(cx),")
            && production.contains("Some(cwd) => self.new_tab_in(Some(cwd), cx),")
            && production.contains("Some(index) => self.open_profile_tab_in(index, cwd, cx),")
            && production.contains("self.duplicate_tab(id, cx);"),
        "the verbs and the strip's rows are one door"
    );
}

/// The refusals only the shell can know are each said, at one line
/// (panel-bands decision 16): a tab gone since the mirror's last
/// push, a pinned tab's move, and a profile name the config does
/// not carry. The lines go to stdout, so the pin reads the source.
#[test]
fn the_shell_s_tab_verb_refusals_are_each_said_at_one_line() {
    let production = module_text();
    assert!(
        production.contains("dropterm: plugins: tabs {verb} dropped: tab {tab} is gone")
            && production.contains("dropterm: plugins: tabs move dropped: tab {tab} is pinned")
            && production.contains("dropterm: plugins: tabs new dropped: no profile named {name}"),
        "each shell-side refusal is one line"
    );
}

/// `new` is the `+`'s door: the verb spawns a tab, which boots a
/// real pane under the pump hand-off (pty-gate-harness): no pump
/// task, so the reader's wakes never reach the test scheduler's
/// thread-affinity gate.
#[gpui::test]
fn a_tab_verb_new_spawns_a_tab_through_the_plus_s_door(cx: &mut gpui::TestAppContext) {
    let _handoff = view::PanePumpHandoff::arm();
    cx.update(gpui_component::init);
    let (shell, _dir) = shell_over_a_tab_verbs_plugin(cx, "tab-new", "d.tabs.new()");
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| !shell.tabs.records().is_empty()),
        "the verb spawns a tab"
    );
    drop(view::take_deferred_pane_events());
}

/// Whether every named pane stands in its directory, as the kernel
/// reports it: polled to a deadline, because the forked child changes
/// directory a moment after the parent holds its pid.
fn every_pane_stands_in(
    cx: &mut gpui::TestAppContext,
    shell: &Entity<Shell>,
    expected: &[(TabId, std::path::PathBuf)],
) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let standing = expected.iter().all(|(id, dir)| {
            let cwd = cx.update(|cx| {
                shell
                    .read(cx)
                    .panes
                    .get(id)
                    .and_then(|pane| pane.read(cx).working_directory())
            });
            cwd.as_deref() == Some(dir.as_path())
        });
        if standing || std::time::Instant::now() >= deadline {
            return standing;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The path a fixture hands a plugin and expects back: `/proc`
/// answers the resolved path, so both sides name the canonical one.
fn lua_dir(dir: &std::path::Path) -> std::path::PathBuf {
    dir.canonicalize().expect("the fixture's directory stands")
}

/// The config the directory tests spawn under: a fixed `/bin/sh`, so
/// no interactive rc file of the tester's own shell can change the
/// directory under the read, and one profile, preset to `preset`, for
/// the named-profile calls.
fn config_over_a_preset(shell: &mut Shell, preset: &std::path::Path) {
    shell.config.shell = Some("/bin/sh".to_owned());
    shell.config.profiles = vec![dropterm::core::profile::Profile {
        name: "work".to_owned(),
        cwd: Some(preset.to_path_buf()),
        ..sh_profile()
    }];
}

/// A directory on `tabs.new` is the spawn's own (tab-verbs T3): the
/// tab opens in it through the `+`'s default spawn and through a named
/// profile's, each read back off the real pane, and over the profile's
/// own preset either way; the plain tab carries no profile, the
/// profile tab its own; a profile the config does not name keeps its
/// refusal and spawns nothing, directory or not.
#[gpui::test]
fn a_directory_on_the_new_verb_spawns_the_tab_in_it(cx: &mut gpui::TestAppContext) {
    let _handoff = view::PanePumpHandoff::arm();
    cx.update(gpui_component::init);
    // The scratch dirs stay bound: they are removed on drop, and the
    // port refuses a directory that does not stand.
    let scratch = ScratchDir::new("tab-new-plain");
    let plain = lua_dir(&scratch.0);
    let scratch = ScratchDir::new("tab-new-work");
    let work = lua_dir(&scratch.0);
    let body = format!(
        "d.tabs.new(nil, '{}'); d.tabs.new('work', '{}'); \
         d.tabs.new('web', '{}'); d.output('done')",
        plain.display(),
        work.display(),
        work.display()
    );
    let (shell, _dir) = shell_over_a_tab_verbs_plugin(cx, "tab-new-cwd", &body);
    cx.update(|cx| shell.update(cx, |shell, _| config_over_a_preset(shell, &plain)));
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(shell, "tabs", "done")),
        "the handler ran to its last line"
    );
    let ids = tab_ids(&shell, cx);
    assert_eq!(
        ids.len(),
        2,
        "the plain tab and the profile's; the unknown profile spawns nothing"
    );
    let profiles: Vec<Option<String>> = cx.update(|cx| {
        let tabs = &shell.read(cx).tabs;
        ids.iter()
            .map(|id| tabs.profile_id_of(*id).map(str::to_owned))
            .collect()
    });
    assert_eq!(
        profiles,
        vec![None, Some("work".to_owned())],
        "a directory never picks the profile"
    );
    assert!(
        every_pane_stands_in(
            cx,
            &shell,
            &[(ids[0], plain.clone()), (ids[1], work.clone())]
        ),
        "each tab stands in the directory its call named, not the preset's"
    );
    drop(view::take_deferred_pane_events());
}

/// With no profile, the `+`'s spawn runs in the directory (Q12): a
/// configured default profile keeps its command and its recorded id,
/// and the tab opens where the call said, over the preset's directory
/// today's composition would have chosen.
#[gpui::test]
fn a_directory_with_no_profile_keeps_the_default_profile(cx: &mut gpui::TestAppContext) {
    let _handoff = view::PanePumpHandoff::arm();
    cx.update(gpui_component::init);
    // Both scratch dirs stay bound to the test, as above: removed
    // on drop, and refused by the port once gone.
    let scratch = ScratchDir::new("tab-new-default-project");
    let project = lua_dir(&scratch.0);
    let scratch = ScratchDir::new("tab-new-default-preset");
    let preset = lua_dir(&scratch.0);
    let (shell, _dir) = shell_over_a_tab_verbs_plugin(
        cx,
        "tab-new-default-profile",
        &format!("d.tabs.new(nil, '{}'); d.output('done')", project.display()),
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            config_over_a_preset(shell, &preset);
            shell.config.default_profile = Some("work".to_owned());
        });
    });
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(shell, "tabs", "done")),
        "the handler ran to its last line"
    );
    let ids = tab_ids(&shell, cx);
    assert_eq!(ids.len(), 1, "the one call spawns the one tab");
    let profile = cx.update(|cx| shell.read(cx).tabs.profile_id_of(ids[0]).map(str::to_owned));
    assert_eq!(
        profile,
        Some("work".to_owned()),
        "the default profile's spawn"
    );
    assert!(
        every_pane_stands_in(cx, &shell, &[(ids[0], project.clone())]),
        "the tab stands in the directory the call named, not the preset's"
    );
    drop(view::take_deferred_pane_events());
}

/// `duplicate` is the menu row's door: the verb spawns a copy of
/// its tab after the active one, under the pump hand-off the pin
/// above rides.
#[gpui::test]
fn a_tab_verb_duplicate_spawns_a_copy_after_the_active_tab(cx: &mut gpui::TestAppContext) {
    let _handoff = view::PanePumpHandoff::arm();
    cx.update(gpui_component::init);
    let (shell, _dir) =
        shell_over_a_tab_verbs_plugin(cx, "tab-duplicate", "d.tabs.select(0); d.tabs.duplicate(0)");
    three_tabs_and_the_mirror(&shell, cx);
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.tabs.records().len() == 4),
        "the verb spawns the copy"
    );
    assert_eq!(
        tab_ids(&shell, cx),
        vec![TabId(0), TabId(3), TabId(1), TabId(2)],
        "the copy lands after the active tab"
    );
    drop(view::take_deferred_pane_events());
}

// --- the tab snapshot's push (tab-verbs) ---

/// The `tabs` plugin's `go` body for the snapshot's tests: it writes
/// what `tabs.list()` answers to its `rows` channel, one row per line
/// as `id|title|name|cwd|label`, behind a sentinel carrying the
/// read's number. A clear comes first, so each read replaces the
/// last.
const SNAPSHOT_READER: &str = "local rows = d.output('rows')\n\
     rows:clear()\n\
     for _, row in ipairs(d.tabs.list()) do\n\
       local label = row.label and (row.label.text .. '/' .. row.label.color) or '-'\n\
       rows:line(row.id .. '|' .. row.title .. '|' .. row.name .. '|' .. tostring(row.cwd) .. '|' .. label)\n\
     end\n\
     rows:line('end ' .. tostring(p.n))";

/// A Shell over the `tabs` plugin running [`SNAPSHOT_READER`] on `go`,
/// with the pump's startup mark sent: the host's load delivers the
/// handler.
fn shell_over_a_snapshot_reader(
    cx: &mut gpui::TestAppContext,
    tag: &str,
) -> (Entity<Shell>, ScratchDir) {
    let dir = ScratchDir::new(tag);
    std::fs::create_dir_all(dir.0.join("plugins").join("tabs")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("tabs").join("plugin.lua"),
        format!("local d = require('dropterm')\nd.on('go', function(p)\n{SNAPSHOT_READER}\nend)"),
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| shell.update(cx, Shell::pump));
    (shell, dir)
}

/// One read of the snapshot through a handler over the real host:
/// `go` runs with `n`, and the rows are whole once its sentinel
/// stands, since the host is serial and the drain reads in arrival
/// order. The sentinel itself is left off.
fn snapshot_read(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, n: u32) -> Vec<String> {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "go".to_owned(),
                    payload: serde_json::json!({ "n": n }),
                });
        });
    });
    let sentinel = format!("end {n}");
    assert!(
        drain_until(cx, shell, |shell| {
            output_lines(shell, "tabs", "rows").is_some_and(|lines| lines.last() == Some(&sentinel))
        }),
        "the handler ran through to its sentinel"
    );
    let mut lines = cx
        .update(|cx| output_lines(shell.read(cx), "tabs", "rows"))
        .expect("the rows channel stands behind its sentinel");
    lines.pop();
    lines
}

/// Three tabs on the shell, then the snapshot's push: the tick's own
/// order, by hand.
fn three_tabs_and_a_snapshot(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> [TabId; 3] {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let tabs = [
                shell.tabs.spawn(false),
                shell.tabs.spawn(false),
                shell.tabs.spawn(false),
            ];
            Shell::push_tabs_snapshot(shell);
            tabs
        })
    })
}

/// The pushed snapshot is the fleet as a handler reads it through
/// `tabs.list()`: a tab opened, a tab closed, and a tab moved each
/// cross, in strip order.
#[gpui::test]
fn a_fleet_change_pushes_the_tab_snapshot(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir) = shell_over_a_snapshot_reader(cx, "tab-snapshot-fleet");
    three_tabs_and_a_snapshot(&shell, cx);
    assert_eq!(
        snapshot_read(&shell, cx, 1),
        [
            "0||Terminal 1|nil|-",
            "1||Terminal 2|nil|-",
            "2||Terminal 3|nil|-",
        ],
        "the fleet's rows, in strip order"
    );

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
            Shell::push_tabs_snapshot(shell);
        });
    });
    assert_eq!(
        snapshot_read(&shell, cx, 2),
        [
            "0||Terminal 1|nil|-",
            "1||Terminal 2|nil|-",
            "2||Terminal 3|nil|-",
            "3||Terminal 4|nil|-",
        ],
        "the opened tab's row crosses"
    );

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.close(TabId(1)).is_some());
            Shell::push_tabs_snapshot(shell);
        });
    });
    assert_eq!(
        snapshot_read(&shell, cx, 3),
        [
            "0||Terminal 1|nil|-",
            "2||Terminal 3|nil|-",
            "3||Terminal 4|nil|-",
        ],
        "the closed tab's row leaves"
    );

    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.tab_moved(TabId(3), 0, cx);
            Shell::push_tabs_snapshot(shell);
        });
    });
    assert_eq!(
        snapshot_read(&shell, cx, 4),
        [
            "3||Terminal 4|nil|-",
            "0||Terminal 1|nil|-",
            "2||Terminal 3|nil|-",
        ],
        "the moved tab's row takes its new place"
    );
}

/// A moved row fact pushes the snapshot (tab-verbs): a title report, a
/// directory move, a rename, and a label each cross, and each lands on
/// the one row it moved.
#[gpui::test]
fn a_moved_row_fact_pushes_the_tab_snapshot(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir) = shell_over_a_snapshot_reader(cx, "tab-snapshot-facts");
    three_tabs_and_a_snapshot(&shell, cx);

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                shell
                    .tabs
                    .sync_title(TabId(1), Some("ssh ops".to_owned()), None)
            );
            Shell::push_tabs_snapshot(shell);
        });
    });
    assert_eq!(
        snapshot_read(&shell, cx, 1),
        [
            "0||Terminal 1|nil|-",
            "1|ssh ops|Terminal 2|nil|-",
            "2||Terminal 3|nil|-",
        ],
        "the title report lands on its row alone"
    );

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.sync_title(
                TabId(1),
                Some("ssh ops".to_owned()),
                Some(std::path::PathBuf::from("/srv/app")),
            ));
            Shell::push_tabs_snapshot(shell);
        });
    });
    assert_eq!(
        snapshot_read(&shell, cx, 2),
        [
            "0||Terminal 1|nil|-",
            "1|ssh ops|Terminal 2|/srv/app|-",
            "2||Terminal 3|nil|-",
        ],
        "the directory move lands on its row alone"
    );

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.commit_rename(TabId(1), "work"));
            Shell::push_tabs_snapshot(shell);
        });
    });
    assert_eq!(
        snapshot_read(&shell, cx, 3),
        [
            "0||Terminal 1|nil|-",
            "1|ssh ops|work|/srv/app|-",
            "2||Terminal 3|nil|-",
        ],
        "the rename lands on its row alone"
    );

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.set_label(
                TabId(1),
                Some(dropterm::core::tabs::TabLabel {
                    text: "prod".to_owned(),
                    color: "red".to_owned(),
                }),
            ));
            Shell::push_tabs_snapshot(shell);
        });
    });
    assert_eq!(
        snapshot_read(&shell, cx, 4),
        [
            "0||Terminal 1|nil|-",
            "1|ssh ops|work|/srv/app|prod/red",
            "2||Terminal 3|nil|-",
        ],
        "the label lands on its row alone"
    );
}

/// An unchanged fleet pushes nothing, tick after tick: a Shell with
/// no tabs never wakes the host over the snapshot, and a fleet
/// standing still sends nothing that would replace a snapshot fed by
/// hand.
#[gpui::test]
fn an_unchanged_fleet_pushes_nothing_tick_after_tick(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("tab-snapshot-empty");
    let empty = shell_over_plugins(dir.0.join("plugins"), cx);
    for _ in 0..3 {
        cx.update(|cx| empty.update(cx, |shell, _| Shell::push_tabs_snapshot(shell)));
    }
    assert!(
        !cx.update(|cx| empty.read(cx).lua_host.spawned()),
        "no tabs, no push: construction's snapshot is the host's own, so the host stays dormant"
    );

    let (shell, _dir) = shell_over_a_snapshot_reader(cx, "tab-snapshot-still");
    three_tabs_and_a_snapshot(&shell, cx);
    assert_eq!(
        snapshot_read(&shell, cx, 1).len(),
        3,
        "the first push crossed: the fleet's three rows answer"
    );
    // A snapshot fed by hand, with a row the fleet never held.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::TabsSnapshot {
                    tabs: vec![dropterm::core::tabs::TabRowsAsk {
                        tab: 99,
                        title: "ghost".to_owned(),
                        name: "ghost".to_owned(),
                        cwd: None,
                        profile: None,
                        label: None,
                    }],
                });
            // The tick's push three times over: no change, so nothing
            // crosses.
            for _ in 0..3 {
                Shell::push_tabs_snapshot(shell);
            }
        });
    });
    assert_eq!(
        snapshot_read(&shell, cx, 2),
        ["99|ghost|ghost|nil|-"],
        "no redundant push replaced the snapshot: the hand-fed row still answers"
    );
}

/// The push rides the tick's apply point directly after the tab
/// mirror's own (tab-verbs): the one line a headless test can read
/// it by, since no test runs the tick loop.
#[test]
fn the_tab_snapshot_s_push_rides_the_tick_right_after_the_tab_mirror_s() {
    let production = module_text();
    let mirror = production
        .lines()
        .position(|line| line.contains("shell.push_tabs_mirror());"))
        .expect("the tick pushes the tab mirror");
    let next = production
        .lines()
        .skip(mirror + 1)
        .find(|line| !line.trim().is_empty())
        .expect("a line follows the mirror's push");
    assert!(
        next.contains("shell.push_tabs_snapshot());"),
        "the snapshot's push is the tick's next line, got {next:?}"
    );
}

#[gpui::test]
fn the_drain_drops_send_text_on_a_dead_tab_and_keeps_serving(cx: &mut gpui::TestAppContext) {
    // The send_text drain's dead-tab half (script-commands spec):
    // a real command dispatch through the real host — the handler
    // send_texts to its ctx tab — over the paneless floor, where
    // every tab is dead. The outbound request rides ahead of the
    // handler's own log line on the same channel, so the line's
    // arrival proves the SendText event was drained through the
    // drop arm; the second dispatch proves the drain survived
    // it. (The write-lands half is the pane-surface walk, SC-w1
    // — the pane-booting gpui class is the parked pty-test-gate.)
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("sendtext");
    std::fs::create_dir_all(dir.0.join("plugins").join("cmd")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("cmd").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.command('ping', 'Ping the pane', function(p)\n\
               d.send_text('ping\\n')\n\
               print('ping ran on tab ' .. tostring(p.tab))\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let dispatch = |tab: u32| {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand {
                        name: "ping".to_owned(),
                        tab,
                    });
            });
        });
    };
    dispatch(42);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let ran = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                !shell.script_commands.is_empty()
            })
        });
        if ran || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        cx.update(|cx| shell.update(cx, |shell, cx| {
            shell.drain_lua_host(cx);
            shell.script_commands.clone()
        })),
        vec![dropterm::core::keybinds::CommandRow {
            name: "ping".to_owned(),
            description: "Ping the pane".to_owned(),
            plugin: Some("cmd".to_owned()),
            link_args: false,
        }],
        "the load's registry landed through a drain that also walked the SendText drop"
    );
    // The drain survived the drop: a second dispatch answers, its
    // registry report and handler line draining clean.
    dispatch(43);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let drained = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.lua_host.spawned()
            })
        });
        if drained || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        cx.update(|cx| shell.update(cx, |shell, cx| {
            shell.drain_lua_host(cx);
            shell.panes.is_empty() && !shell.script_commands.is_empty()
        })),
        "the drain keeps serving after the dead-tab drops (the paneless floor stays paneless)"
    );
}

/// The host wakes in every session, dir or no dir (panel-bands
/// decision 11): construction spawns nothing, and the first pump's
/// startup mark is the work item that loads the dir.
#[gpui::test]
fn the_pump_s_mark_wakes_the_host_whether_or_not_the_plugins_dir_stood(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    for stood in [false, true] {
        let dir = ScratchDir::new("boot");
        let plugins = dir.0.join("plugins");
        if stood {
            std::fs::create_dir_all(&plugins).expect("plugins dir");
        }
        let shell = shell_over_plugins(plugins, cx);
        assert!(
            !cx.update(|cx| shell.read(cx).lua_host.spawned()),
            "construction arms nothing: the first pump sends the mark"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.pump(cx);
            });
        });
        assert!(
            cx.update(|cx| shell.read(cx).lua_host.spawned()),
            "one pump sends the mark: the first work item wakes the host, dir or no dir"
        );
        // The wake loads the (here empty) dir and reports its
        // registries; drain to quiet, no crash and no spam.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let quiet = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.lua_host.try_event().is_none()
                })
            });
            if quiet || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
