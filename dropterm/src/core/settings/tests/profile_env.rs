use super::*;
// --- the profile form's env rows (profile-env) ---

#[test]
fn a_stale_env_row_index_removes_nothing() {
    // The "-" button captures a render-time row index; a double-fire
    // before the re-render hands the shell an index past the end.
    // Core's own edit paths answer stale indices with `get_mut`'s
    // silence (ra-3's census found the shell-side remove the one
    // panicking exception) — the remove answers the same way: in
    // range it takes the row, out of range nothing happens.
    let mut draft = ProfileDraft::add();
    draft.env_rows = vec![env_row("A", "1"), env_row("B", "2")];

    assert!(draft.remove_env_row(1));
    assert_eq!(draft.env_rows, vec![env_row("A", "1")]);

    assert!(!draft.remove_env_row(1));
    assert!(!draft.remove_env_row(9));
    assert_eq!(draft.env_rows, vec![env_row("A", "1")]);
}

#[test]
fn env_map_from_rows_drops_wholly_blank_rows() {
    // An abandoned row (nothing typed in either input) holds
    // nothing: it drops at the write without a word — never an
    // error, never an empty-string variable.
    assert_eq!(
        env_map_from_rows(&[
            env_row("", ""),
            env_row("DROPTERM_PROFILE", "prod"),
            env_row("   ", "   "),
        ]),
        Some(BTreeMap::from([(
            "DROPTERM_PROFILE".to_string(),
            "prod".to_string()
        )]))
    );
}

#[test]
fn env_map_from_rows_trims_keys_and_values() {
    // The form's uniform write rule (the name/command precedent):
    // surrounding whitespace is input debris, never part of the
    // variable. Interior characters — including `=` in a value —
    // are verbatim (ruling 2).
    assert_eq!(
        env_map_from_rows(&[env_row("  KEY  ", "  a=b  ")]),
        Some(BTreeMap::from([("KEY".to_string(), "a=b".to_string())]))
    );
}

#[test]
fn env_map_from_rows_is_none_when_nothing_survives() {
    // "No variables" is the field's unset shape (`None`), never
    // an empty map the store would carry as a set field.
    assert_eq!(env_map_from_rows(&[]), None);
    assert_eq!(env_map_from_rows(&[env_row("", "")]), None);
}

#[test]
fn env_map_from_rows_keeps_the_last_row_on_a_repeated_key() {
    // Ruling 1: discrete rows make duplicates a non-concern; if
    // the buffer holds one anyway, the last row wins (BTreeMap
    // insert order) — never an error surface.
    assert_eq!(
        env_map_from_rows(&[env_row("KEY", "first"), env_row("KEY", "second")]),
        Some(BTreeMap::from([("KEY".to_string(), "second".to_string())]))
    );
}

#[test]
fn env_map_from_rows_never_emits_an_invalid_key() {
    // The airtight floor under the gate: rows the editor rejects
    // (a value without its key, an `=`-bearing key — a name POSIX
    // environ entries cannot carry) also drop here, so no path —
    // however it reaches the transform — can land a broken entry
    // in the store.
    assert_eq!(
        env_map_from_rows(&[
            env_row("", "orphan"),
            env_row("A=B", "v"),
            env_row("KEY", "v")
        ]),
        Some(BTreeMap::from([("KEY".to_string(), "v".to_string())]))
    );
}

#[test]
fn env_rows_seed_from_the_stored_map_in_btree_order() {
    // Clone and Edit seed one row per entry in the map's BTree
    // order — the same profile opens the same form every time;
    // an Add draft starts with no rows.
    let source = sourced_env_profile();
    let seeded = vec![
        env_row("DROPTERM_PROFILE", "ssh-prod"),
        env_row("TERM_PROGRAM", "dropterm-ssh"),
    ];
    assert_eq!(
        ProfileDraft::clone_of(&source, std::slice::from_ref(&source)).env_rows,
        seeded
    );
    assert_eq!(ProfileDraft::edit(0, &source).env_rows, seeded);
    let draft = ProfileDraft::add();
    assert!(draft.env_rows.is_empty(), "not empty: {:?}", draft.env_rows);
}

#[test]
fn typing_into_an_env_row_buffers_and_clears_the_stale_error() {
    // The keystroke rule, row edition: the input buffers into its
    // row and that row's stale error clears — it described text
    // that no longer exists.
    let mut draft = ProfileDraft::edit(0, &sourced_env_profile());
    draft.errors = vec![(ProfileField::EnvKey(1), ProfileFieldError::EnvKeyEquals)];
    draft.set_field_text(ProfileField::EnvKey(1), "TERM".to_string());
    assert_eq!(draft.env_rows[1].key, "TERM");
    assert!(draft.errors.is_empty(), "not empty: {:?}", draft.errors);
    draft.set_field_text(ProfileField::EnvValue(0), "prod".to_string());
    assert_eq!(draft.env_rows[0].value, "prod");
}
