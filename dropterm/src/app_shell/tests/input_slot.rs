use super::*;
// --- the dialog's outcomes through the shell (input-slot, IS2) ---

/// A Shell over a plugins dir holding the slot-event listener,
/// with the given dialog mounted as a probe window's root: the
/// shell's own `mount_dialog` built the dialog and its sink, the
/// real bus carries what the sink emits, and the listener's
/// dialog comes back as the shell's pending spec.
fn mount_dialog_in_shell(
    cx: &mut gpui::TestAppContext,
    spec: dropterm::core::slots::DialogSpec,
) -> (
    gpui::VisualTestContext,
    Entity<Shell>,
    Entity<crate::dialog_slot::DialogSlot>,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("dialog-outcome");
    let plugins = dir.0.join("plugins");
    std::fs::create_dir_all(plugins.join("listener")).expect("the plugin dir");
    std::fs::write(plugins.join("listener").join("plugin.lua"), SLOT_ECHO)
        .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    // The startup mark, as the pump sends it: the interpreter
    // holds its startup window for it before it takes work. The
    // shell is then marked as having sent it, so a pumped test's
    // pump sends no second mark: on a host whose scripts are
    // already scanned, a mark requests an interpreter reload
    // (`lua_host.rs`), which is not what these pins test. The
    // scaffold's startup Toggle comes out for the same reason: it
    // would close a standing dialog on the first pump, while in
    // production the startup action fires once at boot, before
    // any dialog exists.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.startup_marked = true;
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 0 });
        });
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(1000.), px(800.)),
                })),
                ..Default::default()
            },
            |window, cx| {
                shell.update(cx, |shell, cx| shell.mount_dialog(spec, window, cx));
                shell
                    .read(cx)
                    .dialog
                    .clone()
                    .expect("the dialog took the seat")
            },
        )
        .expect("the window opens")
    });
    let dialog = cx.update(|cx| window.root(cx).expect("the dialog is its window's root"));
    let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
    // The harness binds the dialog's own Escape chord, as the
    // shell's boot does.
    cx.update(|_window, cx| {
        cx.bind_keys([gpui::KeyBinding::new(
            "escape",
            DismissDialog,
            Some("dialog"),
        )]);
    });
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    (cx, shell, dialog)
}

/// Drain the shell's host the way the pump does until the
/// listener's echo dialog lands as the shell's pending spec, or
/// the deadline passes (the lua-host tests' own wait-for-the-reply
/// rule: no silence heuristic). The shell's boot asks are round
/// trips only the drain answers, so a test that never drains
/// parks the interpreter behind them.
fn echoed_dialog_title(cx: &mut gpui::VisualTestContext, shell: &Entity<Shell>) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let pending = cx.update(|_window, cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.pending_dialog.as_ref().map(|spec| spec.title.clone())
            })
        });
        if pending.is_some() || Instant::now() >= deadline {
            return pending;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// An input dialog spec carrying a `request_id`.
fn input_dialog_spec() -> dropterm::core::slots::DialogSpec {
    dropterm::core::slots::DialogSpec {
        title: "New branch".to_owned(),
        body: Vec::new(),
        request_id: Some("new-branch".to_owned()),
        kind: dropterm::core::slots::DialogKind::Input {
            placeholder: None,
            value: None,
        },
    }
}

#[gpui::test]
fn a_submit_reaches_the_bus_as_input_submit_with_its_value_and_request_id(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, _dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    cx.simulate_input("feature/x");
    cx.simulate_keystrokes("enter");
    assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some("element_id kind request_id slot surface value | input:submit |  | new-branch | feature/x".to_owned()),
            "one Enter is one input:submit, six keys, the typed text and the request_id"
        );
    cx.update(|_window, cx| {
        assert!(
            shell.read(cx).dialog.is_none(),
            "the outcome closed the seat"
        );
    });
}

#[gpui::test]
fn an_escape_reaches_the_bus_as_input_dismiss_and_nothing_else(cx: &mut gpui::TestAppContext) {
    let (mut cx, shell, _dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    cx.simulate_input("draft");
    cx.simulate_keystrokes("escape");
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | input:dismiss |  | new-branch | -"
                .to_owned()
        ),
        "Escape is one input:dismiss, five keys, and no value"
    );
}

