use super::*;
use dropterm::core::plugins_manifest::DeclaredTabMenuRow;
use std::path::Path;

#[test]
fn every_icon_glyph_paints_at_least_24_square() {
    // The icon size (user-ruled 2026-11-20 at a 16x16 floor, raised
    // to 24x24 2026-11-22): the `+`, gear, and close glyphs paint at
    // 24x24 or larger — never the strip's 14px title size they would
    // inherit unpinned — and each press target stays at least as big
    // as the glyph it carries. The pin is compile-time: a size
    // regression fails the build, not a run.
    const {
        assert!(GLYPH_FONT_SIZE >= 24.0);
        assert!(GLYPH_SIZE >= GLYPH_FONT_SIZE);
    }
}

#[test]
fn readable_on_picks_whichever_ink_contrasts_more() {
    // A dark ground (GitHub Dark's #0d1117): the light ink.
    assert_eq!(readable_on(hsla(0x0d, 0x11, 0x17)), hsla(0xF5, 0xF5, 0xFF));
    // A light ground (Solarized Light's #fdf6e3): the dark ink.
    assert_eq!(readable_on(hsla(0xfd, 0xf6, 0xe3)), hsla(0x1B, 0x1B, 0x22));
    // A mid-tone blue (GitHub Dark's Blue #58a6ff): the dark ink —
    // where a 0.5-luminance split would mis-pick the light one
    // (2.3:1) when the dark ink gives 6.7:1.
    assert_eq!(readable_on(hsla(0x58, 0xa6, 0xff)), hsla(0x1B, 0x1B, 0x22));
    // A darker blue (GitHub Light's #0969da): the light ink — 4.8:1
    // where the dark ink would give 3.3:1.
    assert_eq!(readable_on(hsla(0x09, 0x69, 0xda)), hsla(0xF5, 0xF5, 0xFF));
}

#[test]
fn strip_pair_darkens_the_pane_background_and_picks_readable_foreground() {
    use alacritty_terminal::vte::ansi::Rgb;
    // A dark pane background (Nord's #282A36-ish): the strip
    // darkens a step further and the foreground reads near-white.
    let (strip, fg) = strip_pair(Some(Rgb {
        r: 40,
        g: 42,
        b: 54,
    }));
    assert_eq!(strip, rgb_hsla(37, 39, 50));
    assert_eq!(fg, rgb_hsla(0xF5, 0xF5, 0xFF));
    // A light background flips the foreground near-black.
    let (_, fg) = strip_pair(Some(Rgb {
        r: 235,
        g: 235,
        b: 245,
    }));
    assert_eq!(fg, rgb_hsla(0x1B, 0x1B, 0x22));
    // No scheme background: the fallback pair.
    let (strip, fg) = strip_pair(None);
    assert_eq!((strip, fg), (rgb_hsla(0, 0, 0), rgb_hsla(0xF5, 0xF5, 0xFF)));
}

#[test]
fn row_labels_compose_cores_prefix_ahead_of_the_resolved_title() {
    // The no-duplication pin (the chunk's planning ruling): for
    // every pinned × attention combination the row's label is
    // exactly core's title_prefix output ahead of the stored
    // resolved title — the view composes, never re-derives.
    for pinned in [false, true] {
        for attention in [Attention::None, Attention::Activity, Attention::Bell] {
            let mut list = TabList::default();
            list.spawn(false);
            let tabs = list.tabs_mut();
            tabs[0].pinned = pinned;
            tabs[0].attention = attention;
            tabs[0].title = "My Title".to_string();
            let [row] = list.rows().try_into().expect("one row");
            assert_eq!(
                row.label,
                format!("{}My Title", title_prefix(pinned, attention))
            );
        }
    }
}

#[test]
fn rows_flag_the_active_tab_and_carry_state() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    let second = list.spawn(false);
    let rows = list.rows();
    assert_eq!(rows.len(), 2);
    assert!(!rows[0].is_active);
    assert!(rows[1].is_active);
    assert_eq!(rows[0].id, first);
    assert_eq!(rows[1].id, second);

    assert!(list.select(first));
    let rows = list.rows();
    assert!(rows[0].is_active);
    assert!(!rows[1].is_active);
}

#[test]
fn spawns_insert_through_cores_positions_and_activate() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    assert_eq!(list.active_id(), Some(first));

    // after_current: right of the active tab, and active.
    let second = list.spawn(true);
    assert_eq!(
        list.records().iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![first, second]
    );
    assert_eq!(list.active_id(), Some(second));

    // append: at the end regardless of the active tab.
    let third = list.spawn(false);
    assert_eq!(
        list.records().iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![first, second, third]
    );
    assert_eq!(list.active_id(), Some(third));

    // Fresh spawns title through the id-numbered default.
    assert_eq!(list.records()[0].title, "Terminal 1");
    assert_eq!(list.records()[2].title, "Terminal 3");

    // The empty list's first after_current spawn clamps to append.
    let mut fresh = TabList::default();
    let only = fresh.spawn(true);
    assert_eq!(
        fresh.records().iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![only]
    );
}

