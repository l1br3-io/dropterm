use super::*;
// --- the live tab drag (tab-drag-preview): the shell owns the drag ---

/// The selector of row `index`'s pill, as the strip paints it.
fn tab_row(index: usize) -> &'static str {
    match index {
        0 => "tab-row-0",
        1 => "tab-row-1",
        2 => "tab-row-2",
        _ => "tab-row-3",
    }
}

/// The tab ids in strip order.
fn tab_order(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<TabId> {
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

/// Drags row `from` toward the right half of row `onto`, the gesture
/// as a user makes it with a frame per event, and hands back the
/// release point. The move that lifts a row cannot also be the one
/// the strip hears, so one more move lands inside the same row.
fn drag_row_to(
    visual: &mut gpui::VisualTestContext,
    from: usize,
    onto: usize,
) -> gpui::Point<gpui::Pixels> {
    let start = bounds_of(visual, tab_row(from)).center();
    visual.simulate_mouse_down(start, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(visual);
    let target = bounds_of(visual, tab_row(onto));
    let release = gpui::Point {
        x: target.origin.x + target.size.width * 0.75,
        y: target.center().y,
    };
    visual.simulate_mouse_move(
        release,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    draw_a_frame(visual);
    let release = gpui::Point {
        x: release.x + px(1.),
        y: release.y,
    };
    visual.simulate_mouse_move(
        release,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    draw_a_frame(visual);
    release
}

/// A drag of an unpinned row lifts it: the shell holds the preview,
/// the lifted tab at its own index, and the landing slot follows the
/// pointer across the rows it crossed.
#[gpui::test]
fn a_tab_drag_arms_on_an_unpinned_row_and_the_slot_follows_the_pointer(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-arms", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let first = bounds_of(&mut visual, tab_row(0));
    let release = drag_row_to(&mut visual, 0, 2);
    cx.update(|cx| {
        assert_eq!(
            shell.read(cx).tab_drag,
            Some(tab_bar::DragPreview {
                dragged: TabId(0),
                from: 0,
                to: 2,
                pointer_x: f32::from(release.x),
                grab_x: f32::from(first.size.width / 2.),
            }),
            "row 0 lifted, its slot at the pointer"
        );
    });
    assert_eq!(
        tab_order(&shell, cx),
        vec![TabId(0), TabId(1), TabId(2)],
        "a drag in flight reorders nothing"
    );
    close_probe(visual);
}

/// A release over the strip lands the order the preview showed:
/// the dragged tab takes the landing slot, through the same move a
/// drop always made.
#[gpui::test]
fn a_tab_drag_released_over_the_strip_lands_the_previewed_order(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-drops", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let release = drag_row_to(&mut visual, 0, 2);
    visual.simulate_mouse_up(release, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    assert_eq!(
        tab_order(&shell, cx),
        vec![TabId(1), TabId(2), TabId(0)],
        "the dragged tab lands last, as the preview showed"
    );
    cx.update(|cx| assert_eq!(shell.read(cx).tab_drag, None, "the drop clears the preview"));
    close_probe(visual);
}

/// A release off the strip lands nothing: the order stands, and the
/// shell drops the preview at its next render.
#[gpui::test]
fn a_tab_drag_released_off_the_strip_puts_the_rows_back(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-cancels", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let release = drag_row_to(&mut visual, 0, 2);
    let row = bounds_of(&mut visual, tab_row(1));
    let away = gpui::Point {
        x: release.x,
        y: row.origin.y + row.size.height + px(30.),
    };
    visual.simulate_mouse_up(away, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    assert_eq!(
        tab_order(&shell, cx),
        vec![TabId(0), TabId(1), TabId(2)],
        "nothing landed"
    );
    cx.update(|cx| {
        assert!(
            shell.read(cx).tab_drag.is_some(),
            "the preview waits for the render"
        );
        shell.update(cx, |shell, cx| assert!(shell.settle_tab_drag(cx)));
        assert_eq!(shell.read(cx).tab_drag, None, "the render cleared it");
    });
    close_probe(visual);
}

/// A pinned row never lifts: the press selects it, and no drag arms.
#[gpui::test]
fn a_tab_drag_never_arms_on_a_pinned_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-pinned", 3);
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.toggle_pin(TabId(0))));
    let mut visual = draw_band_probe(&shell, None, cx);
    let _release = drag_row_to(&mut visual, 0, 2);
    cx.update(|cx| assert_eq!(shell.read(cx).tab_drag, None));
    visual.update(|_, cx| assert!(!cx.has_active_drag()));
    assert_eq!(tab_order(&shell, cx), vec![TabId(0), TabId(1), TabId(2)]);
    close_probe(visual);
}

/// Runs a spring to rest: the clock moves well past its response,
/// the frames it asked for are delivered, and one draw lays the
/// settled offsets.
fn settle_the_spring(visual: &mut gpui::VisualTestContext) {
    for _ in 0..4 {
        visual
            .executor()
            .advance_clock(std::time::Duration::from_millis(200));
        visual.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        draw_a_frame(visual);
    }
}

/// A drag of a row floats a copy of it with the pointer: the strip
/// paints `tab-float-N` at the pointer's grip on the row's lane,
/// inside the row area's clip, and the drop takes it away.
#[gpui::test]
fn a_tab_drag_floats_the_lifted_row_with_the_pointer_inside_the_row_area(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-floats", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let area = bounds_of(&mut visual, "strip-rows");
    let row = bounds_of(&mut visual, tab_row(0));
    let release = drag_row_to(&mut visual, 0, 2);
    let floating = bounds_of(&mut visual, "tab-float-0");
    assert!(
        area.origin.x <= floating.origin.x
            && floating.origin.x + floating.size.width <= area.origin.x + area.size.width,
        "the floating row stays inside the row area: {floating:?} in {area:?}"
    );
    let grip = f32::from(row.size.width) / 2.;
    let held = f32::from(floating.origin.x) - (f32::from(release.x) - grip);
    assert!(
        held.abs() <= 1.5,
        "the floating row holds the press's grip: {floating:?} against {release:?} less {grip}"
    );
    assert_eq!(
        floating.origin.y, row.origin.y,
        "the floating row rides the rows' lane"
    );
    visual.simulate_mouse_up(release, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("tab-float-0").is_none(),
        "the drop takes the floating row with it"
    );
    close_probe(visual);
}

/// A row the pointer crosses slides one slot toward the lifted row's
/// own place and stays there while the pointer rests; a release off
/// the strip springs every row back to its flow place.
#[gpui::test]
fn a_crossed_tab_row_slides_one_slot_and_returns_on_a_cancel(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-slides", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let before: Vec<gpui::Pixels> = (0..3)
        .map(|index| bounds_of(&mut visual, tab_row(index)).origin.x)
        .collect();
    let slot = before[1] - before[0];
    let release = drag_row_to(&mut visual, 0, 2);
    settle_the_spring(&mut visual);
    let moved: Vec<gpui::Pixels> = (0..3)
        .map(|index| {
            let selector = if index == 0 {
                "tab-slot-0"
            } else {
                tab_row(index)
            };
            bounds_of(&mut visual, selector).origin.x
        })
        .collect();
    assert_eq!(moved[0], before[0], "the lifted row's own slot stands");
    for index in [1, 2] {
        let slid = f32::from(moved[index]) - (f32::from(before[index]) - f32::from(slot));
        assert!(
            slid.abs() <= 1.,
            "row {index} slid left one slot: {moved:?} against {before:?} (slot {slot:?})"
        );
    }

    // A release off the strip springs them back.
    let row = bounds_of(&mut visual, tab_row(1));
    let away = gpui::Point {
        x: release.x,
        y: row.origin.y + row.size.height + px(30.),
    };
    visual.simulate_mouse_up(away, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    // The probe paints the bands alone: the render that retires a
    // cancelled preview is the shell's own, run here by hand.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            assert!(
                shell.settle_tab_drag(cx),
                "the release off the strip retired the preview"
            );
        });
    });
    settle_the_spring(&mut visual);
    let back: Vec<gpui::Pixels> = (0..3)
        .map(|index| bounds_of(&mut visual, tab_row(index)).origin.x)
        .collect();
    assert_eq!(back, before, "every row springs back to its flow place");
    close_probe(visual);
}

