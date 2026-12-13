use super::*;

use crate::app_shell::panels::Parked;
// --- the Panel calls through the shell (panel-verbs spec) ---

/// `panel_plugins`' dir plus the eager `caller`, whose `go`
/// handler runs `body`.
fn panel_call_plugins(tag: &str, body: &str) -> (ScratchDir, std::path::PathBuf) {
    let (dir, root) = panel_plugins(tag);
    let caller = root.join("caller");
    std::fs::create_dir_all(&caller).expect("the plugin dir");
    std::fs::write(
        caller.join("plugin.lua"),
        format!("local d = require('dropterm')\nd.on('go', function(p)\n{body}\nend)"),
    )
    .expect("the fixture writes");
    (dir, root)
}

/// A Shell over `panel_plugins`' dir and no state file, the rail's
/// gate on, never told to `go`: the twin a pin moves by hand.
fn shell_with_a_panel_and_no_caller(tag: &str, cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (dir, root) = panel_plugins(tag);
    keep_scratch(dir);
    shell_over_panel_plugins(&root, &absent_panels_state(), cx)
}

/// A Shell over `panel_call_plugins` and no state file, the rail's
/// gate on, drained past its load.
fn shell_with_a_panel_caller(
    tag: &str,
    body: &str,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    let (dir, root) = panel_call_plugins(tag, body);
    keep_scratch(dir);
    shell_over_panel_plugins(&root, &absent_panels_state(), cx)
}

/// The `wake` event over the real host, with a payload: the boot's
/// first work item, so the loads run.
fn wake_the_host_with(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    payload: serde_json::Value,
) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload,
                });
        });
    });
}

/// The `go` event over the real host, with a payload.
fn go_with(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, payload: serde_json::Value) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "go".to_owned(),
                    payload,
                });
        });
    });
}

/// The floating list, front last.
fn floating_list(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> Vec<String> {
    cx.update(|cx| shell.read(cx).floating.floating().to_vec())
}

/// What a move leaves in the shell: the floating list, the
/// standing Panels, the rail's views with whether each has
/// content, and the rail's two gap lines as the next tick would
/// say them.
type MoveLeaves = (
    Vec<String>,
    crate::panels::PanelRegistry,
    Vec<(String, bool)>,
    Vec<String>,
);

fn after_a_move(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> MoveLeaves {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let rail = shell
                .panel_rail
                .rail_views()
                .into_iter()
                .map(|view| {
                    let content = shell.panel_rail.has_content(&view.id);
                    (view.id, content)
                })
                .collect();
            (
                shell.floating.floating().to_vec(),
                shell.panels.clone(),
                rail,
                shell.note_rail_sections(),
            )
        })
    })
}

/// A `float` call leaves the shell as the pop-out icon's `pop_out`
/// does, and a `dock` call as the dock button's `dock_panel` does:
/// the floating list, the Panels, the rail's views and their
/// content, and the two gap lines all read the same on a twin
/// shell moved by hand.
#[gpui::test]
fn a_panel_call_leaves_the_shell_as_the_buttons_do(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let by_call = shell_with_a_panel_caller(
        "panel-call-twins-call",
        "if p.step == 'float' then d.panels.float('review'); d.panels.float('walk')\n\
             elseif p.step == 'dock' then d.panels.dock('walk') end",
        cx,
    );
    let by_hand = shell_with_a_panel_and_no_caller("panel-call-twins-hand", cx);
    for shell in [&by_call, &by_hand] {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections = Some(section_list(&["loose", "notes", "tasks"]));
                // The gap lines' first word, had before the move.
                shell.note_rail_sections();
            });
        });
    }
    // Each batch ends on a call whose effect only it leaves, so
    // the drain reads the batch whole.
    let float = || serde_json::json!({ "step": "float" });
    let dock = || serde_json::json!({ "step": "dock" });
    go_with(&by_call, cx, float());
    assert!(
        drain_until(cx, &by_call, |shell| shell.floating.floating().len() == 2),
        "the two floats landed"
    );
    go_with(&by_call, cx, dock());
    assert!(
        drain_until(cx, &by_call, |shell| shell.floating.floating().len() == 1),
        "and the dock behind them"
    );
    cx.update(|cx| {
        by_hand.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
            shell.dock_panel("walk", cx);
        });
    });
    assert_eq!(
        floating_list(cx, &by_call),
        vec!["review".to_owned()],
        "the calls float review and leave walk docked"
    );
    assert_eq!(
        floating_list(cx, &by_hand),
        vec!["review".to_owned()],
        "so do the buttons"
    );
    let called = after_a_move(cx, &by_call);
    let pressed = after_a_move(cx, &by_hand);
    assert_eq!(
        called, pressed,
        "the call and the button leave the same shell"
    );
    assert_eq!(called.3, Vec::<String>::new(), "a float is no gap");
}