#[test]
fn select_clears_attention_through_cores_transition_and_ignores_unknowns() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    list.spawn(false);

    // An inactive tab wearing the bell marker.
    list.tabs_mut()[0].attention = Attention::Bell;
    assert!(list.select(first));
    assert_eq!(list.rows()[0].attention, Attention::None);

    // Re-selecting the active tab changes nothing (and reports
    // no change).
    assert!(!list.select(first));
    // An unknown id is a no-op.
    assert!(!list.select(TabId(99)));
    assert_eq!(list.active_id(), Some(first));
}

/// A tab is `Terminal N` unless a plugin names it (panel-bands
/// ruling 33), through the list: the tick's report is latched for the
/// ask and never titles the tab; a script answer does, and a nil
/// answer returns the default.
#[test]
fn a_report_never_titles_a_tab_and_a_script_answer_does() {
    let mut list = TabList::default();
    let first = list.spawn(false);

    // The report lands in the record, for the ask's ctx alone, and
    // the title stays the default: a cleared report is stored as
    // no-report (core's own storage rule).
    assert!(list.sync_title(first, Some("jpt@rig:~".to_string()), None));
    assert_eq!(list.records()[0].shell_title.as_deref(), Some("jpt@rig:~"));
    assert_eq!(list.records()[0].title, "Terminal 1");
    list.sync_title(first, Some(String::new()), None);
    assert_eq!(list.records()[0].shell_title, None);
    assert_eq!(list.records()[0].title, "Terminal 1");

    // A script answer titles the tab; a nil answer returns the
    // default.
    assert!(list.note_script_title(first, Some("dev box".to_string())));
    assert_eq!(list.records()[0].title, "dev box");
    assert!(list.note_script_title(first, None));
    assert_eq!(list.records()[0].title, "Terminal 1");
}

#[test]
fn close_runs_through_cores_close_decision() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    let second = list.spawn(false);
    let third = list.spawn(false);

    // Closing the active middle tab: its successor activates.
    let decision = list.close(second).expect("a decision");
    assert_eq!(decision.next_active, 1);
    assert!(!decision.respawn);
    assert_eq!(list.active_id(), Some(third));

    // Closing the last tab standing signals the never-empty
    // respawn.
    list.close(first);
    let decision = list.close(third).expect("a decision");
    assert!(decision.respawn);
    assert_eq!(list.active_id(), None);

    // An unknown id decides nothing.
    assert!(list.close(TabId(99)).is_none());
}

#[test]
fn a_rename_commits_through_core_and_sticks_against_answers() {
    let mut list = TabList::default();
    let first = list.spawn(false);

    // A non-empty commit becomes the user rename, shown at once.
    assert!(list.commit_rename(first, "work"));
    assert_eq!(list.records()[0].title, "work");
    assert_eq!(list.records()[0].title_override.as_deref(), Some("work"));

    // The rename wins: a report is no title's input, and a script
    // answer landing under it moves nothing (core's override rule).
    list.sync_title(first, Some("jpt@rig:~".to_string()), None);
    assert!(!list.note_script_title(first, Some("dev box".to_string())));
    assert_eq!(list.records()[0].title, "work");
    assert_eq!(
        list.records()[0].script_title.as_deref(),
        Some("dev box"),
        "the answer is stored under the rename"
    );

    // An empty commit is the explicit clear: the standing answer
    // returns right away, and clearing with no answer shows the
    // default.
    assert!(list.commit_rename(first, ""));
    assert_eq!(list.records()[0].title, "dev box");
    assert_eq!(list.records()[0].title_override, None);
    assert!(list.note_script_title(first, None));
    assert_eq!(list.records()[0].title, "Terminal 1");

    // An unknown id renames nothing.
    assert!(!list.commit_rename(TabId(99), "x"));
}

/// A row's label lays a broken title on one line (owner ruling
/// 2026-12-03): `rows()` composes the label through core's `one_line`,
/// so a line break a rename or a script put in the title never reaches
/// the strip as a second line. The record keeps what was written; the
/// strip's test host builds its rows by hand and cannot show this.
#[test]
fn a_row_s_label_lays_a_broken_title_on_one_line() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    assert!(list.commit_rename(first, BROKEN_LABEL));
    assert_eq!(
        list.records()[0].title,
        BROKEN_LABEL,
        "the record keeps the break"
    );
    assert_eq!(list.rows()[0].label, "two lines");
}

