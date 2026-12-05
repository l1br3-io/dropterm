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

// --- the profile menus (py-5) ---

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn tab_menu_rows_gain_the_switch_profile_section_only_with_profiles() {
    // The reference composition (py-5): the muted, separated
    // "Switch Profile" header plus one enabled row per profile in
    // config order, surfacing exactly while ≥1 profile exists — zero
    // profiles keep the flat menu byte-identical.
    let flat_entries = tab_menu_rows(&[], 5, 2, false, &[]);
    let flat = host_rows(&flat_entries);
    assert!(
        !flat
            .iter()
            .any(|row| row.pick == TabMenuPick::SwitchProfileHeader),
        "zero profiles keep the flat menu"
    );
    let profile_names = names(&["ssh-web", "top"]);
    let entries = tab_menu_rows(&profile_names, 5, 2, false, &[]);
    let rows = host_rows(&entries);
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
            "Switch Profile",
            "ssh-web",
            "top",
            "Move Tab Left",
            "Move Tab Right",
            "Close Tab",
            "Close Other Tabs",
            "Close Tabs to the Right",
        ]
    );
    // The header is the one muted row of the section; its picks carry
    // the config order, and the section separates from the cluster
    // above it.
    let header = &rows[4];
    assert_eq!(header.pick, TabMenuPick::SwitchProfileHeader);
    assert!(!header.enabled, "the section header is muted");
    assert!(header.separated);
    assert_eq!(rows[5].pick, TabMenuPick::SwitchProfile(0));
    assert_eq!(rows[6].pick, TabMenuPick::SwitchProfile(1));
    assert!(rows[5].enabled && rows[6].enabled);
}

#[test]
fn the_plus_dropdown_lists_the_plain_row_then_the_profiles() {
    // The reference `+` dropdown (py-5): row 0 is the plain New Tab —
    // the `+`'s own left-press funnel — then one row per profile in
    // config order; zero profiles yield no rows (no dropdown, the
    // flat-menu ruling).
    assert!(dropdown_rows(&[]).is_empty(), "zero profiles, no dropdown");
    let rows = dropdown_rows(&names(&["ssh-web", "top"]));
    let labels = rows
        .iter()
        .map(|row| row.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(labels, vec!["New Tab", "ssh-web", "top"]);
    assert_eq!(rows[0].profile, None);
    assert_eq!(rows[1].profile, Some(0));
    assert_eq!(rows[2].profile, Some(1));
}

// --- the open rename's paint walk (the blank-input report) ---

/// The strip mounted with an open rename, on a real two-tab list —
/// the harness that banks the rename input's own paint evidence.
struct RenameSlotHost {
    tabs: TabList,
    strip: gpui::Hsla,
    fg: gpui::Hsla,
    tab: TabId,
    state: gpui::Entity<gpui_component::input::InputState>,
    scroll: std::rc::Rc<StripScroll>,
}

impl gpui::Render for RenameSlotHost {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        TabBarView::new(
            self.tabs.rows(),
            self.strip,
            self.fg,
            std::rc::Rc::clone(&self.scroll),
        )
        .renaming(self.tab, self.state.clone())
    }
}

#[gpui::test]
fn the_open_rename_banks_caret_and_selection_in_the_row_slot(cx: &mut gpui::TestAppContext) {
    // The blank-input report's guard: `start_rename`'s exact state
    // steps rendered through the strip's real hosting must land the
    // editor's paint — the caret's hairline quad in the theme's own
    // caret color, and the select-all's selection path. The collapse
    // this catches: a content-sized renamed row starves the Kit
    // input (no intrinsic width of its own) into a clipped sliver,
    // and every editor primitive is culled — the field reads blank
    // while keystrokes still commit.
    //
    // The test platform starts the window inactive, and both the
    // caret and the selection are gated on that flag, so the frame
    // activates first — the compositor's keyboard-grab analog.
    // Glyphs are not banked here: the headless text system paints no
    // sprites at all, so the visible-draft half stays an owner-walk
    // row (docs/docs/testing.md).
    cx.update(gpui_component::init);
    let (strip, fg) = strip_pair(None);
    let (_, cx) = cx.add_window_view(|window, cx| {
        use gpui::Focusable as _;
        let mut tabs = TabList::default();
        let tab = tabs.spawn(false);
        let _ = tabs.spawn(false);
        // `start_rename`'s three steps, verbatim.
        let state =
            cx.new(|cx| gpui_component::input::InputState::new(window, cx).default_value("work"));
        state.update(cx, |state, cx| state.select_all(window, cx));
        state.read(cx).focus_handle(cx).focus(window, cx);
        RenameSlotHost {
            tabs,
            strip,
            fg,
            tab,
            state,
            scroll: std::rc::Rc::default(),
        }
    });
    cx.run_until_parked();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    // The Kit's redraw shape: GPUI Fast replays retained subtrees, so
    // refresh first — a bare draw may skip render/paint.
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });

    cx.update(|window, cx| {
        use gpui_component::ActiveTheme as _;
        let caret_color = cx.theme().caret;
        let quads = window.painted_quads();
        // The caret: the one hairline quad in the caret color.
        let caret = quads.iter().find(|quad| {
            quad.bounds.size.width.as_f32() <= 2.
                && quad.bounds.size.height.as_f32() >= 5.
                && quad.background == caret_color.into()
        });
        assert!(
            caret.is_some(),
            "no caret quad painted for the focused rename input ({} quads total)",
            quads.len(),
        );
        // The select-all: the draft's selection paints.
        let paths = window.rendered_scene().paths.len();
        assert!(paths > 0, "no selection path painted for the select-all");
    });
}

// --- the strip's style seam (style-engine SE3) ---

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

#[test]
fn a_rule_restyles_the_focused_tab_and_the_strip_root() {
    use dropterm::core::style_engine::{RuleOrigin, StyleSet};
    let rows = vec![
        RowVm {
            id: TabId(1),
            label: "one".to_owned(),
            name: "one".to_owned(),
            tab_label: None,
            is_active: true,
            is_pinned: false,
            attention: Attention::None,
            decoration: None,
            content: None,
        },
        RowVm {
            id: TabId(2),
            label: "two".to_owned(),
            name: "two".to_owned(),
            tab_label: None,
            is_active: false,
            is_pinned: false,
            attention: Attention::None,
            decoration: None,
            content: None,
        },
    ];
    let palette = strip_palette();
    // No rules: every style unset — today's look stands.
    let (bg, styles) = resolve_strip_styles(
        &std::cell::RefCell::new(StyleSet::default()).borrow(),
        &palette,
        &rows,
    );
    assert!(bg.is_none());
    assert!(styles.iter().all(|style| style.color.is_none()));

    // A manifest rule colors the focused tab only, and the strip
    // root's background.
    let mut engine = StyleSet::default();
    let rule = |selector: &str, declarations: serde_json::Value| {
        let parsed = dropterm::core::style_engine::parse_declarations(&declarations);
        assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
        dropterm::core::style_engine::Rule {
            origin: RuleOrigin::Manifest {
                plugin: "tabber".to_owned(),
            },
            selector: dropterm::core::style_engine::parse_selector(selector).expect("parses"),
            declarations: parsed.declarations,
        }
    };
    engine.replace_manifest(vec![
        rule(
            "tab.active",
            serde_json::json!({ "color": "red", "font-weight": "bold" }),
        ),
        rule("tabstrip", serde_json::json!({ "background": "green" })),
    ]);
    let engine = std::cell::RefCell::new(engine);
    let (bg, styles) = resolve_strip_styles(&engine.borrow(), &palette, &rows);
    assert_eq!(bg, Some(hsla(40, 200, 40)), "the strip root restyles");
    assert_eq!(
        styles[0].color,
        Some(hsla(200, 40, 40)),
        "the focused tab restyles from launch"
    );
    assert_eq!(styles[0].weight, Some(gpui::FontWeight::BOLD));
    assert_eq!(styles[1].color, None, "the quiet tab keeps today's look");
}

