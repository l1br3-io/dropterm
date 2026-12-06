use super::*;
// --- the font-name and opacity overrides (per-profile settings,
// profile-appearance F3) ---

fn families() -> Vec<String> {
    ["DejaVu Sans Mono", "Mono", "Noto Sans Mono"]
        .map(String::from)
        .to_vec()
}

fn write_of(draft: &ProfileDraft, profiles: &[Profile]) -> Vec<Profile> {
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan_profile_save(draft, profiles, None, &[])
    else {
        panic!("a valid save");
    };
    written
}

#[test]
fn draft_seeding_carries_the_font_and_opacity_into_clone_and_edit_forms() {
    // A Clone draft copies the source's family and opacity verbatim
    // (the name is what re-seeds unique); an Edit draft seeds from
    // the profile; an Add draft starts unset: follow the global pair.
    let mut source = sourced_profile();
    source.font_name = Some("Mono".to_string());
    source.opacity = Some(80);
    let clone = ProfileDraft::clone_of(&source, &[source.clone()]);
    assert_eq!(clone.font_name.as_deref(), Some("Mono"));
    assert_eq!(clone.opacity, Some(80));
    let edit = ProfileDraft::edit(0, &source);
    assert_eq!(edit.font_name.as_deref(), Some("Mono"));
    assert_eq!(edit.opacity, Some(80));
    let add = ProfileDraft::add();
    assert_eq!(add.font_name, None);
    assert_eq!(add.opacity, None);
}

#[test]
fn an_unset_font_and_opacity_seed_as_follow_the_global_pair() {
    let draft = ProfileDraft::edit(0, &sourced_profile());
    assert_eq!(draft.font_name, None);
    assert_eq!(draft.opacity, None);
}

#[test]
fn profile_font_selection_maps_unset_and_unheld_to_the_global_row() {
    // Unset selects row 0 ("Use the global font"); a family the list
    // holds selects its row; a stored family the list no longer
    // holds (uninstalled, hand-edited) selects row 0 too — the
    // scheme picker's rule: the control never invents a row.
    assert_eq!(profile_font_selected(None, &families()), 0);
    assert_eq!(profile_font_selected(Some("Mono"), &families()), 2);
    assert_eq!(profile_font_selected(Some("Unheld Face"), &families()), 0);
}

#[test]
fn profile_font_picks_resolve_to_the_field_value_or_reject() {
    // Row 0 commits the cleared field (follow the global family); a
    // family row commits its name; anything else is stale and
    // rejects — a pick can never invent a value.
    assert_eq!(
        profile_font_write(0, &families()),
        Some(ProfileFontPick::Global)
    );
    assert_eq!(
        profile_font_write(2, &families()),
        Some(ProfileFontPick::Family("Mono".to_string()))
    );
    assert_eq!(profile_font_write(families().len() + 1, &families()), None);
}

#[test]
fn a_font_pick_round_trips_through_the_draft_and_save() {
    // Pick a family, write; pick the global row, write back, and the
    // field returns to unset.
    let profiles = [sourced_profile()];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.font_name = profile_font_write(2, &families())
        .expect("a family row")
        .field_value();
    let written = write_of(&draft, &profiles);
    assert_eq!(written[0].font_name.as_deref(), Some("Mono"));

    let mut cleared = ProfileDraft::edit(0, &written[0]);
    cleared.font_name = profile_font_write(0, &families())
        .expect("the global row")
        .field_value();
    let restored = write_of(&cleared, &written);
    assert_eq!(restored[0].font_name, None);
}

#[test]
fn the_opacity_toggle_writes_the_slider_value_or_none_and_retires_the_stale_error() {
    // The control's pick, with the keystroke rule's contract: the
    // value buffers and the field's stale error retires. Off writes
    // `None` whatever the slider says.
    let mut draft = ProfileDraft::add();
    draft.errors = vec![(ProfileField::Opacity, ProfileFieldError::OpacityOutOfRange)];
    draft.set_opacity_override(true, 80);
    assert_eq!(draft.opacity, Some(80));
    assert!(draft.errors.is_empty(), "not empty: {:?}", draft.errors);
    draft.set_opacity_override(false, 80);
    assert_eq!(draft.opacity, None);
}

#[test]
fn an_opacity_within_the_global_band_rides_the_save() {
    // Zero is a valid, fully transparent surface and 100 the
    // ceiling: the global control's own band, edges included.
    for opacity in [0, 80, 100] {
        let profiles = [sourced_profile()];
        let mut draft = ProfileDraft::edit(0, &profiles[0]);
        draft.set_opacity_override(true, opacity);
        let written = write_of(&draft, &profiles);
        assert_eq!(written[0].opacity, Some(opacity));
    }
}

