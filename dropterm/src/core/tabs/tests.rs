use super::*;

use crate::core::profile::command_line_parts;

#[test]
fn after_current_placement_puts_the_new_tab_after_active() {
    let mut list = vec![10, 20, 30];
    let new_active = insert_new_tab(&mut list, 1, true, 99);
    assert_eq!(list, vec![10, 20, 99, 30]);
    assert_eq!(new_active, 2);
}

#[test]
fn after_current_placement_appends_when_active_is_last() {
    let mut list = vec![10, 20];
    let new_active = insert_new_tab(&mut list, 1, true, 99);
    assert_eq!(list, vec![10, 20, 99]);
    assert_eq!(new_active, 2);
}

#[test]
fn after_current_placement_fills_an_empty_list() {
    let mut list = Vec::new();
    let new_active = insert_new_tab(&mut list, 0, true, 7);
    assert_eq!(list, vec![7]);
    assert_eq!(new_active, 0);
}

#[test]
fn at_end_placement_appends_past_a_mid_list_active() {
    let mut list = vec![10, 20, 30];
    let new_active = insert_new_tab(&mut list, 1, false, 99);
    assert_eq!(list, vec![10, 20, 30, 99]);
    assert_eq!(new_active, 3);
}

#[test]
fn at_end_placement_appends_when_active_is_last() {
    let mut list = vec![10, 20];
    let new_active = insert_new_tab(&mut list, 1, false, 99);
    assert_eq!(list, vec![10, 20, 99]);
    assert_eq!(new_active, 2);
}

#[test]
fn at_end_placement_fills_an_empty_list() {
    let mut list = Vec::new();
    let new_active = insert_new_tab(&mut list, 0, false, 7);
    assert_eq!(list, vec![7]);
    assert_eq!(new_active, 0);
}

#[test]
fn close_tab_active_middle_focuses_successor() {
    let mut list = vec![10, 20, 30];
    let decision = close_tab(&mut list, 1, 1).expect("tab should close");
    assert_eq!(list, vec![10, 30]);
    assert_eq!(decision.next_active, 1);
    assert!(!decision.respawn);
}

#[test]
fn close_tab_active_last_focuses_predecessor() {
    let mut list = vec![10, 20, 30];
    let decision = close_tab(&mut list, 2, 2).expect("tab should close");
    assert_eq!(list, vec![10, 20]);
    assert_eq!(decision.next_active, 1);
    assert!(!decision.respawn);
}

#[test]
fn close_tab_before_active_shifts_active_down() {
    let mut list = vec![10, 20, 30];
    let decision = close_tab(&mut list, 0, 2).expect("tab should close");
    assert_eq!(list, vec![20, 30]);
    assert_eq!(decision.next_active, 1);
    assert!(!decision.respawn);
}

#[test]
fn close_tab_after_active_keeps_active() {
    let mut list = vec![10, 20, 30];
    let decision = close_tab(&mut list, 2, 0).expect("tab should close");
    assert_eq!(list, vec![10, 20]);
    assert_eq!(decision.next_active, 0);
    assert!(!decision.respawn);
}

#[test]
fn close_tab_last_tab_decides_to_respawn() {
    let mut list = vec![10];
    let decision = close_tab(&mut list, 0, 0).expect("tab should close");
    assert!(list.is_empty(), "not empty: {list:?}");
    assert_eq!(decision.next_active, 0);
    assert!(decision.respawn);
}

#[test]
fn close_tab_out_of_bounds_is_none_and_keeps_list() {
    let mut list = vec![10];
    assert!(close_tab(&mut list, 5, 0).is_none());
    assert_eq!(list, vec![10]);
}

#[test]
fn cycle_next_advances_one() {
    assert_eq!(cycle_next(&[10, 20, 30], 0), 1);
}

#[test]
fn cycle_next_wraps_around_to_first() {
    assert_eq!(cycle_next(&[10, 20, 30], 2), 0);
}

#[test]
fn cycle_prev_steps_back() {
    assert_eq!(cycle_prev(&[10, 20, 30], 2), 1);
}

#[test]
fn cycle_prev_wraps_around_to_last() {
    assert_eq!(cycle_prev(&[10, 20, 30], 0), 2);
}

#[test]
fn new_tab_cwd_falls_back_to_the_active_tabs_cwd() {
    let inherited = PathBuf::from("/home/jpt/src");
    assert_eq!(
        resolve_new_tab_cwd(None, Some(inherited.clone())),
        Some(inherited)
    );
}

#[test]
fn new_tab_cwd_without_inheritance_spawns_in_the_pty_default() {
    assert_eq!(resolve_new_tab_cwd(None, None), None);
}

#[test]
fn new_tab_cwd_an_explicit_request_wins_over_inheritance() {
    let explicit = PathBuf::from("/tmp");
    let inherited = PathBuf::from("/home/jpt/src");
    assert_eq!(
        resolve_new_tab_cwd(Some(explicit.clone()), Some(inherited)),
        Some(explicit)
    );
}

// --- the mode-threaded plain-spawn cwd (default-spawn DS-1) ---

#[test]
fn inherit_mode_is_today_exact_chain_and_never_consults_the_default() {
    // Ruling 2: `Inherit` byte-identical — the default leg drops
    // out entirely, set or not, so a dead `default_cwd` can never
    // move (or warn about) an inherit-mode spawn.
    let inherited = PathBuf::from("/home/jpt/src");
    let default = PathBuf::from("/srv");
    assert_eq!(
        resolve_plain_spawn_cwd(
            NewTabCwd::Inherit,
            None,
            Some(inherited.clone()),
            Some(default.clone())
        ),
        Some(inherited)
    );
    assert_eq!(
        resolve_plain_spawn_cwd(NewTabCwd::Inherit, None, None, Some(default)),
        None
    );
}

#[test]
fn default_mode_replaces_the_inherited_leg() {
    // Ruling 2: `Default` *replaces* inheritance — the configured
    // directory wins over the active tab's cwd, not under it.
    let inherited = PathBuf::from("/home/jpt/src");
    let default = PathBuf::from("/srv");
    assert_eq!(
        resolve_plain_spawn_cwd(
            NewTabCwd::Default,
            None,
            Some(inherited),
            Some(default.clone())
        ),
        Some(default)
    );
}

#[test]
fn default_mode_without_a_default_leg_spawns_in_the_pty_default() {
    // The inherited leg is replaced, never kept as a fallback: an
    // unset — or upstream-degraded dead — `default_cwd` means the
    // pty's default directory, not the active tab's cwd.
    let inherited = PathBuf::from("/home/jpt/src");
    assert_eq!(
        resolve_plain_spawn_cwd(NewTabCwd::Default, None, Some(inherited), None),
        None
    );
}