/// `open` performs the declared act and never docks: with the rail
/// on, a `reveal` Panel flashes and a `float` Panel pops out; with
/// the rail off, the `reveal` Panel floats. On a floating Panel
/// `open` raises it and leaves it floating, where the row's summon
/// on the same state docks it.
#[gpui::test]
fn a_panel_call_open_performs_the_declared_act_and_never_docks(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel_caller(
        "panel-call-open",
        "if p.act == 'review' then d.panels.open('review')\n\
             elseif p.act == 'walk' then d.panels.open('walk') end",
        cx,
    );
    let review = || serde_json::json!({ "act": "review" });
    let walk = || serde_json::json!({ "act": "walk" });

    go_with(&shell, cx, review());
    assert!(
        drain_until(cx, &shell, |shell| shell.reveal_flash.is_some()),
        "the rail on, the call reveals"
    );
    assert_eq!(reveal_seat(cx, &shell).as_deref(), Some("review"));
    assert!(!floats(cx, &shell, "review"), "and floats nothing");
    // The reveal's seat outlives its ring; clear it so the next
    // half's "nothing flashes" reads this call alone.
    cx.update(|cx| shell.update(cx, |shell, _| shell.reveal_flash = None));

    go_with(&shell, cx, walk());
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("walk")),
        "a `float` Panel's call floats it, the rail on"
    );

    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    go_with(&shell, cx, review());
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the rail off, nothing could show it: the call floats"
    );
    assert_eq!(reveal_seat(cx, &shell), None, "and nothing flashes");

    // Both floating, `walk` in front: the call raises `review`
    // and docks nothing.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("walk", cx);
            shell.reveal_flash = None;
        });
    });
    assert_eq!(
        floating_list(cx, &shell),
        vec!["review".to_owned(), "walk".to_owned()],
        "walk in front"
    );
    go_with(&shell, cx, review());
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .floating
                .floating()
                .last()
                .is_some_and(|front| front == "review")
        }),
        "the call raises review"
    );
    assert_eq!(
        floating_list(cx, &shell),
        vec!["walk".to_owned(), "review".to_owned()],
        "both floating, review in front: open never docks"
    );
    assert_eq!(reveal_seat(cx, &shell), None);

    // The row on the same state: its pick docks.
    summon(cx, &shell, "review");
    assert!(
        !floats(cx, &shell, "review") && floats(cx, &shell, "walk"),
        "where the row's summon docks it"
    );
}

/// `dock` on a docked Panel changes nothing and writes nothing: no
/// window, no reveal, and no state file.
#[gpui::test]
fn a_panel_call_dock_on_a_docked_panel_changes_nothing_and_writes_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-call-dock");
    let (dir, root) = panel_call_plugins(
        "panel-call-dock",
        "d.panels.dock('review')\nd.output('docked')",
    );
    keep_scratch(dir);
    let shell = shell_over_panel_plugins(&root, &state, cx);
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "caller", "docked"
        )),
        "the call landed behind the load"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(shell.floating.is_empty(), "nothing floats");
        assert!(shell.reveal_flash.is_none(), "nothing flashes");
        assert!(shell.bands_due.is_none(), "nothing is due to write");
    });
    assert!(!state.exists(), "and no state file was written");
}