#[gpui::test]
fn a_button_dialog_through_the_shell_keeps_its_four_keys(cx: &mut gpui::TestAppContext) {
    use dropterm::core::slots::{DialogButton, DialogKind};
    // The shipped payload, byte for byte, through the one sink:
    // no request_id given, so neither additive key rides.
    let spec = dropterm::core::slots::DialogSpec {
        title: "Ping".to_owned(),
        body: Vec::new(),
        request_id: None,
        kind: DialogKind::Buttons(vec![DialogButton {
            id: "ok".to_owned(),
            label: "OK".to_owned(),
            class: None,
            style: Vec::new(),
        }]),
    };
    let (mut cx, shell, _dialog) = mount_dialog_in_shell(cx, spec);
    cx.simulate_keystrokes("tab enter");
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some("element_id kind slot surface | press | ok | - | -".to_owned()),
        "the button dialog's press carries exactly four keys"
    );
}
/// A pick dialog spec carrying a `request_id`, the spec's example.
fn pick_dialog_spec() -> dropterm::core::slots::DialogSpec {
    use dropterm::core::slots::{DialogItem, DialogKind};
    dropterm::core::slots::DialogSpec {
        title: "Deploy where?".to_owned(),
        body: Vec::new(),
        request_id: Some("pick-target".to_owned()),
        kind: DialogKind::Pick {
            items: vec![
                DialogItem {
                    id: "staging".to_owned(),
                    label: "Staging".to_owned(),
                    class: None,
                    style: Vec::new(),
                },
                DialogItem {
                    id: "prod".to_owned(),
                    label: "Production".to_owned(),
                    class: Some("danger".to_owned()),
                    style: Vec::new(),
                },
            ],
        },
    }
}

#[gpui::test]
fn a_select_reaches_the_bus_as_pick_select_with_its_id_and_request_id(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, pick_dialog_spec());
    cx.simulate_keystrokes("down enter");
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | pick:select | prod | pick-target | -"
                .to_owned()
        ),
        "Down and Enter are one pick:select, five keys, the row's id and the request_id"
    );
    repair_slot_after_close(&mut cx, &shell, &dialog, "a pick");
}

#[gpui::test]
fn an_escape_on_a_pick_dialog_reaches_the_bus_as_pick_dismiss(cx: &mut gpui::TestAppContext) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, pick_dialog_spec());
    cx.simulate_keystrokes("escape");
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | pick:dismiss |  | pick-target | -"
                .to_owned()
        ),
        "Escape on a pick is one pick:dismiss, five keys, and no value"
    );
    repair_slot_after_close(&mut cx, &shell, &dialog, "a pick's Escape");
}

// --- the keyboard's return (input-slot, IS2) ---

/// The slot a close seeds, read after the close: the repair slot
/// must hold exactly the handles the dialog could hold, and the
/// live capture must be empty.
fn repair_slot_after_close(
    cx: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    dialog: &Entity<crate::dialog_slot::DialogSlot>,
    path: &str,
) {
    let holds = cx.update(|_window, cx| dialog.read(cx).keyboard_holds());
    cx.update(|_window, cx| {
        let shell = shell.read(cx);
        assert!(
            shell.dialog.is_none(),
            "{path}: the close must leave the seat empty"
        );
        assert!(
            shell.dialog_focus.is_empty(),
            "{path}: the live capture must be spent"
        );
        assert_eq!(
            shell.dialog_focus_repair, holds,
            "{path}: the repair slot must hold every handle the dialog could hold"
        );
    });
}

#[gpui::test]
fn mounting_an_input_dialog_captures_the_field_and_the_container(cx: &mut gpui::TestAppContext) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    let (captured, holds) = cx.update(|_window, cx| {
        (
            shell.read(cx).dialog_focus.clone(),
            dialog.read(cx).keyboard_holds(),
        )
    });
    assert_eq!(holds.len(), 2, "the input kind holds two handles");
    assert_eq!(
        captured, holds,
        "the shell captures every handle at open, so the repair can start from the field"
    );
}

#[gpui::test]
fn mounting_a_button_dialog_captures_the_container_alone(cx: &mut gpui::TestAppContext) {
    use dropterm::core::slots::{DialogButton, DialogKind};
    let spec = dropterm::core::slots::DialogSpec {
        title: "Ping".to_owned(),
        body: Vec::new(),
        request_id: None,
        kind: DialogKind::Buttons(vec![DialogButton {
            id: "ok".to_owned(),
            label: "OK".to_owned(),
            class: None,
            style: Vec::new(),
        }]),
    };
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, spec);
    let (captured, holds) = cx.update(|_window, cx| {
        (
            shell.read(cx).dialog_focus.clone(),
            dialog.read(cx).keyboard_holds(),
        )
    });
    assert_eq!(
        holds.len(),
        1,
        "the button kind holds one handle, as shipped"
    );
    assert_eq!(captured, holds);
}