#[test]
fn move_to_reorders_through_core_keeping_the_active_tab() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    let second = list.spawn(false);
    let third = list.spawn(false);
    list.select(first);

    // Dragging an inactive tab across the active one keeps the
    // active tab active (core's reorder identity rule).
    assert!(list.move_to(third, 0));
    assert_eq!(
        list.records().iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![third, first, second]
    );
    assert_eq!(list.active_id(), Some(first));

    // Dragging the active tab itself carries the activation with
    // it (the moved tab lands at `to` and stays active).
    assert!(list.move_to(first, 2));
    assert_eq!(
        list.records().iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![third, second, first]
    );
    assert_eq!(list.active_id(), Some(first));
}

#[test]
fn move_to_refuses_pinned_unknown_and_no_op_drops() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    list.spawn(false);

    // A pinned tab stays put (the reference bar's ruling 4).
    list.tabs_mut()[0].pinned = true;
    assert!(!list.move_to(first, 1));
    assert_eq!(
        list.records().iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![first, list.records()[1].id]
    );

    // An unknown id, a drop onto the tab's own slot, and an
    // out-of-range target are all quiet no-ops.
    list.tabs_mut()[0].pinned = false;
    assert!(!list.move_to(TabId(99), 0));
    assert!(!list.move_to(first, 0));
    assert!(!list.move_to(first, 9));
}

#[test]
fn move_by_nudges_one_slot_and_clamps_at_the_edges() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    let second = list.spawn(false);
    let third = list.spawn(false);
    list.select(second);

    // One slot toward the direction, the moved tab not necessarily
    // active — the active tab's identity survives (core's rule).
    // The right edge clamps.
    assert!(!list.move_by(third, MoveDirection::Right));
    assert!(list.move_by(third, MoveDirection::Left));
    assert_eq!(
        list.records().iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![first, third, second]
    );
    assert_eq!(list.active_id(), Some(second));

    // The left edge clamps too.
    assert!(!list.move_by(first, MoveDirection::Left));
}

#[test]
fn move_by_refuses_a_pinned_tab() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    list.spawn(false);
    list.tabs_mut()[0].pinned = true;
    assert!(!list.move_by(first, MoveDirection::Right));
}

#[test]
fn toggle_pin_flips_the_clicked_tab_and_ignores_unknowns() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    assert!(!list.records()[0].pinned);
    assert!(list.toggle_pin(first));
    assert!(list.records()[0].pinned);
    assert!(list.toggle_pin(first));
    assert!(!list.records()[0].pinned);
    assert!(!list.toggle_pin(TabId(99)));
}

#[test]
fn spawn_duplicate_seeds_from_the_source_and_lands_after_active() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    let second = list.spawn(false);
    list.sync_title(
        first,
        Some("jpt@rig:~".to_string()),
        Some(PathBuf::from("/home/jpt/src")),
    );
    list.commit_rename(first, "work");
    list.select(second);

    // A duplicate is a fresh record in the source's cwd carrying
    // its rename pin, landing after the active tab and activated
    // (the reference `duplicate-tab --tab-index` semantics).
    let dup = list.spawn_duplicate(first);
    assert_eq!(dup, TabId(2));
    assert_eq!(
        list.records().iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![first, second, dup]
    );
    assert_eq!(list.active_id(), Some(dup));
    let record = &list.records()[2];
    assert_eq!(record.title_override.as_deref(), Some("work"));
    assert_eq!(record.title, "work");
    assert_eq!(record.cwd.as_deref(), Some(Path::new("/home/jpt/src")));

    // A missing source spawns the plain default record (the
    // keybind's empty-list behavior).
    let plain = list.spawn_duplicate(TabId(99));
    assert_eq!(
        list.records().last().map(|tab| tab.title.clone()),
        Some(next_default_title(plain))
    );
    assert_eq!(
        list.records()
            .last()
            .and_then(|tab| tab.title_override.clone()),
        None
    );
}

#[test]
fn close_sweeps_skip_pinned_neighbors_and_descend() {
    let mut list = TabList::default();
    let ids = [(); 5].map(|()| list.spawn(false));
    list.tabs_mut()[3].pinned = true;

    // Others: every tab but the anchor, the pinned one skipped,
    // returned descending so closes never shift later targets.
    assert_eq!(
        list.close_sweep(ids[1], CloseSweep::Others),
        vec![ids[4], ids[2], ids[0]]
    );

    // Right: only right of the anchor (indices 2 and 4), the
    // pinned neighbor 3 gone the same way.
    assert_eq!(
        list.close_sweep(ids[1], CloseSweep::Right),
        vec![ids[4], ids[2]]
    );

    // An unknown anchor sweeps nothing.
    assert_eq!(
        list.close_sweep(TabId(99), CloseSweep::Others),
        Vec::<TabId>::new()
    );
}