#[test]
fn an_explicit_request_wins_in_default_mode_too() {
    // Explicit `--cwd` wins in both modes — ruling 2's constant.
    let explicit = PathBuf::from("/tmp");
    assert_eq!(
        resolve_plain_spawn_cwd(
            NewTabCwd::Default,
            Some(explicit.clone()),
            Some(PathBuf::from("/home/jpt/src")),
            Some(PathBuf::from("/srv"))
        ),
        Some(explicit)
    );
}

#[test]
fn last_tab_activation_targets_the_final_index() {
    assert_eq!(activate_last_target(3), Some(2));
    assert_eq!(activate_last_target(1), Some(0));
}

#[test]
fn last_tab_activation_with_no_tabs_is_a_no_op() {
    assert_eq!(activate_last_target(0), None);
}

#[test]
fn remote_target_absent_resolves_to_the_active_tab() {
    assert_eq!(remote_target_index(3, None, 1), Some(1));
}

#[test]
fn remote_target_index_is_one_based() {
    // The wire's N=1 is the list's index 0; N=len is the last tab.
    assert_eq!(remote_target_index(3, Some(1), 0), Some(0));
    assert_eq!(remote_target_index(3, Some(3), 1), Some(2));
}

#[test]
fn remote_target_beyond_the_list_is_none() {
    assert_eq!(remote_target_index(3, Some(4), 1), None);
}

#[test]
fn remote_target_zero_is_none_even_though_the_parser_rejects_it() {
    // Defense in depth: clap already rejects --tab-index 0, but the
    // helper is the boundary any future wire path goes through.
    assert_eq!(remote_target_index(3, Some(0), 1), None);
}

#[test]
fn remote_target_absent_with_no_tabs_is_none() {
    assert_eq!(remote_target_index(0, None, 0), None);
}

#[test]
fn select_tab_target_is_strictly_one_based() {
    // The wire's N=1 is the list's index 0; N=len is the last tab —
    // there is no `9 = last` idiom and no wrap.
    assert_eq!(select_tab_target(3, 1), Some(0));
    assert_eq!(select_tab_target(3, 3), Some(2));
}

#[test]
fn select_tab_target_beyond_the_list_is_none() {
    assert_eq!(select_tab_target(3, 4), None);
}

#[test]
fn select_tab_target_zero_is_none_even_though_the_parser_rejects_it() {
    // Defense in depth: clap already rejects `select-tab 0`, but the
    // helper is the boundary any future wire path goes through.
    assert_eq!(select_tab_target(3, 0), None);
}

#[test]
fn select_tab_target_with_no_tabs_is_none() {
    assert_eq!(select_tab_target(0, 1), None);
}

#[test]
fn move_target_clamps_at_the_list_edges() {
    // Moving left from index 0 or right from the last index stays
    // put — move binds clamp, they do not wrap.
    assert_eq!(move_target(0, 3, MoveDirection::Left), None);
    assert_eq!(move_target(2, 3, MoveDirection::Right), None);
    assert_eq!(move_target(1, 3, MoveDirection::Left), Some(0));
    assert_eq!(move_target(1, 3, MoveDirection::Right), Some(2));
}

#[test]
fn a_bell_raises_attention_to_the_bell_marker() {
    assert_eq!(Attention::None.on_bell(), Attention::Bell);
    assert_eq!(Attention::Activity.on_bell(), Attention::Bell);
}

#[test]
fn output_in_an_inactive_tab_raises_attention_to_activity_at_least() {
    assert_eq!(Attention::None.on_activity(), Attention::Activity);
}

#[test]
fn output_does_not_demote_an_existing_bell_marker() {
    assert_eq!(Attention::Bell.on_activity(), Attention::Bell);
}

#[test]
fn activating_a_tab_clears_its_attention() {
    assert_eq!(Attention::Bell.on_activated(), Attention::None);
    assert_eq!(Attention::Activity.on_activated(), Attention::None);
}

#[test]
fn attention_markers_prefix_the_tab_title() {
    assert_eq!(Attention::None.marker(), None);
    assert_eq!(Attention::Activity.marker(), Some("• "));
    assert_eq!(Attention::Bell.marker(), Some("\u{1f514} "));
}

#[test]
fn a_pin_prefixes_the_title_ahead_of_any_attention_marker() {
    // Ruling 3: pin, then marker, then title — the pin indicator
    // composes ahead of everything, exactly the attention markers'
    // shape (glyph plus a leading space).
    assert_eq!(title_prefix(true, Attention::None), "\u{1f4cc} ");
    assert_eq!(title_prefix(true, Attention::Activity), "\u{1f4cc} • ");
    assert_eq!(title_prefix(true, Attention::Bell), "\u{1f4cc} \u{1f514} ");
}

/// A title's line breaks become single spaces (owner ruling
/// 2026-12-03): the strip lays one line, whatever a script or a
/// rename put in the title.
#[test]
fn a_title_s_line_breaks_become_spaces() {
    assert_eq!(one_line("two\nlines"), "two lines");
    assert_eq!(one_line("a\r\nb"), "a b");
    assert_eq!(one_line("a\n\nb"), "a b");
    assert_eq!(one_line(" leading and trailing\n "), "leading and trailing");
    assert_eq!(one_line("\n"), "");
    assert_eq!(one_line("plain"), "plain");
}

#[test]
fn an_unpinned_tab_prefixes_the_attention_marker_alone() {
    assert_eq!(title_prefix(false, Attention::None), "");
    assert_eq!(title_prefix(false, Attention::Activity), "• ");
    assert_eq!(title_prefix(false, Attention::Bell), "\u{1f514} ");
}

#[test]
fn sweep_targets_cover_the_sweep_neighborhood() {
    // Today's shape with every tab loose: Others hits every tab
    // but the anchor on both sides, Right only the tabs after it.
    let loose = [false; 5];
    let is_pinned = |pinned: &bool| *pinned;
    assert_eq!(
        sweep_targets(&loose, 1, CloseSweep::Others, is_pinned),
        vec![0, 2, 3, 4]
    );
    assert_eq!(
        sweep_targets(&loose, 1, CloseSweep::Right, is_pinned),
        vec![2, 3, 4]
    );
}