#[gpui::test]
fn the_enter_close_seeds_the_repair_with_the_field_and_the_container(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    cx.simulate_input("feature/x");
    cx.simulate_keystrokes("enter");
    repair_slot_after_close(&mut cx, &shell, &dialog, "Enter");
}

#[gpui::test]
fn the_escape_close_seeds_the_repair_with_the_field_and_the_container(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    cx.simulate_keystrokes("escape");
    repair_slot_after_close(&mut cx, &shell, &dialog, "Escape");
}

#[gpui::test]
fn the_scrim_close_seeds_the_repair_with_the_field_and_the_container(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    // Bare scrim: below the top-centered panel (48px down, the
    // 1000px window's left edge).
    cx.simulate_click(gpui::point(px(20.), px(700.)), gpui::Modifiers::default());
    repair_slot_after_close(&mut cx, &shell, &dialog, "the scrim's press");
}

#[gpui::test]
fn the_focus_escape_close_seeds_the_repair_with_the_field_and_the_container(
    cx: &mut gpui::TestAppContext,
) {
    // The fourth close is the pump's: the dialog's own render
    // latches the escape, and the pump closes the seat.
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    focus_escape_through_the_pump(&mut cx, &shell, &dialog);
    repair_slot_after_close(&mut cx, &shell, &dialog, "the focus escape");
}

#[gpui::test]
fn the_repair_hands_the_keyboard_to_the_pane_from_whichever_handle_holds_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    // The pane's own handle, and a dialog's two.
    let pane = cx.update(|_window, cx| cx.focus_handle());
    let field = cx.update(|_window, cx| cx.focus_handle());
    let container = cx.update(|_window, cx| cx.focus_handle());
    for departed in [&field, &container] {
        cx.update(|window, cx| departed.focus(window, cx));
        let mut repair = vec![field.clone(), container.clone()];
        cx.update(|window, cx| {
            Shell::repair_modal_focus_many(&mut repair, Some(&pane), window, cx);
            assert!(
                pane.is_focused(window),
                "the keyboard on {:?} returns to the pane",
                std::ptr::from_ref(departed)
            );
            assert!(
                repair.is_empty(),
                "nothing holds either handle any more, so both drop"
            );
        });
    }
    // A departed handle nothing holds needs no repair: the
    // keyboard stays where it is.
    let elsewhere = cx.update(|_window, cx| cx.focus_handle());
    cx.update(|window, cx| {
        elsewhere.focus(window, cx);
        let mut repair = vec![field.clone(), container.clone()];
        Shell::repair_modal_focus_many(&mut repair, Some(&pane), window, cx);
        assert!(
            elsewhere.is_focused(window),
            "a handle nothing holds steals nothing"
        );
        assert!(repair.is_empty());
    });
}

#[gpui::test]
fn with_no_pane_a_still_held_departed_handle_keeps_waiting(cx: &mut gpui::TestAppContext) {
    // The repair's watching rule, for a shell with no active
    // pane: a departed handle that still holds the keyboard stays
    // in the slot until something else takes the keyboard.
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let field = cx.update(|_window, cx| cx.focus_handle());
    let container = cx.update(|_window, cx| cx.focus_handle());
    cx.update(|window, cx| {
        field.focus(window, cx);
        let mut repair = vec![field.clone(), container.clone()];
        Shell::repair_modal_focus_many(&mut repair, None, window, cx);
        assert_eq!(
            repair,
            vec![field.clone()],
            "the unheld container drops; the held field keeps waiting"
        );
    });
}

/// A paneless Shell as a window's root under the Kit Root, the
/// production wrap, with the given dialog mounted: the shell's
/// own render composes it.
fn mount_shell_rooted(
    cx: &mut gpui::TestAppContext,
    spec: dropterm::core::slots::DialogSpec,
) -> (gpui::VisualTestContext, Entity<Shell>) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("dialog-frame");
    let plugins = dir.0.join("plugins");
    std::fs::create_dir_all(&plugins).expect("the plugins dir");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 0 });
        });
    });
    let window = cx.update(|cx| {
        cx.bind_keys([gpui::KeyBinding::new(
            "escape",
            DismissDialog,
            Some("dialog"),
        )]);
        crate::dialog_slot::bind_dialog_keys(cx);
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(1000.), px(800.)),
                })),
                ..Default::default()
            },
            |window, cx| {
                shell.update(cx, |shell, cx| shell.mount_dialog(spec, window, cx));
                cx.new(|cx| gpui_component::Root::new(shell.clone(), window, cx))
            },
        )
        .expect("the window opens")
    });
    let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    (cx, shell)
}