#[test]
fn an_opacity_outside_the_global_band_fails_save_with_its_own_error() {
    // A hand-edited figure above the global control's ceiling seeds
    // into the draft verbatim (load validates nothing); Save is
    // where it stops, under its own field and its own error.
    for opacity in [101, 255] {
        let profiles = [Profile {
            opacity: Some(opacity),
            ..sourced_profile()
        }];
        let draft = ProfileDraft::edit(0, &profiles[0]);
        assert_eq!(draft.opacity, Some(opacity));
        let ProfileSavePlan::Invalid { errors } = plan_profile_save(&draft, &profiles, None, &[])
        else {
            panic!("an invalid save at {opacity}");
        };
        assert_eq!(
            errors,
            vec![(ProfileField::Opacity, ProfileFieldError::OpacityOutOfRange)]
        );
    }
    assert_eq!(
        ProfileFieldError::OpacityOutOfRange.message(),
        "Opacity must be between 0 and 100"
    );
}

#[test]
fn the_font_and_opacity_overrides_ride_an_edit_save_both_ways() {
    // Edit writes the draft's values over the base's; the same
    // controls emptied write `None`.
    let mut base = sourced_profile();
    base.font_name = Some("Noto Sans Mono".to_string());
    base.opacity = Some(60);
    let profiles = [base];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.font_name = Some("Mono".to_string());
    draft.set_opacity_override(true, 80);
    let written = write_of(&draft, &profiles);
    assert_eq!(written[0].font_name.as_deref(), Some("Mono"));
    assert_eq!(written[0].opacity, Some(80));

    let mut emptied = ProfileDraft::edit(0, &written[0]);
    emptied.font_name = None;
    emptied.set_opacity_override(false, 80);
    let cleared = write_of(&emptied, &written);
    assert_eq!(cleared[0].font_name, None);
    assert_eq!(cleared[0].opacity, None);
}

#[test]
fn a_clone_save_carries_the_seeded_font_and_opacity_and_an_add_carries_none() {
    // Both ride the planner's Add and Clone arm from the draft's own
    // values: a Clone carries what it seeded, an Add nothing.
    let mut source = sourced_profile();
    source.font_name = Some("Mono".to_string());
    source.opacity = Some(80);
    let profiles = [source.clone()];
    let clone = ProfileDraft::clone_of(&source, &profiles);
    let written = write_of(&clone, &profiles);
    let added = written.last().expect("the appended clone");
    assert_eq!(added.font_name.as_deref(), Some("Mono"));
    assert_eq!(added.opacity, Some(80));

    let mut add = ProfileDraft::add();
    add.name = "top".to_string();
    add.command = "htop".to_string();
    let written = write_of(&add, &profiles);
    let added = written.last().expect("the appended profile");
    assert_eq!(added.font_name, None);
    assert_eq!(added.opacity, None);
}

#[test]
fn an_offers_in_place_edit_keeps_the_written_font_and_opacity() {
    // A declaration names no font or opacity (like `plugins`): an
    // in-place update keeps the values the user wrote — the form
    // never drops a hand-set value — and a fresh Add carries
    // nothing, whatever the offer holds.
    let mut written = sourced_profile();
    written.font_name = Some("Mono".to_string());
    written.opacity = Some(80);
    let declared = Profile {
        command: "ssh web-2".to_string(),
        font_name: None,
        opacity: None,
        ..written.clone()
    };
    let ProfileSavePlan::Write {
        profiles: updated, ..
    } = plan_profile_offer(&offer_of(declared), &[written.clone()], None, &[])
    else {
        panic!("an in-place write");
    };
    assert_eq!(updated[0].command, "ssh web-2");
    assert_eq!(updated[0].font_name.as_deref(), Some("Mono"));
    assert_eq!(updated[0].opacity, Some(80));

    let declared = Profile {
        font_name: Some("Mono".to_string()),
        opacity: Some(80),
        ..sourced_profile()
    };
    let ProfileSavePlan::Write {
        profiles: added, ..
    } = plan_profile_offer(&offer_of(declared), &[], None, &[])
    else {
        panic!("an append");
    };
    assert_eq!(added[0].font_name, None);
    assert_eq!(added[0].opacity, None);
}

#[test]
fn an_unknown_scheme_fails_save_alone() {
    // The registry gate: a name the built-ins lack (a hand-edited
    // config seeded it) rejects Save on the scheme field alone —
    // everything else about the draft is fine, nothing writes.
    let profiles = [sourced_profile()];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.scheme = Some("No such scheme".to_string());
    assert_eq!(
        plan_profile_save(&draft, &profiles, None, &[]),
        ProfileSavePlan::Invalid {
            errors: vec![(ProfileField::Scheme, ProfileFieldError::UnknownScheme)],
        }
    );
}

#[test]
fn an_out_of_band_font_fails_save_alone_and_the_edges_pass() {
    // The global range (the slider's own 6–32 band) is what Save
    // enforces on the text: below, above, unparsable — each alone
    // fails on the font field; the band's edges write through, and
    // surrounding whitespace is input debris like everywhere else.
    for bad in ["5", "33", "0", "70000", "six", "-1", "6.5"] {
        let profiles = [sourced_profile()];
        let mut draft = ProfileDraft::edit(0, &profiles[0]);
        draft.font_size = bad.to_string();
        assert_eq!(
            plan_profile_save(&draft, &profiles, None, &[]),
            ProfileSavePlan::Invalid {
                errors: vec![(ProfileField::FontSize, ProfileFieldError::FontOutOfRange)],
            },
            "font text {bad:?} must fail Save alone"
        );
    }
    for (text, expected) in [("6", 6u16), ("32", 32), (" 12 ", 12)] {
        let profiles = [sourced_profile()];
        let mut draft = ProfileDraft::edit(0, &profiles[0]);
        draft.font_size = text.to_string();
        let ProfileSavePlan::Write {
            profiles: written, ..
        } = plan_profile_save(&draft, &profiles, None, &[])
        else {
            panic!("font {text:?} is in band");
        };
        assert_eq!(written[0].font_size, Some(expected));
    }
}

