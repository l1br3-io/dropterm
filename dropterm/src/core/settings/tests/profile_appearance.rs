use super::*;
// --- the profile form's scheme dropdown (profile-appearance) ---

#[test]
fn profile_scheme_selection_maps_unset_and_unknown_to_the_inherit_row() {
    // Unset → row 0 (Inherit); a set, known name → its option row;
    // a name the registry lacks (hand-edited) falls back to row 0 —
    // the control shows the fallback the resolution chain is already
    // serving, never a value it would invent.
    assert_eq!(profile_scheme_selected(None, &[]), 0);
    assert_eq!(
        profile_scheme_selected(Some("Dracula"), &[]),
        registry_row("Dracula") + 1
    );
    assert_eq!(profile_scheme_selected(Some("Catppuccin Frappe"), &[]), 0);
}

#[test]
fn profile_scheme_picks_resolve_to_the_field_value_or_reject() {
    // Row 0 commits the cleared field (follow the global pick); a
    // registry row commits its name; anything else is stale and
    // rejects — a pick can never invent a value (the
    // `dropdown_write` rule).
    assert_eq!(profile_scheme_write(0, &[]), Some(ProfileSchemePick::None));
    assert_eq!(
        profile_scheme_write(registry_row("Nord") + 1, &[]),
        Some(ProfileSchemePick::Scheme("Nord".to_string()))
    );
    assert_eq!(profile_scheme_write(scheme_names().len() + 1, &[]), None);
}

#[test]
fn a_scheme_pick_round_trips_through_apply_edit() {
    // The Edit-mode write the pick commits: the base profile with
    // only `color_scheme` replaced — pick a scheme, write, pick
    // None, write back, and the field returns to its start.
    let profiles = [sourced_profile()];
    let mut edited = profiles[0].clone();
    edited.color_scheme = profile_scheme_write(registry_row("Dracula") + 1, &[])
        .expect("a registry row")
        .field_value();
    let written = apply_edit(&profiles, 0, edited);
    assert_eq!(written[0].color_scheme, Some("Dracula".to_string()));

    let mut cleared = written[0].clone();
    cleared.color_scheme = profile_scheme_write(0, &[])
        .expect("the None row")
        .field_value();
    let restored = apply_edit(&written, 0, cleared);
    assert_eq!(restored[0].color_scheme, None);
}

#[test]
fn draft_seeding_carries_the_scheme_into_clone_and_edit_forms() {
    // A Clone draft copies the source's scheme verbatim (the
    // name is what re-seeds unique); an Edit draft seeds from the
    // profile; an Add draft starts unset.
    let mut source = sourced_profile();
    source.color_scheme = Some("Dracula".to_string());
    assert_eq!(
        ProfileDraft::clone_of(&source, &[source.clone()]).scheme,
        Some("Dracula".to_string())
    );
    assert_eq!(
        ProfileDraft::edit(0, &source).scheme,
        Some("Dracula".to_string())
    );
    assert_eq!(ProfileDraft::add().scheme, None);
}
