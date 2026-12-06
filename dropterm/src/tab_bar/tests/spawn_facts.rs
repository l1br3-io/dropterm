use super::*;
// --- the spawn facts (py-5) ---

#[test]
fn note_spawn_facts_records_the_pair_on_the_own_tab_alone() {
    // The one spawning body records the profile id and the ephemeral
    // flag on the tab it just spawned — never a neighbor's — and an
    // unknown id (a rollback race) records nothing.
    let mut tabs = TabList::default();
    let a = tabs.spawn(true);
    let b = tabs.spawn(true);
    tabs.note_spawn_facts(a, Some("top".to_string()), false);
    assert_eq!(tabs.profile_id_of(a), Some("top"));
    assert_eq!(tabs.profile_id_of(b), None, "the neighbor stays plain");
    // A `--cmd` tab records the opposite pair.
    tabs.note_spawn_facts(b, None, true);
    assert_eq!(tabs.profile_id_of(b), None);
    let _ = b;
    // A ghost id is a no-op, never a panic.
    tabs.note_spawn_facts(TabId(9999), Some("x".to_string()), true);
}

#[test]
fn set_label_lands_on_its_tab_alone_and_never_moves_the_title() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    let second = list.spawn(false);
    list.commit_rename(first, "work");
    let before = list.records()[0].title.clone();
    let label = TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };

    assert!(list.set_label(first, Some(label.clone())));
    assert_eq!(list.records()[0].label.as_ref(), Some(&label));
    assert_eq!(list.records()[1].label, None, "the neighbor stays plain");
    assert_eq!(list.records()[0].title, before, "the title never moves");
    assert_eq!(
        list.rows()[0].tab_label.as_ref(),
        Some(&label),
        "the row carries the label"
    );
    assert_eq!(list.rows()[1].tab_label, None);

    assert!(list.set_label(first, None), "a clear lands");
    assert_eq!(list.records()[0].label, None);
    assert!(
        !list.set_label(TabId(99), Some(label)),
        "a ghost id is a no-op"
    );
    let _ = second;
}

#[test]
fn spawn_duplicate_carries_the_source_s_label() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    let label = TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    list.set_label(first, Some(label.clone()));

    let dup = list.spawn_duplicate(first);
    assert_eq!(
        list.records()
            .iter()
            .find(|tab| tab.id == dup)
            .and_then(|tab| tab.label.clone()),
        Some(label),
        "the copy wears the source's label"
    );
}

#[test]
fn a_profile_respawn_keeps_the_label() {
    let mut list = TabList::default();
    let id = list.spawn(false);
    let label = TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    list.set_label(id, Some(label.clone()));

    let fields = dropterm::core::tabs::plan_respawn(id, None, "htop");
    list.apply_respawn(id, fields);
    assert_eq!(
        list.records()[0].label,
        Some(label),
        "RespawnFields names the label nowhere, so a respawn keeps it"
    );
}

#[test]
fn a_filled_tab_s_tip_carries_the_label_ahead_of_its_name() {
    let label = TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    assert_eq!(
        filled_tab_tip("Terminal 1", Some(&label)),
        Some("prod · Terminal 1".to_owned())
    );
    assert_eq!(
        filled_tab_tip("Terminal 1", None),
        Some("Terminal 1".to_owned()),
        "with no label the name alone stands"
    );
    assert_eq!(
        filled_tab_tip("", Some(&label)),
        None,
        "an empty name tips nothing"
    );
}

#[test]
fn a_restored_tab_carries_the_plan_s_label() {
    let mut tabs = TabList::default();
    let label = TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    tabs.spawn_restored(
        "vim".to_string(),
        None,
        false,
        None,
        None,
        Some(label.clone()),
    );
    assert_eq!(
        tabs.records().last().and_then(|tab| tab.label.clone()),
        Some(label),
        "the plan's label reaches the restored record"
    );
}

#[test]
fn a_restored_tab_carries_its_plan_resolved_profile_seat() {
    // The restore record carries the profile id the plan re-resolved
    // (a saved id the config still carries), and restores are never
    // ephemeral — the session saved one and never the other.
    let mut tabs = TabList::default();
    tabs.spawn_restored(
        "ssh".to_string(),
        None,
        false,
        Some(Path::new("/srv").to_path_buf()),
        Some("ssh".to_string()),
        None,
    );
    assert_eq!(
        tabs.profile_id_of(tabs.active_id().expect("restored active")),
        Some("ssh")
    );
    let record = tabs.records().last().expect("the restored record");
    assert!(!record.ephemeral, "a restored tab is never ephemeral");
}