/// A call from a `slot-event` handler (a row's press) and from a
/// panel view's handler (its ask) lands in the shell, where the
/// `send_text` beside each call has no ctx tab and drops: the
/// press floats the Panel, the ask docks it again.
#[gpui::test]
fn a_panel_call_from_a_press_handler_and_from_a_view_handler_lands(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (dir, root) = panel_plugins("panel-call-handlers");
    keep_scratch(dir);
    std::fs::create_dir_all(root.join("caller")).expect("the plugin dir");
    std::fs::write(
        root.join("caller").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('slot-event', function(p)\n\
             if p.kind == 'press' then\n\
             d.send_text('nope')\n\
             d.panels.float('review')\n\
             d.output('pressed')\n\
             end\n\
             end)\n\
             d.panel_view('asked', { container = 'right-rail', title = 'Asked' }, function()\n\
             d.send_text('nope')\n\
             d.panels.dock('review')\n\
             return { rows = { { text = 'asked row' } } }\n\
             end)",
    )
    .expect("the fixture writes");
    let shell = shell_over_plugins(root, cx);
    // The boot's wake, as `shell_over_panel_plugins` sends it.
    wake_the_host_with(&shell, cx, serde_json::json!({}));
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 4),
        "the registry's report lands: the fixture's three and the caller's"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("asked")),
        "the boot ask ran the view's handler once, on a docked Panel"
    );
    assert!(!floats(cx, &shell, "review"));

    // A row's press, the rail's own event.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.emit_slot_event(&dropterm::core::slots::SlotEvent {
                surface: "rail".to_owned(),
                slot: "tasks".to_owned(),
                element_id: "0".to_owned(),
                kind: "press".to_owned(),
                request_id: None,
                value: None,
            });
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "caller", "pressed"
        )),
        "the press's handler ran to its channel"
    );
    assert!(
        floats(cx, &shell, "review"),
        "and its call floated the Panel"
    );

    // The view's ask, on the next show.
    show_the_surface(&shell, cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| !shell.floating.floats("review")),
        "the ask's call docks the Panel"
    );
}

/// `float` on a declared, memberless Panel parks the float and
/// wakes its sleeping declarer; the report that follows floats
/// the Panel, the rail on. `dock` on the same Panel parks nothing
/// and wakes nobody: the declarer stays asleep.
#[gpui::test]
fn a_panel_call_float_on_a_sleeping_declarer_s_panel_parks_the_float_and_wakes_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (dir, root) = wake_plugins("panel-call-wake");
    std::fs::create_dir_all(root.join("caller")).expect("the plugin dir");
    std::fs::write(
        root.join("caller").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('dock', function() d.panels.dock('inbox'); d.output('docked') end)\n\
             d.on('float', function() d.panels.float('inbox') end)",
    )
    .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_wake_plugins(&root, cx);

    let docked = |shell: &Shell| channel_stands(shell, "caller", "docked");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "dock".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(drain_until(cx, &shell, docked), "the dock call landed");
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(shell.pending_summons.is_empty(), "dock parks nothing");
        assert!(
            shell.panel_views.is_empty(),
            "and wakes nobody: the declarer is still asleep, no view reported"
        );
    });

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "float".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| !shell.pending_summons.is_empty()),
        "the float parks on the wake"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell
                .pending_summons
                .iter()
                .map(|(id, kind)| (id.clone(), *kind))
                .collect::<Vec<_>>(),
            vec![("inbox".to_owned(), Parked::Float(None))],
            "parked with its kind, and no suggestion"
        );
    });
    assert!(
        !floats(cx, &shell, "inbox"),
        "and nothing moves before the report"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.pending_summons.is_empty()),
        "the report that follows the wake performs the parked float"
    );
    assert!(
        floats(cx, &shell, "inbox"),
        "floated, the rail on: whatever the declared act"
    );
    assert_eq!(reveal_seat(cx, &shell), None, "and not flashed");
}