#[test]
fn sweep_targets_skip_pinned_tabs() {
    // A pin refuses the sweeps as surely as a direct close: pinned
    // tabs drop out of the target list while loose neighbors close.
    let flags = [false, false, true, false, true];
    let is_pinned = |pinned: &bool| *pinned;
    assert_eq!(
        sweep_targets(&flags, 1, CloseSweep::Others, is_pinned),
        vec![0, 3]
    );
    assert_eq!(
        sweep_targets(&flags, 1, CloseSweep::Right, is_pinned),
        vec![3]
    );
}

#[test]
fn a_command_line_splits_into_program_and_args() {
    assert_eq!(
        command_line_parts("htop -u root"),
        Some((
            "htop".to_string(),
            vec!["-u".to_string(), "root".to_string()]
        ))
    );
}

#[test]
fn a_bare_command_line_has_no_trailing_args() {
    assert_eq!(
        command_line_parts("htop"),
        Some(("htop".to_string(), Vec::new()))
    );
}

#[test]
fn an_empty_command_line_is_rejected() {
    assert_eq!(command_line_parts(""), None);
    assert_eq!(command_line_parts("   "), None);
}

#[test]
fn cycling_an_empty_list_stays_at_zero() {
    let empty: [u32; 0] = [];
    assert_eq!(cycle_next(&empty, 0), 0);
    assert_eq!(cycle_prev(&empty, 0), 0);
}

#[test]
fn move_tab_forward_returns_target_index() {
    let mut list = vec![10, 20, 30];
    let new_index = move_tab(&mut list, 0, 2);
    assert_eq!(list, vec![20, 30, 10]);
    assert_eq!(new_index, 2);
}

#[test]
fn move_tab_backward_returns_target_index() {
    let mut list = vec![10, 20, 30];
    let new_index = move_tab(&mut list, 2, 0);
    assert_eq!(list, vec![30, 10, 20]);
    assert_eq!(new_index, 0);
}

#[test]
fn reorder_tabs_moves_the_dragged_tab_and_keeps_it_active() {
    let mut list = vec![10, 20, 30];
    let active = reorder_tabs(&mut list, 0, 0, 2);
    assert_eq!(list, vec![20, 30, 10]);
    assert_eq!(active, 2);
}

#[test]
fn reorder_tabs_keeps_a_later_active_tab_its_index() {
    // Dragging tab 0 between tabs 1 and 2 does not disturb tab 30.
    let mut list = vec![10, 20, 30];
    let active = reorder_tabs(&mut list, 2, 0, 1);
    assert_eq!(list, vec![20, 10, 30]);
    assert_eq!(active, 2);
}

#[test]
fn reorder_tabs_shifts_active_when_a_later_tab_lands_before_it() {
    // Dragging tab 2 to the front pushes the active tab 10 to index 1.
    let mut list = vec![10, 20, 30];
    let active = reorder_tabs(&mut list, 0, 2, 0);
    assert_eq!(list, vec![30, 10, 20]);
    assert_eq!(active, 1);
}

#[test]
fn reorder_tabs_shifts_active_when_an_earlier_tab_lands_after_it() {
    // Dragging tab 0 to the end pulls the active tab 20 up to index 0.
    let mut list = vec![10, 20, 30];
    let active = reorder_tabs(&mut list, 1, 0, 2);
    assert_eq!(list, vec![20, 30, 10]);
    assert_eq!(active, 0);
}

#[test]
fn reorder_tabs_to_the_same_index_is_a_no_op() {
    let mut list = vec![10, 20, 30];
    let active = reorder_tabs(&mut list, 1, 1, 1);
    assert_eq!(list, vec![10, 20, 30]);
    assert_eq!(active, 1);
}

#[test]
fn reorder_tabs_ignores_out_of_range_indices() {
    let mut list = vec![10, 20];
    assert_eq!(reorder_tabs(&mut list, 0, 5, 0), 0);
    assert_eq!(list, vec![10, 20]);
}

// --- a tab's title (panel-bands ruling 33) ---

#[test]
fn next_default_title_numbers_from_tab_id() {
    assert_eq!(next_default_title(TabId(0)), "Terminal 1");
    assert_eq!(next_default_title(TabId(4)), "Terminal 5");
}

/// A tab is `Terminal N` unless a plugin names it (ruling 33). The
/// raw OSC 0/2 report is still latched per tab, for the ask's ctx
/// alone: out of the box no program renames a tab. The owner's
/// visible half.
#[test]
fn a_shell_report_never_titles_a_tab() {
    let latched = shell_title_from_report("vim — src/main.rs".to_owned());
    assert_eq!(
        latched.as_deref(),
        Some("vim — src/main.rs"),
        "the report is latched, for the ask"
    );
    assert_eq!(
        resolve_title(None, TabId(0), None),
        "Terminal 1",
        "and no arm reads it"
    );
}

#[test]
fn no_answer_shows_the_default_number() {
    // No provider, no answer yet, or a nil answer: the ladder's
    // floor.
    assert_eq!(resolve_title(None, TabId(3), None), "Terminal 4");
}

#[test]
fn an_empty_report_stores_as_no_report() {
    // A TUI clearing the title it set (opencode's Ctrl+C is the
    // field report) has one move: OSC 0/2 with an empty payload.
    // Stored as no report — never `Some("")`: the ask's ctx then
    // carries the empty string, and a provider reads "no title".
    assert_eq!(
        shell_title_from_report("OpenCode".to_owned()),
        Some("OpenCode".to_owned())
    );
    assert_eq!(shell_title_from_report(String::new()), None);
}

#[test]
fn a_script_answer_titles_the_tab() {
    // The arm reads whatever the last drain landed — stale until
    // then (the runtime contract), the default before any answer.
    assert_eq!(resolve_title(Some("dev box"), TabId(0), None), "dev box");
}

#[test]
fn an_empty_answer_is_honored_verbatim() {
    // OQ-1's pin: a returned string is honored verbatim — the empty
    // string included (a provider wanting the default returns nil).
    assert_eq!(resolve_title(Some(""), TabId(0), None), "");
}

#[test]
fn a_rename_wins_over_a_script_answer() {
    // The stickiness Guake's `custom_label_set`, kitty's `name or
    // title`, and Yakuake's interactive-rename flag all implement.
    assert_eq!(
        resolve_title(Some("from script"), TabId(0), Some("work")),
        "work"
    );
}

