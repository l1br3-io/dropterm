use super::*;
// --- the Profiles page's pure seams (profile-settings T1) ---

#[test]
fn name_unique_rejects_an_exact_duplicate_and_only_an_exact_one() {
    // Name matching is exact and case-sensitive (the model's id
    // rule): "SSH" does not collide with "ssh".
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    assert!(!name_unique(&profiles, None, "ssh"));
    assert!(name_unique(&profiles, None, "SSH"));
    assert!(name_unique(&profiles, None, "new"));
}

#[test]
fn name_unique_excludes_the_edited_profile_itself() {
    // Re-committing a profile's own name is not a collision (the
    // self-exclusion on edit); any *other* holder still blocks.
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    assert!(name_unique(&profiles, Some(0), "ssh"));
    assert!(!name_unique(&profiles, Some(0), "top"));
}

#[test]
fn default_after_rename_follows_a_renamed_default() {
    // The cascade: renaming the profile `default_profile` names
    // re-points the key in the same interaction — a paired write.
    assert_eq!(
        default_after_rename(Some("ssh"), "ssh", "server"),
        Some("server".to_string())
    );
}

#[test]
fn default_after_rename_leaves_every_other_rename_alone() {
    // Non-default renames and an unset default write nothing
    // extra — no paired write outside the cascade.
    assert_eq!(
        default_after_rename(Some("top"), "ssh", "server"),
        Some("top".to_string())
    );
    assert_eq!(default_after_rename(None, "ssh", "server"), None);
}

#[test]
fn default_after_delete_clears_when_it_named_the_deleted_profile() {
    // The owner's auto-clear ruling: the delete proceeds and the
    // key clears — a write must never dangle.
    assert_eq!(default_after_delete(Some("ssh"), "ssh"), None);
}

#[test]
fn default_after_delete_keeps_a_differently_named_default() {
    assert_eq!(
        default_after_delete(Some("top"), "ssh"),
        Some("top".to_string())
    );
    assert_eq!(default_after_delete(None, "ssh"), None);
}

#[test]
fn clone_name_seeds_the_copy_suffix() {
    let profiles = [profile("web-prod", "ssh web-prod")];
    assert_eq!(clone_name(&profiles, &profiles[0]), "web-prod (copy)");
}

#[test]
fn clone_name_escalates_the_suffix_on_collision() {
    // "(copy)" taken → "(copy 2)", then "(copy 3)" — the seed is
    // always unique against the list it will join.
    let profiles = [
        profile("web-prod", "ssh web-prod"),
        profile("web-prod (copy)", "ssh web-prod"),
    ];
    assert_eq!(
        clone_name(&profiles, &profiles[0]),
        "web-prod (copy 2)".to_string()
    );
    let deeper = [
        profile("web-prod", "ssh web-prod"),
        profile("web-prod (copy)", "ssh web-prod"),
        profile("web-prod (copy 2)", "ssh web-prod"),
    ];
    assert_eq!(clone_name(&deeper, &deeper[0]), "web-prod (copy 3)");
}

#[test]
fn add_profile_appends_at_the_end() {
    // Config order is the `+` dropdown / context-menu order, so
    // the list transform keeps append semantics explicit.
    let profiles = [profile("ssh", "ssh web-prod")];
    let added = add_profile(&profiles, profile("top", "htop"));
    assert_eq!(added.len(), 2);
    assert_eq!(added[1].name, "top");
}

#[test]
fn apply_edit_replaces_in_place_and_ignores_a_stale_index() {
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    let edited = apply_edit(&profiles, 1, profile("monitor", "btop"));
    assert_eq!(edited[0].name, "ssh");
    assert_eq!(edited[1].name, "monitor");
    assert_eq!(edited.len(), 2);
    // An out-of-bounds index (config shrank under a stale click)
    // is a pure no-op, never a panic.
    assert_eq!(apply_edit(&profiles, 9, profile("ghost", "true")), profiles);
}