#[test]
fn a_plain_tab_rule_colors_every_tab_and_active_outspecifies_it() {
    use dropterm::core::style_engine::{RuleOrigin, StyleSet};
    let rows = vec![
        RowVm {
            id: TabId(1),
            label: "one".to_owned(),
            name: "one".to_owned(),
            tab_label: None,
            is_active: true,
            is_pinned: false,
            attention: Attention::None,
            decoration: None,
            content: None,
        },
        RowVm {
            id: TabId(2),
            label: "two".to_owned(),
            name: "two".to_owned(),
            tab_label: None,
            is_active: false,
            is_pinned: false,
            attention: Attention::None,
            decoration: None,
            content: None,
        },
    ];
    let palette = strip_palette();
    let rule = |origin: dropterm::core::style_engine::RuleOrigin,
                selector: &str,
                declarations: serde_json::Value| {
        let parsed = dropterm::core::style_engine::parse_declarations(&declarations);
        assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
        dropterm::core::style_engine::Rule {
            origin,
            selector: dropterm::core::style_engine::parse_selector(selector).expect("parses"),
            declarations: parsed.declarations,
        }
    };
    // A plain `tab` rule colors every tab; `tab.active` out-specifies
    // it for the focused one — the CSS ladder, on the strip.
    let mut engine = StyleSet::default();
    engine.replace_manifest(vec![
        rule(
            RuleOrigin::Manifest {
                plugin: "a".to_owned(),
            },
            "tab",
            serde_json::json!({ "color": "green" }),
        ),
        rule(
            RuleOrigin::Manifest {
                plugin: "a".to_owned(),
            },
            "tab.active",
            serde_json::json!({ "color": "red" }),
        ),
    ]);
    let engine = std::cell::RefCell::new(engine);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &palette, &rows);
    assert_eq!(styles[0].color, Some(hsla(200, 40, 40)));
    assert_eq!(styles[1].color, Some(hsla(40, 200, 40)));
}

// --- the strip band's section (panel-bands, PB12) ---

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

impl gpui::Render for SectionHost {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let rows = (0..self.tabs)
            .map(|k| {
                let id = u32::try_from(k).expect("a test tab") + 1;
                let pinned = self.pinned.contains(&id);
                let attention = self
                    .marked
                    .iter()
                    .find(|(marked, _)| *marked == id)
                    .map_or(Attention::None, |(_, attention)| *attention);
                let name = format!("{} {k}", self.label);
                RowVm {
                    id: TabId(id),
                    label: format!("{}{}", title_prefix(pinned, attention), name),
                    name,
                    tab_label: None,
                    is_active: k == self.active,
                    is_pinned: pinned,
                    attention,
                    decoration: self
                        .decorations
                        .iter()
                        .find(|(decorated, _)| *decorated == id)
                        .map(|(_, decoration)| decoration.clone()),
                    content: self
                        .content
                        .iter()
                        .find(|(filled, _)| *filled == id)
                        .map(|(_, content)| content.clone()),
                }
            })
            .collect();
        let docked = (0..self.docked)
            .map(|k| {
                gpui::div()
                    .size(gpui::px(24.))
                    .debug_selector(move || format!("docked-{k}"))
                    .into_any_element()
            })
            .collect();
        let settings = {
            let presses = std::rc::Rc::clone(&self.presses);
            move |_: &mut gpui::Window, _: &mut gpui::App| presses.borrow_mut().push("settings")
        };
        let mut section =
            TabBarView::new(rows, self.strip, self.fg, std::rc::Rc::clone(&self.scroll))
                .docked(docked)
                .settings_tip(self.settings_tip.clone())
                .on_settings(settings)
                .when_some(self.rename.clone(), |bar, (tab, state)| {
                    bar.renaming(tab, state)
                });
        let hide_button = self.hide_button.clone();
        let presses = std::rc::Rc::clone(&self.presses);
        section = section.hide_button(hide_button).on_hide(
            move |_: &mut gpui::Window, _: &mut gpui::App| presses.borrow_mut().push("hide"),
        );
        section
    }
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

/// A painted selector's right edge.
fn right_of(visual: &mut gpui::VisualTestContext, selector: &'static str) -> gpui::Pixels {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    bounds.origin.x + bounds.size.width
}

/// A painted selector's left edge.
fn left_of(visual: &mut gpui::VisualTestContext, selector: &'static str) -> gpui::Pixels {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    bounds.origin.x
}

/// Whether `selector` painted in the frame.
fn paints(visual: &mut gpui::VisualTestContext, selector: &'static str) -> bool {
    visual.debug_bounds(selector).is_some()
}

/// From two tabs the section shows its own chrome (panel-bands ruling
/// 23): every tab row, the `+`, and the gear.
#[gpui::test]
fn the_section_shows_its_rows_and_corner_buttons_from_two_tabs(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 2, 0);
    assert!(paints(&mut visual, "strip-section"), "the section lays");
    assert!(paints(&mut visual, "tab-row-1"), "the first tab's row");
    assert!(paints(&mut visual, "tab-row-2"), "the second tab's row");
    assert!(paints(&mut visual, "strip-plus"), "the `+`");
    assert!(paints(&mut visual, "strip-gear"), "the gear");
}

/// The bar keeps its rows off its own edges: a row lays `STRIP_PAD_Y`
/// inside the pane-facing edge, whose lane room (the hairline and the
/// handle) stands beyond it, and that room mirrored
/// (`STRIP_PAD_Y + HANDLE_ROOM`) inside the free edge, so both gaps
/// read the same.
#[gpui::test]
fn the_rows_keep_the_bars_own_edges(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 2, 0);
    let section = visual
        .debug_bounds("strip-section")
        .expect("the section lays");
    let row = visual
        .debug_bounds("tab-row-1")
        .expect("the first row lays");
    let top_gap = row.origin.y - section.origin.y;
    let bottom_gap = section.origin.y + section.size.height - row.origin.y - row.size.height;
    assert_eq!(
        top_gap,
        gpui::px(STRIP_PAD_Y),
        "the row starts {top_gap:?} under the section's top, off {STRIP_PAD_Y}"
    );
    assert_eq!(
        bottom_gap,
        gpui::px(STRIP_PAD_Y + crate::band::HANDLE_ROOM),
        "the row ends {bottom_gap:?} over the section's bottom, off {STRIP_PAD_Y} + {}",
        crate::band::HANDLE_ROOM
    );
}

/// At one tab the section lays its row and corner buttons (panel-
/// bands ruling 23 as superseded 2026-12-02 at the owner's call),
/// and a docked view lays beside them.
#[gpui::test]
fn at_one_tab_the_section_lays_its_row_and_corner_buttons(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 1, 0);
    assert!(paints(&mut visual, "strip-section"), "the section lays");
    for selector in ["tab-row-1", "strip-plus", "strip-gear"] {
        assert!(paints(&mut visual, selector), "{selector} lays at one tab");
    }
    let mut visual = open_section(cx, 1, 1);
    assert!(
        paints(&mut visual, "docked-0"),
        "a docked view stands in the section"
    );
    for selector in ["tab-row-1", "strip-plus", "strip-gear"] {
        assert!(
            paints(&mut visual, selector),
            "{selector} lays beside the docked view"
        );
    }
}

/// A docked view lays after the last tab row and before the `+`
/// (panel-bands decision 14), left to right with its fellows.
#[gpui::test]
fn a_docked_view_lays_after_the_last_tab_row_and_before_the_plus(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 2, 2);
    let last_row = right_of(&mut visual, "tab-row-2");
    let first_chip = left_of(&mut visual, "docked-0");
    let last_chip = right_of(&mut visual, "docked-1");
    let plus = left_of(&mut visual, "strip-plus");
    let gear = left_of(&mut visual, "strip-gear");
    assert!(
        last_row <= first_chip && first_chip < last_chip && last_chip <= plus && plus < gear,
        "rows, then the docked chips, then the `+`, then the gear: {last_row} {first_chip} {last_chip} {plus} {gear}"
    );
}

