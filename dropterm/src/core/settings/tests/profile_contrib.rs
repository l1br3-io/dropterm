use super::*;
// --- the acceptance planner (profile-contrib PR2) ---

#[test]
fn an_addable_offer_plans_an_append_of_exactly_the_declared_fields() {
    // No profile carries the name: the declaration crosses the form's
    // planner as a fresh draft and comes back as the one append the
    // form would make, every declared field intact, no default write.
    let declared = Profile {
        cwd: Some(PathBuf::from("/srv/web")),
        color_scheme: Some("Dracula".to_string()),
        env: Some(BTreeMap::from([(
            "TERM".to_string(),
            "xterm-256color".to_string(),
        )])),
        font_size: Some(12),
        scrollback_lines: Some(50_000),
        input_mode: None,
        ..profile("web-prod", "ssh web-prod")
    };
    assert_eq!(
        plan_profile_offer(&offer_of(declared.clone()), &[], None, &[]),
        ProfileSavePlan::Write {
            profiles: vec![declared],
            default_after_rename: None,
        }
    );
}

#[test]
fn an_added_offer_follows_the_global_input_mode() {
    // The form's own Add rule, unchanged: a declaration has no
    // input-mode field, and an Add carries nothing to carry — the
    // added profile follows the global pick, whatever the offer holds.
    let declared = Profile {
        input_mode: Some(InputMode::Rich),
        ..profile("web-prod", "ssh web-prod")
    };
    let ProfileSavePlan::Write { profiles, .. } =
        plan_profile_offer(&offer_of(declared), &[], None, &[])
    else {
        panic!("an addable offer plans a write");
    };
    assert_eq!(profiles[0].input_mode, None);
}

#[test]
fn an_added_offer_plans_no_write() {
    // The user's profile of that name equals the declaration: the
    // transaction is empty, exactly as an untouched Edit's is.
    let stored = sourced_profile();
    let offer = offer_of(sourced_profile());
    assert_eq!(
        plan_profile_offer(&offer, std::slice::from_ref(&stored), None, &[]),
        ProfileSavePlan::Unchanged
    );
}

#[test]
fn a_users_input_mode_pick_keeps_an_equal_offer_added() {
    // The one field a declaration cannot express is not compared: the
    // user's copy pins the input mode, the declaration says nothing
    // about it, and on every declared field the two agree.
    let mut stored = profile("web-prod", "ssh web-prod");
    stored.input_mode = Some(InputMode::Native);
    let offer = offer_of(profile("web-prod", "ssh web-prod"));
    assert_eq!(
        plan_profile_offer(&offer, std::slice::from_ref(&stored), None, &[]),
        ProfileSavePlan::Unchanged
    );
}

#[test]
fn an_update_available_offer_plans_an_in_place_replacement_with_no_default_write() {
    // A profile carries the name and differs: the plan is the form's
    // own edit of that row — replaced at the same index, neighbors
    // byte-identical. A differing command is an update, never a
    // refusal, and because the name did not change, the default that
    // names the profile is not rewritten.
    let neighbors = [
        profile("top", "htop"),
        profile("web-prod", "ssh web-prod-old"),
        profile("git", "lazygit"),
    ];
    let declared = profile("web-prod", "ssh web-prod");
    assert_eq!(
        plan_profile_offer(
            &offer_of(declared.clone()),
            &neighbors,
            Some("web-prod"),
            &[]
        ),
        ProfileSavePlan::Write {
            profiles: vec![profile("top", "htop"), declared, profile("git", "lazygit"),],
            default_after_rename: None,
        }
    );
}

#[test]
fn an_update_keeps_the_users_undeclarable_pick() {
    // Update replaces what the plugin declares and nothing else: the
    // input mode is not a declared field, so the user's pin survives
    // the replacement — the form's edit keeps the base's pick the
    // same way.
    let mut stored = profile("web-prod", "ssh web-prod-old");
    stored.input_mode = Some(InputMode::Rich);
    let offer = offer_of(profile("web-prod", "ssh web-prod"));
    let plan = plan_profile_offer(&offer, std::slice::from_ref(&stored), None, &[]);
    let ProfileSavePlan::Write { profiles, .. } = plan else {
        panic!("a differing command plans an update, got {plan:?}");
    };
    assert_eq!(profiles[0].command, "ssh web-prod");
    assert_eq!(profiles[0].input_mode, Some(InputMode::Rich));
}

#[test]
fn an_offer_naming_an_unknown_scheme_is_refused_with_the_forms_copy() {
    let mut declared = profile("web-prod", "ssh web-prod");
    declared.color_scheme = Some("No such scheme".to_string());
    assert_eq!(
        plan_profile_offer(&offer_of(declared), &[], None, &[]),
        ProfileSavePlan::Invalid {
            errors: vec![(ProfileField::Scheme, ProfileFieldError::UnknownScheme)],
        }
    );
}

#[test]
fn an_offer_naming_a_user_scheme_is_not_refused() {
    // theme-files F3: the registry is the merged one, so a loaded
    // user scheme is as valid a pick for a declaration as for the form.
    let mut declared = profile("web-prod", "ssh web-prod");
    declared.color_scheme = Some("Evening".to_string());
    let offer = offer_of(declared);
    assert_eq!(
        plan_profile_offer(&offer, &[], None, &[user_scheme("Evening")]),
        ProfileSavePlan::Write {
            profiles: vec![offer.profile.clone()],
            default_after_rename: None,
        }
    );
}