#[test]
fn a_rename_after_an_answer_wins_and_a_clear_returns_to_the_answer() {
    // The precedence orderings: a rename committed after an answer
    // keeps winning, and clearing it re-resolves to the standing
    // answer at once — never a flicker of the default in between.
    let mut title = String::from("dev box");
    let mut title_override = None;
    commit_rename(
        Some("dev box"),
        TabId(0),
        &mut title,
        &mut title_override,
        "work",
    );
    assert_eq!(title, "work");
    assert_eq!(title_override.as_deref(), Some("work"));
    commit_rename(
        Some("dev box"),
        TabId(0),
        &mut title,
        &mut title_override,
        "",
    );
    assert_eq!(title_override, None);
    assert_eq!(title, "dev box");
}

// --- the ask gating (tab-titles spec; panel-bands rulings 14 and 15) ---

/// One expected row: the tab and its raw report, with no folder and
/// no profile name.
fn ask(tab: u32, title: &str) -> TabTitleAsk {
    TabTitleAsk {
        tab,
        title: title.to_owned(),
        cwd: None,
        profile: None,
    }
}

/// The ask's snapshot rows: each tab's raw report, `""` for none,
/// with no folder and no profile name; the pins that read those give
/// their rows by hand.
fn snap(rows: &[(u32, Option<&str>)]) -> Vec<TabTitleAsk> {
    rows.iter()
        .map(|&(tab, title)| ask(tab, title.unwrap_or("")))
        .collect()
}

/// The provider gate, and nothing else: no sync ever reported one,
/// and no boot ask stands, since every session boots the host off the
/// pump's startup mark (panel-bands decision 11). A change and a
/// spawn all stay quiet.
#[test]
fn asks_never_fire_without_a_provider() {
    let mut asks = TabTitleAsks::default();
    let fresh = snap(&[(0, Some("vim")), (1, None)]);
    assert!(
        asks.ask_due(&fresh).is_none(),
        "no provider: no ask, however new the material"
    );
    asks.note_provider(false);
    let changed = snap(&[(0, Some("nvim")), (1, None)]);
    assert!(
        asks.ask_due(&changed).is_none(),
        "a sync reporting no provider changes nothing"
    );
}

/// The flip's replacement (ruling 14: a provider applies whenever it
/// is registered): its arrival asks every tab once, batched, seen or
/// not. A sync that reports the same provider again is no arrival; a
/// provider that goes and comes back is a new one.
#[test]
fn a_provider_s_arrival_asks_every_tab_once() {
    let mut asks = TabTitleAsks::default();
    let steady = snap(&[(0, Some("vim")), (1, Some("zsh"))]);
    assert!(asks.ask_due(&steady).is_none(), "no provider yet");
    asks.note_provider(true);
    let (token, entries) = asks
        .ask_due(&steady)
        .expect("the arrival asks every tab, changed or not");
    assert_eq!(token, 1, "the arrival's ask is the first dispatch");
    assert_eq!(entries, vec![ask(0, "vim"), ask(1, "zsh")]);
    asks.note_provider(true);
    assert!(
        asks.ask_due(&steady).is_none(),
        "the same provider again is no arrival"
    );
    asks.note_provider(false);
    assert!(asks.ask_due(&steady).is_none(), "gone: nobody is asked");
    asks.note_provider(true);
    let (_, entries) = asks.ask_due(&steady).expect("back: every tab once more");
    assert_eq!(entries.len(), 2, "a return is an arrival");
}

#[test]
fn an_unchanged_tab_is_never_re_asked() {
    let mut asks = TabTitleAsks::default();
    asks.note_provider(true);
    let steady = snap(&[(0, Some("vim")), (1, None)]);
    let (_, first) = asks
        .ask_due(&steady)
        .expect("the first pass asks the unseen tabs");
    assert_eq!(first.len(), 2, "both tabs are new exactly once");
    assert!(
        asks.ask_due(&steady).is_none(),
        "unchanged material re-asks nobody"
    );
}

#[test]
fn a_changed_tab_and_a_spawn_each_ask_exactly_their_tabs() {
    let mut asks = TabTitleAsks::default();
    asks.note_provider(true);
    let steady = snap(&[(0, Some("vim")), (1, Some("zsh"))]);
    let _ = asks.ask_due(&steady).expect("seed what the last ask sent");
    // A changed report on one tab asks exactly that tab, the new
    // report in its row.
    let moved = snap(&[(0, Some("vim")), (1, Some("fish"))]);
    let (_, entries) = asks.ask_due(&moved).expect("a changed tab is asked");
    assert_eq!(entries, vec![ask(1, "fish")]);
    let cleared = snap(&[(0, None), (1, Some("fish"))]);
    let (_, entries) = asks
        .ask_due(&cleared)
        .expect("a cleared report is a change");
    assert_eq!(
        entries,
        vec![ask(0, "")],
        "an unset report crosses as the empty string (assumption 2)"
    );
    // A spawn asks the new tab alone: the others stand as they were
    // last asked, the cleared one included.
    let grown = snap(&[(0, None), (1, Some("fish")), (2, None)]);
    let (_, entries) = asks.ask_due(&grown).expect("a new tab is asked");
    assert_eq!(entries, vec![ask(2, "")]);
}

/// An invalidation re-arms the whole list once (profile-plugin-scope):
/// a tab's plugin scope can move while its report, folder, and
/// profile name all stand, a change the row diff cannot see, so the
/// shell arms the gate by hand. Every tab crosses, seen or not, and
/// the pass after is quiet again.
#[test]
fn invalidate_re_arms_the_whole_list() {
    let mut asks = TabTitleAsks::default();
    asks.note_provider(true);
    let steady = snap(&[(0, Some("vim")), (1, Some("zsh"))]);
    let _ = asks.ask_due(&steady).expect("seed what the last ask sent");
    assert!(asks.ask_due(&steady).is_none(), "the list stands asked");
    asks.invalidate();
    let (token, entries) = asks
        .ask_due(&steady)
        .expect("the invalidation asks every tab, changed or not");
    assert_eq!(token, 2, "the re-ask is its own dispatch");
    assert_eq!(entries, vec![ask(0, "vim"), ask(1, "zsh")]);
    assert!(
        asks.ask_due(&steady).is_none(),
        "once: the same rows re-ask nobody"
    );
}

/// A due row crosses whole (panel-bands open question 18): the
/// folder and the profile name ride the ask beside the report, and a
/// tab with neither crosses with neither.
#[test]
fn a_due_row_carries_the_tab_s_cwd_and_profile_name() {
    let mut asks = TabTitleAsks::default();
    asks.note_provider(true);
    let rows = vec![
        TabTitleAsk {
            tab: 0,
            title: "zsh".to_owned(),
            cwd: Some("/home/me/src".to_owned()),
            profile: Some("work".to_owned()),
        },
        ask(1, ""),
    ];
    let (_, entries) = asks.ask_due(&rows).expect("the arrival asks every tab");
    assert_eq!(
        entries, rows,
        "a due row carries the folder and the profile name as the shell latched them"
    );
}