/// A drag frame paints the strip and nothing of the pane: the
/// terminal's rows re-shape none through the gesture (the kept rows'
/// rule, read here through the pane's counter).
#[gpui::test]
fn a_tab_drag_frame_reshapes_no_pane_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    cx.update(|cx| cx.background_executor().allow_parking());
    let (shell, pane) = shell_with_a_live_pane(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
            // The spawned tab is active; the pane lives on tab 0,
            // which the drag's frames must keep painting.
            shell.tabs.activate_index(0);
        });
    });
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(800.), px(600.)),
                    })),
                    ..Default::default()
                },
                |_, _| shell.clone(),
            )
        })
        .expect("open the shell's window");
    let visual = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
    let frame = |visual: &mut gpui::VisualTestContext| {
        visual.run_until_parked();
        visual.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    };
    // The pane paints until its grid stands still.
    let mut standing = None;
    let mut quiet = 0;
    for _ in 0..60 {
        frame(visual);
        let reshaped = visual.update(|_, cx| pane.read(cx).reshaped_rows());
        if standing == Some(reshaped) {
            quiet += 1;
            if quiet >= 3 {
                break;
            }
        } else {
            quiet = 0;
            standing = Some(reshaped);
        }
    }
    let standing = standing.expect("the pane painted");
    drag_row_to(visual, 0, 1);
    for _ in 0..3 {
        frame(visual);
    }
    let after = visual.update(|_, cx| pane.read(cx).reshaped_rows());
    assert_eq!(after, standing, "the drag paints no terminal row");
    visual.update(|window, _| window.remove_window());
}

/// The strip band's handle is the band's own (panel-bands decision
/// 15): a drag on it reaches the shell and resizes the strip band
/// there, and no write lands inside the debounce.
#[gpui::test]
fn a_drag_on_the_strip_band_s_handle_resizes_it_in_the_shell(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let state = absent_panels_state();
    let shell = shell_with_tabs(cx, "strip-drag", 2);
    let mut visual = draw_band_probe(&shell, None, cx);
    let band = bounds_of(&mut visual, "band-tab-strip");
    let (edge, height) = laid_band(&shell, cx, SHELL_BAND_ID).expect("the strip stands");
    // The handle hugs the band's pane-facing edge: its top for a
    // band below the pane, its bottom for one above. The handle is
    // the boundary with the pane, so the pointer grows the band by
    // travelling toward the pane's far side.
    let handle_at_bottom = edge == crate::panels::BandEdge::Top;
    let y = if handle_at_bottom {
        band.origin.y + band.size.height - px(2.)
    } else {
        band.origin.y + px(2.)
    };
    let press = gpui::Point {
        x: band.origin.x + px(100.),
        y,
    };
    let way = if handle_at_bottom { 1.0_f32 } else { -1.0 };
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
        laid_band(&shell, cx, SHELL_BAND_ID),
        Some((edge, height + 30)),
        "the strip band's height grown by the travel past the move that began the drag"
    );
    assert!(!state.exists(), "a drag's moves wait for the debounce");
}

/// The strip band is under the user's control like every band
/// (panel-bands decision 5): its menu's move and hide, and its
/// palette row's toggle, each change the band and reach the state
/// file, never the config.
#[gpui::test]
fn the_strip_band_s_menu_and_palette_row_move_hide_and_show_it_through_the_state_file(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("strip-controls");
    let plugin_dir = ScratchDir::new("strip-controls-plugins");
    std::fs::create_dir_all(plugin_dir.0.join("plugins")).expect("the plugins dir");
    let shell = shell_over_plugins_with_state(plugin_dir.0.join("plugins"), &state, cx);
    keep_scratch(plugin_dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
            shell.tabs.spawn(false);
        });
    });
    let config = cx.update(|cx| shell.read(cx).config.clone());

    // The menu's move: the strip takes the top edge.
    cx.update(|cx| Shell::band_menu_pick(&shell, SHELL_BAND_ID, BandMenuPick::MoveToTop, cx));
    pump_panels(&shell, cx);
    assert_eq!(
        laid_band(&shell, cx, SHELL_BAND_ID),
        Some((
            crate::panels::BandEdge::Top,
            crate::panels::STRIP_BAND_HEIGHT
        )),
        "moved above the pane"
    );
    assert_eq!(
        written_strip(&state),
        Some(crate::panels::BandState {
            edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
            hidden: false,
            height_px: crate::panels::STRIP_BAND_HEIGHT,
        }),
        "the move is written"
    );

    // The menu's hide: the strip lays no row, and its entry says so.
    cx.update(|cx| Shell::band_menu_pick(&shell, SHELL_BAND_ID, BandMenuPick::Hide, cx));
    pump_panels(&shell, cx);
    assert_eq!(laid_band(&shell, cx, SHELL_BAND_ID), None, "hidden");
    assert_eq!(
        written_strip(&state).map(|entry| entry.hidden),
        Some(true),
        "the hide is written"
    );

    // Its palette row brings it back, as it was left.
    cx.update(|cx| shell.update(cx, |shell, cx| shell.toggle_band(SHELL_BAND_ID, cx)));
    pump_panels(&shell, cx);
    assert_eq!(
        laid_band(&shell, cx, SHELL_BAND_ID),
        Some((
            crate::panels::BandEdge::Top,
            crate::panels::STRIP_BAND_HEIGHT
        )),
        "shown again, where it was left"
    );
    assert_eq!(
        written_strip(&state),
        Some(crate::panels::BandState {
            edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
            hidden: false,
            height_px: crate::panels::STRIP_BAND_HEIGHT,
        }),
        "the show is written"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        config,
        "never the config"
    );
}

