use super::*;
// --- the profile form: drafts, lifecycle (T3) ---

#[test]
fn an_add_draft_opens_empty() {
    let draft = ProfileDraft::add();
    assert_eq!(draft.name, "");
    assert_eq!(draft.command, "");
    assert_eq!(draft.cwd, "");
    assert!(draft.errors.is_empty(), "not empty: {:?}", draft.errors);
}

#[test]
fn a_clone_draft_seeds_from_the_source_with_a_unique_name() {
    // The seed is T1's clone_name output; command and cwd copy
    // verbatim; no write happens here — seeding only.
    let profiles = [sourced_profile()];
    let draft = ProfileDraft::clone_of(&profiles[0], &profiles);
    assert_eq!(draft.name, "web-prod (copy)");
    assert_eq!(draft.command, "ssh web-prod");
    assert_eq!(draft.cwd, "/srv/web");
    assert!(draft.errors.is_empty(), "not empty: {:?}", draft.errors);
}

#[test]
fn an_edit_draft_seeds_from_the_profile() {
    let draft = ProfileDraft::edit(0, &sourced_profile());
    assert_eq!(draft.name, "web-prod");
    assert_eq!(draft.command, "ssh web-prod");
    assert_eq!(draft.cwd, "/srv/web");
    // An unset cwd seeds as empty text.
    let bare = ProfileDraft::edit(0, &profile("top", "htop"));
    assert_eq!(bare.cwd, "");
}

#[test]
fn typing_into_a_draft_field_clears_the_stale_error() {
    let mut draft = ProfileDraft::add();
    draft.errors = vec![(ProfileField::Name, ProfileFieldError::DuplicateName)];
    draft.set_field_text(ProfileField::Name, "server".to_string());
    assert!(draft.errors.is_empty(), "not empty: {:?}", draft.errors);
    assert_eq!(draft.name, "server");
}

#[test]
fn a_focus_loss_hide_preserves_the_profile_draft_and_its_text() {
    // The close-clears/hide-preserves rule, page-local half: a hide keeps
    // the open draft and its buffered text for the next show.
    let mut draft = Some(ProfileDraft::add());
    draft.as_mut().unwrap().name = "half-typed".to_string();
    apply_profile_draft_transition(&mut draft, ProfileDraftTransition::Hide);
    let kept = draft.expect("the draft survives the hide");
    assert_eq!(kept.name, "half-typed");
}

#[test]
fn an_explicit_close_or_leaving_the_profiles_tab_clears_the_draft() {
    // One transition, two call sites (the drawer's explicit
    // close, a tab turn away from the Profiles page): both drop
    // the draft — a reopened Profiles page starts from config.
    let mut draft = Some(ProfileDraft::add());
    apply_profile_draft_transition(&mut draft, ProfileDraftTransition::Clear);
    assert!(draft.is_none());
    let mut draft = Some(ProfileDraft::add());
    apply_profile_draft_transition(&mut draft, ProfileDraftTransition::Clear);
    assert!(draft.is_none());
}

// --- row actions: delete + auto-clear, reorder (T4) ---

#[test]
fn a_delete_plan_removes_and_auto_clears_only_the_named_default() {
    // The owner's auto-clear ruling: deleting the profile the
    // key names clears `default_profile` in the same
    // interaction; any other delete writes nothing extra.
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    let (list, paired) =
        plan_profile_delete(&profiles, 0, Some("ssh")).expect("a live index deletes");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "top");
    assert_eq!(paired, Some(ProfileWrite::DefaultProfile(None)));

    let (_, untouched) =
        plan_profile_delete(&profiles, 0, Some("top")).expect("a live index deletes");
    assert_eq!(untouched, None);

    let (_, absent) = plan_profile_delete(&profiles, 0, None).expect("a live index deletes");
    assert_eq!(absent, None);
}

#[test]
fn a_stale_delete_index_plans_nothing() {
    let profiles = [profile("ssh", "ssh web-prod")];
    assert_eq!(plan_profile_delete(&profiles, 9, None), None);
}

#[test]
fn a_reorder_plan_moves_one_slot_or_rejects_the_boundary() {
    // A move with a neighbor plans the swapped list; a boundary
    // press (the disabled direction) plans nothing — no
    // same-value write.
    let profiles = [
        profile("a", "true"),
        profile("b", "true"),
        profile("c", "true"),
    ];
    let moved =
        plan_profile_reorder(&profiles, 1, ReorderDirection::Up).expect("an interior row moves");
    assert_eq!(
        moved.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["b", "a", "c"]
    );
    assert_eq!(
        plan_profile_reorder(&profiles, 0, ReorderDirection::Up),
        None
    );
    assert_eq!(
        plan_profile_reorder(&profiles, 2, ReorderDirection::Down),
        None
    );
}