/// A move in any of a row's facts re-asks that tab alone: the folder
/// and the profile name cross in the ctx beside the report, so each
/// is ask material as the report is.
#[test]
fn a_tab_whose_folder_or_profile_name_moved_is_re_asked_alone() {
    let mut asks = TabTitleAsks::default();
    asks.note_provider(true);
    let mut steady = vec![
        TabTitleAsk {
            tab: 0,
            title: "vim".to_owned(),
            cwd: Some("/home/me/a".to_owned()),
            profile: Some("work".to_owned()),
        },
        ask(1, "zsh"),
    ];
    let _ = asks
        .ask_due(&steady)
        .expect("the first pass asks both tabs");
    assert!(
        asks.ask_due(&steady).is_none(),
        "the same rows re-ask nobody"
    );

    steady[0].cwd = Some("/home/me/b".to_owned());
    assert_eq!(
        asks.ask_due(&steady).map(|(_, due)| due),
        Some(vec![steady[0].clone()]),
        "a moved folder re-asks its tab alone"
    );
    steady[0].profile = Some("play".to_owned());
    assert_eq!(
        asks.ask_due(&steady).map(|(_, due)| due),
        Some(vec![steady[0].clone()]),
        "a changed profile name re-asks its tab alone"
    );
}

#[test]
fn a_stale_or_superseded_reply_drops_whole_and_a_matched_one_lands() {
    let mut asks = TabTitleAsks::default();
    asks.note_provider(true);
    let due = snap(&[(4, Some("vim"))]);
    let (token, _) = asks.ask_due(&due).expect("the dispatch");
    let answer = vec![TabTitleValue {
        tab: 4,
        title: Some("dev box".to_owned()),
    }];
    assert!(
        asks.apply_reply(token + 1, false, answer.clone()).is_none(),
        "a superseded token drops whole — priors kept"
    );
    assert!(
        asks.apply_reply(token, true, answer.clone()).is_none(),
        "a stale reply drops whole — priors kept"
    );
    assert_eq!(
        asks.apply_reply(token, false, answer.clone()),
        Some(answer),
        "the matched reply passes to the caller to land"
    );
}

// --- the strip's decoration entries (panel-bands decision 13) ---

/// The three keys cross whole, and an entry carrying none of them is
/// no decoration.
#[test]
fn a_decoration_entry_parses_its_three_keys_and_an_empty_one_is_none() {
    let full = parse_tab_decoration(&serde_json::json!({
        "badge": "remote",
        "class": "ssh",
        "tip": "A remote shell",
    }));
    assert_eq!(
        full,
        Ok(Some(TabDecoration {
            badge: Some("remote".to_owned()),
            class: Some("ssh".to_owned()),
            tip: Some("A remote shell".to_owned()),
        })),
        "the three keys cross whole"
    );
    assert_eq!(
        parse_tab_decoration(&serde_json::json!({ "tip": "only a tip" })),
        Ok(Some(TabDecoration {
            badge: None,
            class: None,
            tip: Some("only a tip".to_owned()),
        })),
        "the keys it leaves out stay empty"
    );
    assert_eq!(
        parse_tab_decoration(&serde_json::json!({})),
        Ok(None),
        "an entry with no key decorates nothing"
    );
}

/// A `text` key, any other key, a value that is not a string, and an
/// entry that is not a table are each a typed refusal: the label is
/// never the source's.
#[test]
fn a_decoration_entry_with_a_text_key_or_a_wrong_shape_is_refused() {
    assert_eq!(
        parse_tab_decoration(&serde_json::json!({ "text": "HACKED" })),
        Err(TabDecorationError::UnknownKey("text".to_owned())),
        "a label never lands"
    );
    assert_eq!(
        parse_tab_decoration(&serde_json::json!({ "badge": "ok", "colour": "red" })),
        Err(TabDecorationError::UnknownKey("colour".to_owned())),
        "any other key is refused beside a good one"
    );
    assert_eq!(
        parse_tab_decoration(&serde_json::json!({ "badge": 3 })),
        Err(TabDecorationError::WrongType("badge".to_owned())),
        "a value that is not a string is refused"
    );
    assert_eq!(
        parse_tab_decoration(&serde_json::json!("remote")),
        Err(TabDecorationError::NotATable),
        "an entry that is not a table is refused"
    );
}

// --- the merge of two sources (tab-chips-compose; TCC-1) ---

/// A later source's key overwrites an earlier's, and every key the two
/// both set comes back by name for the round's clash line.
#[test]
fn merge_decoration_lets_the_later_source_win_each_key_and_names_the_clashes() {
    let mut into = TabDecoration {
        badge: Some("first-badge".to_owned()),
        class: Some("first-class".to_owned()),
        tip: Some("first-tip".to_owned()),
    };
    let from = TabDecoration {
        badge: Some("second-badge".to_owned()),
        class: Some("second-class".to_owned()),
        tip: Some("second-tip".to_owned()),
    };
    assert_eq!(
        merge_decoration(&mut into, &from),
        vec!["badge", "class", "tip"],
        "every key the two both set is named"
    );
    assert_eq!(
        into,
        TabDecoration {
            badge: Some("second-badge".to_owned()),
            class: Some("second-class".to_owned()),
            tip: Some("second-tip".to_owned()),
        },
        "the later source's value stands on every key"
    );
}

/// A clash is named per key, only for the keys the later source set:
/// a key the earlier source alone set stays standing.
#[test]
fn merge_decoration_names_only_the_keys_the_later_source_sets() {
    let mut into = TabDecoration {
        badge: None,
        class: Some("first-class".to_owned()),
        tip: Some("first-tip".to_owned()),
    };
    let from = TabDecoration {
        badge: Some("second-badge".to_owned()),
        class: None,
        tip: Some("second-tip".to_owned()),
    };
    assert_eq!(merge_decoration(&mut into, &from), vec!["tip"]);
    assert_eq!(
        into,
        TabDecoration {
            badge: Some("second-badge".to_owned()),
            class: Some("first-class".to_owned()),
            tip: Some("second-tip".to_owned()),
        }
    );
}