/// The tab bar's chord is the way back from a hide: `Ctrl+Shift+J`
/// fires the strip band's verb from the default key map, and that
/// verb hides and shows the band through the state file, never the
/// config (the chips band's own chord's shape).
#[gpui::test]
fn the_tab_bar_s_chord_hides_and_shows_the_strip_band_through_the_state_file(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("strip-chord");
    let plugin_dir = ScratchDir::new("strip-chord-plugins");
    std::fs::create_dir_all(plugin_dir.0.join("plugins")).expect("the plugins dir");
    let shell = shell_over_plugins_with_state(plugin_dir.0.join("plugins"), &state, cx);
    keep_scratch(plugin_dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
            shell.tabs.spawn(false);
        });
    });
    let config = cx.update(|cx| shell.read(cx).config.clone());
    let mut visual = draw_band_probe(&shell, None, cx);

    // The chord's action, as the key map resolves the press.
    let pressed = gpui::Keystroke {
        key: "j".to_owned(),
        key_char: None,
        modifiers: gpui::Modifiers {
            control: true,
            shift: true,
            ..gpui::Modifiers::default()
        },
    };
    let chord = crate::terminal::input::matched_action(
        &crate::terminal::input::default_key_binds(),
        &pressed,
    )
    .expect("the chord fires an action");
    assert_eq!(
        chord,
        crate::terminal::input::TermAction::ToggleBand(SHELL_BAND_ID.to_owned()),
        "the strip band's own verb"
    );

    verb(&mut visual, &shell, &chord);
    pump_panels(&shell, cx);
    assert_eq!(
        laid_band(&shell, cx, SHELL_BAND_ID),
        None,
        "hidden by the chord"
    );
    assert_eq!(
        written_strip(&state).map(|entry| entry.hidden),
        Some(true),
        "the hide is written"
    );

    verb(&mut visual, &shell, &chord);
    pump_panels(&shell, cx);
    assert_eq!(
        laid_band(&shell, cx, SHELL_BAND_ID),
        Some((
            crate::panels::BandEdge::Bottom,
            crate::panels::STRIP_BAND_HEIGHT
        )),
        "shown again by the same chord, where it was left"
    );
    assert_eq!(
        written_strip(&state).map(|entry| entry.hidden),
        Some(false),
        "the show is written"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        config,
        "never the config"
    );
}

/// No content lays under the handle (panel-bands decision 25): a
/// band's chips and the strip's tab rows stay clear of the lane
/// the frame keeps at the pane-facing edge, on both band edges. A
/// chip or a row under the lane would hand its press to a resize.
#[gpui::test]
fn chips_and_tab_rows_lay_clear_of_the_handle_s_lane_on_both_band_edges(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
            shell.tabs.spawn(false);
        });
    });
    // Both bands free, a top-anchored drawer: below the pane, the
    // lane at the top of each.
    let mut visual = draw_band_probe(&shell, None, cx);
    let (chips, chip) = (
        bounds_of(&mut visual, "band-chips"),
        bounds_of(&mut visual, "band-chip-chips-cwd"),
    );
    let (strip, row) = (
        bounds_of(&mut visual, "band-tab-strip"),
        bounds_of(&mut visual, "tab-row-0"),
    );
    assert!(
        clear_of_the_lane(chips, chip, crate::panels::BandEdge::Bottom),
        "a chip clear of the lane under it: {chip:?} in {chips:?}"
    );
    assert!(
        clear_of_the_lane(strip, row, crate::panels::BandEdge::Bottom),
        "a tab row clear of the lane under it: {row:?} in {strip:?}"
    );
    close_probe(visual);

    // Both moved to the top edge, the band menu's door: above the
    // pane, the lane at the bottom of each.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            for id in [CHIPS_BAND_ID, SHELL_BAND_ID] {
                shell
                    .bands
                    .get_mut(id)
                    .expect("the band")
                    .move_to(crate::panels::BandEdge::Top);
            }
        });
    });
    let mut visual = draw_band_probe(&shell, None, cx);
    let (chips, chip) = (
        bounds_of(&mut visual, "band-chips"),
        bounds_of(&mut visual, "band-chip-chips-cwd"),
    );
    let (strip, row) = (
        bounds_of(&mut visual, "band-tab-strip"),
        bounds_of(&mut visual, "tab-row-0"),
    );
    assert!(
        clear_of_the_lane(chips, chip, crate::panels::BandEdge::Top),
        "a chip clear of the lane over it: {chip:?} in {chips:?}"
    );
    assert!(
        clear_of_the_lane(strip, row, crate::panels::BandEdge::Top),
        "a tab row clear of the lane over it: {row:?} in {strip:?}"
    );
}