#[test]
fn an_unparsable_scrollback_fails_save_alone_and_the_clamp_rules_ride() {
    // `parse_scrollback` is the authority: text without a number
    // rejects on the scrollback field alone; its clamp rules
    // (negatives to zero, absurd magnitudes to u32::MAX) ride the
    // Save instead of erroring, exactly as the global input behaves.
    for bad in ["lots", "12x", "1.5"] {
        let profiles = [sourced_profile()];
        let mut draft = ProfileDraft::edit(0, &profiles[0]);
        draft.scrollback = bad.to_string();
        assert_eq!(
            plan_profile_save(&draft, &profiles, None, &[]),
            ProfileSavePlan::Invalid {
                errors: vec![(
                    ProfileField::Scrollback,
                    ProfileFieldError::UnparsableScrollback
                )],
            },
            "scrollback text {bad:?} must fail Save alone"
        );
    }
    for (text, expected) in [("-5", 0u32), ("99999999999999999999", u32::MAX)] {
        let profiles = [sourced_profile()];
        let mut draft = ProfileDraft::edit(0, &profiles[0]);
        draft.scrollback = text.to_string();
        let ProfileSavePlan::Write {
            profiles: written, ..
        } = plan_profile_save(&draft, &profiles, None, &[])
        else {
            panic!("scrollback {text:?} clamps, never rejects");
        };
        assert_eq!(written[0].scrollback_lines, Some(expected));
    }
}

#[test]
fn the_override_errors_ride_a_rejected_save_in_form_order() {
    // The atomic gate grew three rules and they evaluate with the
    // rest: one Save, every offending field — old and new — in form
    // order (name, command, scheme, font, scrollback, env rows).
    let mut draft = ProfileDraft::add();
    draft.name = "  ".to_string();
    draft.command = "btop".to_string();
    draft.scheme = Some("Nope".to_string());
    draft.font_size = "33".to_string();
    draft.scrollback = "lots".to_string();
    draft.env_rows = vec![env_row("", "orphan")];
    assert_eq!(
        plan_profile_save(&draft, &[], None, &[]),
        ProfileSavePlan::Invalid {
            errors: vec![
                (ProfileField::Name, ProfileFieldError::BlankName),
                (ProfileField::Scheme, ProfileFieldError::UnknownScheme),
                (ProfileField::FontSize, ProfileFieldError::FontOutOfRange),
                (
                    ProfileField::Scrollback,
                    ProfileFieldError::UnparsableScrollback
                ),
                (ProfileField::EnvKey(0), ProfileFieldError::BlankEnvKey),
            ],
        }
    );
}

#[test]
fn arming_a_delete_arms_one_row_and_both_ends_disarm() {
    // Single-row arming by construction: an Arm press names the one
    // armed row (arming another row disarms the first — the inline
    // pair renders on exactly one row), and both ends of the pair
    // clear the arm: Confirm (whose delete lands through
    // `plan_profile_delete`, cascade intact) and Keep.
    let mut armed = armed_profile_delete_row(ProfileDeletePress::Arm(1));
    assert_eq!(armed, Some(1));
    armed = armed_profile_delete_row(ProfileDeletePress::Arm(0));
    assert_eq!(armed, Some(0));
    armed = armed_profile_delete_row(ProfileDeletePress::Keep);
    assert_eq!(armed, None);
    assert_eq!(
        armed_profile_delete_row(ProfileDeletePress::Confirm(1)),
        None
    );
}

#[test]
fn the_inherit_row_preview_resolves_the_global_scheme_for_the_mode() {
    // The Inherit row's swatch is the global scheme the terminal
    // would render for the current system mode — the same
    // `effective_scheme_name` resolution — and honest `None` when
    // the configured global name is one the registry lacks (the
    // closed control's unknown-name rule; the row shows no strip).
    let mut config = DropTermConfig {
        color_scheme_dark: "Dracula".to_string(),
        color_scheme_light: "Solarized Light".to_string(),
        ..DropTermConfig::default()
    };
    let dark = inherit_scheme_preview(&config, true, &[]).expect("the dark name resolves");
    let light = inherit_scheme_preview(&config, false, &[]).expect("the light name resolves");
    assert_eq!(
        dark,
        crate::core::theme_source::scheme_previews()[registry_row("Dracula")].1
    );
    assert_eq!(
        light,
        crate::core::theme_source::scheme_previews()[registry_row("Solarized Light")].1
    );

    config.color_scheme_dark = "No such scheme".to_string();
    assert_eq!(inherit_scheme_preview(&config, true, &[]), None);
}

