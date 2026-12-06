use super::*;
// --- the transactional save (profile-form-commit PF-1) ---

#[test]
fn a_valid_add_save_plans_one_append_and_no_default_write() {
    // The whole draft lands as one profile on one whole-list write:
    // every field the form exposes — text, scheme, env rows — rides
    // the Save, trimmed through the same rules the per-field commits
    // used. An Add never touches `default_profile`.
    let profiles = [profile("ssh", "ssh web-prod")];
    let mut draft = ProfileDraft::add();
    draft.name = "  monitor ".to_string();
    draft.command = "btop".to_string();
    draft.cwd = "/srv/mon".to_string();
    draft.scheme = Some("Dracula".to_string());
    draft.env_rows = vec![env_row("DROPTERM_PROFILE", "monitor"), env_row("", "")];
    let ProfileSavePlan::Write {
        profiles: written,
        default_after_rename,
    } = plan_profile_save(&draft, &profiles, Some("ssh"), &[])
    else {
        panic!("a valid add saves");
    };
    assert_eq!(written.len(), 2);
    assert_eq!(written[1].name, "monitor");
    assert_eq!(written[1].command, "btop");
    assert_eq!(written[1].cwd, Some(PathBuf::from("/srv/mon")));
    assert_eq!(written[1].color_scheme, Some("Dracula".to_string()));
    assert_eq!(
        written[1].env,
        Some(BTreeMap::from([(
            "DROPTERM_PROFILE".to_string(),
            "monitor".to_string()
        )]))
    );
    assert_eq!(default_after_rename, None);
}

#[test]
fn a_valid_edit_save_replaces_every_field_in_one_write() {
    // The Edit counterpart: the whole draft replaces the profile at
    // its index — no field rides along nowhere, no field needs its
    // own Enter — and every other slot stays byte-identical.
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.name = "server".to_string();
    draft.command = "ssh backup".to_string();
    draft.cwd = "/srv/backup".to_string();
    draft.scheme = Some("Dracula".to_string());
    draft.env_rows = vec![env_row("KEY", "v")];
    let ProfileSavePlan::Write {
        profiles: written,
        default_after_rename,
    } = plan_profile_save(&draft, &profiles, None, &[])
    else {
        panic!("a valid edit saves");
    };
    assert_eq!(written.len(), 2);
    assert_eq!(written[0].name, "server");
    assert_eq!(written[0].command, "ssh backup");
    assert_eq!(written[0].cwd, Some(PathBuf::from("/srv/backup")));
    assert_eq!(written[0].color_scheme, Some("Dracula".to_string()));
    assert_eq!(
        written[0].env,
        Some(BTreeMap::from([("KEY".to_string(), "v".to_string())]))
    );
    assert_eq!(written[1].command, "htop");
    assert_eq!(default_after_rename, None);
}

#[test]
fn an_edit_save_cascades_only_when_the_rename_hits_the_default() {
    // One Save, at most one paired default write: present iff the
    // draft renamed the default-named profile (the once-per-Save
    // rule the per-field cascade already followed); a non-default
    // rename or an absent default writes nothing extra.
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    let mut draft = ProfileDraft::edit(0, &profiles[0]);
    draft.name = "server".to_string();
    let ProfileSavePlan::Write {
        default_after_rename: hit,
        ..
    } = plan_profile_save(&draft, &profiles, Some("ssh"), &[])
    else {
        panic!("a valid rename saves");
    };
    assert_eq!(hit, Some("server".to_string()));

    let ProfileSavePlan::Write {
        default_after_rename: missed,
        ..
    } = plan_profile_save(&draft, &profiles, Some("top"), &[])
    else {
        panic!("a valid rename saves");
    };
    assert_eq!(missed, None);

    let ProfileSavePlan::Write {
        default_after_rename: absent,
        ..
    } = plan_profile_save(&draft, &profiles, None, &[])
    else {
        panic!("a valid rename saves");
    };
    assert_eq!(absent, None);
}