/// The shell's own chip alone stands the chips band (panel-bands
/// decision 8): with the band declared and no view seated in it,
/// nothing stands until a progress item or a paste's refusal is
/// held, and nothing stands again once both are gone. The band's
/// stand rule reads the state its chips are built from.
#[gpui::test]
fn a_native_chip_alone_stands_the_chips_band(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_declared_bands(cx, &["chips"]);
    let standing = |cx: &mut gpui::TestAppContext| -> Vec<String> {
        cx.update(|cx| {
            standing_bands(shell.read(cx), Edge::Top)
                .into_iter()
                .map(|(id, _, _)| id)
                .collect()
        })
    };
    assert_eq!(
        standing(cx),
        Vec::<String>::new(),
        "declared, with no view seated and no chip held: nothing stands"
    );

    // A progress item alone.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_progress = Some(dropterm::core::status::ProgressItem {
                id: "deploy".to_owned(),
                title: "deploy".to_owned(),
                total: Some(10),
                done: 4,
                cancellable: true,
            });
        });
    });
    assert_eq!(
        standing(cx),
        ["chips"],
        "a progress item alone stands the band"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chips").is_some(),
        "the band paints"
    );
    assert!(
        visual.debug_bounds("band-chip-shell-progress").is_some(),
        "with its own chip"
    );
    close_probe(visual);

    // A paste's refusal alone, the progress item gone.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_progress = None;
            shell.paste_refusal = Some((
                dropterm::core::status::PasteRefusal::OverCap,
                Instant::now() + STATUS_REFUSAL_FLASH,
            ));
        });
    });
    assert_eq!(standing(cx), ["chips"], "a refusal alone stands the band");
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chip-shell-refusal").is_some(),
        "with its verdict chip"
    );
    close_probe(visual);

    // Both gone.
    cx.update(|cx| shell.update(cx, |shell, _| shell.paste_refusal = None));
    assert_eq!(
        standing(cx),
        Vec::<String>::new(),
        "and nothing stands again"
    );
}

/// Every band's element hands the shell its two controls, the
/// handle's drag and the menu's picks: the strip band's frame and
/// every other band's view take the same two callbacks, and each
/// routes into the shell. The Kit's menu is reachable by no
/// headless pin (PB8), so the tie is held by its source, the way
/// the New Tab row's is.
#[test]
fn every_band_s_element_reports_its_controls_to_the_shell() {
    let source = include_str!("../../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let bands = production
        .split("fn standing_bands(")
        .nth(1)
        .expect("the bands stand")
        .split("\n    }\n")
        .next()
        .expect("standing_bands' body");
    assert_eq!(
        bands.matches(".on_resize(on_resize)").count(),
        2,
        "the strip band's frame and every other band's view report the drag:\n{bands}"
    );
    assert_eq!(
        bands.matches(".on_menu_pick(on_menu_pick)").count(),
        2,
        "and the menu's picks:\n{bands}"
    );
    let drag = production
        .split("fn band_on_resize(")
        .nth(1)
        .expect("the drag stands")
        .split("\n    }\n")
        .next()
        .expect("band_on_resize's body");
    let picks = production
        .split("fn band_on_menu_pick(")
        .nth(1)
        .expect("the picks stand")
        .split("\n    }\n")
        .next()
        .expect("band_on_menu_pick's body");
    assert!(
        drag.contains("shell.band_resized(id, height, cx)")
            && picks.contains("Self::band_menu_pick(&shell, id, pick, cx)"),
        "and each callback lands in the shell's own door:\n{drag}\n{picks}"
    );
}

/// The column composes through the one composer: no headless test
/// renders the real column, since it needs a live pane, so the tie
/// from `band_column` to the composer is held by its source.
#[test]
fn band_column_composes_its_rows_through_the_one_composer() {
    let source = include_str!("../../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let band = production
        .split("fn band_column(")
        .nth(1)
        .expect("the column stands")
        .split("\n    }\n")
        .next()
        .expect("band_column's body");
    assert!(
        band.contains("crate::panels::column_rows(&self.standing(self.inputs.geometry.edge))")
            && band.contains("Self::column_children(&rows, pane_area, bands)"),
        "the rows come from the band state, and the composer lays them:\n{band}"
    );
}

/// The popup layer wraps the column before the slide applies
/// (settings-popup spec, R7), so show and hide carry the terminal
/// and its popup as one: in the render, the column, then the
/// layer, then the slide, and the terminal's own overlays after.
#[test]
fn the_popup_layer_wraps_the_column_before_the_slide_applies() {
    let source = include_str!("../../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let render = production
        .split("impl gpui::Render for Shell {\n")
        .nth(1)
        .expect("the Shell's render")
        .split("\nimpl Shell {\n")
        .next()
        .expect("the render's own");
    let column = render
        .find("        let column = self.band_column(cx);\n")
        .expect("the column");
    let layer = render
        .find("        let mut band = self.popup_layer(column);\n")
        .expect("the popup layer");
    let slide = render
        .find("        band = self.slide(band);\n")
        .expect("the slide");
    assert!(
        column < layer && layer < slide,
        "the column, then the popup layer, then the slide"
    );
}

/// The column composes its rows around the pane (panel-bands
/// decision 4): the top rows in their order, the pane, then the
/// bottom rows, each row taking its own band's element and the
/// strip row the strip's.
#[gpui::test]
fn the_column_lays_the_top_rows_then_the_pane_then_the_bottom_rows(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let rows = crate::panels::ColumnRows {
        top: vec![
            crate::panels::ColumnRow::Band("logs".to_owned()),
            crate::panels::ColumnRow::Strip,
        ],
        bottom: vec![
            crate::panels::ColumnRow::Band("chips".to_owned()),
            crate::panels::ColumnRow::Band("build".to_owned()),
        ],
    };
    let (_, cx) = cx.add_window_view(|_window, _cx| ColumnHost { rows });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    let mut under = px(0.);
    for selector in ["row-logs", "row-strip", "pane", "row-chips", "row-build"] {
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} lays"));
        assert!(
            bounds.origin.y >= under,
            "{selector} lays under the row before it: {bounds:?}"
        );
        under = bounds.origin.y + bounds.size.height;
    }
}

/// The distinct `(top, bottom)` border widths, in px, of the
/// quads painted in the hairline's color, and how many quads the
/// frame painted in all. The probe draws several frames and the
/// scene keeps a quad for each, so one frame's hairline comes back
/// more than once.
fn hairline_widths(
    visual: &mut gpui::VisualTestContext,
    hairline: gpui::Hsla,
) -> (Vec<(f32, f32)>, usize) {
    visual.update(|window, _cx| {
        let painted = window.painted_quads();
        let mut widths: Vec<(f32, f32)> = Vec::new();
        for quad in painted.iter().filter(|quad| quad.border_color == hairline) {
            let width = (
                quad.border_widths.top.as_f32(),
                quad.border_widths.bottom.as_f32(),
            );
            if !widths.contains(&width) {
                widths.push(width);
            }
        }
        (widths, painted.len())
    })
}

/// The strip band's hairline stands on the edge facing the pane on
/// both band edges (panel-bands open question 7): on the band's
/// top when it sits below the pane, on its bottom when moved
/// above it.
#[gpui::test]
fn the_strip_band_s_hairline_stands_on_the_edge_facing_the_pane_on_both_band_edges(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_, fg) = tab_bar::strip_pair(None);
    let hairline = gpui::Hsla {
        a: tab_bar::BORDER_ALPHA,
        ..fg
    };
    // The free edge of a top-anchored drawer: below the pane.
    let shell = shell_with_tabs(cx, "strip-hairline", 2);
    let mut visual = draw_band_probe(&shell, None, cx);
    let (widths, painted) = hairline_widths(&mut visual, hairline);
    assert!(
        widths.len() == 1 && widths[0].0 > 0. && widths[0].1 == 0.,
        "below the pane the hairline is the band's top edge, and the only one in its color: {widths:?} of {painted} quads"
    );
    close_probe(visual);

    // Moved to the top edge, the band menu's door: above the pane.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .bands
                .get_mut(SHELL_BAND_ID)
                .expect("the strip band")
                .move_to(crate::panels::BandEdge::Top);
        });
    });
    let mut visual = draw_band_probe(&shell, None, cx);
    let (widths, painted) = hairline_widths(&mut visual, hairline);
    assert!(
        widths.len() == 1 && widths[0].0 == 0. && widths[0].1 > 0.,
        "above the pane the hairline is the band's bottom edge, and the only one in its color: {widths:?} of {painted} quads"
    );
}