#[test]
fn note_activity_marks_inactive_tabs_only_through_core() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    let second = list.spawn(false);
    // `second` is active (the last spawn); `first` is not.

    // Output in an inactive tab accrues the activity marker…
    list.note_attention(first, false, true);
    assert_eq!(list.rows()[0].attention, Attention::Activity);
    // …a bell outranks it, and later output never demotes it.
    list.note_attention(first, true, true);
    assert_eq!(list.rows()[0].attention, Attention::Bell);
    list.note_attention(first, false, true);
    assert_eq!(list.rows()[0].attention, Attention::Bell);

    // The active tab never accrues a marker — the user is already
    // looking at it.
    list.note_attention(second, true, true);
    assert_eq!(list.rows()[1].attention, Attention::None);

    // An unknown id is a quiet no-op.
    list.note_attention(TabId(99), true, true);
}

#[test]
fn close_retires_the_successors_attention_marker() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    let second = list.spawn(false);
    let third = list.spawn(false);
    // `third` is active; closing it hands activation to its
    // successor-shaped neighbor `second` — wearing a bell, it
    // clears through core's activation transition.
    list.tabs_mut()[1].attention = Attention::Bell;
    let decision = list.close(third).expect("a decision");
    assert_eq!(decision.next_active, 1);
    assert_eq!(list.active_id(), Some(second));
    assert_eq!(list.rows()[1].attention, Attention::None);
    assert_eq!(first, list.records()[0].id);
}

#[test]
fn confirm_needs_both_the_toggle_and_a_running_child() {
    // The close gate's truth table: either input false closes
    // immediately, exactly the reference bar's criterion 3.
    assert!(!confirm_needed(false, false));
    assert!(!confirm_needed(false, true));
    assert!(!confirm_needed(true, false));
    assert!(confirm_needed(true, true));
}

/// Every entry of a composed menu as a host row: a menu composed with
/// no plugin row is host rows whole, and a `Plugins` entry in one is
/// the composition gone wrong, not a row to step over.
fn host_rows(entries: &[TabMenuEntry]) -> Vec<&TabMenuRow> {
    entries
        .iter()
        .map(|entry| match entry {
            TabMenuEntry::Row(row) => row,
            TabMenuEntry::Plugins(_) => {
                panic!("a Plugins entry in a menu composed without plugin rows")
            }
        })
        .collect()
}

/// Every entry's label as the menu lays it, the `Plugins` entry under
/// its own name.
fn menu_labels(entries: &[TabMenuEntry]) -> Vec<&str> {
    entries
        .iter()
        .map(|entry| match entry {
            TabMenuEntry::Row(row) => row.label.as_str(),
            TabMenuEntry::Plugins(_) => "Plugins",
        })
        .collect()
}

#[test]
fn menu_rows_compose_the_per_tab_surface() {
    // A middle loose tab of five: every row present, both moves
    // live, the close cluster complete.
    let middle = tab_menu_rows(&[], 5, 2, false, &[]);
    let rows = host_rows(&middle);
    let labels = rows
        .iter()
        .map(|row| row.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        vec![
            "New Tab",
            "Rename Tab",
            "Duplicate Tab",
            "Pin Tab",
            "Move Tab Left",
            "Move Tab Right",
            "Close Tab",
            "Close Other Tabs",
            "Close Tabs to the Right",
        ]
    );
    // Every row is clickable (no profiles means no muted header on
    // this surface), each carrying its pick, with the separators
    // ahead of the rename cluster, the moves, and the close cluster.
    assert!(rows.iter().all(|row| row.enabled));
    assert_eq!(
        rows.iter().map(|row| row.pick.clone()).collect::<Vec<_>>(),
        vec![
            TabMenuPick::NewTab,
            TabMenuPick::Rename,
            TabMenuPick::Duplicate,
            TabMenuPick::Pin,
            TabMenuPick::Move(MoveDirection::Left),
            TabMenuPick::Move(MoveDirection::Right),
            TabMenuPick::Close,
            TabMenuPick::CloseOthers,
            TabMenuPick::CloseRight,
        ]
    );
    assert_eq!(
        rows.iter().map(|row| row.separated).collect::<Vec<_>>(),
        vec![false, true, false, false, true, false, true, false, false]
    );

    // A pinned tab: the pin row's label flips, both moves and the
    // close row mute (they would refuse), the sweeps stay live.
    let pinned_entries = tab_menu_rows(&[], 4, 1, true, &[]);
    let pinned = host_rows(&pinned_entries);
    assert_eq!(pinned[3].label, "Unpin Tab");
    assert!(pinned[3].enabled);
    assert!(!pinned[4].enabled, "Move Tab Left mutes for a pinned tab");
    assert!(!pinned[5].enabled, "Move Tab Right mutes for a pinned tab");
    assert!(!pinned[6].enabled, "Close Tab mutes for a pinned tab");
    assert!(pinned[7].enabled && pinned[8].enabled);

    // Edge clamps: the leftmost tab's Move Left mutes; the
    // rightmost tab's Move Right mutes and its Close-Right row is
    // absent entirely (it would always no-op).
    let leftmost_entries = tab_menu_rows(&[], 3, 0, false, &[]);
    let leftmost = host_rows(&leftmost_entries);
    assert!(!leftmost[4].enabled);
    assert!(leftmost[5].enabled);
    let rightmost_entries = tab_menu_rows(&[], 3, 2, false, &[]);
    let rightmost = host_rows(&rightmost_entries);
    assert!(rightmost[4].enabled);
    assert!(!rightmost[5].enabled);
    assert_eq!(rightmost.len(), 8, "Close Tabs to the Right is hidden");
    assert_eq!(
        rightmost.last().map(|row| row.label.as_str()),
        Some("Close Other Tabs")
    );
}