#[test]
fn remove_profile_drops_only_the_index_and_ignores_a_stale_one() {
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    let removed = remove_profile(&profiles, 0);
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].name, "top");
    assert_eq!(remove_profile(&profiles, 9), profiles);
}

#[test]
fn move_profile_swaps_exactly_one_slot_per_press() {
    let profiles = [
        profile("a", "true"),
        profile("b", "true"),
        profile("c", "true"),
    ];
    let up = move_profile(&profiles, 1, ReorderDirection::Up);
    assert_eq!(
        up.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["b", "a", "c"]
    );
    let down = move_profile(&profiles, 1, ReorderDirection::Down);
    assert_eq!(
        down.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["a", "c", "b"]
    );
}

#[test]
fn move_profile_is_a_no_op_at_the_boundaries_and_beyond() {
    // Boundary rows have no out-of-bounds neighbor: the transform
    // is a pure no-op (the view disables the direction instead).
    let profiles = [profile("a", "true"), profile("b", "true")];
    assert_eq!(move_profile(&profiles, 0, ReorderDirection::Up), profiles);
    assert_eq!(move_profile(&profiles, 1, ReorderDirection::Down), profiles);
    assert_eq!(move_profile(&profiles, 9, ReorderDirection::Up), profiles);
}

#[test]
fn parse_cwd_clears_empty_text_to_none() {
    assert_eq!(parse_cwd(""), None);
    assert_eq!(parse_cwd("   "), None);
}

#[test]
fn parse_cwd_accepts_a_path_without_existence_checks() {
    // The model's define-time rule: a profile may be written
    // before its directory exists; spawn-time fallback is
    // `profile-launch`'s.
    assert_eq!(
        parse_cwd("/dropterm/profile-settings/not/yet/created"),
        Some(PathBuf::from("/dropterm/profile-settings/not/yet/created"))
    );
    assert_eq!(parse_cwd(" ~/src "), Some(PathBuf::from("~/src")));
}

// --- the default-profile picker (profile-settings T2) ---

#[test]
fn default_picker_options_are_plain_shell_then_config_order() {
    // Row 0 is the None row; the profiles follow in `profiles`
    // Vec order — the `+` dropdown / context-menu order.
    assert_eq!(
        default_picker_options(&[]),
        vec!["None (plain shell)".to_string()]
    );
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    assert_eq!(
        default_picker_options(&profiles),
        vec![
            "None (plain shell)".to_string(),
            "ssh".to_string(),
            "top".to_string()
        ]
    );
}

#[test]
fn default_picker_selection_mirrors_effective_default_never_a_missing_name() {
    // Unset → row 0; a set, existing name → its row; a dangling
    // name (hand-edited) falls back to row 0 — the picker never
    // displays a name the list lacks.
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    assert_eq!(default_picker_selected(&profiles, None), 0);
    assert_eq!(default_picker_selected(&profiles, Some("top")), 2);
    assert_eq!(default_picker_selected(&profiles, Some("ghost")), 0);
    assert_eq!(default_picker_selected(&[], Some("ghost")), 0);
}

#[test]
fn default_picker_picks_resolve_to_the_key_value_or_reject() {
    // Row 0 commits the cleared key (`None` = plain shell); a
    // profile row commits its name; anything else is stale and
    // rejects — a pick can never invent a value.
    let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
    assert_eq!(
        default_picker_write(&profiles, 0),
        Some(ProfileWrite::DefaultProfile(None))
    );
    assert_eq!(
        default_picker_write(&profiles, 2),
        Some(ProfileWrite::DefaultProfile(Some("top".to_string())))
    );
    assert_eq!(default_picker_write(&profiles, 3), None);
    // The None row exists even on an empty list; profile rows do
    // not.
    assert_eq!(
        default_picker_write(&[], 0),
        Some(ProfileWrite::DefaultProfile(None))
    );
    assert_eq!(default_picker_write(&[], 1), None);
}