#[test]
fn the_scheme_dropdowns_serve_user_schemes_behind_the_registry() {
    // F3's pin at the settings seams: the per-mode dropdown's options
    // carry a loaded user scheme behind the registry, a stored
    // user-scheme name selects its row, and the write commits the
    // name — the unknown-name rules unchanged.
    let schemes = vec![user_scheme("Evening")];
    let last_row = crate::core::theme_source::scheme_names().len();
    let config = DropTermConfig {
        color_scheme_dark: "Evening".to_string(),
        ..DropTermConfig::default()
    };
    assert_eq!(
        dropdown_selected(ConfigKey::ColorSchemeDark, &config, &schemes),
        Some(last_row)
    );
    assert_eq!(
        dropdown_write(ConfigKey::ColorSchemeDark, last_row, &schemes),
        Some(PlannedWrite::ColorSchemeDark("Evening".to_string()))
    );
    // Without the list the name is unknown: no row, no write.
    assert_eq!(
        dropdown_selected(ConfigKey::ColorSchemeDark, &config, &[]),
        None
    );
    assert_eq!(
        dropdown_write(ConfigKey::ColorSchemeDark, last_row, &[]),
        None
    );
}

#[test]
fn the_inherit_row_preview_resolves_a_user_scheme() {
    let config = DropTermConfig {
        color_scheme_dark: "Evening".to_string(),
        ..DropTermConfig::default()
    };
    let preview =
        inherit_scheme_preview(&config, true, &[user_scheme("Evening")]).expect("resolves");
    assert_eq!(
        preview.background,
        Some(alacritty_terminal::vte::ansi::Rgb {
            r: 0x1A,
            g: 0x1B,
            b: 0x26
        })
    );
    assert_eq!(inherit_scheme_preview(&config, true, &[]), None);
}

// --- the "Input and suggestions" picks: the draft model (per-profile
// settings, profile-pane-options O4) ---

/// The draft's twelve boolean picks, in `PROFILE_PICK_ROWS` order.
fn boolean_picks(draft: &ProfileDraft) -> [Option<bool>; 12] {
    [
        draft.input_ghost,
        draft.input_menu,
        draft.input_auto_popup,
        draft.input_descriptions,
        draft.input_badges,
        draft.input_icons,
        draft.input_argument_hint,
        draft.input_compact_rows,
        draft.autosuggestions_paths_enabled,
        draft.autosuggestions_commands_enabled,
        draft.autosuggestions_history_context,
        draft.images_enabled,
    ]
}

/// A profile's twelve boolean overrides, the same order.
fn boolean_overrides(profile: &Profile) -> [Option<bool>; 12] {
    [
        profile.input_ghost,
        profile.input_menu,
        profile.input_auto_popup,
        profile.input_descriptions,
        profile.input_badges,
        profile.input_icons,
        profile.input_argument_hint,
        profile.input_compact_rows,
        profile.autosuggestions_paths_enabled,
        profile.autosuggestions_commands_enabled,
        profile.autosuggestions_history_context,
        profile.images_enabled,
    ]
}

/// The twelve picks [`every_pick_set`] sets, the same order: each
/// against its global default, so a pick left following the global
/// cannot read as a set override.
const EVERY_BOOLEAN_SET: [Option<bool>; 12] = [
    Some(false),
    Some(false),
    Some(false),
    Some(false),
    Some(false),
    Some(false),
    Some(false),
    Some(true),
    Some(false),
    Some(false),
    Some(false),
    Some(false),
];

/// A profile with every pane-option pick set: the mode, the twelve
/// booleans, and the delay.
fn every_pick_set() -> Profile {
    Profile {
        input_mode: Some(InputMode::Native),
        input_ghost: EVERY_BOOLEAN_SET[0],
        input_menu: EVERY_BOOLEAN_SET[1],
        input_auto_popup: EVERY_BOOLEAN_SET[2],
        input_descriptions: EVERY_BOOLEAN_SET[3],
        input_badges: EVERY_BOOLEAN_SET[4],
        input_icons: EVERY_BOOLEAN_SET[5],
        input_argument_hint: EVERY_BOOLEAN_SET[6],
        input_compact_rows: EVERY_BOOLEAN_SET[7],
        autosuggestions_paths_enabled: EVERY_BOOLEAN_SET[8],
        autosuggestions_commands_enabled: EVERY_BOOLEAN_SET[9],
        autosuggestions_history_context: EVERY_BOOLEAN_SET[10],
        images_enabled: EVERY_BOOLEAN_SET[11],
        autosuggestions_delay_ms: Some(300),
        ..sourced_profile()
    }
}