/// A paneless Shell over a plugin dir whose one manifest declares
/// `bands` and nothing else: no activation, so no script ever
/// loads, and the bands stand by their declarations alone.
fn shell_over_declared_bands(cx: &mut gpui::TestAppContext, bands: &[&str]) -> Entity<Shell> {
    let dir = ScratchDir::new("declared-bands");
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    let declared: Vec<String> = bands
        .iter()
        .map(|id| format!(r#"{{ "id": "{id}" }}"#))
        .collect();
    std::fs::write(
        plugin.join("plugin.json"),
        format!(r#"{{ "bands": [{}] }}"#, declared.join(", ")),
    )
    .expect("the manifest");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
    keep_scratch(dir);
    shell
}

/// The catalog the palette opens over.
fn catalog(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<Command> {
    cx.update(|cx| shell.read(cx).palette_catalog())
}

/// The catalog's `Bands` rows' ids, in catalog order.
fn band_row_ids(catalog: &[Command]) -> Vec<&str> {
    catalog
        .iter()
        .filter(|row| row.section == Section::Bands)
        .map(|row| row.id.as_str())
        .collect()
}

/// The catalog's `Bands` rows' chord hints, in catalog order.
fn band_row_chords(catalog: &[Command]) -> Vec<Option<String>> {
    catalog
        .iter()
        .filter(|row| row.section == Section::Bands)
        .map(|row| row.chord.clone())
        .collect()
}

/// The `Bands` row at `at`, in catalog order.
fn band_row(catalog: &[Command], at: usize) -> &Command {
    catalog
        .iter()
        .filter(|row| row.section == Section::Bands)
        .nth(at)
        .unwrap_or_else(|| panic!("no Bands row {at}"))
}

/// Run a shell verb through the handoff the keyboard and the
/// palette's route share, in the probe's window.
fn verb(
    visual: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    action: &crate::terminal::input::TermAction,
) {
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.shell_verb(action, TabId(0), window, cx);
        });
    });
}

/// The catalog lists one `Bands` row per band, in declaration
/// order, the strip band's first since it is a band too
/// (panel-bands PB12): the chips band's is the registry's
/// `toggle_status_bar` row and the strip's the registry's
/// `toggle_tab_strip` row, each under its default chord, and the
/// others are `toggle_band_<id>` and unbound until bound. No id
/// stands twice in the catalog, and a hidden band keeps its row,
/// since it needs it to come back.
#[expect(
    clippy::too_many_lines,
    reason = "the catalog's one walk: ids, chords, labels, verbs, a bound chord, the script rows' order, and a hidden band's row"
)]
#[gpui::test]
fn the_palette_s_catalog_lists_one_row_per_band_under_bands(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_declared_bands(cx, &["chips", "build", "logs"]);
    let unbound = catalog(&shell, cx);
    assert_eq!(
        band_row_ids(&unbound),
        [
            "toggle_tab_strip",
            "toggle_status_bar",
            "toggle_band_build",
            "toggle_band_logs",
        ],
        "one row per band, in declaration order"
    );
    assert_eq!(
        band_row_chords(&unbound),
        [
            Some("Ctrl + Shift + J".to_owned()),
            Some("Ctrl + Shift + B".to_owned()),
            None,
            None
        ],
        "the strip's and the chips band's chords, and no other"
    );
    assert_eq!(band_row(&unbound, 0).label, "Toggle the tab bar");
    assert_eq!(band_row(&unbound, 1).label, "Toggle the chips band");
    assert_eq!(
        band_row(&unbound, 0).verb,
        Verb::ToggleBand("tab-strip".to_owned()),
        "the strip's row carries its own id"
    );
    assert_eq!(
        band_row(&unbound, 2).verb,
        Verb::ToggleBand("build".to_owned()),
        "the verb carries the band's own id"
    );
    let mut every: Vec<&str> = unbound.iter().map(|row| row.id.as_str()).collect();
    every.sort_unstable();
    let before = every.len();
    every.dedup();
    assert_eq!(
        before,
        every.len(),
        "no id stands twice: the registry's row took its seat under Bands"
    );

    // A chord the user bound reaches its row through the shell's
    // config, the chips band's on its kept id.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let alt = dropterm::core::keybinds::ModifierName::Alt;
            shell.config.custom_key_binds.insert(
                "toggle_status_bar".to_owned(),
                dropterm::core::keybinds::Binding {
                    modifiers: vec![alt],
                    key: "J".to_owned(),
                },
            );
            shell.config.custom_key_binds.insert(
                "toggle_band_build".to_owned(),
                dropterm::core::keybinds::Binding {
                    modifiers: vec![alt],
                    key: "G".to_owned(),
                },
            );
        });
    });
    assert_eq!(
        band_row_chords(&catalog(&shell, cx)),
        [
            Some("Ctrl + Shift + J".to_owned()),
            Some("Alt + J".to_owned()),
            Some("Alt + G".to_owned()),
            None
        ],
        "a customized binding survives on the kept ids, and a band's own id is keybindable"
    );

    // The script commands follow the bands: each row searchable
    // from launch, under the script namespace's id.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.note_script_commands(
                vec![dropterm::core::keybinds::CommandRow {
                    name: "greet".to_owned(),
                    description: "Say hello".to_owned(),
                    plugin: Some("greeter".to_owned()),
                }],
                cx,
            );
        });
    });
    let with_scripts = catalog(&shell, cx);
    let scripts: Vec<(&str, &str)> = with_scripts
        .iter()
        .filter(|row| row.section == Section::ScriptCommands)
        .map(|row| (row.id.as_str(), row.label.as_str()))
        .collect();
    assert_eq!(
        scripts,
        [("script/greet", "Say hello")],
        "one row per script command"
    );
    let last_band = with_scripts
        .iter()
        .rposition(|row| row.section == Section::Bands)
        .expect("the bands list");
    let first_script = with_scripts
        .iter()
        .position(|row| row.section == Section::ScriptCommands)
        .expect("the script commands list");
    assert!(
        last_band < first_script,
        "the bands' rows stand before the script commands'"
    );

    // A hidden band keeps its row.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.toggle_band("build", cx));
    });
    assert_eq!(
        band_row_ids(&catalog(&shell, cx)).len(),
        4,
        "a hidden band still lists: it needs its row to come back"
    );
}