/// The `Plugins` entry (plugin-tab-menu spec): with plugin rows one
/// entry stands between the moves and Close Tab, behind its own
/// divider, holding every row in order with a `Command` pick carrying
/// the command's name alone; with none the entry is absent and the
/// menu is the host rows whole.
#[test]
fn plugin_rows_stand_under_one_plugins_entry_between_the_moves_and_close() {
    let plugin_rows = [
        PluginTabMenuRow {
            plugin: "ops".to_owned(),
            row: DeclaredTabMenuRow {
                label: "Pin or unpin".to_owned(),
                command: "pin-this".to_owned(),
            },
        },
        PluginTabMenuRow {
            plugin: "notes".to_owned(),
            row: DeclaredTabMenuRow {
                label: "Copy the title".to_owned(),
                command: "copy-title".to_owned(),
            },
        },
    ];
    let entries = tab_menu_rows(&[], 5, 2, false, &plugin_rows);
    assert_eq!(
        menu_labels(&entries),
        [
            "New Tab",
            "Rename Tab",
            "Duplicate Tab",
            "Pin Tab",
            "Move Tab Left",
            "Move Tab Right",
            "Plugins",
            "Close Tab",
            "Close Other Tabs",
            "Close Tabs to the Right",
        ]
    );
    let TabMenuEntry::Plugins(submenu) = &entries[6] else {
        panic!("the seventh entry is the Plugins entry: {entries:?}");
    };
    assert!(
        entries[6].separated(),
        "the entry stands behind its own divider"
    );
    // The submenu is flat and every row live: each row in its scan
    // order, and its pick the command's name and nothing more.
    assert_eq!(
        submenu
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        ["Pin or unpin", "Copy the title"]
    );
    assert_eq!(
        submenu
            .iter()
            .map(|row| row.pick.clone())
            .collect::<Vec<_>>(),
        [
            TabMenuPick::Command("pin-this".to_owned()),
            TabMenuPick::Command("copy-title".to_owned()),
        ]
    );
    assert!(
        submenu.iter().all(|row| row.enabled && !row.separated),
        "{submenu:?}"
    );

    // With no plugin row the entry is absent: the menu is exactly the
    // one a tab with no plugin in reach shows.
    let bare = tab_menu_rows(&[], 5, 2, false, &[]);
    assert_eq!(
        menu_labels(&bare),
        [
            "New Tab",
            "Rename Tab",
            "Duplicate Tab",
            "Pin Tab",
            "Move Tab Left",
            "Move Tab Right",
            "Close Tab",
            "Close Other Tabs",
            "Close Tabs to the Right",
        ]
    );
}

/// The tick's sync latches the report and the cwd, and never a
/// title: standing inputs move nothing, an unknown tab is a no-op,
/// and a moved cwd lands in the record (a duplicate spawns there).
#[test]
fn sync_title_latches_the_report_and_the_cwd_and_never_a_title() {
    let mut list = TabList::default();
    let first = list.spawn(false);
    assert!(list.sync_title(
        first,
        Some("standing".to_string()),
        Some(PathBuf::from("/tmp"))
    ));
    // The same inputs again: nothing moves.
    assert!(!list.sync_title(
        first,
        Some("standing".to_string()),
        Some(PathBuf::from("/tmp"))
    ));
    assert_eq!(list.records()[0].cwd.as_deref(), Some(Path::new("/tmp")));
    assert_eq!(list.records()[0].title, "Terminal 1");
    // An unknown tab is a no-op.
    assert!(!list.sync_title(TabId(99), Some("x".to_string()), None));
}

/// A latched directory is a move `cwd-changed` tells the plugins of
/// only when it is a known directory that differs from the last value
/// latched for the tab (event-cwd spec, the latch table).
#[test]
fn cwd_moved_fires_on_a_tabs_first_latched_directory() {
    assert!(cwd_moved(None, Some(Path::new("/home/jpt"))));
}

#[test]
fn cwd_moved_stays_quiet_on_the_same_directory() {
    let same = Some(Path::new("/home/jpt"));
    assert!(!cwd_moved(same, same));
}

#[test]
fn cwd_moved_fires_on_a_different_directory() {
    assert!(cwd_moved(
        Some(Path::new("/home/jpt")),
        Some(Path::new("/tmp"))
    ));
}