// --- the strip's overflow ---

/// A row's selector: `tab-row-7` for tab 7.
fn row(tab: u32) -> &'static str {
    Box::leak(format!("tab-row-{tab}").into_boxed_str())
}

/// Whether `bounds` lays whole inside the row area's viewport.
fn inside_viewport(
    bounds: gpui::Bounds<gpui::Pixels>,
    viewport: gpui::Bounds<gpui::Pixels>,
) -> bool {
    bounds.origin.x >= viewport.origin.x
        && bounds.origin.x + bounds.size.width <= viewport.origin.x + viewport.size.width
}

/// A label wider than any row at any font: its row lays at
/// `MAX_BUTTON_WIDTH`, so a squeeze always has room to show.
const LONG_LABEL: &str = "user@host: a long shell title";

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

/// A title a script or a rename can carry: a line break in the middle.
/// No wrapping mode removes one, since the shaper splits on it, so
/// only flattening the title keeps the row to a single line.
const BROKEN_LABEL: &str = "two\nlines";

/// A long title lays on one line (owner ruling 2026-12-03): its label
/// is as tall as a short one's, at the host's own height and at the
/// default band's. The heights are laid boxes read against each other,
/// never a pixel count: a runner's font and scale factor are not this
/// machine's.
#[gpui::test]
fn a_long_title_lays_on_one_line(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut short = Vec::new();
    let mut long = Vec::new();
    for label in ["Terminal", LONG_LABEL] {
        let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
        reframe(&mut visual, &host, |host| host.label = label);
        for height in [80., 32.] {
            visual.simulate_resize(gpui::size(gpui::px(800.), gpui::px(height)));
            visual.run_until_parked();
            draw(&mut visual);
            draw(&mut visual);
            let laid = visual
                .debug_bounds("tab-label-1")
                .unwrap_or_else(|| panic!("a {label:?} label lays at {height}px"))
                .size
                .height;
            if label == LONG_LABEL {
                long.push((height, laid));
            } else {
                short.push((height, laid));
            }
        }
    }
    assert_eq!(
        long, short,
        "a long title wraps: {long:?} against {short:?}"
    );
}

/// A long title leaves the close glyph its place (owner ruling
/// 2026-12-03): the truncating label shrinks inside the row, so the
/// glyph still stands the row's padding in from its right edge. Both
/// insets are that padding after the engine's rounding, so they are
/// read against each other, a device pixel apart at most: a style
/// constant compared with a laid box breaks at an odd scale factor.
#[gpui::test]
fn a_long_title_leaves_the_close_glyph_its_place(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
    reframe(&mut visual, &host, |host| host.label = LONG_LABEL);
    let row = visual.debug_bounds("tab-row-1").expect("the row lays");
    let label = visual.debug_bounds("tab-label-1").expect("the label lays");
    let close = visual
        .debug_bounds("tab-close-1")
        .expect("the close glyph lays");
    let label_right = label.origin.x + label.size.width;
    assert!(
        label_right <= close.origin.x && label_right <= row.origin.x + row.size.width,
        "the label ends inside its row, ahead of the close glyph: {label:?} against {close:?} in {row:?}"
    );
    let glyph_inset = row.origin.x + row.size.width - (close.origin.x + close.size.width);
    let label_inset = label.origin.x - row.origin.x;
    assert!(
        glyph_inset <= label_inset + gpui::px(1.) && label_inset <= glyph_inset + gpui::px(1.),
        "the close glyph keeps its place at the row's right edge: {glyph_inset:?} in from the row's right, the label {label_inset:?} in from its left"
    );
}

/// A badge keeps its width beside a long title (owner ruling
/// 2026-12-03: the badge is among what must not change): the
/// truncating label gives the room, so the badge lays as wide beside
/// `LONG_LABEL`, where the row sits at its cap, as beside a short
/// title. Two laid widths against each other.
#[gpui::test]
fn a_badge_keeps_its_width_beside_a_long_title(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut short = Vec::new();
    let mut long = Vec::new();
    for label in ["Terminal", LONG_LABEL] {
        let decorations = vec![(
            1,
            TabDecoration {
                badge: Some("remote".to_owned()),
                class: None,
                tip: None,
            },
        )];
        let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, decorations, None);
        reframe(&mut visual, &host, |host| host.label = label);
        let width = visual
            .debug_bounds("tab-badge-1")
            .expect("the badge lays")
            .size
            .width;
        if label == LONG_LABEL {
            long.push(width);
        } else {
            short.push(width);
        }
    }
    assert_eq!(
        long, short,
        "the badge narrows beside a long title: {long:?} against {short:?}"
    );
}

/// Many tabs never push the corner off the strip and never squeeze a
/// row: the `+` and the gear lay inside the section at any tab count,
/// every row keeps the width its own title asks for (a title past the
/// cap lays at `MAX_BUTTON_WIDTH`, however many rows stand beside it),
/// and the row area is the part that gives, so its scroller has room
/// to travel.
#[gpui::test]
fn many_tabs_keep_the_corner_inside_and_never_squeeze_a_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, scroll) = mount_section(cx, 30, 0, 0, Vec::new(), None);
    reframe(&mut visual, &host, |host| host.label = LONG_LABEL);
    let section = visual
        .debug_bounds("strip-section")
        .expect("the section lays");
    let section_right = section.origin.x + section.size.width;
    let plus_right = right_of(&mut visual, "strip-plus");
    let gear_right = right_of(&mut visual, "strip-gear");
    assert!(
        gear_right <= section_right && plus_right <= section_right,
        "the corner lays inside the section: + ends at {plus_right}, gear at {gear_right}, the section at {section_right}"
    );
    for tab in [1, 15, 30] {
        let width = visual
            .debug_bounds(row(tab))
            .unwrap_or_else(|| panic!("{} lays", row(tab)))
            .size
            .width;
        assert_eq!(
            width,
            gpui::px(MAX_BUTTON_WIDTH),
            "{} squeezes to {width:?}, under the cap {MAX_BUTTON_WIDTH}",
            row(tab)
        );
    }
    assert!(
        scroll.handle.max_offset().x > gpui::px(0.),
        "the row area scrolls, {}px of travel",
        scroll.handle.max_offset().x
    );
}

/// A new tab never re-sizes the rows already in the strip. A fleet
/// that fills the row area keeps every row's width when one more tab
/// lands, default titles and long ones alike, and the row area is
/// what gives: it scrolls.
#[gpui::test]
fn a_new_tab_leaves_every_row_at_its_width_and_scrolls(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    for (label, tabs) in [("Terminal", 5), (LONG_LABEL, 3)] {
        let (host, mut visual, scroll) = mount_section(cx, tabs, 0, 0, Vec::new(), None);
        reframe(&mut visual, &host, |host| host.label = label);
        let before = row_widths(&mut visual, tabs);
        reframe(&mut visual, &host, |host| host.tabs = tabs + 1);
        assert_eq!(
            row_widths(&mut visual, tabs),
            before,
            "{label:?}: a new tab re-sizes the rows already there"
        );
        assert!(
            scroll.handle.max_offset().x > gpui::px(0.),
            "{label:?}: the row area scrolls, {}px of travel",
            scroll.handle.max_offset().x
        );
    }
}

/// A docked chip never re-sizes a row either: the chips of a view
/// docked in the strip take their own room past the rows, so the row
/// area scrolls further and every row keeps its width.
#[gpui::test]
fn a_docked_chip_leaves_every_row_at_its_width(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, scroll) = mount_section(cx, 4, 0, 0, Vec::new(), None);
    reframe(&mut visual, &host, |host| host.label = LONG_LABEL);
    let before = row_widths(&mut visual, 4);
    let travel = scroll.handle.max_offset().x;
    reframe(&mut visual, &host, |host| host.docked = 2);
    assert_eq!(
        row_widths(&mut visual, 4),
        before,
        "a docked chip re-sizes the rows"
    );
    assert!(
        scroll.handle.max_offset().x > travel,
        "the chips lay past the rows: {travel} of travel before, {} after",
        scroll.handle.max_offset().x
    );
}