/// The palette opens over the catalog the shell composes: no test
/// opens it without a pane, so the one line is held by its source.
#[test]
fn the_palette_opens_over_the_catalog_the_shell_composes() {
    let source = include_str!("../../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let open = production
        .split("fn toggle_palette(")
        .nth(1)
        .expect("the open stands")
        .split("\n    }\n")
        .next()
        .expect("the open's body");
    assert!(
        open.contains("let catalog = self.palette_catalog();"),
        "the open composes through the one catalog:\n{open}"
    );
    assert_eq!(
        production
            .matches("dropterm::core::palette::compose(")
            .count(),
        1,
        "and that catalog is the one place the catalog is composed"
    );
}

/// The chord hides and shows the chips band through the state
/// file, never the config (panel-bands ruling 32): `Ctrl+Shift+B`
/// resolves to the status bar's verb, and that verb, the band's
/// own verb, and a palette pick's verb all land in one funnel.
#[gpui::test]
fn the_chord_s_verb_hides_and_shows_the_chips_band_through_the_state_file_never_the_config(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-chord");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let config = cx.update(|cx| shell.read(cx).config.clone());
    let mut visual = draw_band_probe(&shell, None, cx);

    // The chord's action, as the key map resolves its registry row.
    let chord = crate::terminal::input::action_from_id("toggle_status_bar")
        .expect("the registry row resolves");
    assert_eq!(chord, crate::terminal::input::TermAction::ToggleStatusBar);
    verb(&mut visual, &shell, &chord);
    assert!(read_chips_band(&shell, cx).1, "hidden by the chord");
    assert!(
        !written(&state, |entry| entry.hidden),
        "the write waits for the tick"
    );
    pump_panels(&shell, cx);
    assert!(
        written(&state, |entry| entry.hidden),
        "written to the state file"
    );

    verb(
        &mut visual,
        &shell,
        &crate::terminal::input::TermAction::ToggleBand(CHIPS_BAND_ID.to_owned()),
    );
    pump_panels(&shell, cx);
    assert!(
        !read_chips_band(&shell, cx).1,
        "shown again by the band's own verb, the palette pick's"
    );
    assert!(written(&state, |entry| !entry.hidden));

    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        config,
        "config.ron's keys are not touched"
    );
}

/// A stale id, a band no plugin declares any more, plans nothing
/// and costs one line: no flag moves and nothing is written.
#[gpui::test]
fn a_stale_band_toggle_plans_nothing_and_costs_one_line(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-stale");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let mut visual = draw_band_probe(&shell, None, cx);
    verb(
        &mut visual,
        &shell,
        &crate::terminal::input::TermAction::ToggleBand("gone".to_owned()),
    );
    assert_eq!(
        read_chips_band(&shell, cx),
        (DeclaredEdge::Free, false, 28),
        "no flag moves"
    );
    pump_panels(&shell, cx);
    assert!(!state.exists(), "nothing is written");
}

/// The drain routes real host events into the band state
/// (panel-bands): a plugin's view seated in a declared band
/// answers an ask, the mirror's fact crosses to it, and the chip
/// paints off the reply that landed through the drain. The
/// paneless floor never dispatches, so the test seeds the host by
/// hand, the ask carrying the mirror a pane'd refresh would hold.
#[gpui::test]
fn the_drain_routes_real_host_events_into_the_band_state(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("segments");
    let plugin = dir.0.join("plugins").join("net");
    std::fs::create_dir_all(&plugin).expect("plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    )
    .expect("fixture manifest");
    std::fs::write(
        plugin.join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.panel_view('net', { container = 'chips', title = 'Net' }, function(ctx)\n\
               return { rows = {\n\
                 { chip = 'cwd', text = 'cwd' },\n\
                 { text = 'ctx:' .. tostring(ctx.cwd) },\n\
               } }\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    // Phase 1: the registry lands. The first pump's startup mark
    // is the work item that loads the script (declared
    // `on_startup`), and the load reports its view through the
    // drain.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pump(cx);
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "net")
        }),
        "the load's view sync must land through the drain"
    );
    // Phase 2: the ask carries the mirror the shell holds, under
    // the token the rail armed, and the reply lands in the state
    // through the drain.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.status_mirror = serde_json::json!({ "cwd": "/home/u/src" });
            shell.panel_ask_tick();
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("net")),
        "the drain must route the ask's reply into the state"
    );
    assert_eq!(
        cx.update(|cx| view_text(shell.read(cx), "net").expect("the view's answer landed")),
        "ctx:/home/u/src",
        "the ctx crossed: the view answered with the mirrored cwd"
    );
    // Phase 2: the band paints the chip off the landed reply.
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chip-net-cwd").is_some(),
        "a real reply lands in the band through the drain"
    );
}