#[test]
fn draft_seeding_carries_every_pane_option_into_clone_and_edit_forms() {
    // A Clone draft copies the source's picks verbatim, the delay as
    // its text; an Edit draft seeds from the profile; an Add draft
    // starts unset: follow the global.
    let source = every_pick_set();
    let clone = ProfileDraft::clone_of(&source, std::slice::from_ref(&source));
    let edit = ProfileDraft::edit(0, &source);
    for draft in [&clone, &edit] {
        assert_eq!(draft.input_mode, Some(InputMode::Native));
        assert_eq!(boolean_picks(draft), EVERY_BOOLEAN_SET);
        assert_eq!(draft.autosuggestions_delay_ms, "300");
    }
    let add = ProfileDraft::add();
    assert_eq!(add.input_mode, None);
    assert!(boolean_picks(&add).iter().all(Option::is_none));
    assert_eq!(add.autosuggestions_delay_ms, "");
}

#[test]
fn an_unset_pane_option_seeds_as_follow_the_global() {
    let draft = ProfileDraft::edit(0, &sourced_profile());
    assert_eq!(draft.input_mode, None);
    assert!(boolean_picks(&draft).iter().all(Option::is_none));
    assert_eq!(draft.autosuggestions_delay_ms, "");
}

#[test]
fn boolean_picks_resolve_to_the_field_value_or_reject() {
    // Row 0 commits the cleared field; rows 1 and 2 commit an
    // explicit on and off; anything else is stale and rejects — a
    // pick can never invent a value.
    assert_eq!(profile_boolean_write(0), Some(ProfileBooleanPick::Global));
    assert_eq!(profile_boolean_write(1), Some(ProfileBooleanPick::On));
    assert_eq!(profile_boolean_write(2), Some(ProfileBooleanPick::Off));
    assert_eq!(profile_boolean_write(3), None);
    assert_eq!(ProfileBooleanPick::Global.field_value(), None);
    assert_eq!(ProfileBooleanPick::On.field_value(), Some(true));
    assert_eq!(ProfileBooleanPick::Off.field_value(), Some(false));
    assert_eq!(profile_boolean_selected(None), 0);
    assert_eq!(profile_boolean_selected(Some(true)), 1);
    assert_eq!(profile_boolean_selected(Some(false)), 2);
}

#[test]
fn a_boolean_pick_rides_an_edit_save_both_ways() {
    // "Off" writes an explicit false — an override, never an unset
    // key; "Use the global setting" writes the field back to unset.
    let profiles = [sourced_profile()];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.input_ghost = profile_boolean_write(2).expect("the off row").field_value();
    let written = write_of(&draft, &profiles);
    assert_eq!(written[0].input_ghost, Some(false));

    let mut cleared = ProfileDraft::edit(0, &written[0]);
    cleared.input_ghost = profile_boolean_write(0)
        .expect("the global row")
        .field_value();
    let restored = write_of(&cleared, &written);
    assert_eq!(restored[0].input_ghost, None);
}

#[test]
fn mode_picks_resolve_to_the_field_value_or_reject() {
    assert_eq!(profile_mode_write(0), Some(ProfileModePick::Global));
    assert_eq!(profile_mode_write(1), Some(ProfileModePick::Rich));
    assert_eq!(profile_mode_write(2), Some(ProfileModePick::Native));
    assert_eq!(profile_mode_write(3), None);
    assert_eq!(ProfileModePick::Global.field_value(), None);
    assert_eq!(ProfileModePick::Rich.field_value(), Some(InputMode::Rich));
    assert_eq!(
        ProfileModePick::Native.field_value(),
        Some(InputMode::Native)
    );
    assert_eq!(profile_mode_selected(None), 0);
    assert_eq!(profile_mode_selected(Some(InputMode::Rich)), 1);
    assert_eq!(profile_mode_selected(Some(InputMode::Native)), 2);
}

#[test]
fn the_mode_pick_rides_the_save_in_every_mode() {
    // Edit writes the draft's mode over the base's; a Clone carries
    // the mode it seeded; an Add carries none.
    let profiles = [Profile {
        input_mode: Some(InputMode::Rich),
        ..sourced_profile()
    }];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.input_mode = profile_mode_write(2).expect("the native row").field_value();
    let written = write_of(&draft, &profiles);
    assert_eq!(written[0].input_mode, Some(InputMode::Native));

    let source = every_pick_set();
    let clone = ProfileDraft::clone_of(&source, std::slice::from_ref(&source));
    let written = write_of(&clone, std::slice::from_ref(&source));
    assert_eq!(
        written.last().expect("the appended clone").input_mode,
        Some(InputMode::Native)
    );

    let mut add = ProfileDraft::add();
    add.name = "top".to_string();
    add.command = "htop".to_string();
    let written = write_of(&add, &[]);
    assert_eq!(written[0].input_mode, None);
}