/// An empty `from` changes nothing and returns no clash.
#[test]
fn merge_decoration_with_an_empty_from_changes_nothing() {
    let mut into = TabDecoration {
        badge: Some("badge".to_owned()),
        class: Some("class".to_owned()),
        tip: Some("tip".to_owned()),
    };
    let before = into.clone();
    let from = TabDecoration {
        badge: None,
        class: None,
        tip: None,
    };
    assert!(
        merge_decoration(&mut into, &from).is_empty(),
        "no key clashed"
    );
    assert_eq!(into, before, "nothing changed");
}

/// An empty `into` takes every key the later source set, with no clash.
#[test]
fn merge_decoration_into_an_empty_decoration_takes_every_key_without_a_clash() {
    let mut into = TabDecoration {
        badge: None,
        class: None,
        tip: None,
    };
    let from = TabDecoration {
        badge: Some("badge".to_owned()),
        class: Some("class".to_owned()),
        tip: Some("tip".to_owned()),
    };
    assert!(
        merge_decoration(&mut into, &from).is_empty(),
        "no key clashed"
    );
    assert_eq!(into, from, "every key crossed whole");
}

// --- the tab rows content (tab-rows spec; TR1, TR9, R2, R4) ---

use crate::core::slots::{PanelChip, PanelError, PanelItem, PanelRow, Span};

/// A parse over a fresh sink for the shared parse's drop notes.
fn parse_content(entry: &serde_json::Value) -> Result<Option<TabContent>, TabContentError> {
    parse_tab_content(entry, &mut Vec::new())
}

/// The three keys cross whole, and the rows parse with a view's own
/// parser: a chip and a text row here. An entry with no rows is the
/// app's own tab with its class and wrap choice applied, and an
/// entry carrying nothing effective is none.
#[test]
fn a_tab_rows_answer_parses_per_tab() {
    let replaced = parse_content(&serde_json::json!({
        "class": "remote",
        "wrap": true,
        "rows": [
            { "chip": "host", "text": "⇄", "copy": "user@host" },
            { "text": "the name" },
        ],
    }));
    assert_eq!(
        replaced,
        Ok(Some(TabContent {
            class: Some("remote".to_owned()),
            wrap: true,
            rows: Some(vec![
                PanelItem::Chip(PanelChip {
                    chip: "host".to_owned(),
                    text: Some("⇄".to_owned()),
                    spans: None,
                    badge: None,
                    tip: None,
                    class: None,
                    copy: Some("user@host".to_owned()),
                    action: None,
                }),
                PanelItem::Row(PanelRow {
                    spans: vec![Span {
                        text: "the name".to_owned(),
                        class: None,
                        id: None,
                        style: Vec::new(),
                    }],
                    id: None,
                    class: None,
                    style: Vec::new(),
                }),
            ]),
        })),
        "a replaced tab carries its class, its wrap choice, and its rows"
    );
    assert_eq!(
        parse_content(&serde_json::json!({ "wrap": true })),
        Ok(Some(TabContent {
            class: None,
            wrap: true,
            rows: None,
        })),
        "a wrap-only entry replaces nothing and applies the flag"
    );
    assert_eq!(
        parse_content(&serde_json::json!({ "class": "remote" })),
        Ok(Some(TabContent {
            class: Some("remote".to_owned()),
            wrap: false,
            rows: None,
        })),
        "a class-only entry replaces nothing and applies the class"
    );
    assert_eq!(
        parse_content(&serde_json::json!({ "rows": [] })),
        Ok(None),
        "an empty rows is no replacement"
    );
    assert_eq!(
        parse_content(&serde_json::json!({ "rows": {} })),
        Ok(None),
        "an empty table is no rows: a Lua table with nothing in it crosses as an object"
    );
    assert_eq!(
        parse_content(&serde_json::json!({})),
        Ok(None),
        "an entry with no key is none"
    );
}

/// A field row and each malformed shape are refused with a typed
/// verdict: a field is the one row a view takes and a tab does not,
/// and the rows parse's own refusals pass through in its words.
#[test]
fn a_tab_rows_entry_refuses_a_field_and_each_bad_row() {
    assert_eq!(
        parse_content(&serde_json::json!({ "rows": [{ "field": "search" }] })),
        Err(TabContentError::Field),
        "no text input goes inside a tab"
    );
    assert_eq!(
        parse_content(&serde_json::json!({
            "rows": [{ "chip": "run", "text": "▶", "spans": [{ "text": "▶" }] }],
        })),
        Err(TabContentError::Row(PanelError::ChipLabel)),
        "a chip with both text and spans is the shared parse's refusal"
    );
    assert_eq!(
        parse_content(&serde_json::json!({ "text": "HACKED" })),
        Err(TabContentError::UnknownKey("text".to_owned())),
        "a key outside the three is refused"
    );
    assert_eq!(
        parse_content(&serde_json::json!({ "wrap": "yes" })),
        Err(TabContentError::WrapNotABoolean),
        "a wrap that is not a boolean is refused"
    );
    assert_eq!(
        parse_content(&serde_json::json!("remote")),
        Err(TabContentError::NotATable),
        "an entry that is not a table is refused"
    );
}

// --- the tab rows ask's gate (tab-rows spec; R3, R7) ---

/// A manual rename is the plugin's to show, so the tab's name is ask
/// material for the tab rows source alone: a changed name re-asks its
/// gate and leaves the naming and badge gate quiet.
#[test]
fn a_rename_changes_the_tab_rows_ask_and_no_other() {
    let mut rows_asks = TabTitleAsks::<TabRowsAsk>::default();
    let mut title_asks = TabTitleAsks::default();
    rows_asks.note_provider(true);
    title_asks.note_provider(true);
    let rows = vec![TabRowsAsk {
        tab: 0,
        title: "ssh box".to_owned(),
        name: "Terminal 1".to_owned(),
        cwd: None,
        profile: None,
        label: None,
    }];
    let titles = vec![ask(0, "ssh box")];
    let _ = rows_asks
        .ask_due(&rows)
        .expect("the arrival asks the tab rows gate");
    let _ = title_asks
        .ask_due(&titles)
        .expect("the arrival asks the naming and badge gate");
    assert!(
        rows_asks.ask_due(&rows).is_none(),
        "unchanged rows re-ask nobody"
    );
    assert!(
        title_asks.ask_due(&titles).is_none(),
        "unchanged rows re-ask nobody"
    );

    let renamed = vec![TabRowsAsk {
        name: "work".to_owned(),
        ..rows[0].clone()
    }];
    assert_eq!(
        rows_asks.ask_due(&renamed).map(|(_, due)| due),
        Some(renamed.clone()),
        "a changed name re-asks the tab rows gate"
    );
    assert!(
        title_asks.ask_due(&titles).is_none(),
        "the naming and badge gate never saw the name, so nothing changed for it"
    );
}