/// A narrower window follows the same rule as a new tab: every row
/// keeps its width, and the row area scrolls what no longer fits.
#[gpui::test]
fn a_narrower_window_leaves_every_row_at_its_width_and_scrolls(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    for (label, tabs, window) in [("Terminal", 5, 700.), (LONG_LABEL, 3, 660.)] {
        let (host, mut visual, scroll) = mount_section(cx, tabs, 0, 0, Vec::new(), None);
        reframe(&mut visual, &host, |host| host.label = label);
        let before = row_widths(&mut visual, tabs);
        visual.simulate_resize(gpui::size(gpui::px(window), gpui::px(80.)));
        visual.run_until_parked();
        draw(&mut visual);
        draw(&mut visual);
        assert_eq!(
            row_widths(&mut visual, tabs),
            before,
            "{label:?}: a narrower window re-sizes the rows"
        );
        assert!(
            scroll.handle.max_offset().x > gpui::px(0.),
            "{label:?}: the row area scrolls at {window}px, {}px of travel",
            scroll.handle.max_offset().x
        );
    }
}

/// A fleet that fits lays as it always did: every row whole inside
/// the row area, and nothing to scroll.
#[gpui::test]
fn a_fitting_fleet_lays_whole_with_nothing_to_scroll(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_, mut visual, scroll) = mount_section(cx, 5, 0, 0, Vec::new(), None);
    let viewport = scroll.handle.bounds();
    assert_eq!(
        scroll.handle.max_offset().x,
        gpui::px(0.),
        "nothing to scroll"
    );
    for tab in 1..=5 {
        let bounds = visual
            .debug_bounds(row(tab))
            .unwrap_or_else(|| panic!("{} lays", row(tab)));
        assert!(
            inside_viewport(bounds, viewport),
            "{} lays inside the row area: {bounds:?} in {viewport:?}",
            row(tab)
        );
    }
}

/// A plain wheel over the row area scrolls the rows by its lines, and
/// the corner stays where it was: the mouse wheel's vertical lines are
/// its only axis, and the row area takes them as travel.
#[gpui::test]
fn a_wheel_scrolls_the_rows_and_leaves_the_corner_standing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_, mut visual, scroll) = mount_section(cx, 30, 0, 0, Vec::new(), None);
    // The strip's follow-up frame (its first reveal) lands first, as
    // it does before any pointer event at launch.
    draw(&mut visual);
    let first_row = left_of(&mut visual, "tab-row-1");
    let plus = left_of(&mut visual, "strip-plus");
    let at = center(&mut visual, "strip-rows");
    let wheel = |lines: f32| gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Lines(gpui::point(0., -lines)),
        ..Default::default()
    };
    visual.simulate_event(wheel(1.));
    visual.run_until_parked();
    draw(&mut visual);
    let one_line = scroll.handle.offset().x;
    assert!(
        one_line < gpui::px(0.),
        "one line of wheel travels the row area"
    );

    // Each further line travels the same distance.
    visual.simulate_event(wheel(3.));
    visual.run_until_parked();
    draw(&mut visual);
    let travelled = scroll.handle.offset().x;
    assert_eq!(travelled, 4. * one_line, "four lines, four travels");
    assert_eq!(
        left_of(&mut visual, "tab-row-1"),
        first_row + travelled,
        "the rows travelled with the scroll"
    );
    assert_eq!(
        left_of(&mut visual, "strip-plus"),
        plus,
        "the corner stayed"
    );
}

/// The active row comes into view when the activation moves to it,
/// the least travel that shows it whole; a frame with the same
/// activation moves nothing, so the user's own scrolling stands.
#[gpui::test]
fn the_active_row_scrolls_into_view_when_the_activation_moves(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, scroll) = mount_section(cx, 30, 0, 0, Vec::new(), None);
    assert_eq!(
        scroll.handle.offset().x,
        gpui::px(0.),
        "the first row is in view from the start"
    );
    visual.update(|_, cx| {
        host.update(cx, |host, cx| {
            host.active = 29;
            cx.notify();
        });
    });
    draw(&mut visual);
    let viewport = scroll.handle.bounds();
    let last = visual.debug_bounds(row(30)).expect("the active row lays");
    assert!(
        inside_viewport(last, viewport),
        "the active row is whole inside the row area: {last:?} in {viewport:?}"
    );
    let revealed_to = scroll.handle.offset().x;
    assert!(revealed_to < gpui::px(0.), "the row area travelled");

    // The user scrolls back to the start: a frame with the same
    // activation leaves it there.
    scroll
        .handle
        .set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
    draw(&mut visual);
    draw(&mut visual);
    assert_eq!(
        scroll.handle.offset().x,
        gpui::px(0.),
        "no reveal without a change of the active row"
    );
}

/// The strip's first frame is no exception: an active row beyond the
/// viewport at launch — a session restored onto a far tab — comes into
/// view although the scroller cannot answer the ask before its first
/// paint. The ask waits for the follow-up frame the strip requests;
/// the repaint here stands in for it.
#[gpui::test]
fn the_first_frame_reveals_an_active_row_beyond_the_viewport(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_, mut visual, scroll) = mount_section(cx, 30, 29, 0, Vec::new(), None);
    draw(&mut visual);
    let viewport = scroll.handle.bounds();
    let last = visual.debug_bounds(row(30)).expect("the active row lays");
    assert!(
        inside_viewport(last, viewport),
        "the active row is whole inside the row area from the start: {last:?} in {viewport:?}"
    );
}

/// An open rename brings its row into view too: the renamed row
/// claims the full max width, and a row at the right edge would
/// otherwise grow out of the row area.
#[gpui::test]
fn an_open_rename_scrolls_its_row_into_view(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_, mut visual, scroll) = mount_section(cx, 30, 0, 0, Vec::new(), Some(30));
    draw(&mut visual);
    let viewport = scroll.handle.bounds();
    let renamed = visual.debug_bounds(row(30)).expect("the renamed row lays");
    assert_eq!(
        renamed.size.width,
        gpui::px(MAX_BUTTON_WIDTH),
        "the renamed row claims the full max width"
    );
    assert!(
        inside_viewport(renamed, viewport),
        "the renamed row is whole inside the row area: {renamed:?} in {viewport:?}"
    );
    assert!(scroll.handle.offset().x < gpui::px(0.));
}

// --- the hide button (close-button R1, R2, R5) ---

/// A `HideButton` as the shell hands it over for `edge`.
fn hide_button_for(edge: Edge) -> HideButton {
    HideButton {
        icon: hide_button_icon(edge),
        tip: "Hide DropTerm (Ctrl+Shift+Q)".into(),
    }
}

/// The icon follows the edge (close-button R2): the arrow points
/// where the terminal goes, up for a terminal that hangs from the top
/// edge and down for one that stands on the bottom.
#[test]
fn the_hide_buttons_icon_follows_the_edge() {
    assert_eq!(hide_button_icon(Edge::Top), IconName::ChevronUp);
    assert_eq!(hide_button_icon(Edge::Bottom), IconName::ChevronDown);
}

/// The hide button sits between the `+` and the gear (close-button
/// R1), left to right, whenever the corner stands.
#[gpui::test]
fn the_hide_button_sits_left_of_the_gear(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, _presses) = open_strip(cx, Some(hide_button_for(Edge::Top)));
    let plus = left_of(&mut visual, "strip-plus");
    let hide = left_of(&mut visual, "strip-hide");
    let gear = left_of(&mut visual, "strip-gear");
    assert!(
        plus < hide && hide < gear,
        "`+`, then the hide button, then the gear: {plus} {hide} {gear}"
    );
}

