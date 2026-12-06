use super::*;
// --- the profile form's plugin pick list (profile-plugin-scope P5) ---

/// A draft's plugin list over `ids`.
fn plugin_list(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_string()).collect()
}

#[test]
fn checking_the_last_unchecked_plugin_leaves_the_list_unset() {
    // All checked is every plugin, and the unset list is how the
    // store says so.
    assert_eq!(
        plugin_pick_toggle(
            &["git", "core-chips"],
            Some(plugin_list(&["git"])).as_deref(),
            "core-chips",
            true
        ),
        None
    );
}

#[test]
fn unchecking_from_the_unset_list_writes_every_other_scanned_plugin() {
    // `None` is every plugin checked, so one uncheck has to write the
    // whole rest of the scan explicitly.
    assert_eq!(
        plugin_pick_toggle(&["git", "core-chips", "uptime"], None, "core-chips", false),
        Some(plugin_list(&["git", "uptime"]))
    );
}

#[test]
fn rechecking_the_last_unchecked_plugin_returns_to_the_unset_list() {
    // The round trip: one uncheck writes the rest, and checking it
    // again lands back on `None`.
    let one_off = plugin_pick_toggle(&["git", "core-chips"], None, "core-chips", false);
    assert_eq!(one_off, Some(plugin_list(&["git"])));
    assert_eq!(
        plugin_pick_toggle(
            &["git", "core-chips"],
            one_off.as_deref(),
            "core-chips",
            true
        ),
        None
    );
}

#[test]
fn a_toggle_keeps_the_other_picks_and_sorts_the_list() {
    // One more pick stands beside the rest, sorted and without
    // duplicates; a pick still missing keeps the list explicit.
    assert_eq!(
        plugin_pick_toggle(
            &["a", "b", "c", "d"],
            Some(plugin_list(&["c", "a", "a"])).as_deref(),
            "b",
            true
        ),
        Some(plugin_list(&["a", "b", "c"]))
    );
    assert_eq!(
        plugin_pick_toggle(
            &["a", "b", "c", "d"],
            Some(plugin_list(&["a", "b"])).as_deref(),
            "a",
            false
        ),
        Some(plugin_list(&["b"]))
    );
}

#[test]
fn unchecking_the_only_scanned_plugin_keeps_an_explicit_empty_list() {
    // No plugins at all is a real choice, distinct from every plugin.
    assert_eq!(
        plugin_pick_toggle(
            &["git"],
            Some(plugin_list(&["git"])).as_deref(),
            "git",
            false
        ),
        Some(plugin_list(&[]))
    );
}

#[test]
fn an_unknown_plugin_survives_another_plugins_toggle_and_drops_on_normalization() {
    // A listed id nothing scans is the user's to keep through another
    // toggle; it names nothing, so the all-checked form drops it.
    let listed = Some(plugin_list(&["ghost", "git"]));
    assert_eq!(
        plugin_pick_toggle(&["git", "core-chips"], listed.as_deref(), "git", false),
        Some(plugin_list(&["ghost"]))
    );
    assert_eq!(
        plugin_pick_toggle(
            &["git", "core-chips"],
            listed.as_deref(),
            "core-chips",
            true
        ),
        None
    );
}

#[test]
fn the_pick_rows_mark_an_unscanned_plugin_checked_and_not_installed() {
    // Every scanned id in the scan's order, then each listed id
    // nothing scans, once; the unset list checks every row.
    assert_eq!(
        plugin_pick_rows(&["git", "core-chips"], None),
        [
            ("git".to_string(), true, true),
            ("core-chips".to_string(), true, true)
        ]
    );
    assert_eq!(
        plugin_pick_rows(
            &["git", "core-chips"],
            Some(plugin_list(&["ghost", "git", "ghost"])).as_deref()
        ),
        [
            ("git".to_string(), true, true),
            ("core-chips".to_string(), false, true),
            ("ghost".to_string(), true, false)
        ]
    );
}

#[test]
fn clone_and_edit_drafts_seed_the_profiles_plugin_list() {
    let source = Profile {
        plugins: Some(plugin_list(&["git"])),
        ..sourced_profile()
    };
    assert_eq!(
        ProfileDraft::clone_of(&source, std::slice::from_ref(&source)).plugins,
        Some(plugin_list(&["git"]))
    );
    assert_eq!(
        ProfileDraft::edit(0, &source).plugins,
        Some(plugin_list(&["git"]))
    );
    assert_eq!(
        ProfileDraft::add().plugins,
        None,
        "a new profile runs every plugin"
    );
}

#[test]
fn a_save_writes_the_plugin_list_sorted_and_deduplicated() {
    let mut draft = ProfileDraft::add();
    draft.name = "ssh".to_string();
    draft.command = "ssh web-prod".to_string();
    draft.plugins = Some(
        ["uptime", "git", "uptime"]
            .iter()
            .map(|id| (*id).to_string())
            .collect(),
    );
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan_profile_save(&draft, &[], None, &[])
    else {
        panic!("a valid add saves");
    };
    assert_eq!(written[0].plugins, Some(plugin_list(&["git", "uptime"])));
}

#[test]
fn an_edit_save_carries_the_seeded_plugin_list() {
    // The form never drops a hand-set value: an edit that moved only
    // the name writes the profile's own list back.
    let source = Profile {
        plugins: Some(plugin_list(&["git"])),
        ..sourced_profile()
    };
    let mut draft = ProfileDraft::edit(0, &source);
    draft.name = "web-2".to_string();
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan_profile_save(&draft, std::slice::from_ref(&source), None, &[])
    else {
        panic!("a valid edit saves");
    };
    assert_eq!(written[0].plugins, Some(plugin_list(&["git"])));
}

#[test]
fn an_offered_profiles_edit_keeps_the_users_plugin_list_and_an_add_carries_none() {
    // A declaration has no `plugins` field: an Add carries nothing to
    // carry, and an in-place edit keeps the list the user wrote. The
    // offer differs in its command, or the planner would write nothing.
    let mut existing = profile("web-prod", "ssh web-prod");
    existing.plugins = Some(plugin_list(&["git"]));
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan_profile_offer(
        &offer_of(profile("web-prod", "ssh web-2")),
        &[existing],
        None,
        &[],
    )
    else {
        panic!("an offer naming a written profile edits it in place");
    };
    assert_eq!(
        written[0].command, "ssh web-2",
        "the declaration replaced the row"
    );
    assert_eq!(written[0].plugins, Some(plugin_list(&["git"])));
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan_profile_offer(
        &offer_of(profile("web-prod", "ssh web-prod")),
        &[],
        None,
        &[],
    )
    else {
        panic!("an offer naming no written profile adds it");
    };
    assert_eq!(written[0].plugins, None);
}