#[test]
fn the_selection_after_a_delete_drops_or_shifts() {
    // The deleted row's selection drops (its draft with it); a
    // later selection shifts down to keep naming the same
    // profile; earlier selections and none are untouched.
    assert_eq!(selection_after_delete(Some(1), 1), None);
    assert_eq!(selection_after_delete(Some(2), 1), Some(1));
    assert_eq!(selection_after_delete(Some(0), 1), Some(0));
    assert_eq!(selection_after_delete(None, 1), None);
}

#[test]
fn an_edit_draft_after_a_delete_drops_or_shifts() {
    // An edit of the deleted row drops; a later edit shifts;
    // non-edit drafts pass through untouched.
    let later = ProfileDraft::edit(2, &profile("c", "true"));
    let shifted = draft_after_delete(Some(later), 1).expect("a later edit shifts");
    assert_eq!(shifted.mode, ProfileDraftMode::Edit { index: 1 });

    let deleted = ProfileDraft::edit(1, &profile("b", "true"));
    assert_eq!(draft_after_delete(Some(deleted), 1), None);

    let adding = ProfileDraft::add();
    let kept = draft_after_delete(Some(adding.clone()), 1).expect("an add draft survives");
    assert_eq!(kept.mode, adding.mode);
}

#[test]
fn the_selection_after_a_reorder_follows_the_moved_profile() {
    // The swap trades the two involved slots' selections (moving
    // row 1 down swaps slots 1 and 2: each selection follows its
    // profile to the other slot); every other selection is
    // untouched.
    assert_eq!(
        selection_after_move(Some(1), 1, ReorderDirection::Up),
        Some(0)
    );
    assert_eq!(
        selection_after_move(Some(0), 1, ReorderDirection::Up),
        Some(1)
    );
    assert_eq!(
        selection_after_move(Some(2), 1, ReorderDirection::Down),
        Some(1)
    );
    assert_eq!(
        selection_after_move(Some(0), 1, ReorderDirection::Down),
        Some(0)
    );
    assert_eq!(selection_after_move(None, 1, ReorderDirection::Up), None);
}

// --- the wire and the view: Save/Cancel, the pencil (PF-2) ---

#[test]
fn env_row_errors_flags_every_value_without_its_key() {
    // The row gate's whole-draft edition: every keyless-value row
    // rejects at its own index, not just the first — each gets its
    // inline error on one failed Save.
    assert_eq!(
        env_row_errors(&[env_row("", "orphan"), env_row("KEY", "v"), env_row("", "x")]),
        vec![
            (ProfileField::EnvKey(0), ProfileFieldError::BlankEnvKey),
            (ProfileField::EnvKey(2), ProfileFieldError::BlankEnvKey),
        ]
    );
}

#[test]
fn env_row_errors_flags_every_equals_bearing_key() {
    assert_eq!(
        env_row_errors(&[env_row("A=B", "v"), env_row("C=D", "v")]),
        vec![
            (ProfileField::EnvKey(0), ProfileFieldError::EnvKeyEquals),
            (ProfileField::EnvKey(1), ProfileFieldError::EnvKeyEquals),
        ]
    );
}

#[test]
fn env_row_errors_passes_blank_and_wholesome_rows() {
    // A wholly blank row is an abandoned row, not a violation (the
    // write drops it); an empty value is legitimate — `FOO=` is a
    // real variable.
    assert_eq!(
        env_row_errors(&[env_row("", ""), env_row("KEY", "v"), env_row("EMPTY", "")]),
        Vec::new()
    );
}

#[test]
fn a_clone_save_writes_the_rows_not_the_source_map() {
    // The rows — not the source's stored map — are what a clone
    // saves: buffer edits between seeding and Save land with the
    // clone.
    let source = sourced_env_profile();
    let mut draft = ProfileDraft::clone_of(&source, std::slice::from_ref(&source));
    draft.env_rows[1].value = "edited".to_string();
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan_profile_save(&draft, std::slice::from_ref(&source), None, &[])
    else {
        panic!("expected a write plan");
    };
    assert_eq!(
        written[1].env,
        Some(BTreeMap::from([
            ("DROPTERM_PROFILE".to_string(), "ssh-prod".to_string()),
            ("TERM_PROGRAM".to_string(), "edited".to_string()),
        ]))
    );
}