/// With no hide button handed over the section lays none, and the
/// corner keeps its `+` and gear.
#[gpui::test]
fn no_hide_button_renders_when_none_is_passed(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, _presses) = open_strip(cx, None);
    assert!(
        !paints(&mut visual, "strip-hide"),
        "no hide button without one"
    );
    assert!(paints(&mut visual, "strip-plus"), "the `+` stays");
    assert!(paints(&mut visual, "strip-gear"), "the gear stays");
}

/// One press on the hide button reaches `on_hide` once, and no other
/// corner callback.
#[gpui::test]
fn a_press_on_the_hide_button_calls_on_hide_once(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, presses) = open_strip(cx, Some(hide_button_for(Edge::Top)));
    let at = center(&mut visual, "strip-hide");
    visual.simulate_click(at, gpui::Modifiers::default());
    visual.run_until_parked();
    assert_eq!(*presses.borrow(), ["hide"]);
}

/// The pointer resting on a button arms the tip's timer.
fn rest_the_pointer_on(visual: &mut gpui::VisualTestContext, selector: &'static str) {
    let at = center(visual, selector);
    visual.simulate_mouse_move(at, None, gpui::Modifiers::default());
    visual
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    visual.run_until_parked();
    draw(visual);
}

/// A passed tip stands over the hide button once the pointer rests
/// there (close-button R5), and only over the button under the
/// pointer.
#[gpui::test]
fn a_passed_tip_stands_over_the_hide_button_on_hover(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, _presses) = open_strip(cx, Some(hide_button_for(Edge::Top)));
    rest_the_pointer_on(&mut visual, "strip-hide");
    assert!(
        visual.debug_bounds("strip-hide-tip").is_some(),
        "the hide button's tip stands"
    );
    assert!(
        visual.debug_bounds("strip-gear-tip").is_none(),
        "and only over the button under the pointer"
    );
}

/// A passed tip stands over the gear once the pointer rests there
/// (close-button R5), and only over the button under the pointer.
#[gpui::test]
fn a_passed_tip_stands_over_the_gear_on_hover(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, _presses) = open_strip(cx, Some(hide_button_for(Edge::Top)));
    rest_the_pointer_on(&mut visual, "strip-gear");
    assert!(
        visual.debug_bounds("strip-gear-tip").is_some(),
        "the gear's tip stands"
    );
    assert!(
        visual.debug_bounds("strip-hide-tip").is_none(),
        "and only over the button under the pointer"
    );
}

/// No tip stands over a button that was handed none (close-button
/// R5): the bare section's gear.
#[gpui::test]
fn no_tip_stands_over_a_button_handed_none(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 2, 0);
    rest_the_pointer_on(&mut visual, "strip-gear");
    assert!(
        visual.debug_bounds("strip-gear-tip").is_none(),
        "a tip stands only where one was passed"
    );
}

/// The builders keep what the shell passed (close-button R5): the
/// tips' text is a field read; where each tip stands is the hover
/// pins above, and how it draws is the owner's walk (CB-w1).
#[test]
fn the_corner_buttons_keep_the_tips_the_shell_passed() {
    let (strip, fg) = strip_pair(None);
    let section = TabBarView::new(
        Vec::new(),
        strip,
        fg,
        std::rc::Rc::new(StripScroll::default()),
    )
    .hide_button(Some(hide_button_for(Edge::Top)))
    .settings_tip(Some("Settings".into()));
    assert_eq!(
        section.hide_button.as_ref().map(|hide| hide.tip.clone()),
        Some("Hide DropTerm (Ctrl+Shift+Q)".into())
    );
    assert_eq!(section.settings_tip.as_deref(), Some("Settings"));
}

// --- the strip's decoration (panel-bands decision 13) ---

/// Paint one more frame, as a repaint after a hover would.
fn draw(visual: &mut gpui::VisualTestContext) {
    visual.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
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

/// A decoration carrying all three keys.
fn full_decoration() -> TabDecoration {
    TabDecoration {
        badge: Some("remote".to_owned()),
        class: Some("ssh".to_owned()),
        tip: Some("A remote shell".to_owned()),
    }
}

/// The decoration lands on its tab alone and never moves a title: the
/// label is the record's, whatever the source answered. The same
/// decoration again is no move, `None` clears it, and an unknown id
/// lands nothing.
#[test]
fn a_decoration_lands_on_its_tab_alone_and_never_moves_a_title() {
    let mut list = TabList::default();
    let _first = list.spawn(false);
    let second = list.spawn(false);
    assert!(list.note_decoration(second, Some(full_decoration())));
    assert_eq!(
        list.rows()[0].decoration,
        None,
        "the other tab is not decorated"
    );
    assert_eq!(list.rows()[1].decoration, Some(full_decoration()));
    assert_eq!(
        list.rows()[1].label,
        "Terminal 2",
        "the label is the record title"
    );
    assert!(
        !list.note_decoration(second, Some(full_decoration())),
        "the same decoration again is no move"
    );
    assert!(
        list.note_decoration(second, None),
        "a cleared decoration lands"
    );
    assert_eq!(list.rows()[1].decoration, None);
    assert_eq!(
        list.rows()[1].label,
        "Terminal 2",
        "and the label stands through it"
    );
    assert!(
        !list.note_decoration(TabId(9), Some(full_decoration())),
        "an unknown id lands nothing"
    );
}

/// A decorated tab's class reaches its style node: a `tab.remote`
/// rule restyles that row alone, an active decorated row matches its
/// own rule and the class's, and with no rule the class styles
/// nothing.
#[test]
fn a_decorated_tab_s_class_reaches_its_style_node() {
    use dropterm::core::style_engine::{RuleOrigin, StyleSet};
    let mut rows = vec![
        RowVm {
            id: TabId(1),
            label: "one".to_owned(),
            name: "one".to_owned(),
            tab_label: None,
            is_active: true,
            is_pinned: false,
            attention: Attention::None,
            decoration: None,
            content: None,
        },
        RowVm {
            id: TabId(2),
            label: "two".to_owned(),
            name: "two".to_owned(),
            tab_label: None,
            is_active: false,
            is_pinned: false,
            attention: Attention::None,
            decoration: Some(TabDecoration {
                class: Some("remote".to_owned()),
                ..full_decoration()
            }),
            content: None,
        },
    ];
    let palette = strip_palette();
    let rule = |selector: &str, declarations: serde_json::Value| {
        let parsed = dropterm::core::style_engine::parse_declarations(&declarations);
        assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
        dropterm::core::style_engine::Rule {
            origin: RuleOrigin::Manifest {
                plugin: "tabber".to_owned(),
            },
            selector: dropterm::core::style_engine::parse_selector(selector).expect("parses"),
            declarations: parsed.declarations,
        }
    };
    let mut engine = StyleSet::default();
    engine.replace_manifest(vec![
        rule("tab.active", serde_json::json!({ "color": "green" })),
        rule(
            "tab.remote",
            serde_json::json!({ "color": "red", "font-weight": "bold" }),
        ),
    ]);
    let engine = std::cell::RefCell::new(engine);
    // A quiet decorated row wears its class's rule alone, and the
    // plain active row its own.
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &palette, &rows);
    assert_eq!(
        styles[0].color,
        Some(hsla(40, 200, 40)),
        "the plain active row keeps `tab.active`"
    );
    assert_eq!(styles[0].weight, None);
    assert_eq!(
        styles[1].color,
        Some(hsla(200, 40, 40)),
        "the decorated row wears its class's rule"
    );
    assert_eq!(styles[1].weight, Some(gpui::FontWeight::BOLD));
    // An active decorated row still matches the class's rule, beside
    // the active one.
    rows[0].is_active = false;
    rows[1].is_active = true;
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &palette, &rows);
    assert_eq!(
        styles[1].color,
        Some(hsla(200, 40, 40)),
        "an active decorated row wears `tab.remote`"
    );
    assert_eq!(
        styles[0].color, None,
        "and the plain quiet row wears neither"
    );
    // With no rule standing, the class styles nothing.
    let (_, styles) = resolve_strip_styles(
        &std::cell::RefCell::new(StyleSet::default()).borrow(),
        &palette,
        &rows,
    );
    assert!(
        styles
            .iter()
            .all(|style| style.color.is_none() && style.weight.is_none()),
        "today's look stands: {styles:?}"
    );
}