/// A call naming a Panel the registry lost costs one line and
/// moves nothing. The line goes to stdout, so the pin reads the
/// source, as the tab verbs' does.
#[gpui::test]
fn a_panel_call_naming_a_lost_panel_costs_one_line_and_moves_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel_and_no_caller("panel-call-lost", cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            for call in [
                dropterm::core::lua_host::PanelCall::Float,
                dropterm::core::lua_host::PanelCall::Open,
                dropterm::core::lua_host::PanelCall::Dock,
            ] {
                shell.apply_panel_verb(call, "gone", None, cx);
            }
        });
    });
    assert!(cx.update(|cx| shell.read(cx).floating.is_empty()));
    assert_eq!(reveal_seat(cx, &shell), None);
    assert!(
        cx.update(|cx| shell.read(cx).pending_summons.is_empty()),
        "a lost Panel wakes nobody"
    );
    let production = module_text();
    assert!(
        production.contains("dropterm: panels: {} dropped: no panel '{id}' stands"),
        "the shell's one refusal is one line"
    );
}

/// The mirror's push sends the registry's ids, in row order, when
/// they changed, and nothing when they did not: a hand-fed carry
/// survives a push with no change, and a Shell whose registry is
/// empty never spawns the host over it.
#[gpui::test]
fn a_panel_call_mirror_push_sends_a_change_and_nothing_otherwise(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (empty_dir, root) = panel_call_plugins("panel-push-empty", "unused");
    std::fs::remove_dir_all(root.join("walk")).expect("the fixture's plugins leave");
    std::fs::remove_dir_all(root.join("neighbor")).expect("the fixture's plugins leave");
    let empty_shell = shell_over_plugins(root, cx);
    keep_scratch(empty_dir);
    for _ in 0..2 {
        cx.update(|cx| empty_shell.update(cx, |shell, _| Shell::push_panels_mirror(shell)));
    }
    assert!(
        !cx.update(|cx| empty_shell.read(cx).lua_host.spawned()),
        "an empty registry pushes nothing: the host stays dormant"
    );

    let (dir, root) = panel_call_plugins(
        "panel-push",
        "if d.panels.open('ghost') then d.output('ghost-stands') end",
    );
    std::fs::remove_dir_all(root.join("walk")).expect("the fixture's plugins leave");
    std::fs::remove_dir_all(root.join("neighbor")).expect("the fixture's plugins leave");
    std::fs::create_dir_all(root.join("dev")).expect("the plugin dir");
    std::fs::write(
        root.join("dev").join("plugin.json"),
        r#"{ "panels": [{ "id": "dev", "title": "Dev" }] }"#,
    )
    .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(root, cx);
    assert!(
        !cx.update(|cx| shell.read(cx).lua_host.spawned()),
        "nothing was sent at construction"
    );
    cx.update(|cx| shell.update(cx, |shell, _| Shell::push_panels_mirror(shell)));
    assert_eq!(
        cx.update(|cx| shell.read(cx).panels_mirror.clone()),
        vec!["dev".to_owned()],
        "the registry's ids, in row order: the declared Panel alone"
    );
    assert!(
        cx.update(|cx| shell.read(cx).lua_host.spawned()),
        "the change crossed: the push is the host's first work item"
    );
    // A carry fed by hand, with an id the registry never held.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::PanelsSync {
                    panels: vec!["dev".to_owned(), "ghost".to_owned()],
                });
            // The tick's push again: no change, so nothing crosses.
            Shell::push_panels_mirror(shell);
        });
    });
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell,
            "caller",
            "ghost-stands"
        )),
        "no redundant push replaced the carry: the hand-fed id still stands"
    );
}

// --- the suggestion through the shell (panel-verbs, PV3) ---

/// The caller's `go` body: a `float` of `review` with the bounds
/// `text` suggests.
fn suggesting(text: &str) -> String {
    format!("d.panels.float('review', {text})")
}

/// The suggested place of the pins: 40 by 48, 560 by 320.
const ASKED: crate::panels::PanelBounds = crate::panels::PanelBounds {
    x: 40.,
    y: 48.,
    w: 560.,
    h: 320.,
};

/// A Shell over `panel_call_plugins` and a chosen state file,
/// drained past its load.
fn shell_with_a_suggesting_caller(
    tag: &str,
    body: &str,
    state: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    let (dir, root) = panel_call_plugins(tag, body);
    keep_scratch(dir);
    shell_over_panel_plugins(&root, state, cx)
}