/// A label change is material for the chips and rows seats alone
/// (tab-labels): the title ask's row carries no label, so its gate
/// re-asks nobody while the other two see the change.
#[test]
fn a_label_change_re_asks_the_chips_and_rows_seats_but_not_the_title() {
    let label = TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    let mut title_asks = TabTitleAsks::default();
    let mut chips_asks = TabTitleAsks::<TabChipsAsk>::default();
    let mut rows_asks = TabTitleAsks::<TabRowsAsk>::default();
    title_asks.note_provider(true);
    chips_asks.note_provider(true);
    rows_asks.note_provider(true);

    let titles = vec![ask(0, "ssh box")];
    let chips = vec![TabChipsAsk {
        tab: 0,
        title: "ssh box".to_owned(),
        cwd: None,
        profile: None,
        label: None,
    }];
    let rows = vec![TabRowsAsk {
        tab: 0,
        title: "ssh box".to_owned(),
        name: "Terminal 1".to_owned(),
        cwd: None,
        profile: None,
        label: None,
    }];
    let _ = title_asks.ask_due(&titles).expect("the arrival asks");
    let _ = chips_asks.ask_due(&chips).expect("the arrival asks");
    let _ = rows_asks.ask_due(&rows).expect("the arrival asks");

    let labelled_chips = vec![TabChipsAsk {
        label: Some(label.clone()),
        ..chips[0].clone()
    }];
    let labelled_rows = vec![TabRowsAsk {
        label: Some(label),
        ..rows[0].clone()
    }];
    assert_eq!(
        chips_asks.ask_due(&labelled_chips).map(|(_, due)| due),
        Some(labelled_chips.clone()),
        "a label change re-asks the chips seat"
    );
    assert_eq!(
        rows_asks.ask_due(&labelled_rows).map(|(_, due)| due),
        Some(labelled_rows.clone()),
        "a label change re-asks the rows seat"
    );
    assert!(
        title_asks.ask_due(&titles).is_none(),
        "the title seat's row carries no label, so a set re-asks it not"
    );
}

// --- the rename policy and the respawn plan ---

#[test]
fn committed_rename_sets_override_and_displayed_title() {
    let mut title = String::from("dev box");
    let mut title_override = None;
    commit_rename(
        Some("dev box"),
        TabId(1),
        &mut title,
        &mut title_override,
        "work",
    );
    assert_eq!(title, "work");
    assert_eq!(title_override.as_deref(), Some("work"));
}

#[test]
fn a_committed_rename_survives_a_later_answer() {
    let mut title = String::from("Terminal 1");
    let mut title_override = None;
    commit_rename(None, TabId(0), &mut title, &mut title_override, "work");
    // A later answer resolves under the override and cannot clobber
    // it.
    assert_eq!(
        resolve_title(Some("dev box"), TabId(0), title_override.as_deref()),
        "work"
    );
}

#[test]
fn clearing_a_rename_returns_to_the_answer_or_the_default_at_once() {
    let mut title = String::from("work");
    let mut title_override = Some(String::from("work"));
    // The cleared rename falls back to the standing answer —
    // immediately, not on the next drain.
    commit_rename(
        Some("dev box"),
        TabId(1),
        &mut title,
        &mut title_override,
        "",
    );
    assert_eq!(title_override, None);
    assert_eq!(title, "dev box");
    // With no answer, to the default number.
    commit_rename(None, TabId(2), &mut title, &mut title_override, "");
    assert_eq!(title, "Terminal 3");
}

#[test]
fn plan_respawn_keeps_a_user_rename_verbatim_in_title_and_override() {
    // The stickiness rule: a respawn is not a title action, so the
    // rename survives — displayed title and stored override both.
    let plan = plan_respawn(TabId(6), Some("work"), "htop");
    assert_eq!(plan.title, "work");
    assert_eq!(plan.title_override.as_deref(), Some("work"));
}

#[test]
fn plan_respawn_without_a_rename_titles_from_the_fresh_terminal_number() {
    // The respawn resets the script answer with the new PTY (the
    // OSC tracker's own rule): the default number until the new
    // shell's material is asked.
    let plan = plan_respawn(TabId(6), None, "htop");
    assert_eq!(plan.title, "Terminal 7");
}

#[test]
fn plan_respawn_resets_attention_and_bell_notification_even_from_a_bell() {
    // The plan clears both unconditionally — a Bell the old
    // terminal accrued dies with it, and the new program starts
    // with a clean attention slate.
    let plan = plan_respawn(TabId(6), None, "htop");
    assert_eq!(plan.attention, Attention::None);
    assert!(!plan.bell_notified);
}

#[test]
fn plan_respawn_clears_the_ephemeral_flag_a_cmd_tab_carried() {
    // Whatever the tab was before — a `--cmd` tab is ephemeral —
    // a profile respawn makes it a persistent profile tab.
    let plan = plan_respawn(TabId(6), None, "htop");
    assert!(!plan.ephemeral);
}

#[test]
fn plan_respawn_records_the_profile_name() {
    let plan = plan_respawn(TabId(6), None, "htop");
    assert_eq!(plan.profile.as_deref(), Some("htop"));
}

#[test]
fn plan_respawn_resets_the_shell_title_tracker() {
    // The stored OSC 0/2 report belongs to the dead PTY; the new
    // one has reported nothing yet.
    let plan = plan_respawn(TabId(6), None, "htop");
    assert_eq!(plan.shell_title, None);
}

#[test]
fn tab_records_its_spawn_shell() {
    // The heaviest test in the module — the only one constructing
    // a real Terminal, hence a real /bin/sh PTY — because the
    // point under test is exactly what `Tab::new` captures off a
    // live spawn: the shell it was spawned with, recorded so a
    // later session save replays the right one.
    use alacritty_terminal::term::{self as aterm, Config as TermConfig};
    use alacritty_terminal::tty::{Options as PtyOptions, Shell as PtyShell};
    use tokio::sync::mpsc;

    use crate::core::terminal::TerminalOptions;

    let (tx, _rx) = mpsc::unbounded_channel();
    let terminal = Terminal::new(
        Box::new(crate::core::terminal::PlainHost::default()),
        TabId(0),
        tx,
        TermConfig::default(),
        &PtyOptions {
            shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
            drain_on_exit: true,
            ..PtyOptions::default()
        },
        &TerminalOptions::default(),
        &aterm::color::Colors::default(),
    )
    .expect("spawn a /bin/sh test terminal");
    let tab = Tab::new(TabId(3), "/bin/bash".to_owned(), terminal);
    assert_eq!(tab.shell, "/bin/bash");
    // A fresh tab is never pinned: only the menu verb — or a
    // restore replaying a saved pin — sets the flag.
    assert!(!tab.pinned);
}