/// A badge rule reaches the badge node alone (tab-labels): a
/// `tab-badge.<class>` rule colors the badge's text and background,
/// while the title keeps what its own `tab.<class>` rule set; with no
/// rule the badge keeps the Tag's own look.
#[test]
fn a_badge_rule_colors_the_badge_alone_and_leaves_the_title() {
    use dropterm::core::style_engine::StyleSet;
    let mut row = classed_row(1, false, None);
    row.decoration = Some(TabDecoration {
        class: Some("red".to_owned()),
        ..full_decoration()
    });
    let rows = vec![row];
    let engine = engine_with_rules(&[
        ("tab.red", serde_json::json!({ "color": "green" })),
        (
            "tab-badge.red",
            serde_json::json!({ "color": "red", "background": "#331122" }),
        ),
    ]);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &strip_palette(), &rows);
    assert_eq!(
        styles[0].badge_color,
        Some(hsla(200, 40, 40)),
        "the badge wears its own node's color"
    );
    assert_eq!(
        styles[0].badge_background,
        crate::band::parse_hex("#331122"),
        "and its own background"
    );
    assert_eq!(
        styles[0].color,
        Some(hsla(40, 200, 40)),
        "the title keeps the color its `tab` node set"
    );
    // An unresolved node leaves the Tag's look.
    let (_, styles) = resolve_strip_styles(
        &std::cell::RefCell::new(StyleSet::default()).borrow(),
        &strip_palette(),
        &rows,
    );
    assert_eq!(styles[0].badge_color, None);
    assert_eq!(styles[0].badge_background, None);
}

// --- a filled tab's class and fill (tab-rows spec; TR13, R10) ---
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

/// A content wearing the `remote` class and nothing else.
fn remote_class() -> RowContent {
    RowContent {
        class: Some("remote".to_owned()),
        wrap: false,
        items: Vec::new(),
    }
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

/// A `tab.<class>` rule's `background` resolves for the tab that wears
/// the class through its content (tab-rows spec, TR13), active or not,
/// and for no other tab.
#[test]
fn a_tab_class_background_resolves_for_the_tab_that_wears_it() {
    let fill = crate::band::parse_hex("#331122");
    let rows = vec![
        classed_row(1, true, Some(remote_class())),
        classed_row(2, false, Some(remote_class())),
        classed_row(3, false, None),
    ];
    let engine =
        engine_with_rules(&[("tab.remote", serde_json::json!({ "background": "#331122" }))]);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &strip_palette(), &rows);
    assert_eq!(
        styles[0].background, fill,
        "the active row's style carries the fill"
    );
    assert_eq!(
        styles[1].background, fill,
        "and the inactive row's carries it"
    );
    assert_eq!(
        styles[2].background, None,
        "and a row without the class carries none"
    );
}

/// A filled tab's class reaches its style node as the badge's does
/// (tab-rows spec, R10): a `tab.<class>` rule's color and weight reach
/// the filled tab alone.
#[test]
fn a_filled_tab_s_class_reaches_its_style_node() {
    let rows = vec![
        classed_row(1, false, Some(remote_class())),
        classed_row(2, false, None),
    ];
    let engine = engine_with_rules(&[(
        "tab.remote",
        serde_json::json!({ "color": "red", "font-weight": "bold" }),
    )]);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &strip_palette(), &rows);
    assert_eq!(
        styles[0].color,
        Some(hsla(200, 40, 40)),
        "the filled tab wears its class's rule"
    );
    assert_eq!(styles[0].weight, Some(gpui::FontWeight::BOLD));
    assert_eq!(
        styles[1].color, None,
        "and the tab beside it keeps today's look"
    );
}

/// A replaced tab wears its content's class and none of the badge
/// hook's (tab-rows spec, R9): the badge hook's class reaches the
/// style node only on a tab the app draws, where both classes ride
/// side by side (R10).
#[test]
fn a_replaced_tab_wears_the_content_s_class_and_none_of_the_badge_hook_s() {
    let badge = || TabDecoration {
        class: Some("ssh".to_owned()),
        ..full_decoration()
    };
    let mut rows = vec![
        classed_row(
            1,
            false,
            Some(RowContent {
                class: Some("remote".to_owned()),
                wrap: false,
                items: vec![row_text(hsla(0, 0, 0), "a row")],
            }),
        ),
        classed_row(2, false, Some(remote_class())),
    ];
    rows[0].decoration = Some(badge());
    rows[1].decoration = Some(badge());
    let engine = engine_with_rules(&[
        ("tab.ssh", serde_json::json!({ "color": "red" })),
        ("tab.remote", serde_json::json!({ "font-weight": "bold" })),
    ]);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &strip_palette(), &rows);
    assert_eq!(
        styles[0].color, None,
        "a replaced tab wears none of the badge hook's class"
    );
    assert_eq!(
        styles[0].weight,
        Some(gpui::FontWeight::BOLD),
        "and its content's class does reach it"
    );
    assert_eq!(
        styles[1].color,
        Some(hsla(200, 40, 40)),
        "an app-drawn tab wears the badge hook's class beside the content's"
    );
    assert_eq!(
        styles[1].weight,
        Some(gpui::FontWeight::BOLD),
        "with both rules on the one node"
    );
}

/// The active tab keeps its highlight over a class fill (tab-rows
/// spec, TR13): the fill shows on an inactive tab alone.
#[test]
fn an_active_tab_keeps_its_highlight_over_a_class_fill() {
    let pill = hsla(245, 245, 245);
    let fill = hsla(40, 200, 40);
    let style = TabStyle {
        color: None,
        weight: None,
        background: Some(fill),
        badge_color: None,
        badge_background: None,
    };
    assert_eq!(
        row_fill(true, style, pill),
        Some(pill),
        "the active row keeps its highlight"
    );
    assert_eq!(
        row_fill(false, style, pill),
        Some(fill),
        "an inactive row wears its class's fill"
    );
    assert_eq!(
        row_fill(
            false,
            TabStyle {
                background: None,
                ..style
            },
            pill
        ),
        None,
        "an inactive row without a fill paints none"
    );
}

/// A filled tab's text wears the tab's own color and weight unless a
/// span sets its own (tab-rows spec, R10): so an inactive tab's rows
/// dim like its siblings' titles, and a `tab.<class>` rule's `color`
/// and `weight` reach a replaced tab.
#[test]
fn a_span_that_sets_no_color_or_weight_takes_the_tab_s_own() {
    use dropterm::core::style_engine::FontWeight;
    let tab = TabText {
        color: hsla(10, 20, 30),
        weight: Some(gpui::FontWeight::BOLD),
    };
    let bare = RowText {
        runs: Vec::new(),
        color: None,
        background: None,
    };
    let span = |color: Option<gpui::Hsla>, weight| RowRun {
        text: "a".to_owned(),
        color,
        background: None,
        weight,
        slant: None,
        decoration: None,
    };
    assert_eq!(
        run_paint(&span(None, None), &bare, &tab),
        (tab.color, Some(gpui::FontWeight::BOLD)),
        "a span that sets neither takes the tab's own"
    );
    assert_eq!(
        run_paint(
            &span(Some(hsla(200, 40, 40)), Some(FontWeight::Normal)),
            &bare,
            &tab
        ),
        (hsla(200, 40, 40), Some(gpui::FontWeight::NORMAL)),
        "a span that sets its own keeps it"
    );
    let classed = RowText {
        runs: Vec::new(),
        color: Some(hsla(40, 200, 40)),
        background: None,
    };
    assert_eq!(
        run_paint(&span(None, None), &classed, &tab).0,
        hsla(40, 200, 40),
        "the row node's color stands under the tab's own"
    );
}