#[test]
fn an_offer_with_a_font_size_outside_the_band_is_refused_with_the_forms_copy() {
    // The band is the form's, 6 to 32: either side refuses on the
    // font field, and both edges write through.
    for size in [FONT_SIZE_MIN - 1, FONT_SIZE_MAX + 1] {
        let declared = Profile {
            font_size: Some(size),
            ..profile("web-prod", "ssh web-prod")
        };
        assert_eq!(
            plan_profile_offer(&offer_of(declared), &[], None, &[]),
            ProfileSavePlan::Invalid {
                errors: vec![(ProfileField::FontSize, ProfileFieldError::FontOutOfRange)],
            },
            "font size {size}"
        );
    }
    for size in [FONT_SIZE_MIN, FONT_SIZE_MAX] {
        let declared = Profile {
            font_size: Some(size),
            ..profile("web-prod", "ssh web-prod")
        };
        assert!(
            matches!(
                plan_profile_offer(&offer_of(declared), &[], None, &[]),
                ProfileSavePlan::Write { .. }
            ),
            "the band's edge {size} writes through"
        );
    }
}

#[test]
fn an_offer_with_an_env_key_the_form_rejects_is_refused_with_the_forms_copy() {
    // The env key rules were never the scan's: an `=`-bearing key and
    // a value without a key both reach the planner and stop there.
    let equal_sign = Profile {
        env: Some(BTreeMap::from([("A=B".to_string(), "x".to_string())])),
        ..profile("web-prod", "ssh web-prod")
    };
    assert_eq!(
        plan_profile_offer(&offer_of(equal_sign), &[], None, &[]),
        ProfileSavePlan::Invalid {
            errors: vec![(ProfileField::EnvKey(0), ProfileFieldError::EnvKeyEquals)],
        }
    );
    let nameless = Profile {
        env: Some(BTreeMap::from([(String::new(), "x".to_string())])),
        ..profile("web-prod", "ssh web-prod")
    };
    assert_eq!(
        plan_profile_offer(&offer_of(nameless), &[], None, &[]),
        ProfileSavePlan::Invalid {
            errors: vec![(ProfileField::EnvKey(0), ProfileFieldError::BlankEnvKey)],
        }
    );
}

#[test]
fn an_offer_naming_a_twice_written_profile_is_refused_as_a_taken_name() {
    // A hand-edited list may repeat a name (read time tolerates it).
    // The declaration addresses the first, and the form's own
    // uniqueness rule refuses the edit — the planner's verdict, not a
    // rule of the offer's.
    let twice = [
        profile("web-prod", "ssh first"),
        profile("web-prod", "ssh second"),
    ];
    let offer = offer_of(profile("web-prod", "ssh web-prod"));
    assert_eq!(
        plan_profile_offer(&offer, &twice, None, &[]),
        ProfileSavePlan::Invalid {
            errors: vec![(ProfileField::Name, ProfileFieldError::DuplicateName)],
        }
    );
}

#[test]
fn a_declared_name_with_surrounding_space_addresses_the_profile_the_form_commits() {
    // The form commits a name trimmed of surrounding whitespace, so a
    // padded declaration names that profile: Added against an equal
    // copy, an update against a differing one — never a refusal for a
    // name "already taken" by the very profile it means.
    let stored = profile("web-prod", "ssh web-prod");
    let equal = offer_of(profile(" web-prod ", "ssh web-prod"));
    assert_eq!(
        plan_profile_offer(&equal, std::slice::from_ref(&stored), None, &[]),
        ProfileSavePlan::Unchanged
    );
    let differing = offer_of(profile(" web-prod ", "ssh web-prod-2"));
    assert_eq!(
        plan_profile_offer(
            &differing,
            std::slice::from_ref(&stored),
            Some("web-prod"),
            &[]
        ),
        ProfileSavePlan::Write {
            profiles: vec![profile("web-prod", "ssh web-prod-2")],
            default_after_rename: None,
        }
    );
}

#[test]
fn an_offers_write_lands_on_the_profile_file_and_replans_as_added() {
    // The write half of the gesture, over the real section writer: the
    // plan's list persists, the next load reads it back, and the same
    // offer against that list plans nothing — the second click's plan.
    let dir = TempDir::new("offer-write");
    let offer = offer_of(profile("web-prod", "ssh web-prod"));
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan_profile_offer(&offer, &[], None, &[])
    else {
        panic!("an addable offer plans a write");
    };
    ProfileWrite::Profiles(written.clone())
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist the offer's list");
    let loaded = DropTermConfig::load_from(&dir.0);
    assert_eq!(loaded.profiles, written);
    assert_eq!(
        plan_profile_offer(&offer, &loaded.profiles, None, &[]),
        ProfileSavePlan::Unchanged
    );
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn the_hotkey_draft_refuses_through_the_parsers_own_verdict() {
    // The field's refusal (macos-hotkey mh-4): submit_write runs the
    // parser's gate — an invalid spec returns None (no write is
    // planned, the blur revert snaps the display back) while a valid
    // one lands verbatim as the trimmed string, and the stored default
    // itself always commits.
    assert_eq!(
        submit_write(TextField::Hotkey, "Alt+Space"),
        Some(PlannedWrite::Hotkey("Alt+Space".to_string()))
    );
    assert_eq!(
        submit_write(TextField::Hotkey, "  Ctrl+Shift+T  "),
        Some(PlannedWrite::Hotkey("Ctrl+Shift+T".to_string()))
    );
    assert_eq!(submit_write(TextField::Hotkey, "Hyper+Space"), None);
    assert_eq!(submit_write(TextField::Hotkey, ""), None);
}
