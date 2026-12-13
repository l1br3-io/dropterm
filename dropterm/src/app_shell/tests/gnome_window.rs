use super::*;
// --- window mode's close button (gnome-window Task 8) ---

/// Both window-mode verdicts, for the tests that can loop: the
/// pure ones, with no shell to stand up.
const WINDOW_MODES: [Verdict; 2] = [Verdict::PlainWindow, Verdict::X11Window];

/// The close contract under one window-mode verdict: the window
/// manager's close request is refused, so GPUI never destroys the
/// window on its own. The hook queues a hide, the tick dispatches
/// it down the one hide path, and the machine, the published phase
/// (`--is-visible` derives from it), and the executor's registry
/// all read hidden. The daemon outlives its window: the shell
/// shows again afterwards.
fn x_button_hides_the_window_and_the_app_keeps_running(
    cx: &mut gpui::TestAppContext,
    mode: Verdict,
) {
    let ((shell, _verbs, _tray, phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
    // No startup verb. As the first pump's own toggle it would arm
    // the debounce the close's hide rides, and it could hide the
    // window by itself; the close request has to be the only input.
    // The retained output is the boot's seed in production: plain
    // mode has no measuring pass, so the show needs it here.
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.machine.output_size = Some((1280, 720));
        });
    });
    show_and_apply(&shell, cx);
    let SurfaceState::Shown(handle) = cx.update(|_window, cx| shell.read(cx).machine.state) else {
        panic!("the plain strategy shows a window");
    };
    let window = cx.update(|_window, cx| shell.read(cx).executor.window_of(handle));
    assert_eq!(
        *phase.lock().expect("the phase lock"),
        SurfacePhase::Shown,
        "the phase publishes the show"
    );

    // The user's X button.
    let closed = gpui::VisualTestContext::from_window(window, cx).simulate_close();
    assert!(
        !closed,
        "the hook refuses the close: the hide path removes the window, never GPUI"
    );
    assert!(
        cx.update(|_window, cx| window.update(cx, |_, _, _| ()).is_ok()),
        "a refused close leaves the window standing"
    );

    pump_and_apply(&shell, cx);

    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Hidden
        ),
        "the close's hide runs the machine to hidden"
    );
    assert_eq!(
        *phase.lock().expect("the phase lock"),
        SurfacePhase::Hidden,
        "the served phase flips, so --is-visible answers false"
    );
    assert!(
        cx.update(|_window, cx| window.update(cx, |_, _, _| ()).is_err()),
        "the remove arm destroyed the window"
    );
    assert!(
        !cx.update(|_window, cx| shell.read(cx).executor.is_live(handle)),
        "the executor retires the closed surface's handle"
    );

    // The daemon outlives its window: the next summon shows again.
    show_and_apply(&shell, cx);
    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Shown(_)
        ),
        "the shell shows again after the close"
    );
}

#[gpui::test]
fn the_x_button_hides_the_plain_window_and_the_app_keeps_running(cx: &mut gpui::TestAppContext) {
    x_button_hides_the_window_and_the_app_keeps_running(cx, Verdict::PlainWindow);
}

#[gpui::test]
fn the_x_button_hides_the_x11_window_and_the_app_keeps_running(cx: &mut gpui::TestAppContext) {
    x_button_hides_the_window_and_the_app_keeps_running(cx, Verdict::X11Window);
}

#[gpui::test]
fn a_layer_shell_window_carries_no_close_hook(cx: &mut gpui::TestAppContext) {
    // The hook is the plain strategy's alone. A layer surface is
    // never framed, so the open that registers the hook for a
    // plain-mode shell registers nothing here, and a close request
    // on the window queues no hide and moves no state.
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), Verdict::LayerShell);
    // No startup verb: the first pump's own toggle would move the
    // machine whatever the close request does.
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| shell.pending_startup = None);
    });
    let handle = dropterm::core::intent::SurfaceHandle::next();
    cx.update(|_, cx| {
        open_shaped_window(
            cx,
            &shell,
            handle,
            gpui::WindowOptions::default(),
            "close-hook probe",
        );
    });
    let window = cx.update(|_window, cx| shell.read(cx).executor.window_of(handle));
    gpui::VisualTestContext::from_window(window, cx).simulate_close();
    assert!(
        cx.update(|_window, cx| shell.read(cx).queued_verbs.is_empty()),
        "a close request on a layer-shell shell's window queues no verb"
    );
    pump_and_apply(&shell, cx);
    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Hidden
        ),
        "nothing moved: the machine never left hidden"
    );
}

// --- window mode's size memory, the shell's half (gnome-window Task 4) ---