/// The line count a wrapping tab gets (TR12): the row's height over a
/// line's, floored, and never under one line, whatever the heights.
#[test]
fn lines_that_fit_never_lays_under_one_line() {
    let line = 22.65;
    assert_eq!(
        lines_that_fit(26., line),
        1,
        "the default lane lays one line"
    );
    assert_eq!(
        lines_that_fit(46., line),
        2,
        "a 52 px band's lane, the height the docs name, lays two"
    );
    assert_eq!(lines_that_fit(54., line), 2, "and a taller one two as well");
    assert_eq!(lines_that_fit(0., line), 1, "no height at all is one line");
    assert_eq!(lines_that_fit(-5., line), 1, "and so is a negative one");
    assert_eq!(
        lines_that_fit(f32::NAN, line),
        1,
        "and a height that is not a number"
    );
}

/// A decorated tab wears its badge inside its row, and no other tab
/// wears one.
#[gpui::test]
fn a_decorated_tab_wears_its_badge_and_no_other_tab_does(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let decoration = TabDecoration {
        badge: Some("remote".to_owned()),
        class: None,
        tip: None,
    };
    let mut visual = open_section_with(cx, 2, 0, vec![(2, decoration)]);
    assert!(
        paints(&mut visual, "tab-badge-2"),
        "the decorated tab wears its badge"
    );
    assert!(!paints(&mut visual, "tab-badge-1"), "and no other tab does");
    let row_left = left_of(&mut visual, "tab-row-2");
    let badge_left = left_of(&mut visual, "tab-badge-2");
    let badge_right = right_of(&mut visual, "tab-badge-2");
    let row_right = right_of(&mut visual, "tab-row-2");
    assert!(
        row_left < badge_left && badge_right <= row_right,
        "the badge lays inside its row: {row_left} {badge_left} {badge_right} {row_right}"
    );
}

/// A decorated tab's hover tip stands over its row once the pointer
/// rests there, and only the decorated tab has one.
#[gpui::test]
fn a_decorated_tab_s_tip_stands_on_hover(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let decoration = TabDecoration {
        badge: None,
        class: None,
        tip: Some("A remote shell".to_owned()),
    };
    let mut visual = open_section_with(cx, 2, 0, vec![(1, decoration)]);
    assert!(
        visual.debug_bounds("tab-tip-1").is_none(),
        "no tip before the hover"
    );
    let at = center(&mut visual, "tab-row-1");
    visual.simulate_mouse_move(at, None, gpui::Modifiers::default());
    visual
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    visual.run_until_parked();
    draw(&mut visual);
    assert!(
        visual.debug_bounds("tab-tip-1").is_some(),
        "the hover tip stands"
    );
    assert!(
        visual.debug_bounds("tab-tip-2").is_none(),
        "and only the decorated tab has one"
    );
}

// --- a filled tab (tab-rows spec; TR1, TR5, TR6, TR10) ---

/// A tab row's chip for the strip host, built the way the shell's own
/// chips are: one plain run in the strip's foreground, under the tab's
/// address.
fn row_chip(tab: u32, fg: gpui::Hsla, id: &str, text: &str) -> crate::band::ChipVm {
    crate::band::ChipVm {
        key: crate::band::ChipKey {
            seat: crate::band::ChipSeat::Tab(tab),
            chip: id.to_owned(),
        },
        runs: vec![crate::band::StyledRun {
            text: text.to_owned(),
            color: fg,
            background: None,
            weight: None,
            slant: None,
            decoration: None,
        }],
        badge: None,
        tip: None,
        fill: gpui::Hsla { a: 0.1, ..fg },
        text: fg,
        outline: gpui::Hsla { a: 0.25, ..fg },
        click: crate::band::ChipClick::Press,
    }
}

/// A tab row's text row for the strip host: one plain run per span,
/// each in the strip's foreground.
fn row_spans(fg: gpui::Hsla, spans: &[&str]) -> RowItem {
    RowItem::Text(RowText {
        runs: spans
            .iter()
            .map(|text| RowRun {
                text: (*text).to_owned(),
                color: Some(fg),
                background: None,
                weight: None,
                slant: None,
                decoration: None,
            })
            .collect(),
        color: None,
        background: None,
    })
}

/// A tab row's text row for the strip host: one plain run.
fn row_text(fg: gpui::Hsla, text: &str) -> RowItem {
    row_spans(fg, &[text])
}

/// The filled content the strip pins lay: a chip, then a text row.
fn filled_items(fg: gpui::Hsla, tab: u32, text: &str) -> Vec<RowItem> {
    vec![
        RowItem::Chip(row_chip(tab, fg, "run", "▶")),
        row_text(fg, text),
    ]
}

/// A replaced tab lays its marks, then its rows, then the close glyph,
/// and lays no label and no badge: the rows replace the app's own
/// title (TR5, R9). A tab beside it is the app's own.
#[gpui::test]
fn a_replaced_tab_lays_its_marks_then_its_rows_then_the_close_glyph(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
    let (_, fg) = strip_pair(None);
    reframe(&mut visual, &host, |host| {
        host.pinned = vec![1];
        host.marked = vec![(1, Attention::Bell)];
        // The badge hook answered for this tab too: a replaced tab
        // wears none of it.
        host.decorations = vec![(1, full_decoration())];
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: filled_items(fg, 1, "the name"),
            },
        )];
    });
    let marks = visual.debug_bounds("tab-marks-1").expect("the marks lay");
    let chip = visual
        .debug_bounds("tab-chip-1-run")
        .expect("the chip lays");
    let text = visual
        .debug_bounds("tab-text-1-0")
        .expect("the text row lays");
    let close = visual
        .debug_bounds("tab-close-1")
        .expect("the close glyph lays");
    assert!(
        marks.origin.x + marks.size.width <= chip.origin.x
            && chip.origin.x + chip.size.width <= text.origin.x
            && text.origin.x + text.size.width <= close.origin.x,
        "the marks, then the rows, then the close glyph, left to right: {marks:?} {chip:?} {text:?} {close:?}"
    );
    assert!(
        !paints(&mut visual, "tab-label-1"),
        "a replaced tab lays no label"
    );
    assert!(
        !paints(&mut visual, "tab-badge-1"),
        "and wears no badge, though the badge hook answered for it"
    );
    assert!(
        paints(&mut visual, "tab-label-2"),
        "a tab beside it is the app's own"
    );
}

/// A filled tab keeps the width band (TR10, R13): it lies within
/// [`MIN_BUTTON_WIDTH`]..=[`MAX_BUTTON_WIDTH`] by what it holds, short
/// or long, and its neighbours keep their widths when its content
/// changes.
#[gpui::test]
fn a_replaced_tab_keeps_the_width_band_and_never_squeezes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 3, 0, 0, Vec::new(), None);
    let (_, fg) = strip_pair(None);
    let before = row_widths(&mut visual, 3);
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            2,
            RowContent {
                class: None,
                wrap: false,
                items: vec![RowItem::Chip(row_chip(2, fg, "run", "▶"))],
            },
        )];
    });
    let short = row_widths(&mut visual, 3);
    assert!(
        paints(&mut visual, "tab-chip-2-run"),
        "the filled tab lays its chip"
    );
    assert!(
        gpui::px(MIN_BUTTON_WIDTH) <= short[1] && short[1] <= gpui::px(MAX_BUTTON_WIDTH),
        "a short content lies inside the band: {:?}",
        short[1]
    );
    assert_eq!(
        (&short[0], &short[2]),
        (&before[0], &before[2]),
        "its neighbours keep their widths"
    );
    let long: Vec<RowItem> = std::iter::once(row_text(fg, LONG_LABEL))
        .chain((0..8).map(|k| RowItem::Chip(row_chip(2, fg, &format!("chip-{k}"), "▶"))))
        .collect();
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            2,
            RowContent {
                class: None,
                wrap: false,
                items: long,
            },
        )];
    });
    let full = row_widths(&mut visual, 3);
    assert!(
        paints(&mut visual, "tab-chip-2-chip-7"),
        "every row of the content lays"
    );
    assert_eq!(
        full[1],
        gpui::px(MAX_BUTTON_WIDTH),
        "a full row sits at the cap, which clips what does not fit"
    );
    assert_eq!(
        (&full[0], &full[2]),
        (&before[0], &before[2]),
        "and still no neighbour moves"
    );
}