#[test]
fn cwd_moved_stays_quiet_when_no_directory_is_found() {
    assert!(!cwd_moved(Some(Path::new("/tmp")), None));
}

#[test]
fn cwd_moved_compares_against_the_last_latched_value() {
    // /tmp, then none, then /tmp: the comparison is against `None`
    // at the third latch, so it fires although the directory is the
    // one the tab had before.
    assert!(!cwd_moved(Some(Path::new("/tmp")), None));
    assert!(cwd_moved(None, Some(Path::new("/tmp"))));
}

// -- helpers ------------------------------------------------------

fn rgb_hsla(r: u8, g: u8, b: u8) -> gpui::Hsla {
    gpui::Rgba {
        r: f32::from(r) / 255.,
        g: f32::from(g) / 255.,
        b: f32::from(b) / 255.,
        a: 1.,
    }
    .into()
}

#[test]
fn running_comm_records_per_tab_and_reads_back_the_last() {
    // The frozen duration's pairing name (command-lifecycle OQ-1):
    // the comm sampled running lands on its own tab alone, so a
    // switch can never pair one tab's name with another's duration.
    let mut tabs = TabList::default();
    let a = tabs.spawn(true);
    let b = tabs.spawn(true);
    assert_eq!(tabs.running_comm(a), None);
    tabs.note_running_comm(a, "cargo".to_string());
    tabs.note_running_comm(b, "vim".to_string());
    assert_eq!(tabs.running_comm(a).as_deref(), Some("cargo"));
    assert_eq!(tabs.running_comm(b).as_deref(), Some("vim"));
    // A re-sample replaces; an unknown id records nothing.
    tabs.note_running_comm(a, "make".to_string());
    assert_eq!(tabs.running_comm(a).as_deref(), Some("make"));
    tabs.note_running_comm(TabId(9999), "ghost".to_string());
    assert_eq!(tabs.running_comm(TabId(9999)), None);
    // A fresh spawn carries no name (a fresh shell runs no command
    // yet) — the pairing never inherits.
    let fresh = tabs.spawn(true);
    assert_eq!(tabs.running_comm(fresh), None);
}

#[test]
fn a_pasted_image_records_its_ledger_row_on_the_pasting_tab() {
    // The paste-ledger funnel (gpui-parity Task 2): the pane's
    // ImagePasted hand-up lands one core PastedImage row on the
    // pasting tab alone — the stamp from the pasted filename, the
    // dimensions from a header-only read of the bytes (None for
    // non-image bytes, the honest floor). An unknown id records
    // nothing; a fresh spawn inherits no rows.
    let mut tabs = TabList::default();
    let a = tabs.spawn(true);
    let b = tabs.spawn(true);
    let path = std::path::PathBuf::from("/tmp/paste-20261115-101010-1.png");
    tabs.note_pasted_image(b, path.clone(), b"not an image");
    let rows = &tabs.records()[1].pasted_images;
    assert_eq!(rows.len(), 1, "the pasting tab alone carries the row");
    assert_eq!(rows[0].path, path);
    assert_eq!(rows[0].stamp, "paste-20261115-101010-1");
    assert_eq!(rows[0].dims, None, "plain bytes carry no dimensions");
    assert!(
        tabs.records()
            .iter()
            .find(|tab| tab.id == a)
            .expect("a stands")
            .pasted_images
            .is_empty(),
        "the neighbor carries nothing"
    );
    tabs.note_pasted_image(TabId(9999), path, b"x");
    assert_eq!(tabs.records()[1].pasted_images.len(), 1);
    let fresh = tabs.spawn(true);
    assert!(
        tabs.records()
            .iter()
            .find(|tab| tab.id == fresh)
            .expect("the fresh tab stands")
            .pasted_images
            .is_empty()
    );
}

#[test]
fn the_bell_latch_arms_per_tab_and_clears_on_show() {
    // One notification per tab per hide period (gpui-parity Task 3):
    // the latch arms on its own tab alone — a neighboring bell never
    // silences it — and every latch clears together on the show
    // transition, so the next hide period notifies again.
    let mut tabs = TabList::default();
    let a = tabs.spawn(true);
    let b = tabs.spawn(true);
    assert!(!tabs.bell_latched(a), "a fresh tab is unlatched");
    tabs.note_bell_notified(a);
    assert!(tabs.bell_latched(a));
    assert!(!tabs.bell_latched(b), "the neighbor stays unlatched");
    tabs.note_bell_notified(TabId(9999));
    assert!(!tabs.bell_latched(TabId(9999)), "a ghost never latches");
    tabs.clear_bell_latches();
    assert!(!tabs.bell_latched(a), "the show cleared every latch");
}

/// A title a script or a rename can carry: a line break in the middle.
/// No wrapping mode removes one, since the shaper splits on it, so
/// only flattening the title keeps the row to a single line.
const BROKEN_LABEL: &str = "two\nlines";