#[test]
fn a_delay_parses_like_the_font_size_and_rejects_the_same_way() {
    // A whole number of milliseconds rides the Save — any `u16`, the
    // global key's own band; empty text clears the field to inherit;
    // text with no whole number in it fails Save under its own field
    // and error, and nothing is written.
    let profiles = [sourced_profile()];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.autosuggestions_delay_ms = " 250 ".to_string();
    let written = write_of(&draft, &profiles);
    assert_eq!(written[0].autosuggestions_delay_ms, Some(250));

    let mut cleared = ProfileDraft::edit(0, &written[0]);
    cleared.autosuggestions_delay_ms = "   ".to_string();
    let restored = write_of(&cleared, &written);
    assert_eq!(restored[0].autosuggestions_delay_ms, None);

    for text in ["soon", "-5", "70000", "2.5"] {
        let mut draft = ProfileDraft::edit(0, &profiles[0]);
        draft.autosuggestions_delay_ms = text.to_string();
        let ProfileSavePlan::Invalid { errors } = plan_profile_save(&draft, &profiles, None, &[])
        else {
            panic!("an invalid save at {text:?}");
        };
        assert_eq!(
            errors,
            vec![(
                ProfileField::AutosuggestionsDelay,
                ProfileFieldError::UnparsableDelay
            )]
        );
    }
    assert_eq!(
        ProfileFieldError::UnparsableDelay.message(),
        "Delay must be a whole number of milliseconds"
    );
}

#[test]
fn a_keystroke_in_the_delay_input_retires_its_stale_error() {
    // The keystroke rule's contract holds for the delay as for every
    // text input: the text buffers, and the delay's own error retires
    // with the text it described; the other fields' errors stay.
    let mut draft = ProfileDraft::add();
    draft.errors = vec![
        (
            ProfileField::AutosuggestionsDelay,
            ProfileFieldError::UnparsableDelay,
        ),
        (ProfileField::FontSize, ProfileFieldError::FontOutOfRange),
    ];
    draft.set_field_text(ProfileField::AutosuggestionsDelay, "250".to_string());
    assert_eq!(draft.autosuggestions_delay_ms, "250");
    assert_eq!(
        draft.errors,
        vec![(ProfileField::FontSize, ProfileFieldError::FontOutOfRange)]
    );
}

#[test]
fn a_save_with_every_pick_set_writes_each_override() {
    // Edit and Clone alike: every pick rides the Save as its field,
    // and an untouched Edit of a profile with every pick set is still
    // the empty transaction — the seeding round-trips each field.
    let profiles = [sourced_profile()];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.input_mode = Some(InputMode::Native);
    [
        draft.input_ghost,
        draft.input_menu,
        draft.input_auto_popup,
        draft.input_descriptions,
        draft.input_badges,
        draft.input_icons,
        draft.input_argument_hint,
        draft.input_compact_rows,
        draft.autosuggestions_paths_enabled,
        draft.autosuggestions_commands_enabled,
        draft.autosuggestions_history_context,
        draft.images_enabled,
    ] = EVERY_BOOLEAN_SET;
    draft.autosuggestions_delay_ms = "300".to_string();
    let written = write_of(&draft, &profiles);
    assert_eq!(written[0].input_mode, Some(InputMode::Native));
    assert_eq!(boolean_overrides(&written[0]), EVERY_BOOLEAN_SET);
    assert_eq!(written[0].autosuggestions_delay_ms, Some(300));

    let source = every_pick_set();
    let clone = ProfileDraft::clone_of(&source, std::slice::from_ref(&source));
    let written = write_of(&clone, std::slice::from_ref(&source));
    let added = written.last().expect("the appended clone");
    assert_eq!(added.input_mode, Some(InputMode::Native));
    assert_eq!(boolean_overrides(added), EVERY_BOOLEAN_SET);
    assert_eq!(added.autosuggestions_delay_ms, Some(300));

    let untouched = ProfileDraft::edit(0, &source);
    assert_eq!(
        plan_profile_save(&untouched, std::slice::from_ref(&source), None, &[]),
        ProfileSavePlan::Unchanged
    );
}

#[test]
fn the_pick_rows_cover_every_pane_option_field_once() {
    // The form renders the section from the table alone: each of the
    // seventeen fields stands in exactly one row, with a label, and
    // its control is the one its kind takes — the mode and the delay
    // their own, every boolean the three-entry dropdown.
    let mut fields: Vec<String> = PROFILE_PICK_ROWS
        .iter()
        .map(|row| format!("{:?}", row.field))
        .collect();
    fields.sort();
    let mut expected: Vec<String> = [
        "InputMode",
        "InputGhost",
        "InputMenu",
        "InputAutoPopup",
        "InputDescriptions",
        "InputBadges",
        "InputIcons",
        "InputArgumentHint",
        "InputCompactRows",
        "AutosuggestionsPathsEnabled",
        "AutosuggestionsCommandsEnabled",
        "AutosuggestionsHistoryContext",
        "AutosuggestionsDelay",
        "ImagesEnabled",
        "ShellIntegration",
        "BellNotificationEnabled",
        "CloseConfirmationEnabled",
    ]
    .iter()
    .map(|field| (*field).to_string())
    .collect();
    expected.sort();
    assert_eq!(fields, expected, "each field stands in exactly one row");
    for row in &PROFILE_PICK_ROWS {
        assert!(!row.label.is_empty());
        let control = match row.field {
            ProfileField::InputMode => ProfilePickControl::Mode,
            ProfileField::AutosuggestionsDelay => ProfilePickControl::Delay,
            _ => ProfilePickControl::Boolean,
        };
        assert_eq!(row.control, control, "{}", row.label);
    }
}