/// The remove arm reads the window's last live size before the
/// removal, and the next show opens at it. The read is also
/// where the config stays out: a border resize changes no
/// percent and no surface input.
fn border_resize_survives_a_hide_and_show(cx: &mut gpui::TestAppContext, mode: Verdict) {
    let ((shell, verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.machine.output_size = Some((1280, 720));
        });
    });
    show_and_apply(&shell, cx);
    let SurfaceState::Shown(first) = cx.update(|_window, cx| shell.read(cx).machine.state) else {
        panic!("the plain strategy shows a window");
    };
    let window = cx.update(|_window, cx| shell.read(cx).executor.window_of(first));
    // The user drags the window manager's border.
    gpui::VisualTestContext::from_window(window, cx)
        .simulate_resize(gpui::Size::new(px(900.), px(500.)));

    verbs.send(cli::Action::Hide).expect("the hide verb queues");
    pump_and_apply(&shell, cx);
    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Hidden
        ),
        "the verb hides the window"
    );

    show_and_apply(&shell, cx);
    let SurfaceState::Shown(second) = cx.update(|_window, cx| shell.read(cx).machine.state) else {
        panic!("the plain strategy shows the window again");
    };
    let reopened = cx.update(|_window, cx| shell.read(cx).executor.window_of(second));
    assert_eq!(
        cx.update(|_window, cx| reopened.update(cx, |_, window, _| window.viewport_size()))
            .expect("the reopened window stands"),
        gpui::Size::new(px(900.), px(500.)),
        "the next show opens at the size the user left"
    );
    let (height_percent, width_percent, geometry) = cx.update(|_window, cx| {
        let shell = shell.read(cx);
        (
            shell.config.height_percent,
            shell.config.width_percent,
            shell.inputs.geometry,
        )
    });
    assert_eq!(
        (height_percent, width_percent),
        (
            dropterm::core::config::DEFAULT_HEIGHT_PERCENT,
            dropterm::core::config::DEFAULT_WIDTH_PERCENT,
        ),
        "a border resize writes nothing to the config"
    );
    assert_eq!(
        geometry,
        dropterm::core::geometry::Geometry::from_config(&DropTermConfig::default()),
        "and nothing to the surface inputs"
    );
}

#[gpui::test]
fn a_border_resize_survives_a_hide_and_show_and_never_reaches_the_config(
    cx: &mut gpui::TestAppContext,
) {
    border_resize_survives_a_hide_and_show(cx, Verdict::PlainWindow);
}

#[gpui::test]
fn a_border_resize_survives_a_hide_and_show_in_the_x11_window(cx: &mut gpui::TestAppContext) {
    border_resize_survives_a_hide_and_show(cx, Verdict::X11Window);
}

#[test]
fn the_plain_inputs_patch_kills_the_slide_and_keeps_the_focus_loss_setting() {
    // `hide_on_focus_loss` applies in window mode as on the
    // drawer: the one patch plain mode makes to the surface inputs
    // kills the slide and nothing else, on either backend.
    for mode in WINDOW_MODES {
        for hide_on_focus_loss in [true, false] {
            let mut inputs = SurfaceInputs::from_config(&DropTermConfig::default());
            inputs.hide_on_focus_loss = hide_on_focus_loss;
            inputs.slide_animation_enabled = true;
            let patched = Shell::plain_mode_inputs(mode, inputs);
            assert!(
                !patched.slide_animation_enabled,
                "{mode:?}: a toplevel cannot slide itself anywhere"
            );
            assert_eq!(patched.hide_on_focus_loss, hide_on_focus_loss);
        }
    }
}

#[gpui::test]
fn linux_display_change_invalidates_layer_shell_output(cx: &mut gpui::TestAppContext) {
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), Verdict::LayerShell);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.machine.output_size = Some((1920, 1080));
        });
        handle_display_change(cx, &shell);
    });
    assert_eq!(
        cx.update(|_window, cx| shell.read(cx).machine.output_size),
        None,
        "layer-shell clears its cached output on display change so the next show re-measures"
    );
}

#[gpui::test]
fn linux_display_change_refreshes_plain_window_output(cx: &mut gpui::TestAppContext) {
    for mode in WINDOW_MODES {
        let ((shell, _verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
        let expected = cx.update(|_window, cx| primary_output(cx));
        assert!(
            expected.is_some(),
            "the test host advertises a display to refresh from"
        );
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.pending_startup = None;
                shell.machine.output_size = Some((640, 480));
            });
            handle_display_change(cx, &shell);
        });
        assert_eq!(
            cx.update(|_window, cx| shell.read(cx).machine.output_size),
            expected,
            "{mode:?}: display change refreshes output metadata instead of clearing to None"
        );
    }
}