/// A label wider than any row at any font: its row lays at
/// `MAX_BUTTON_WIDTH`, so a squeeze always has room to show.
const LONG_LABEL: &str = "user@host: a long shell title";

/// The section mounted as a window root: `tabs` rows with row `active`
/// flagged, `docked` chips standing in for the ones the shell builds,
/// `decorations` standing in for the answers the shell lands, an open
/// rename on `rename`'s tab, if any, and the corner buttons' inputs as
/// the shell would hand them (close-button R1, R5), their presses
/// logged. The row area's scroll state is the host's own, as the
/// shell's is the shell's.
struct SectionHost {
    tabs: usize,
    active: usize,
    /// The prefix of every row's label, `{label} {k}`: a short one
    /// lays at the width floor, a long one at the cap.
    label: &'static str,
    docked: usize,
    decorations: Vec<(u32, TabDecoration)>,
    /// The pinned tabs' ids.
    pinned: Vec<u32>,
    /// Each marked tab's id and its attention state.
    marked: Vec<(u32, Attention)>,
    /// Each filled tab's id and the content it wears (tab-rows spec).
    content: Vec<(u32, RowContent)>,
    rename: Option<(TabId, gpui::Entity<gpui_component::input::InputState>)>,
    strip: gpui::Hsla,
    fg: gpui::Hsla,
    scroll: std::rc::Rc<StripScroll>,
    hide_button: Option<HideButton>,
    settings_tip: Option<gpui::SharedString>,
    /// Every corner press the section reports, in order.
    presses: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
}

/// A painted selector's center.
fn center(
    visual: &mut gpui::VisualTestContext,
    selector: &'static str,
) -> gpui::Point<gpui::Pixels> {
    visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"))
        .center()
}

/// A hand-built row for the resolve pins: unmarked, undecorated, and
/// wearing `content` when given.
fn classed_row(id: u32, is_active: bool, content: Option<RowContent>) -> RowVm {
    RowVm {
        id: TabId(id),
        label: format!("tab {id}"),
        name: format!("tab {id}"),
        tab_label: None,
        is_active,
        is_pinned: false,
        attention: Attention::None,
        decoration: None,
        content,
    }
}

/// Paint one more frame, as a repaint after a hover would.
fn draw(visual: &mut gpui::VisualTestContext) {
    visual.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// An engine holding manifest rules.
fn engine_with_rules(
    rules: &[(&str, serde_json::Value)],
) -> std::cell::RefCell<dropterm::core::style_engine::StyleSet> {
    use dropterm::core::style_engine::{Rule, RuleOrigin, StyleSet};
    let mut engine = StyleSet::default();
    engine.replace_manifest(
        rules
            .iter()
            .map(|(selector, declarations)| {
                let parsed = dropterm::core::style_engine::parse_declarations(declarations);
                assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
                Rule {
                    origin: RuleOrigin::Manifest {
                        plugin: "tabber".to_owned(),
                    },
                    selector: dropterm::core::style_engine::parse_selector(selector)
                        .expect("parses"),
                    declarations: parsed.declarations,
                }
            })
            .collect(),
    );
    std::cell::RefCell::new(engine)
}

/// A decoration carrying all three keys.
fn full_decoration() -> TabDecoration {
    TabDecoration {
        badge: Some("remote".to_owned()),
        class: Some("ssh".to_owned()),
        tip: Some("A remote shell".to_owned()),
    }
}

/// A painted selector's left edge.
fn left_of(visual: &mut gpui::VisualTestContext, selector: &'static str) -> gpui::Pixels {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    bounds.origin.x
}

/// The section mounted in an 800 px window, at its widest: the host
/// (to change its state between frames), its visual context, and the
/// row area's scroll state.
fn mount_section(
    cx: &mut gpui::TestAppContext,
    tabs: usize,
    active: usize,
    docked: usize,
    decorations: Vec<(u32, TabDecoration)>,
    rename: Option<u32>,
) -> (
    gpui::Entity<SectionHost>,
    gpui::VisualTestContext,
    std::rc::Rc<StripScroll>,
) {
    let (strip, fg) = strip_pair(None);
    let scroll = std::rc::Rc::new(StripScroll::default());
    let host = cx.update(|cx| {
        cx.new(|_| SectionHost {
            tabs,
            active,
            label: "tab",
            docked,
            decorations,
            pinned: Vec::new(),
            marked: Vec::new(),
            content: Vec::new(),
            rename: None,
            strip,
            fg,
            scroll: std::rc::Rc::clone(&scroll),
            hide_button: None,
            settings_tip: None,
            presses: std::rc::Rc::new(std::cell::RefCell::new(Vec::new())),
        })
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(gpui::px(800.), gpui::px(80.)),
                })),
                ..Default::default()
            },
            |window, cx| {
                // The rename's input state, as `start_rename` builds
                // it: once, with the window.
                if let Some(tab) = rename {
                    let state = cx.new(|cx| gpui_component::input::InputState::new(window, cx));
                    host.update(cx, |host, _| host.rename = Some((TabId(tab), state)));
                }
                host.clone()
            },
        )
        .expect("the window opens")
    });
    (
        host,
        gpui::VisualTestContext::from_window(window.into(), cx),
        scroll,
    )
}

