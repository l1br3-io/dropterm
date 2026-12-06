use super::*;
// --- window mode's slide, boot seed, and show (x11-window Task 3) ---
//
// One scaffold per test: each helper below stands one shell up,
// so a test that needs both verdicts is a pair of thin twins.

/// Whether a shell built under `mode` starts with the slide
/// armed. The test config arms it, so the answer is what the
/// constructor's patch decided.
fn fresh_shell_slides(cx: &mut gpui::TestAppContext, mode: Verdict) -> bool {
    assert!(
        SurfaceInputs::from_config(&sliding_test_config()).slide_animation_enabled,
        "the test config arms the slide, so a disarmed shell is the patch's doing"
    );
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, sliding_test_config(), mode);
    cx.update(|_window, cx| shell.read(cx).inputs.slide_animation_enabled)
}

#[gpui::test]
fn a_plain_window_shell_is_built_with_the_slide_off(cx: &mut gpui::TestAppContext) {
    // A toplevel cannot slide itself off-screen: an armed slide
    // would animate content inside a static rectangle.
    assert!(
        !fresh_shell_slides(cx, Verdict::PlainWindow),
        "the constructor disarms the slide"
    );
}

#[gpui::test]
fn an_x11_window_shell_is_built_with_the_slide_off(cx: &mut gpui::TestAppContext) {
    assert!(
        !fresh_shell_slides(cx, Verdict::X11Window),
        "the constructor disarms the slide"
    );
}

/// Whether a shell under `mode` still has the slide after one
/// config echo from a config that arms it. The echo recomputes
/// the surface inputs, so the constructor's patch has to hold a
/// second time there.
fn slide_after_a_config_echo(cx: &mut gpui::TestAppContext, mode: Verdict) -> bool {
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, sliding_test_config(), mode);
    let store = ScratchDir::new("slide-config-echo");
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &sliding_test_config(),
    )
    .expect("the fixture writes the armed section");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
            shell.inputs.slide_animation_enabled
        })
    })
}

#[gpui::test]
fn a_config_echo_leaves_the_plain_windows_slide_off(cx: &mut gpui::TestAppContext) {
    assert!(!slide_after_a_config_echo(cx, Verdict::PlainWindow));
}

#[gpui::test]
fn a_config_echo_leaves_the_x11_windows_slide_off(cx: &mut gpui::TestAppContext) {
    assert!(!slide_after_a_config_echo(cx, Verdict::X11Window));
}

#[gpui::test]
fn a_config_echo_leaves_the_layer_shells_slide_armed(cx: &mut gpui::TestAppContext) {
    // The control for the two tests above: the echo does hand the
    // armed slide to a surface that can slide, so their `false`
    // is the window-mode patch and not an echo that did nothing.
    assert!(slide_after_a_config_echo(cx, Verdict::LayerShell));
}