/// The reserved emit's surviving half (panel-bands): a script's
/// `emit('status-refresh')` lands as a dirty request, and the
/// drain's arm marks the rail dirty, so the next ask is due at
/// once, with no interval past.
#[gpui::test]
fn a_scripted_status_refresh_pulls_the_rail_s_ask(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("refresh-pull");
    let plugin = dir.0.join("plugins").join("net");
    std::fs::create_dir_all(&plugin).expect("plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "activation": ["on_startup"] }"#,
    )
    .expect("fixture manifest");
    std::fs::write(
        plugin.join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.panel_view('net', { container = 'right-rail', title = 'Net' }, function()\n\
               return { rows = { { text = 'x' } } }\n\
             end)\n\
             d.on('wake', function() d.emit('status-refresh', {}) end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pump(cx);
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "net")
        }),
        "the load's view sync lands through the drain"
    );
    // The sync arms the boot ask. With it spent, and no interval
    // past (every decision reads the same instant), nothing is due.
    let asked_at = Instant::now();
    let due = |cx: &mut gpui::TestAppContext| {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.panel_rail.requery_due(asked_at, true, None).is_some()
            })
        })
    };
    assert!(due(cx), "the sync arms the boot ask");
    assert!(
        !due(cx),
        "the boot ask spent, and no pull yet: nothing is due with no interval past"
    );
    // The scripted refresh: the host translates the reserved emit
    // into the dirty request, and the drain's arm marks the rail.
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
    let deadline = Instant::now() + Duration::from_secs(5);
    let pulled = loop {
        let pulled = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.panel_rail.requery_due(asked_at, true, None).is_some()
            })
        });
        if pulled || Instant::now() >= deadline {
            break pulled;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(
        pulled,
        "the dirty pull makes the rail's next ask due at once"
    );
}

/// The drain stores the script progress item (progress-slot spec)
/// and the chips band carries it (panel-bands decision 8): the
/// shell's own progress chip paints while an item stands, with no
/// plugin chip beside it, and leaves when the script finishes it.
/// The fixture declares the chips band and seats no view in it, so
/// the band stands on the shell's own chip or not at all.
#[gpui::test]
fn the_drain_stores_the_script_progress_item_and_the_band_carries_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("progress");
    std::fs::create_dir_all(dir.0.join("plugins").join("deploy")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("deploy").join("plugin.json"),
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    )
    .expect("fixture manifest");
    std::fs::write(
            dir.0.join("plugins").join("deploy").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.on('go', function() d.progress.open('deploy', { title = 'Deploying', total = 10 }) end)\n\
             d.on('stop', function() d.progress.finish('deploy') end)",
        )
        .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let send = |event: &str, cx: &mut gpui::TestAppContext| {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: event.to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
    };
    // Drain until the stored item answers a predicate, or the
    // deadline passes: the host thread works off its own clock.
    let settle = |want: fn(Option<&dropterm::core::status::ProgressItem>) -> bool,
                  cx: &mut gpui::TestAppContext| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let stored = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.script_progress.clone()
                })
            });
            if want(stored.as_ref()) || Instant::now() >= deadline {
                return stored;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let item = dropterm::core::status::ProgressItem {
        id: "deploy".to_owned(),
        title: "Deploying".to_owned(),
        total: Some(10),
        done: 0,
        cancellable: false,
    };

    // Before any item: no chip, and no band.
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chips").is_none(),
        "no item, no chip, no band"
    );

    // Open: the drain stores the whole item, and the chips band
    // stands on its own chip.
    send("go", cx);
    assert_eq!(
        settle(|item| item.is_some_and(|item| item.id == "deploy"), cx),
        Some(item.clone()),
        "the drain must store the host's whole item"
    );
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("band-chips").is_some(),
        "the chips band stands on the progress chip alone"
    );
    assert!(
        visual.debug_bounds("band-chip-shell-progress").is_some(),
        "the chips band carries the progress chip"
    );

    // Finish empties the seat, and the chip leaves with it.
    send("stop", cx);
    assert_eq!(
        settle(|item| item.is_none(), cx),
        None,
        "finish empties the seat"
    );
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("band-chip-shell-progress").is_none(),
        "no item, no chip"
    );
    assert!(
        visual.debug_bounds("band-chips").is_none(),
        "and no band: nothing else stands in it"
    );
}
/// The shell's progress chip's address: the shell's own view,
/// the chip `progress`.
fn progress_chip_key() -> ChipKey {
    ChipKey {
        seat: ChipSeat::View(SHELL_CHIPS.to_owned()),
        chip: "progress".to_owned(),
    }
}

/// Click the chips band's progress chip, the item standing: the
/// band reports the click as the shell's own, and the shell forks
/// on the item.
fn click_progress_chip(
    shell: &mut Shell,
    item: dropterm::core::status::ProgressItem,
    cx: &mut Context<Shell>,
) {
    shell.script_progress = Some(item);
    shell.band_chip_pressed(&progress_chip_key(), &ChipClick::Progress, cx);
}

#[gpui::test]
fn a_cancellable_chip_click_emits_the_four_key_cancel_and_a_plain_one_copies(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("progress-click");
    let plugins = dir.0.join("plugins");
    std::fs::create_dir_all(plugins.join("listener")).expect("the plugin dir");
    std::fs::write(plugins.join("listener").join("plugin.lua"), SLOT_ECHO)
        .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    // The startup mark, as the dialog harness sends it (see
    // `mount_dialog_in_shell`): the listener loads behind it, and
    // no pump sends a second.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.startup_marked = true;
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 0 });
        });
    });
    let item = |cancellable: bool| dropterm::core::status::ProgressItem {
        id: "deploy".to_owned(),
        title: "Deploying".to_owned(),
        total: Some(10),
        done: 3,
        cancellable,
    };
    // The listener's echo, read once it lands: the shell drains
    // until the dialog the handler opens is pending.
    let echo = |cx: &mut gpui::TestAppContext| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let pending = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.pending_dialog.clone()
                })
            });
            if pending.is_some() || Instant::now() >= deadline {
                return pending;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };

    // A cancellable chip: the click is the cancel and nothing
    // else. No copy flashes, the chip stays for the script to
    // finish, and the listener hears exactly the four keys.
    cx.update(|cx| shell.update(cx, |shell, cx| click_progress_chip(shell, item(true), cx)));
    assert_eq!(
        cx.update(|cx| {
            shell
                .read(cx)
                .chip_copied
                .as_ref()
                .map(|(key, _)| key.clone())
        }),
        None,
        "the cancel click copies nothing"
    );
    assert!(
        cx.update(|cx| shell.read(cx).script_progress.is_some()),
        "the chip stays until the script finishes it"
    );
    let spec = echo(cx).expect("the listener heard the cancel");
    assert_eq!(
        spec.title, "element_id kind slot surface | cancel | deploy | - | -",
        "exactly the contract's four keys: surface, slot, element_id, kind"
    );

    // A plain chip: the click is the band's copy, and nothing
    // rides the bus. The echo above is the positive control.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.pending_dialog = None;
            shell.chip_copied = None;
        });
    });
    cx.update(|cx| shell.update(cx, |shell, cx| click_progress_chip(shell, item(false), cx)));
    assert_eq!(
        cx.update(|cx| {
            shell
                .read(cx)
                .chip_copied
                .as_ref()
                .map(|(key, _)| key.clone())
        }),
        Some(progress_chip_key()),
        "the copy verb ran: its flash stands on the progress chip"
    );
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard())
            .and_then(|copied| copied.text()),
        Some("Deploying 30%".to_owned()),
        "the display without the glyph, the copy segments' payload"
    );
    let deadline = Instant::now() + Duration::from_millis(400);
    while Instant::now() < deadline {
        let heard = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.pending_dialog.is_some()
            })
        });
        assert!(!heard, "a plain chip's click emits nothing");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The shell's own progress chip leads the chips band, and gives
