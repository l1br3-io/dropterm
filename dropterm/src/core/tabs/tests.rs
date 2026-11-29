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
fn numbered_activation_targets_the_requested_index() {
    assert_eq!(activate_index_target(3, 0), Some(0));
    assert_eq!(activate_index_target(3, 2), Some(2));
}

#[test]
fn numbered_activation_out_of_range_is_a_no_op() {
    assert_eq!(activate_index_target(3, 3), None);
    assert_eq!(activate_index_target(0, 0), None);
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

// --- the ask gating (tab-titles spec; panel-bands ruling 14) ---

/// One ask snapshot row: the tab, its raw report, and whether this
/// tick's poll moved it.
fn snap(rows: &[(u32, Option<&str>, bool)]) -> Vec<(TabId, Option<String>, bool)> {
    rows.iter()
        .map(|&(tab, title, changed)| (TabId(tab), title.map(str::to_owned), changed))
        .collect()
}

/// The provider gate, and nothing else: no sync ever reported one,
/// and no boot ask stands, since every session boots the host off
/// the pump's startup mark (panel-bands decision 11). A change and a
/// spawn all stay quiet.
#[test]
fn asks_never_fire_without_a_provider() {
    let mut asks = TabTitleAsks::default();
    let due = snap(&[(0, Some("vim"), true), (1, None, true)]);
    assert!(
        asks.ask_due(&due).is_none(),
        "no provider: no ask, however the material moved"
    );
    asks.note_provider(false);
    assert!(
        asks.ask_due(&due).is_none(),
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
    let steady = snap(&[(0, Some("vim"), false), (1, Some("zsh"), false)]);
    assert!(asks.ask_due(&steady).is_none(), "no provider yet");
    asks.note_provider(true);
    let (token, entries) = asks
        .ask_due(&steady)
        .expect("the arrival asks every tab, changed or not");
    assert_eq!(token, 1, "the arrival's ask is the first dispatch");
    assert_eq!(
        entries,
        vec![
            TabTitleAsk {
                tab: 0,
                title: "vim".to_owned()
            },
            TabTitleAsk {
                tab: 1,
                title: "zsh".to_owned()
            },
        ]
    );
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
    let steady = snap(&[(0, Some("vim"), false), (1, None, false)]);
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
    let steady = snap(&[(0, Some("vim"), false), (1, Some("zsh"), false)]);
    let _ = asks.ask_due(&steady).expect("seed the seen set");
    // A change on one tab asks exactly that tab, its raw report in
    // the ctx — and an unset report crosses as the empty string.
    let moved = snap(&[(0, Some("vim"), false), (1, Some("fish"), true)]);
    let (_, entries) = asks.ask_due(&moved).expect("a changed tab is asked");
    assert_eq!(
        entries,
        vec![TabTitleAsk {
            tab: 1,
            title: "fish".to_owned()
        }]
    );
    let cleared = snap(&[(0, None, true), (1, Some("fish"), false)]);
    let (_, entries) = asks
        .ask_due(&cleared)
        .expect("a cleared report is a change");
    assert_eq!(
        entries,
        vec![TabTitleAsk {
            tab: 0,
            title: String::new()
        }],
        "an unset report crosses as the empty string (assumption 2)"
    );
    // A spawn asks the new tab alone.
    let grown = snap(&[
        (0, Some("vim"), false),
        (1, Some("zsh"), false),
        (2, None, false),
    ]);
    let (_, entries) = asks.ask_due(&grown).expect("a new tab is asked");
    assert_eq!(
        entries,
        vec![TabTitleAsk {
            tab: 2,
            title: String::new()
        }]
    );
}

#[test]
fn a_stale_or_superseded_reply_drops_whole_and_a_matched_one_lands() {
    let mut asks = TabTitleAsks::default();
    asks.note_provider(true);
    let due = snap(&[(4, Some("vim"), true)]);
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