/// A call that floats a docked Panel opens the window at the
/// suggested bounds, and the state file is written once with the
/// entry; the same call after a dock writes nothing and floats
/// the Panel at the suggestion again.
#[gpui::test]
fn a_panel_call_suggestion_places_the_first_open_and_is_written_once(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-place");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-place",
        &suggesting("{ x = 40, y = 48, width = 560, height = 320 }"),
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(40.), px(48.), px(560.), px(320.)),
        "at the suggestion"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_some()),
        "the entry is due to write"
    );
    pump_panels(&shell, cx);
    assert_eq!(
        written_file(&state).panels.get("review").copied(),
        Some(ASKED),
        "the file holds the suggestion"
    );
    let once = modified(&state);
    pump_panels(&shell, cx);
    assert_eq!(
        modified(&state),
        once,
        "nothing pending after it: written once"
    );

    // Docked by the button, then the same call again.
    cx.update(|cx| shell.update(cx, |shell, cx| shell.dock_panel("review", cx)));
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "and floats it again"
    );
    draw_a_frame(&mut visual);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(40.), px(48.), px(560.), px(320.)),
        "at the suggestion again: its entry stands"
    );
    pump_panels(&shell, cx);
    assert_eq!(modified(&state), once, "and writes nothing");
}

/// A suggestion is clamped at paint, like every geometry, and the
/// file holds what the plugin asked.
#[gpui::test]
fn a_panel_call_suggestion_is_clamped_at_paint_and_the_file_holds_what_was_asked(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-clamp");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-clamp",
        &suggesting("{ x = -50, y = 48, width = 100, height = 320 }"),
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(0.), px(48.), px(240.), px(320.)),
        "a place off the left edge paints at 0, a width under the minimum at 240"
    );
    pump_panels(&shell, cx);
    assert_eq!(
        written_file(&state).panels.get("review").copied(),
        Some(crate::panels::PanelBounds {
            x: -50.,
            y: 48.,
            w: 100.,
            h: 320.
        }),
        "the file holds what was asked, unclamped"
    );
}

/// A suggestion on a floating Panel raises it and moves nothing:
/// the window stays where it was and nothing is written.
#[gpui::test]
fn a_panel_call_suggestion_on_a_floating_panel_raises_it_and_moves_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-floating");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-floating",
        &suggesting("{ x = 40, y = 48, width = 560, height = 320 }"),
        &state,
        cx,
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let before = xywh(&mut visual, "panel-float-review");
    assert_eq!(
        before,
        (px(504.), px(48.), px(480.), px(320.)),
        "the cascade's place, `walk` in front"
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell
            .floating
            .floating()
            .last()
            .is_some_and(|front| front == "review")),
        "raised to the front"
    );
    draw_a_frame(&mut visual);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        before,
        "and never moves"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "nothing to write"
    );
    assert!(!state.exists(), "and no file");
}

/// A suggestion loses to the file's entry: the window opens where
/// the file remembers and the file stands.
#[gpui::test]
fn a_panel_call_suggestion_loses_to_the_file_s_entry(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-filed");
    let remembered = crate::panels::PanelBounds {
        x: 100.,
        y: 120.,
        w: 400.,
        h: 300.,
    };
    let mut file = crate::panels::PanelsFile::default();
    file.panels.insert("review".to_owned(), remembered);
    std::fs::write(&state, file.encode()).expect("the state file writes");
    let before = modified(&state);
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-filed",
        &suggesting("{ x = 40, y = 48, width = 560, height = 320 }"),
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(100.), px(120.), px(400.), px(300.)),
        "the file's entry wins"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "nothing to write"
    );
    pump_panels(&shell, cx);
    assert_eq!(modified(&state), before, "and the file stands");
}

