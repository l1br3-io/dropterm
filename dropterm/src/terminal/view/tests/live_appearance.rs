use super::*;
// --- the background alpha (the live-opacity fix) ---

#[test]
fn opacity_alpha_maps_the_band_and_clamps() {
    // The one math the spawn's bake and the tick's retune share:
    // 100 saturates at full alpha, 0 goes fully transparent, and
    // an over-band value clamps — never overshoots — so a
    // mid-session flip renders exactly what a fresh tab would.
    assert_eq!(opacity_alpha(100), 1.0);
    assert_eq!(opacity_alpha(0), 0.0);
    assert_eq!(opacity_alpha(50), 0.5);
    assert_eq!(opacity_alpha(255), 1.0);
}

// --- the live-font fix: the boot resolution and the tick's
// per-pane apply ---

#[gpui::test]
fn a_pane_boots_in_the_configured_family_and_a_live_edit_lands(cx: &mut gpui::TestAppContext) {
    // The font-name contract, end to end at the pane: an unheld
    // configured name falls back to the candidate walk (the
    // resolution rule host.rs pins — an unheld family silently
    // fails to rasterize), the fallback name itself lands
    // verbatim (a held name wins), and `set_font_family` — the
    // tick's fleet pass — swaps the skin's paint font to the
    // resolved family (the engine's own re-measure rides the
    // same call).
    cx.update(gpui_component::init);
    let unheld = "Dropterm Unheld Test Face";
    let fallback =
        cx.update(|cx| crate::terminal::host::resolve_family(cx.text_system(), Some(unheld)));
    assert_eq!(
        fallback,
        cx.update(|cx| crate::terminal::host::resolve_family(cx.text_system(), None)),
        "an unheld name falls back to the candidate walk"
    );
    assert_eq!(
        cx.update(|cx| crate::terminal::host::resolve_family(cx.text_system(), Some(&fallback))),
        fallback,
        "a held name lands verbatim"
    );

    // Boot with the unheld name: the pane lands in the fallback
    // face, not the configured string.
    let config = dropterm::core::config::DropTermConfig {
        font_name: unheld.to_string(),
        ..request_config()
    };
    let _handoff = PanePumpHandoff::arm();
    let (_terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest::for_command(
                &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
                None,
                &config,
                &[],
            );
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let _events = take_boot_events();
    let booted = cx.update(|cx| pane.read(cx).skin.font.family.to_string());
    assert_eq!(
        booted, fallback,
        "an unheld configured name boots the fallback walk's pick"
    );

    // The live edit to the (held) fallback family lands on the
    // skin verbatim.
    cx.update(|cx| pane.update(cx, |pane, cx| pane.set_font_family(&fallback, cx)));
    let edited = cx.update(|cx| pane.read(cx).skin.font.family.to_string());
    assert_eq!(edited, fallback, "the live edit lands the resolved family");
}

#[gpui::test]
fn apply_options_preserves_the_pane_s_spawn_truth(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let config = request_config();
    let _handoff = PanePumpHandoff::arm();
    let (_terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest::for_command(
                &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
                None,
                &config,
                &[],
            );
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let _events = take_boot_events();
    assert_eq!(
        cx.update(|cx| pane.read(cx).spawn_program().to_owned()),
        "/bin/sh"
    );

    let fresh = crate::terminal::suggest::pane_options(&config, None, None);
    cx.update(|cx| pane.update(cx, |pane, cx| pane.apply_options(fresh, cx)));
    assert_eq!(
        cx.update(|cx| pane.read(cx).spawn_program().to_owned()),
        "/bin/sh",
        "apply_options must keep spawn truth instead of overwriting it with empty defaults"
    );
}