#[test]
fn an_offers_in_place_edit_keeps_the_written_pane_options() {
    // A declaration names none of the pane-option keys (like the
    // family and the opacity): an in-place update keeps what the user
    // wrote, and a fresh Add carries nothing, whatever the offer
    // holds.
    let written = every_pick_set();
    let declared = Profile {
        command: "ssh web-2".to_string(),
        ..sourced_profile()
    };
    let ProfileSavePlan::Write {
        profiles: updated, ..
    } = plan_profile_offer(
        &offer_of(declared.clone()),
        std::slice::from_ref(&written),
        None,
        &[],
    )
    else {
        panic!("an in-place write");
    };
    assert_eq!(updated[0].command, "ssh web-2");
    assert_eq!(updated[0].input_mode, Some(InputMode::Native));
    assert_eq!(boolean_overrides(&updated[0]), EVERY_BOOLEAN_SET);
    assert_eq!(updated[0].autosuggestions_delay_ms, Some(300));

    let fresh = plan_profile_offer(&offer_of(declared), &[], None, &[]);
    let ProfileSavePlan::Write {
        profiles: added, ..
    } = fresh
    else {
        panic!("a fresh add");
    };
    assert_eq!(added[0].input_mode, None);
    assert!(boolean_overrides(&added[0]).iter().all(Option::is_none));
    assert_eq!(added[0].autosuggestions_delay_ms, None);
}

#[test]
fn each_boolean_field_buffers_only_its_own_pick() {
    // The field-to-slot mapping behind the form's dropdowns and the
    // shell's one pick handler (profile-pane-options O5): every
    // boolean field reads back the pick written under it, no other
    // pick moves, and a field outside the group moves nothing.
    let mut draft = ProfileDraft::add();
    let fields = [
        ProfileField::InputGhost,
        ProfileField::InputMenu,
        ProfileField::InputAutoPopup,
        ProfileField::InputDescriptions,
        ProfileField::InputBadges,
        ProfileField::InputIcons,
        ProfileField::InputArgumentHint,
        ProfileField::InputCompactRows,
        ProfileField::AutosuggestionsPathsEnabled,
        ProfileField::AutosuggestionsCommandsEnabled,
        ProfileField::AutosuggestionsHistoryContext,
        ProfileField::ImagesEnabled,
    ];
    // The picks accumulate: each turn writes one more field, and
    // every earlier pick stands as written.
    let mut expected = [None; 12];
    for (index, field) in fields.iter().enumerate() {
        let pick = Some(index % 2 == 0);
        assert!(draft.set_boolean_pick(*field, pick), "under {field:?}");
        expected[index] = pick;
        assert_eq!(
            boolean_picks(&draft),
            expected,
            "after a pick under {field:?}"
        );
        assert_eq!(draft.boolean_pick(*field), pick);
    }
    assert!(!draft.set_boolean_pick(ProfileField::InputMode, Some(true)));
    assert!(!draft.set_boolean_pick(ProfileField::FontSize, Some(true)));
    assert_eq!(
        draft.input_mode, None,
        "the mode is no boolean field's to write"
    );
    assert_eq!(
        draft.font_size, "",
        "a text input is no boolean field's to write"
    );
    assert_eq!(draft.boolean_pick(ProfileField::InputMode), None);
}

// --- the behavior picks: the draft model (per-profile settings,
// profile-behavior B4) ---

/// The three behavior fields, in `PROFILE_PICK_ROWS` order.
const BEHAVIOR_FIELDS: [ProfileField; 3] = [
    ProfileField::ShellIntegration,
    ProfileField::BellNotificationEnabled,
    ProfileField::CloseConfirmationEnabled,
];

/// The draft's three behavior picks, the same order.
fn behavior_picks(draft: &ProfileDraft) -> [Option<bool>; 3] {
    [
        draft.shell_integration,
        draft.bell_notification_enabled,
        draft.close_confirmation_enabled,
    ]
}

/// A profile's three behavior overrides, the same order.
fn behavior_overrides(profile: &Profile) -> [Option<bool>; 3] {
    [
        profile.shell_integration,
        profile.bell_notification_enabled,
        profile.close_confirmation_enabled,
    ]
}

/// The three picks [`every_behavior_pick_set`] sets, the same order:
/// each against its global default, so a pick left following the
/// global cannot read as a set override.
const EVERY_BEHAVIOR_SET: [Option<bool>; 3] = [Some(false), Some(false), Some(false)];

/// A profile with every behavior pick set.
fn every_behavior_pick_set() -> Profile {
    Profile {
        shell_integration: EVERY_BEHAVIOR_SET[0],
        bell_notification_enabled: EVERY_BEHAVIOR_SET[1],
        close_confirmation_enabled: EVERY_BEHAVIOR_SET[2],
        ..sourced_profile()
    }
}