#[gpui::test]
fn a_shell_frame_walks_a_closed_dialogs_handles_through_the_repair(cx: &mut gpui::TestAppContext) {
    // The render's own glue: the dialog's repair slot reaches the
    // repair on the next frame. With no pane to receive the
    // keyboard, the watching rule shows: the handle still holding
    // it keeps waiting, the other drops, and the first one drops
    // once the keyboard moves on.
    let (mut cx, shell) = mount_shell_rooted(cx, input_dialog_spec());
    let (field, container) = cx.update(|_window, cx| {
        let dialog = shell
            .read(cx)
            .dialog
            .clone()
            .expect("the dialog is mounted");
        let mut holds = dialog.read(cx).keyboard_holds().into_iter();
        (
            holds.next().expect("the field"),
            holds.next().expect("the container"),
        )
    });
    cx.simulate_input("feature/x");
    cx.simulate_keystrokes("enter");
    // The shell's frame after the close sends both handles through
    // the repair.
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let (slot, field_holds) = cx.update(|window, cx| {
        (
            shell.read(cx).dialog_focus_repair.clone(),
            field.is_focused(window),
        )
    });
    assert!(field_holds, "the keyboard is still on the departed field");
    assert_eq!(
        slot,
        vec![field.clone()],
        "the frame sent both handles through the repair: the unheld container dropped, the held field keeps waiting with no pane to take it"
    );
    let onwards = cx.update(|_window, cx| cx.focus_handle());
    assert!(
        !slot.contains(&container),
        "a handle nothing holds drops on the first frame"
    );
    cx.update(|window, cx| {
        onwards.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    cx.update(|_window, cx| {
        assert!(
            shell.read(cx).dialog_focus_repair.is_empty(),
            "the keyboard moved on, so the last departed handle dropped"
        );
    });
}

/// Drive a focus escape to its end on a mounted dialog: the
/// keyboard leaves for a foreign handle, the dialog's own frame
/// latches it, and the pump acts on the latch. The pump's window
/// intents are not applied: the escape arm runs inside the pump,
/// and applying them opens a real window whose render would take
/// the echo this harness reads.
fn focus_escape_through_the_pump(
    cx: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    dialog: &Entity<crate::dialog_slot::DialogSlot>,
) {
    let outside = cx.update(|_window, cx| cx.focus_handle());
    cx.update(|window, cx| {
        outside.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    assert!(
        cx.update(|_window, cx| dialog.read(cx).focus_escaped()),
        "the keyboard leaving the dialog's handles latches the escape"
    );
    let _ = cx.update(|_window, cx| shell.update(cx, Shell::pump));
}

#[gpui::test]
fn a_focus_escape_on_an_input_dialog_reaches_the_bus_as_input_dismiss(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    focus_escape_through_the_pump(&mut cx, &shell, &dialog);
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | input:dismiss |  | new-branch | -"
                .to_owned()
        ),
        "a focus escape on an input dialog is one input:dismiss"
    );
}

#[gpui::test]
fn a_focus_escape_on_a_pick_dialog_reaches_the_bus_as_pick_dismiss(cx: &mut gpui::TestAppContext) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, pick_dialog_spec());
    focus_escape_through_the_pump(&mut cx, &shell, &dialog);
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | pick:dismiss |  | pick-target | -"
                .to_owned()
        ),
        "a focus escape on a pick dialog is one pick:dismiss"
    );
}

#[gpui::test]
fn a_focus_escape_on_a_button_dialog_reaches_the_bus_as_dismiss(cx: &mut gpui::TestAppContext) {
    use dropterm::core::slots::{DialogButton, DialogKind};
    // The shipped page's promise for the button dialog: "Escape,
    // the scrim's press, and a focus escape each emit `dismiss`".
    let spec = dropterm::core::slots::DialogSpec {
        title: "Ping".to_owned(),
        body: Vec::new(),
        request_id: None,
        kind: DialogKind::Buttons(vec![DialogButton {
            id: "ok".to_owned(),
            label: "OK".to_owned(),
            class: None,
            style: Vec::new(),
        }]),
    };
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, spec);
    focus_escape_through_the_pump(&mut cx, &shell, &dialog);
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some("element_id kind slot surface | dismiss |  | - | -".to_owned()),
        "a focus escape on a button dialog is one dismiss"
    );
}
