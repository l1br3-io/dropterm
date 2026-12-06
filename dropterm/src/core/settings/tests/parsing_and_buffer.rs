use super::*;
// --- parsing, timing copy, and buffer semantics ---

#[test]
fn empty_args_text_parses_to_no_arguments() {
    let args = parse_args("");
    assert!(args.is_empty(), "not empty: {args:?}");
    let args = parse_args("   ");
    assert!(args.is_empty(), "not empty: {args:?}");
    let args = parse_args("\t \n");
    assert!(args.is_empty(), "not empty: {args:?}");
}

#[test]
fn args_text_splits_on_whitespace_runs() {
    assert_eq!(
        parse_args("  --login     -i\tverbose  "),
        vec![
            "--login".to_string(),
            "-i".to_string(),
            "verbose".to_string()
        ]
    );
}

#[test]
fn args_text_keeps_embedded_tokens_verbatim() {
    // No quoting (the documented limitation): every token lands
    // exactly as typed, spaces being the only separator.
    assert_eq!(
        parse_args("--command=echo hi"),
        vec!["--command=echo".to_string(), "hi".to_string()]
    );
}

#[test]
fn scrollback_text_parses_plain_numbers() {
    assert_eq!(parse_scrollback("10000"), Some(10_000));
    assert_eq!(parse_scrollback("  250 \n"), Some(250));
    assert_eq!(parse_scrollback("0"), Some(0));
}

#[test]
fn scrollback_text_clamps_negatives_to_zero() {
    // Scrollback is >= 0 — a negative entry never persists,
    // clamping instead of rejecting so the intent ("as small as
    // possible") still lands.
    assert_eq!(parse_scrollback("-1"), Some(0));
    assert_eq!(parse_scrollback("-5000"), Some(0));
}

#[test]
fn scrollback_text_rejects_garbage_and_emptiness() {
    // Nothing numeric to commit: no write at all (the draft stays
    // for the user to fix).
    assert_eq!(parse_scrollback(""), None);
    assert_eq!(parse_scrollback("   "), None);
    assert_eq!(parse_scrollback("10k"), None);
    assert_eq!(parse_scrollback("1e4"), None);
}

#[test]
fn command_notify_secs_parses_plain_numbers() {
    // The threshold's numeric row — scrollback's parse shape: plain
    // numbers land (0 = every finish notifies), whitespace trims.
    assert_eq!(parse_command_notify_secs("5"), Some(5));
    assert_eq!(parse_command_notify_secs(" 30 \n"), Some(30));
    assert_eq!(parse_command_notify_secs("0"), Some(0));
}

#[test]
fn command_notify_secs_clamps_negatives_and_overflow() {
    // Clamp, don't reject — the scrollback call: a negative entry
    // means "every finish", an absurd one saturates u16.
    assert_eq!(parse_command_notify_secs("-1"), Some(0));
    assert_eq!(parse_command_notify_secs("99999999"), Some(u16::MAX));
}

#[test]
fn command_notify_secs_rejects_garbage_and_emptiness() {
    // Nothing numeric to commit: no write at all (the draft stays
    // for the user to fix).
    assert_eq!(parse_command_notify_secs(""), None);
    assert_eq!(parse_command_notify_secs("   "), None);
    assert_eq!(parse_command_notify_secs("5s"), None);
    assert_eq!(parse_command_notify_secs("1e2"), None);
}

#[test]
fn scrollback_text_clamps_above_u32_range() {
    assert_eq!(parse_scrollback("99999999999999999999"), Some(u32::MAX));
}

#[test]
fn submitted_text_fields_commit_trimmed_values() {
    assert_eq!(
        submit_write(TextField::Shell, " /usr/bin/fish "),
        Some(PlannedWrite::Shell("/usr/bin/fish".to_string()))
    );
}

#[test]
fn submitted_background_image_text_commits_through_the_cwd_parse_rules() {
    // The path row's commit (pane-background): an empty field clears
    // to `None` (the flat background) and anything else lands
    // verbatim through `parse_cwd` — reused, not twinned; the file
    // keeps what the user typed, `~` expanding at resolve.
    assert_eq!(
        submit_write(TextField::BackgroundImage, "   "),
        Some(PlannedWrite::BackgroundImage(None))
    );
    assert_eq!(
        submit_write(TextField::BackgroundImage, " ~/My Pictures/wall.jpg "),
        Some(PlannedWrite::BackgroundImage(Some(PathBuf::from(
            "~/My Pictures/wall.jpg"
        ))))
    );
}