/// A replaced tab's hover tip is its name (TR6): the tab lays no title
/// of its own, so the name stands over the row once the pointer rests
/// there.
#[gpui::test]
fn a_replaced_tab_s_hover_tip_is_its_name(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
    let (_, fg) = strip_pair(None);
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: filled_items(fg, 1, "⇄"),
            },
        )];
    });
    assert!(
        visual.debug_bounds("tab-tip-1").is_none(),
        "no tip before the hover"
    );
    let at = center(&mut visual, "tab-row-1");
    visual.simulate_mouse_move(at, None, gpui::Modifiers::default());
    visual
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    visual.run_until_parked();
    draw(&mut visual);
    assert!(
        visual.debug_bounds("tab-tip-1").is_some(),
        "the tab's name stands as the hover tip"
    );
    assert!(
        visual.debug_bounds("tab-tip-2").is_none(),
        "and only the replaced tab has one"
    );
}

/// The rename box takes a replaced tab's row and hands it back (R8):
/// while the rename is open the row claims the full max width and lays
/// neither its chip nor its text row; closed, the chip lays again.
#[gpui::test]
fn the_rename_box_takes_a_replaced_tab_and_hands_it_back(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), Some(1));
    let (_, fg) = strip_pair(None);
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: filled_items(fg, 1, "the name"),
            },
        )];
    });
    let row = visual.debug_bounds("tab-row-1").expect("the row lays");
    assert_eq!(
        row.size.width,
        gpui::px(MAX_BUTTON_WIDTH),
        "the renamed row claims the full max width"
    );
    assert!(
        !paints(&mut visual, "tab-chip-1-run") && !paints(&mut visual, "tab-text-1-0"),
        "the rename box takes the content's place"
    );
    reframe(&mut visual, &host, |host| host.rename = None);
    assert!(
        paints(&mut visual, "tab-chip-1-run") && paints(&mut visual, "tab-text-1-0"),
        "and hands the row back once it closes"
    );
}

/// A filled tab's text row of two spans lays on one line, its spans
/// side by side (tab-rows spec, R4): as tall as a one-span row, never
/// one line per span.
#[gpui::test]
fn a_text_row_of_two_spans_lays_on_one_line(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
    let (_, fg) = strip_pair(None);
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: vec![row_text(fg, "two spans")],
            },
        )];
    });
    let one = visual
        .debug_bounds("tab-text-1-0")
        .expect("the one-span row lays")
        .size
        .height;
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: vec![row_spans(fg, &["two ", "spans"])],
            },
        )];
    });
    let two = visual
        .debug_bounds("tab-text-1-0")
        .expect("the two-span row lays")
        .size
        .height;
    assert_eq!(
        two, one,
        "a row of two spans is as tall as one span's: {two:?} against {one:?}"
    );
}

// --- the drag model (tab-drag-preview): pure over the rows' painted spans ---

/// Five rows of 100 px with the strip's 4 px gap, as painted in a
/// flow: each span is a row's x-range.
fn five_spans() -> Vec<(f32, f32)> {
    (0..5)
        .scan(0., |left, _| {
            let span = (*left, *left + 100.);
            *left += 104.;
            Some(span)
        })
        .collect()
}

#[test]
fn a_preview_starts_on_the_lifted_row_s_own_slot() {
    // A row lifts and nothing has moved yet: the slot is its own
    // index, and no row slides under it.
    let preview = DragPreview::lift(TabId(2), 1, 340., 30.);
    assert_eq!(preview.dragged, TabId(2));
    assert_eq!(preview.to, 1, "the slot is the row's own index at the lift");
    for index in 0..5 {
        assert_eq!(preview.shift(index), Shift::None);
    }
}

#[test]
fn landing_index_counts_the_rows_whose_center_lies_left_of_the_pointer() {
    // The slot follows the row midpoints (the five centers sit at 50,
    // 154, 258, 362 and 466): a row swaps with the slot once per
    // crossing of its center, so the pointer resting in a row's left
    // half leaves the slot before it and in its right half moves it
    // past.
    let spans = five_spans();
    assert_eq!(landing_index(&spans, 50.0), 0, "on a center: not past it");
    assert_eq!(landing_index(&spans, 51.0), 1);
    assert_eq!(landing_index(&spans, 150.0), 1);
    assert_eq!(landing_index(&spans, 158.0), 2);
    // The gaps and both ends of the strip.
    assert_eq!(landing_index(&spans, 102.0), 1, "in the first gap");
    assert_eq!(landing_index(&spans, -20.0), 0, "left of every row");
    assert_eq!(landing_index(&spans, 900.0), 5, "right of every row");
    assert_eq!(landing_index(&[], 40.0), 0, "no rows: the first slot");
}

#[test]
fn landing_index_holds_while_the_pointer_rests_in_the_open_slot() {
    // The lifted row (100 px) left the flow at index 1 and the slot
    // stands at index 3: rows 1 to 3 sit one slot (104 px) left of
    // their flow places, and the free slot lies between row 3's shifted
    // place and row 4's. A pointer in that slot counts the three rows
    // left of it, which is the slot's own index: nothing moves while
    // the pointer rests there.
    let shifted = vec![(0.0, 100.0), (104.0, 204.0), (208.0, 308.0), (416.0, 516.0)];
    assert_eq!(landing_index(&shifted, 360.0), 3, "in the slot: it holds");
    assert_eq!(landing_index(&shifted, 312.0), 3, "at the slot's left edge");
    // Past row 4's center the slot moves on: that row slides left.
    assert_eq!(landing_index(&shifted, 470.0), 4);
}

#[test]
fn row_shift_moves_one_slot_toward_the_lifted_row_s_own_slot() {
    // Lifted at 1 toward a slot at 3: the rows between slide left,
    // into the lifted row's own place.
    assert_eq!(row_shift(1, 3, 0), Shift::None);
    assert_eq!(row_shift(1, 3, 1), Shift::None, "the lifted row itself");
    assert_eq!(row_shift(1, 3, 2), Shift::Left);
    assert_eq!(row_shift(1, 3, 3), Shift::Left);
    assert_eq!(row_shift(1, 3, 4), Shift::None);
    // Lifted at 3 toward a slot at 1: the rows between slide right.
    assert_eq!(row_shift(3, 1, 0), Shift::None);
    assert_eq!(row_shift(3, 1, 1), Shift::Right);
    assert_eq!(row_shift(3, 1, 2), Shift::Right);
    assert_eq!(row_shift(3, 1, 3), Shift::None);
    assert_eq!(row_shift(3, 1, 4), Shift::None);
    // A drag that never left its own slot moves nothing.
    for index in 0..5 {
        assert_eq!(row_shift(2, 2, index), Shift::None);
    }
}

#[test]
fn slot_px_is_the_lifted_row_s_width_plus_the_row_gap() {
    // A displaced row travels one slot: the lifted row's width plus
    // one gap, which leaves the lifted row a gap on each side of its
    // landing.
    assert_eq!(slot_px(100.0), 104.0);
    assert_eq!(slot_px(0.0), BUTTON_GAP);
}