/// A suggestion loses to the user's drag: after a drag and a dock,
/// a call with a suggestion floats the Panel where the drag left
/// it.
#[gpui::test]
fn a_panel_call_suggestion_loses_to_the_user_s_drag(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-drag");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-drag",
        &suggesting("{ x = 40, y = 48, width = 560, height = 320 }"),
        &state,
        cx,
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    drag_window(
        &mut visual,
        "panel-float-review",
        gpui::point(px(100.), px(10.)),
        // 30 px right asks for x = 534; a 480-wide window in a
        // 1000-wide drop-down stops at 520.
        &[(30., 40.)],
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.dock_panel("review", cx)));
    pump_panels(&shell, cx);
    let after_the_drag = modified(&state);
    assert_eq!(
        written_file(&state).panels.get("review").copied(),
        Some(crate::panels::PanelBounds {
            x: 520.,
            y: 88.,
            w: 480.,
            h: 320.
        }),
        "the drag's entry is the file's, the drag clamped at the window's edge"
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    draw_a_frame(&mut visual);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(520.), px(88.), px(480.), px(320.)),
        "where the drag left it, not at the suggestion"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "the suggestion wrote nothing"
    );
    assert_eq!(modified(&state), after_the_drag, "and the file stands");
}

/// A suggestion on a reveal is dropped: the members flash where
/// they stand and no file is written.
#[gpui::test]
fn a_panel_call_suggestion_on_a_reveal_writes_no_file(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-reveal");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-reveal",
        "d.panels.open('review', { x = 40, y = 48, width = 560, height = 320 })",
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.reveal_flash.is_some()),
        "the rail on, the call reveals"
    );
    assert!(!floats(cx, &shell, "review"), "and floats nothing");
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "the suggestion wrote nothing"
    );
    assert!(!state.exists(), "and no file");
}

/// A malformed suggestion floats the Panel where the cascade puts
/// it and writes nothing.
#[gpui::test]
fn a_panel_call_suggestion_that_is_malformed_floats_at_the_cascade_and_writes_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-malformed");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-malformed",
        &suggesting("{ x = 40 }"),
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(504.), px(48.), px(480.), px(320.)),
        "the cascade's first place"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "nothing to write"
    );
    assert!(!state.exists(), "and no file");
}

/// A parked `float` carries its suggestion, and the report's float
/// opens at it.
#[gpui::test]
fn a_panel_call_parked_float_carries_its_suggestion(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (dir, root) = wake_plugins("panel-suggestion-parked");
    std::fs::create_dir_all(root.join("caller")).expect("the plugin dir");
    std::fs::write(
        root.join("caller").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('float', function()\n\
             d.panels.float('inbox', { x = 40, y = 48, width = 560, height = 320 })\n\
             end)",
    )
    .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_wake_plugins(&root, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "float".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| !shell.pending_summons.is_empty()),
        "the float parks on the wake"
    );
    let parked: Vec<(String, Parked)> = cx.update(|cx| {
        shell
            .read(cx)
            .pending_summons
            .iter()
            .map(|(id, parked)| (id.clone(), *parked))
            .collect()
    });
    assert_eq!(
        parked,
        vec![(
            "inbox".to_owned(),
            Parked::Float(Some(dropterm::core::lua_host::PanelSuggestion {
                x: 40.,
                y: 48.,
                w: 560.,
                h: 320.
            }))
        )],
        "parked with its kind and its suggestion"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.pending_summons.is_empty()),
        "the report that follows the wake performs the parked float"
    );
    assert!(floats(cx, &shell, "inbox"), "floated");
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-inbox"),
        (px(40.), px(48.), px(560.), px(320.)),
        "the report's float opens at the suggestion"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_some()),
        "and the entry is due to write"
    );
}

/// `drain_until` stops at the first host event that satisfies its
/// predicate, even when a later event that reverses the state is
/// already queued behind it in the host channel.
#[gpui::test]
fn drain_until_stops_before_a_queued_reversing_event(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let marker_dir = ScratchDir::new("drain-until-stop");
    let marker = marker_dir.0.join("queued");
    let shell = shell_with_a_panel_caller(
        "drain-until-stop",
        "d.panels.float('review')\n\
         d.panels.dock('review')\n\
         local f = assert(io.open(p.path, 'w'))\n\
         f:close()",
        cx,
    );
    go_with(&shell, cx, serde_json::json!({ "path": marker }));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !marker.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        marker.exists(),
        "both panel verbs are queued in the channel"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "stops on the float before consuming the queued dock"
    );
    assert!(
        drain_until(cx, &shell, |shell| !shell.floating.floats("review")),
        "the queued dock still lands on the next drain"
    );
}