#[test]
fn a_save_never_loses_the_override_fields_the_seed_carried() {
    // The override fields ride the draft text and the seeding
    // round-trips them, so no Save can lose them: an Edit's base
    // clone re-writes what the draft carried, a Clone's seed copies
    // the source's values through its own text, and only an Add
    // starts unset.
    let overridden = Profile {
        font_size: Some(11),
        scrollback_lines: Some(50_000),
        ..sourced_profile()
    };
    let profiles = [overridden.clone()];

    let mut edit = ProfileDraft::edit(0, &profiles[0]);
    edit.name = "renamed".to_string();
    let ProfileSavePlan::Write {
        profiles: edited, ..
    } = plan_profile_save(&edit, &profiles, None, &[])
    else {
        panic!("a valid edit saves");
    };
    assert_eq!(edited[0].font_size, Some(11));
    assert_eq!(edited[0].scrollback_lines, Some(50_000));

    let clone = ProfileDraft::clone_of(&profiles[0], &profiles);
    let ProfileSavePlan::Write {
        profiles: cloned, ..
    } = plan_profile_save(&clone, &profiles, None, &[])
    else {
        panic!("a valid clone saves");
    };
    assert_eq!(cloned[1].font_size, Some(11));
    assert_eq!(cloned[1].scrollback_lines, Some(50_000));

    let mut typed = ProfileDraft::add();
    typed.name = "fresh".to_string();
    typed.command = "htop".to_string();
    let ProfileSavePlan::Write {
        profiles: added, ..
    } = plan_profile_save(&typed, &[], None, &[])
    else {
        panic!("a valid add saves");
    };
    assert_eq!(added[0].font_size, None);
    assert_eq!(added[0].scrollback_lines, None);
}

#[test]
fn an_edit_save_rejects_a_duplicate_name_self_excluded() {
    // Uniqueness self-excludes the edited row, the model's id rule:
    // renaming onto another profile's name rejects; the profile's
    // own name is not a collision (it plans `Unchanged`, not an
    // error).
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.name = "top".to_string();
    assert_eq!(
        plan_profile_save(&draft, &profiles, None, &[]),
        ProfileSavePlan::Invalid {
            errors: vec![(ProfileField::Name, ProfileFieldError::DuplicateName)],
        }
    );
    let seeded = ProfileDraft::edit(0, &profiles[0]);
    assert_eq!(
        plan_profile_save(&seeded, &profiles, None, &[]),
        ProfileSavePlan::Unchanged
    );
}

#[test]
fn env_rows_round_trip_through_a_save_and_reopen() {
    // The store's shape and the form's shape meet twice — the Save
    // (plan → write) and the reseed (`ProfileDraft::edit` off the
    // written list, the reopening gesture) — and the rows come back
    // identical, in the map's `BTree` order.
    let profiles = [sourced_env_profile()];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.env_rows.push(env_row("EXTRA", "1"));
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan_profile_save(&draft, &profiles, None, &[])
    else {
        panic!("expected a write plan");
    };
    assert_eq!(
        ProfileDraft::edit(0, &written[0]).env_rows,
        vec![
            env_row("DROPTERM_PROFILE", "ssh-prod"),
            env_row("EXTRA", "1"),
            env_row("TERM_PROGRAM", "dropterm-ssh"),
        ]
    );
}

#[test]
fn typing_into_an_override_field_buffers_and_clears_the_stale_error() {
    // The keystroke rule, override edition: the input buffers its
    // text and that field's stale error retires.
    let mut draft = ProfileDraft::add();
    draft.errors = vec![(ProfileField::FontSize, ProfileFieldError::FontOutOfRange)];
    draft.set_field_text(ProfileField::FontSize, "12".to_string());
    assert_eq!(draft.font_size, "12");
    assert!(draft.errors.is_empty(), "not empty: {:?}", draft.errors);
    draft.errors = vec![(
        ProfileField::Scrollback,
        ProfileFieldError::UnparsableScrollback,
    )];
    draft.set_field_text(ProfileField::Scrollback, String::new());
    assert_eq!(draft.scrollback, "");
    assert!(draft.errors.is_empty(), "not empty: {:?}", draft.errors);
}

#[test]
fn the_override_fields_ride_the_save_and_empty_persists_none() {
    // The inherit round-trip (the additive shape profile-appearance
    // pinned on load): values write through, the same draft emptied
    // writes None — empty-means-inherit, both fields.
    let profiles = [sourced_profile()];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.font_size = "11".to_string();
    draft.scrollback = "50000".to_string();
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan_profile_save(&draft, &profiles, None, &[])
    else {
        panic!("a valid save");
    };
    assert_eq!(written[0].font_size, Some(11));
    assert_eq!(written[0].scrollback_lines, Some(50_000));

    // The same draft emptied against the written list writes None:
    // empty-means-inherit, both fields.
    let mut cleared_draft = ProfileDraft::edit(0, &written[0]);
    assert_eq!(cleared_draft.font_size, "11");
    cleared_draft.font_size = "  ".to_string();
    cleared_draft.scrollback = String::new();
    let ProfileSavePlan::Write {
        profiles: cleared, ..
    } = plan_profile_save(&cleared_draft, &written, None, &[])
    else {
        panic!("a valid save");
    };
    assert_eq!(cleared[0].font_size, None);
    assert_eq!(cleared[0].scrollback_lines, None);
}