/// its seat first when the band overflows (panel-bands decision
/// 8): a column with room for the plugin chips and none for it
/// beside them keeps the plugin chips and drops it. A band
/// overflows only at its cap, so the column is one too short for
/// a second row: left to grow, the band would wrap the chip
/// instead. The widths are read off a wide frame, and that window
/// closes before the narrow one opens: two probe windows painting
/// one shell's bands would fight over one recorder cell and never
/// settle.
/// The pasted chip's click (py-6 revival): the closed action
/// set's second word is the images panel's door, the one the
/// band menu row and the chord ride. The chip is a view chip —
/// the core chips' own seat here — and the panel opens over the
/// active tab, wherever the chip sits.
#[gpui::test]
fn a_chip_s_open_images_panel_action_opens_the_panel(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("images-chip-click");
    let plugins = dir.0.join("plugins");
    std::fs::create_dir_all(&plugins).expect("the plugins dir");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    let key = ChipKey {
        seat: ChipSeat::View("core-chips".to_owned()),
        chip: "pasted".to_owned(),
    };
    assert!(
        !cx.update(|cx| shell.read(cx).images_panel.is_open()),
        "the panel starts closed"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.band_chip_pressed(
                &key,
                &ChipClick::Action(dropterm::core::slots::ChipAction::OpenImagesPanel),
                cx,
            );
        });
    });
    assert!(
        cx.update(|cx| shell.read(cx).images_panel.is_open()),
        "the click is the panel's door"
    );
}

#[gpui::test]
fn the_progress_chip_leads_the_chips_band_and_drops_first(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(
        cx,
        "    { chip = 'a', text = 'a' },\n    { chip = 'b', text = 'b' },",
    );
    column_height(&shell, cx, 56.);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_progress = Some(dropterm::core::status::ProgressItem {
                id: "deploy".to_owned(),
                title: "deploy".to_owned(),
                total: Some(10),
                done: 4,
                cancellable: true,
            });
        });
    });
    // Wide: the progress chip leads, left of the first plugin chip.
    let mut wide = draw_band_probe(&shell, Some(2000.0), cx);
    let progress = wide
        .debug_bounds("band-chip-shell-progress")
        .expect("the progress chip paints");
    let a = wide
        .debug_bounds("band-chip-chips-a")
        .expect("the first plugin chip");
    let band = wide.debug_bounds("band-chips").expect("the band");
    assert!(
        progress.origin.x + progress.size.width <= a.origin.x,
        "the progress chip leads: {progress:?} before {a:?}"
    );
    // The band's own padding at each end is read off the wide frame.
    let pad = progress.origin.x - band.origin.x;
    wide.update(|window, _| window.remove_window());
    cx.run_until_parked();
    // A column with room for the progress chip alone, and for the
    // two plugin chips together, but not for all three: beside the
    // whole progress chip no plugin chip seats, the elision remedy
    // seats the first beside an elided one and drops the second, and
    // only the progress chip giving its seat first leaves the two
    // plugin chips standing.
    let narrow = progress.size.width + 2.0 * pad + gpui::px(2.0);
    let mut narrow_view = draw_band_probe(&shell, Some(f32::from(narrow)), cx);
    assert!(
        narrow_view
            .debug_bounds("band-chip-shell-progress")
            .is_none(),
        "the progress chip gives its seat first"
    );
    assert!(
        narrow_view.debug_bounds("band-chip-chips-a").is_some()
            && narrow_view.debug_bounds("band-chip-chips-b").is_some(),
        "and the plugin chips stand"
    );
}
/// The paste-refusal verdict is the shell's own chip (panel-bands
/// decision 8, this plan's default 1): it stands on the chips band
/// while its window stands, behind the progress chip and before
/// the plugin chips, and one refresh past its window retires it.
#[gpui::test]
fn the_refusal_chip_stands_on_the_chips_band_for_its_window(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_progress = Some(dropterm::core::status::ProgressItem {
                id: "deploy".to_owned(),
                title: "deploy".to_owned(),
                total: Some(10),
                done: 4,
                cancellable: true,
            });
            shell.paste_refusal = Some((
                dropterm::core::status::PasteRefusal::OverCap,
                Instant::now() + STATUS_REFUSAL_FLASH,
            ));
        });
    });
    let mut visual = draw_band_probe(&shell, Some(2000.0), cx);
    let progress = visual
        .debug_bounds("band-chip-shell-progress")
        .expect("the progress chip paints");
    let refusal = visual
        .debug_bounds("band-chip-shell-refusal")
        .expect("the refusal chip paints");
    let first = visual
        .debug_bounds("band-chip-chips-cwd")
        .expect("the first plugin chip");
    assert!(
        progress.origin.x + progress.size.width <= refusal.origin.x
            && refusal.origin.x + refusal.size.width <= first.origin.x,
        "the shell's chips lead, the progress chip first: {progress:?} {refusal:?} {first:?}"
    );
    // The window passes: one refresh retires the chip, and the
    // progress chip stays.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            if let Some((_, until)) = shell.paste_refusal.as_mut() {
                *until = Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .expect("a second ago stands");
            }
        });
    });
    cx.update(|cx| shell.update(cx, Shell::refresh_status_band));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("band-chip-shell-refusal").is_none(),
        "past its window the chip is gone"
    );
    assert!(
        visual.debug_bounds("band-chip-shell-progress").is_some(),
        "and the progress chip stays"
    );
}