#[test]
fn an_invalid_save_names_every_offending_field_at_once() {
    // The transactional gate: every rule evaluates at Save, and
    // every offending field surfaces in one plan — the form shows
    // them all simultaneously, each under its own input. A wholly
    // blank env row never rejects (the write drops it).
    let profiles = [profile("ssh", "ssh web-prod")];
    let mut draft = ProfileDraft::add();
    draft.name = "  ".to_string();
    draft.command = "   ".to_string();
    draft.env_rows = vec![env_row("A=B", "v"), env_row("", ""), env_row("", "orphan")];
    assert_eq!(
        plan_profile_save(&draft, &profiles, None, &[]),
        ProfileSavePlan::Invalid {
            errors: vec![
                (ProfileField::Name, ProfileFieldError::BlankName),
                (ProfileField::Command, ProfileFieldError::BlankCommand),
                (ProfileField::EnvKey(0), ProfileFieldError::EnvKeyEquals),
                (ProfileField::EnvKey(2), ProfileFieldError::BlankEnvKey),
            ],
        }
    );
}

#[test]
fn a_duplicate_name_errors_alongside_its_fellow_offenders() {
    // The rule set is unchanged, only its evaluation point: a
    // duplicate name still rejects — now shoulder to shoulder with
    // every other bad field, not first-past-the-post.
    let profiles = [profile("ssh", "ssh web-prod")];
    let mut draft = ProfileDraft::add();
    draft.name = "ssh".to_string();
    draft.command = "btop".to_string();
    draft.env_rows = vec![env_row("", "orphan")];
    assert_eq!(
        plan_profile_save(&draft, &profiles, None, &[]),
        ProfileSavePlan::Invalid {
            errors: vec![
                (ProfileField::Name, ProfileFieldError::DuplicateName),
                (ProfileField::EnvKey(0), ProfileFieldError::BlankEnvKey),
            ],
        }
    );
}

#[test]
fn an_unchanged_edit_save_plans_no_write() {
    // The anti-churn idiom (`echo_retitles_tabs`'s): a seeded,
    // untouched Edit draft compares equal against the committed
    // profile — the Save is an empty transaction, not a same-value
    // write. Seeding round-trips every field, so equality is exact.
    let profiles = [sourced_profile()];
    let draft = ProfileDraft::edit(0, &profiles[0]);
    assert_eq!(
        plan_profile_save(&draft, &profiles, Some("web-prod"), &[]),
        ProfileSavePlan::Unchanged
    );
}

#[test]
fn a_stale_edit_save_plans_a_drop() {
    // The list shrank under the open draft: the Save reports the
    // staleness — never a panic, never a write.
    let profiles = [profile("ssh", "ssh web-prod")];
    let draft = ProfileDraft {
        mode: ProfileDraftMode::Edit { index: 9 },
        ..ProfileDraft::add()
    };
    assert_eq!(
        plan_profile_save(&draft, &profiles, None, &[]),
        ProfileSavePlan::StaleEdit
    );
}

#[test]
fn a_keystroke_clears_only_its_own_field_s_error() {
    // The stale-error rule, field-scoped: typing re-validates
    // nothing, it only retires the error that described the text
    // being replaced — the other fields' errors describe text that
    // still exists and stay.
    let mut draft = ProfileDraft::add();
    draft.errors = vec![
        (ProfileField::Name, ProfileFieldError::DuplicateName),
        (ProfileField::Command, ProfileFieldError::BlankCommand),
    ];
    draft.set_field_text(ProfileField::Name, "server".to_string());
    assert_eq!(
        draft.errors,
        vec![(ProfileField::Command, ProfileFieldError::BlankCommand)]
    );
    assert_eq!(draft.name, "server");
}

#[test]
fn selection_after_save_follows_the_written_row() {
    // Save closes the form on the row it wrote: an Edit keeps the
    // row it rewrote; an Add/Clone selects the appended row —
    // `profiles_len` is the pre-append length, the Save's own +1.
    assert_eq!(
        selection_after_save(&ProfileDraftMode::Edit { index: 1 }, 3),
        1
    );
    assert_eq!(selection_after_save(&ProfileDraftMode::Add, 3), 3);
    assert_eq!(
        selection_after_save(
            &ProfileDraftMode::Clone {
                source: sourced_profile()
            },
            3
        ),
        3
    );
}