/// A tiny solid-color PNG of the given dimensions, as bytes — the
/// engine suite's own fixture shape (`engine/tests.rs`'s `png_bytes`).
fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(width, height, image::Rgba([200, 60, 60, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("encode the test png");
    bytes.into_inner()
}

// --- the pasted-image row (paste-ledger spec, PL-1) ---

#[test]
fn pasted_row_reads_dimensions_from_the_png_header() {
    let row = PastedImage::new(
        PathBuf::from("/home/x/.cache/dropterm/paste/paste-20261108-143012-1.png"),
        &png_bytes(64, 32),
    );
    assert_eq!(row.dims, Some((64, 32)));
}

#[test]
fn pasted_row_stamp_is_the_filenames_own_segment() {
    let row = PastedImage::new(
        PathBuf::from("/home/x/.cache/dropterm/paste/paste-20261108-143012-1.png"),
        &png_bytes(1, 1),
    );
    assert_eq!(row.stamp, "paste-20261108-143012-1");
}

#[test]
fn pasted_row_keeps_the_paste_when_the_payload_is_not_an_image() {
    // The paste already happened by the time the row is built; a
    // headerless payload costs its dimensions and nothing else.
    let row = PastedImage::new(
        PathBuf::from("/home/x/.cache/dropterm/paste/paste-20261108-143012-2.png"),
        b"not a png at all",
    );
    assert_eq!(row.dims, None);
    assert_eq!(row.stamp, "paste-20261108-143012-2");
}

// --- the ledger's existence prune (paste-ledger spec, PL-2) ---

#[test]
fn the_prune_drops_rows_whose_file_is_gone_and_keeps_the_rest() {
    let kept = std::env::temp_dir().join("dropterm-pl2-kept.png");
    std::fs::write(&kept, b"png").expect("write the kept fixture");
    let mut rows = vec![
        PastedImage::new(kept.clone(), b"png"),
        PastedImage::new(
            PathBuf::from("/nonexistent/dropterm-pl2-gone/paste-20261108-1.png"),
            b"png",
        ),
    ];
    let retained = prune_pasted_images(&mut rows);
    std::fs::remove_file(&kept).expect("clean the kept fixture");
    assert_eq!(retained, 1);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, kept);
}

#[test]
fn the_prune_reports_zero_for_an_all_gone_ledger() {
    let mut rows = vec![
        PastedImage::new(PathBuf::from("/gone/1.png"), b"png"),
        PastedImage::new(PathBuf::from("/gone/2.png"), b"png"),
    ];
    assert_eq!(prune_pasted_images(&mut rows), 0);
    assert!(rows.is_empty());
}

#[test]
fn two_ledgers_prune_independently() {
    // Per-tab isolation at the data level: one tab's prune never
    // touches another's rows.
    let mut mine = vec![PastedImage::new(PathBuf::from("/gone/mine.png"), b"png")];
    let mut yours = vec![PastedImage::new(PathBuf::from("/gone/yours.png"), b"png")];
    prune_pasted_images(&mut mine);
    prune_pasted_images(&mut yours);
    assert!(mine.is_empty() && yours.is_empty());
}

#[test]
fn the_stamp_display_restates_the_filename_for_reading() {
    // The panel's stamp line: the cache filename's own
    // `paste-YYYYMMDD-HHMMSS-<n>` stem restated as
    // `YYYY-MM-DD HH:MM:SS` — same digits, spaced for reading, the
    // counter off the display (order and pixels tell same-second
    // siblings apart).
    assert_eq!(
        stamp_display("paste-20261109-143025-1"),
        "2026-11-09 14:30:25"
    );
    assert_eq!(
        stamp_display("paste-20260101-000000-12"),
        "2026-01-01 00:00:00"
    );
}

#[test]
fn an_empty_label_text_clears() {
    assert_eq!(check_label("", Some("red")), Ok(None));
    assert_eq!(check_label("", None), Ok(None));
}

#[test]
fn a_label_without_a_color_is_accent() {
    assert_eq!(
        check_label("prod", None),
        Ok(Some(TabLabel {
            text: "prod".to_owned(),
            color: "accent".to_owned(),
        }))
    );
}

#[test]
fn a_label_color_is_a_palette_word() {
    assert_eq!(
        check_label("prod", Some("red")),
        Ok(Some(TabLabel {
            text: "prod".to_owned(),
            color: "red".to_owned(),
        }))
    );
}

#[test]
fn a_label_text_over_32_characters_is_refused() {
    assert_eq!(
        check_label(&"x".repeat(32), None).map(|label| label.is_some()),
        Ok(true)
    );
    assert_eq!(
        check_label(&"x".repeat(33), None),
        Err("rejected: the text is longer than 32 characters".to_owned())
    );
}

#[test]
fn a_label_text_with_a_line_break_is_refused() {
    assert_eq!(
        check_label("a\nb", None),
        Err("rejected: the text must be one line".to_owned())
    );
    assert_eq!(
        check_label("a\rb", None),
        Err("rejected: the text must be one line".to_owned())
    );
}

#[test]
fn a_label_color_outside_the_palette_is_refused() {
    assert_eq!(
        check_label("prod", Some("orange")),
        Err("rejected: the color must be a palette word or nil".to_owned())
    );
    assert_eq!(
        check_label("prod", Some("#ff0000")),
        Err("rejected: the color must be a palette word or nil".to_owned())
    );
}

#[test]
fn the_stamp_display_falls_back_verbatim_on_foreign_shapes() {
    // A hand-renamed cache file renders verbatim — the honest
    // fallback, never a guessed date: no `paste-` prefix, wrong part
    // counts, and non-digit shapes all pass through.
    assert_eq!(stamp_display("photo.png"), "photo.png");
    assert_eq!(stamp_display("paste-20261109"), "paste-20261109");
    assert_eq!(
        stamp_display("paste-20261109-143025"),
        "paste-20261109-143025"
    );
    assert_eq!(
        stamp_display("paste-2026110X-143025-1"),
        "paste-2026110X-143025-1"
    );
    assert_eq!(
        stamp_display("paste-20261109-143025-1-extra"),
        "paste-20261109-143025-1-extra"
    );
}