#[test]
fn draft_seeding_carries_every_behavior_pick_into_clone_and_edit_forms() {
    // A Clone draft copies the source's picks verbatim, an Edit draft
    // seeds from the profile, and an Add draft starts unset: follow
    // the global.
    let source = every_behavior_pick_set();
    let clone = ProfileDraft::clone_of(&source, std::slice::from_ref(&source));
    let edit = ProfileDraft::edit(0, &source);
    assert_eq!(behavior_picks(&clone), EVERY_BEHAVIOR_SET);
    assert_eq!(behavior_picks(&edit), EVERY_BEHAVIOR_SET);
    let add = ProfileDraft::add();
    assert!(behavior_picks(&add).iter().all(Option::is_none));
}

#[test]
fn each_behavior_field_buffers_only_its_own_pick() {
    // The field-to-slot mapping behind the form's dropdowns and the
    // shell's one pick handler: every behavior field reads back the
    // pick written under it, an earlier pick stands as the next is
    // written, and no pane-option pick moves.
    let mut draft = ProfileDraft::add();
    // The picks accumulate, alternating on and off, so a field left
    // unwritten cannot read as written.
    let mut expected = [None; 3];
    for (index, field) in BEHAVIOR_FIELDS.iter().enumerate() {
        let pick = Some(index % 2 == 0);
        assert!(draft.set_boolean_pick(*field, pick), "under {field:?}");
        expected[index] = pick;
        assert_eq!(
            behavior_picks(&draft),
            expected,
            "after a pick under {field:?}"
        );
        assert_eq!(draft.boolean_pick(*field), pick);
    }
    assert!(
        boolean_picks(&draft).iter().all(Option::is_none),
        "no pane-option pick is a behavior field's to write"
    );
}

#[test]
fn a_behavior_pick_rides_an_edit_save_both_ways() {
    // "Off" writes an explicit false, an override and never an unset
    // key; "Use the global setting" writes the field back to unset,
    // and an unset field leaves the stored profile as an absent key.
    let profiles = [sourced_profile()];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    for field in BEHAVIOR_FIELDS {
        assert!(draft.set_boolean_pick(field, Some(false)));
    }
    let written = write_of(&draft, &profiles);
    assert_eq!(behavior_overrides(&written[0]), EVERY_BEHAVIOR_SET);

    let mut cleared = ProfileDraft::edit(0, &written[0]);
    for field in BEHAVIOR_FIELDS {
        assert!(cleared.set_boolean_pick(field, None));
    }
    let restored = write_of(&cleared, &written);
    assert!(behavior_overrides(&restored[0]).iter().all(Option::is_none));
    let stored = ron::to_string(&restored[0]).expect("the stored profile serializes");
    for key in [
        "shell_integration",
        "bell_notification_enabled",
        "close_confirmation_enabled",
    ] {
        assert!(!stored.contains(key), "`{key}` stored as {stored}");
    }
}

#[test]
fn a_save_with_every_behavior_pick_set_writes_each_override() {
    // Edit and Clone alike: every pick rides the Save as its field, an
    // Add carries none, and an untouched Edit of a profile with every
    // pick set is still the empty transaction — the seeding
    // round-trips each field.
    let profiles = [sourced_profile()];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    for field in BEHAVIOR_FIELDS {
        assert!(draft.set_boolean_pick(field, Some(true)));
    }
    let written = write_of(&draft, &profiles);
    assert_eq!(
        behavior_overrides(&written[0]),
        [Some(true), Some(true), Some(true)]
    );

    let source = every_behavior_pick_set();
    let clone = ProfileDraft::clone_of(&source, std::slice::from_ref(&source));
    let written = write_of(&clone, std::slice::from_ref(&source));
    assert_eq!(
        behavior_overrides(written.last().expect("the appended clone")),
        EVERY_BEHAVIOR_SET
    );

    let mut add = ProfileDraft::add();
    add.name = "top".to_string();
    add.command = "htop".to_string();
    let written = write_of(&add, &[]);
    assert!(behavior_overrides(&written[0]).iter().all(Option::is_none));

    let untouched = ProfileDraft::edit(0, &source);
    assert_eq!(
        plan_profile_save(&untouched, std::slice::from_ref(&source), None, &[]),
        ProfileSavePlan::Unchanged
    );
}

#[test]
fn an_offers_in_place_edit_keeps_the_written_behavior_picks() {
    // A plugin's declaration names none of the behavior keys: an
    // in-place update keeps what the user wrote, and a fresh Add
    // carries nothing, whatever the offer holds.
    let written = every_behavior_pick_set();
    let declared = Profile {
        command: "ssh web-2".to_string(),
        ..sourced_profile()
    };
    let ProfileSavePlan::Write {
        profiles: updated, ..
    } = plan_profile_offer(
        &offer_of(declared.clone()),
        std::slice::from_ref(&written),
        None,
        &[],
    )
    else {
        panic!("an in-place write");
    };
    assert_eq!(updated[0].command, "ssh web-2");
    assert_eq!(behavior_overrides(&updated[0]), EVERY_BEHAVIOR_SET);

    let fresh = plan_profile_offer(&offer_of(declared), &[], None, &[]);
    let ProfileSavePlan::Write {
        profiles: added, ..
    } = fresh
    else {
        panic!("a fresh add");
    };
    assert!(behavior_overrides(&added[0]).iter().all(Option::is_none));
}