/// The section painted in one frame, in an 800 px window, the first
/// tab active.
fn open_section(
    cx: &mut gpui::TestAppContext,
    tabs: usize,
    docked: usize,
) -> gpui::VisualTestContext {
    open_section_with(cx, tabs, docked, Vec::new())
}

/// One window over `host`, its frame painted.
fn open_section_on(
    cx: &mut gpui::TestAppContext,
    host: &gpui::Entity<SectionHost>,
) -> gpui::VisualTestContext {
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(gpui::px(800.), gpui::px(80.)),
                })),
                ..Default::default()
            },
            |_window, _cx| host.clone(),
        )
        .expect("the window opens")
    });
    gpui::VisualTestContext::from_window(window.into(), cx)
}

/// [`open_section`] over decorated tabs: each entry is a tab's id and
/// the decoration it wears.
fn open_section_with(
    cx: &mut gpui::TestAppContext,
    tabs: usize,
    docked: usize,
    decorations: Vec<(u32, TabDecoration)>,
) -> gpui::VisualTestContext {
    mount_section(cx, tabs, 0, docked, decorations, None).1
}

/// The corner's rig (close-button R1): the section from two tabs, so
/// the corner lays, with the hide button the shell would hand it
/// (`None` leaves it out) and the gear's tip. Returns the press log
/// beside the frame.
fn open_strip(
    cx: &mut gpui::TestAppContext,
    hide_button: Option<HideButton>,
) -> (
    gpui::VisualTestContext,
    std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
) {
    let (strip, fg) = strip_pair(None);
    let presses = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let host = cx.update(|cx| {
        cx.new(|_| SectionHost {
            tabs: 2,
            active: 0,
            label: "tab",
            docked: 0,
            decorations: Vec::new(),
            pinned: Vec::new(),
            marked: Vec::new(),
            content: Vec::new(),
            rename: None,
            strip,
            fg,
            scroll: std::rc::Rc::default(),
            hide_button,
            settings_tip: Some("Settings".into()),
            presses: std::rc::Rc::clone(&presses),
        })
    });
    (open_section_on(cx, &host), presses)
}

/// Whether `selector` painted in the frame.
fn paints(visual: &mut gpui::VisualTestContext, selector: &'static str) -> bool {
    visual.debug_bounds(selector).is_some()
}

/// Change the host between frames, then paint the settled frame: a
/// change that moves the active row makes the strip ask for one more
/// frame, so two paints stand between the change and a reading.
fn reframe(
    visual: &mut gpui::VisualTestContext,
    host: &gpui::Entity<SectionHost>,
    change: impl FnOnce(&mut SectionHost),
) {
    visual.update(|_, cx| {
        host.update(cx, |host, cx| {
            change(host);
            cx.notify();
        });
    });
    draw(visual);
    draw(visual);
}

/// A painted selector's right edge.
fn right_of(visual: &mut gpui::VisualTestContext, selector: &'static str) -> gpui::Pixels {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    bounds.origin.x + bounds.size.width
}

/// A row's selector: `tab-row-7` for tab 7.
fn row(tab: u32) -> &'static str {
    Box::leak(format!("tab-row-{tab}").into_boxed_str())
}

/// The painted widths of rows `1..=tabs`, in strip order.
fn row_widths(visual: &mut gpui::VisualTestContext, tabs: usize) -> Vec<gpui::Pixels> {
    (1..=tabs)
        .map(|tab| {
            let selector = row(u32::try_from(tab).expect("a test tab"));
            visual
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} lays"))
                .size
                .width
        })
        .collect()
}

/// The fixture palette: every token a distinct gray step, so a
/// resolved color is identifiable by value.
fn strip_palette() -> crate::band::ScriptPalette {
    use alacritty_terminal::term::color::Colors;
    use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
    let mut colors = Colors::default();
    colors[NamedColor::BrightBlue] = Some(Rgb {
        r: 16,
        g: 16,
        b: 16,
    });
    colors[NamedColor::Red] = Some(Rgb {
        r: 200,
        g: 40,
        b: 40,
    });
    colors[NamedColor::Green] = Some(Rgb {
        r: 40,
        g: 200,
        b: 40,
    });
    let fg = hsla(245, 245, 245);
    crate::band::ScriptPalette::resolve(&colors, fg, hsla(10, 10, 10))
}

mod close_button;
mod panel_bands;
mod profile_menus;
mod rename_paint_walk;
mod spawn_facts;
mod strip_overflow;
mod style_engine;
mod tab_drag_preview;
mod tab_rows;