#[test]
fn submitted_shell_text_commits_empty_as_unset() {
    // An emptied shell field writes "": `resolved_shell` filters
    // it back to the $SHELL fallback — same effect as a
    // hand-edited empty value in the file.
    assert_eq!(
        submit_write(TextField::Shell, "   "),
        Some(PlannedWrite::Shell(String::new()))
    );
}

#[test]
fn submitted_args_text_parses_through_the_args_rules() {
    assert_eq!(
        submit_write(TextField::Args, " --login  --noprofile "),
        Some(PlannedWrite::Args(vec![
            "--login".to_string(),
            "--noprofile".to_string()
        ]))
    );
    assert_eq!(
        submit_write(TextField::Args, ""),
        Some(PlannedWrite::Args(Vec::new()))
    );
}

#[test]
fn submitted_scrollback_follows_the_scrollback_rules() {
    assert_eq!(
        submit_write(TextField::ScrollbackLines, "5000"),
        Some(PlannedWrite::ScrollbackLines(5000))
    );
    assert_eq!(
        submit_write(TextField::ScrollbackLines, "-3"),
        Some(PlannedWrite::ScrollbackLines(0))
    );
    assert_eq!(submit_write(TextField::ScrollbackLines, "lots"), None);
}

#[test]
fn apply_timing_states_each_field_s_documented_semantics() {
    // The apply-timing copy, per key: geometry/font/colors/opacity
    // live (respect_panel rezones and hide_on_focus_loss re-holds a
    // shown surface live too); layer/keyboard_mode at next show;
    // shell/args/scrollback on new tabs; the toggles on their next
    // trigger.
    for key in [
        ConfigKey::HeightPercent,
        ConfigKey::WidthPercent,
        ConfigKey::HAlign,
        ConfigKey::Edge,
        ConfigKey::FontName,
        ConfigKey::FontSize,
        ConfigKey::Opacity,
        ConfigKey::ColorSchemeDark,
        ConfigKey::ColorSchemeLight,
        ConfigKey::ThemePreference,
        // The panel-respect flip rezones a shown surface live (the
        // `Rezone` intent); a hidden surface applies at its next show.
        ConfigKey::RespectPanel,
        // The stay-open flip re-holds a shown surface live (the
        // `Hold` intent): the exclusive grab downgrades before the
        // next focus loss, not at it.
        ConfigKey::HideOnFocusLoss,
        // The hide button's switch (close-button R3): the button
        // leaves or returns on the strip's next frame.
        ConfigKey::HideButtonEnabled,
        // The scrollbar's toggle (terminal-scrollbar spec): the pane's
        // strip stands or leaves on the next tick's pass, the grid
        // reflowing to the new width.
        ConfigKey::ScrollbarVisible,
        // The rail's gate (rail-settings spec): the rail stands or
        // leaves on the next frame.
        ConfigKey::PanelRailEnabled,
        // The rail's section list (rail-settings spec): the rail lays
        // its sections in the new order on the next frame.
        ConfigKey::PanelRailSections,
        // The left rail's gate (left-rail spec): the left rail stands
        // or leaves on the next frame, behind its own key.
        ConfigKey::LeftRailEnabled,
        // The left rail's section list (left-rail spec): the left rail
        // lays its sections in the new order on the next frame.
        ConfigKey::LeftRailSections,
        // The three background rows (pane-background): a changed
        // path, fit, or opacity lands on the running panes through
        // the tick's reconcile — live, no restart.
        ConfigKey::BackgroundImage,
        ConfigKey::BackgroundImageMode,
        ConfigKey::BackgroundImageOpacity,
    ] {
        assert_eq!(apply_timing(key), ApplyTiming::Live, "{key:?}");
    }
    for key in [ConfigKey::Layer, ConfigKey::KeyboardMode] {
        assert_eq!(apply_timing(key), ApplyTiming::NextShow, "{key:?}");
    }
    for key in [
        ConfigKey::Shell,
        ConfigKey::Args,
        ConfigKey::ScrollbackLines,
        ConfigKey::NewTabCwd,
        ConfigKey::DefaultCwd,
    ] {
        assert_eq!(apply_timing(key), ApplyTiming::NewTab, "{key:?}");
    }
    for key in [
        ConfigKey::SessionPersistenceEnabled,
        ConfigKey::SlideAnimationEnabled,
        ConfigKey::NewTabAfterCurrent,
        ConfigKey::CloseConfirmationEnabled,
    ] {
        assert_eq!(apply_timing(key), ApplyTiming::NextTrigger, "{key:?}");
    }
}

#[test]
fn apply_timing_copy_names_every_timing() {
    // The UI copy itself: each timing has its human-readable
    // label, and they are all distinct.
    let labels = [
        ApplyTiming::Live.label(),
        ApplyTiming::NewTab.label(),
        ApplyTiming::NextShow.label(),
        ApplyTiming::NextTrigger.label(),
    ];
    for pair in labels.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
    assert_eq!(ApplyTiming::NewTab.label(), "new tabs only");
    assert_eq!(ApplyTiming::NextShow.label(), "next show");
    assert_eq!(ApplyTiming::NextTrigger.label(), "next trigger");
}

#[test]
fn dropdown_selections_round_trip_through_their_options() {
    let config = DropTermConfig::default();
    for key in [
        ConfigKey::HAlign,
        ConfigKey::Edge,
        ConfigKey::Layer,
        ConfigKey::KeyboardMode,
        ConfigKey::ColorSchemeDark,
        ConfigKey::ColorSchemeLight,
        ConfigKey::ThemePreference,
        ConfigKey::NewTabCwd,
        ConfigKey::BackgroundImageMode,
    ] {
        let selected = dropdown_selected(key, &config, &[])
            .unwrap_or_else(|| panic!("{key:?} has no selection"));
        let write =
            dropdown_write(key, selected, &[]).unwrap_or_else(|| panic!("{key:?} pick vanished"));
        // Re-selecting the current index reproduces the current
        // config value — the dropdown can never invent one.
        let back = dropdown_selected(key, &config, &[]).unwrap();
        assert_eq!(
            dropdown_write(key, back, &[]).unwrap(),
            write,
            "{key:?} round trip"
        );
    }
}

#[test]
fn background_image_mode_dropdown_round_trips_all_three_fits() {
    // The mode's table is exactly the three fits, in declaration
    // order (pane-background), and every row round-trips through
    // selected→write — the dropdown can never invent a fit.
    assert_eq!(
        BACKGROUND_IMAGE_MODE_OPTIONS,
        &[
            (BackgroundImageMode::Cover, "Cover"),
            (BackgroundImageMode::Contain, "Contain"),
            (BackgroundImageMode::Stretch, "Stretch"),
        ]
    );
    for (value, _) in BACKGROUND_IMAGE_MODE_OPTIONS {
        let config = DropTermConfig {
            background_image_mode: *value,
            ..DropTermConfig::default()
        };
        let selected = dropdown_selected(ConfigKey::BackgroundImageMode, &config, &[])
            .unwrap_or_else(|| panic!("{value:?} has no selection"));
        assert_eq!(
            dropdown_write(ConfigKey::BackgroundImageMode, selected, &[]),
            Some(PlannedWrite::BackgroundImageMode(*value)),
        );
    }
}

#[test]
fn dropdown_picks_out_of_range_reject_instead_of_panicking() {
    for key in [
        ConfigKey::HAlign,
        ConfigKey::Edge,
        ConfigKey::Layer,
        ConfigKey::KeyboardMode,
        ConfigKey::ColorSchemeDark,
        ConfigKey::ColorSchemeLight,
        ConfigKey::ThemePreference,
    ] {
        assert!(dropdown_write(key, 99, &[]).is_none(), "{key:?}");
    }
}

#[test]
fn dropdown_writes_reject_keys_without_dropdowns() {
    // Shell's dropdown is dynamic — the `/etc/shells` picker with
    // its own planner — so it is no longer among the static-table
    // rejections; the other text and slider keys stay off the
    // dropdown paths entirely.
    assert!(dropdown_write(ConfigKey::FontName, 0, &[]).is_none());
    assert!(dropdown_write(ConfigKey::Opacity, 0, &[]).is_none());
    assert!(dropdown_selected(ConfigKey::FontName, &DropTermConfig::default(), &[]).is_none());
}
