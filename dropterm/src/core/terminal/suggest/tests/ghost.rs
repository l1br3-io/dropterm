use super::*;
// --- the dismiss latch (the owner's 2026-11-30 report: Escape must
// --- clear the ghost) ---

#[test]
fn a_dismissed_ghost_stays_dark_over_the_same_line() {
    // The model re-derives the showing on every step, so a dismiss
    // has to be remembered. Over the very line it was dismissed on
    // nothing shows, however many updates pass; a line that differs -
    // a keystroke, a history recall, a new prompt - releases the
    // latch, and the ghost derives over it again.
    let mut suggest = adopted();
    assert!(
        step(&obs(), &mut suggest).is_some(),
        "the pin's own stage: the ghost shows"
    );
    assert!(suggest.dismiss("$ gi"), "a showing ghost dismisses");
    assert_eq!(suggest.showing(), None);
    assert_eq!(
        step(&obs(), &mut suggest),
        None,
        "the same line re-derives nothing"
    );
    assert_eq!(step(&obs(), &mut suggest), None, "and stays dark");

    let typed = Observation {
        before_cursor: "$ git",
        cursor_column: 5,
        ..obs()
    };
    assert!(
        step(&typed, &mut suggest).is_some(),
        "a changed line shows again"
    );

    // The new line takes its own dismiss, and the line darkened
    // before is not special any more: back on it, the latch is long
    // released.
    assert!(
        suggest.dismiss("$ git"),
        "the new line's ghost dismisses too"
    );
    assert_eq!(step(&typed, &mut suggest), None);
    assert!(
        step(&obs(), &mut suggest).is_some(),
        "returning to the first line shows again"
    );
}

#[test]
fn a_dismiss_with_nothing_showing_latches_nothing() {
    // The inert guard, the accept's twin: with nothing showing a
    // dismiss is no one's - it answers false and leaves the next step
    // free to show.
    let mut suggest = adopted();
    assert!(!suggest.dismiss("$ gi"), "nothing showed to dismiss");
    assert!(
        step(&obs(), &mut suggest).is_some(),
        "the refused dismiss latched nothing"
    );
}

// --- the ring ---

#[test]
fn ring_evicts_the_oldest_past_the_cap() {
    let mut ring = VecDeque::new();
    let mut contexts = HashMap::new();
    for i in 0..=RING_CAP {
        commit(&mut ring, &mut contexts, &format!("cmd-{i}"), None);
    }
    assert_eq!(ring.len(), RING_CAP);
    assert_eq!(
        ring.front().map(String::as_str),
        Some("cmd-1"),
        "the oldest entry (cmd-0) evicted"
    );
}

#[test]
fn ring_promotes_a_retyped_command_to_most_recent() {
    let mut ring = VecDeque::new();
    let mut contexts = HashMap::new();
    commit(&mut ring, &mut contexts, "ls", None);
    commit(&mut ring, &mut contexts, "cd", None);
    commit(&mut ring, &mut contexts, "ls", None);
    assert_eq!(ring.len(), 2, "the retype promoted, never duplicated");
    assert_eq!(ring.back().map(String::as_str), Some("ls"));
}

#[test]
fn ring_never_records_blank_lines() {
    let mut ring = VecDeque::new();
    let mut contexts = HashMap::new();
    commit(&mut ring, &mut contexts, "", None);
    commit(&mut ring, &mut contexts, " \t ", None);
    assert!(ring.is_empty());
}

#[test]
fn commit_fires_on_the_idle_to_running_transition_with_the_freshest_capture() {
    let mut suggest = adopted();
    // Typing refreshes the capture but records nothing.
    step(
        &Observation {
            before_cursor: "$ git stash",
            cursor_column: 11,
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(
        suggest.ring.back().map(String::as_str),
        Some("git status"),
        "idle typing never commits"
    );
    // Enter: the child takes the foreground, and the freshest
    // capture lands in the ring as the most recent entry.
    step(
        &Observation {
            foreground_child: true,
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(suggest.ring.back().map(String::as_str), Some("git stash"));
}

// --- the anchor ---

#[test]
fn anchor_adopts_at_the_settle_fresh_prompt() {
    let mut suggest = Suggest::new();
    step(
        &Observation {
            before_cursor: "$ ",
            cursor_column: 2,
            fresh_prompt: true,
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(suggest.anchor.as_deref(), Some("$ "));
}

#[test]
fn anchor_re_adopts_after_each_finish_replacing_the_old_one() {
    let mut suggest = Suggest::new();
    // The settle adopts "$ ".
    step(
        &Observation {
            before_cursor: "$ ",
            cursor_column: 2,
            fresh_prompt: true,
            ..obs()
        },
        &mut suggest,
    );
    // A command runs, then finishes under a different prompt:
    // the running→idle diff arms, the fresh-prompt observation
    // adopts, and the old anchor is replaced.
    step(
        &Observation {
            before_cursor: "$ git status",
            cursor_column: 11,
            ..obs()
        },
        &mut suggest,
    );
    step(
        &Observation {
            foreground_child: true,
            ..obs()
        },
        &mut suggest,
    );
    step(
        &Observation {
            before_cursor: "% ",
            cursor_column: 2,
            fresh_prompt: true,
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(suggest.anchor.as_deref(), Some("% "));
    // And the new anchor keys suggestions immediately: ring
    // entries are commands, anchor-less.
    let mut ring = VecDeque::new();
    ring.push_back("echo hi".to_string());
    suggest.ring = ring;
    let shown = step(
        &Observation {
            before_cursor: "% ec",
            cursor_column: 4,
            ..obs()
        },
        &mut suggest,
    )
    .expect("the replaced anchor keys the new prompt");
    assert_eq!(shown.suffix, "ho hi");
}

#[test]
fn anchor_adoption_requires_a_fresh_prompt_observation() {
    // Armed (fresh state) but no fresh-prompt moment: no
    // adoption, so typing stays silent.
    let mut suggest = Suggest::new();
    step(
        &Observation {
            before_cursor: "$ ",
            cursor_column: 2,
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(suggest.anchor, None);
}

#[test]
fn anchor_adoption_requires_the_cursor_at_line_end() {
    // The post-finish update caught a line with text after the
    // cursor: not certainly a bare prompt, so no adoption.
    let mut suggest = Suggest::new();
    step(
        &Observation {
            before_cursor: "$ vi src",
            cursor_column: 8,
            after_cursor_blank: false,
            fresh_prompt: true,
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(suggest.anchor, None);
}

#[test]
fn anchor_adoption_declines_a_non_whitespace_terminated_line() {
    // In-run ruling (build record): a type-ahead user's buffered
    // keystrokes can echo into the same update as the post-finish
    // prompt redraw, leaving a half-typed line that still has the
    // cursor at its end. A line that does not end in whitespace
    // is not certainly a bare prompt — adoption waits rather than
    // key suggestions on the half-typed tail (never a wrong
    // suffix).
    let mut suggest = Suggest::new();
    step(
        &Observation {
            before_cursor: "$ l",
            cursor_column: 3,
            fresh_prompt: true,
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(suggest.anchor, None);
}

// --- the splitter ---

#[test]
fn splitter_takes_leading_spaces_through_the_next_boundary() {
    assert_eq!(split_word(" -la --color"), (" -la", " --color"));
}

#[test]
fn splitter_takes_a_bare_word_and_leaves_the_rest_suggestable() {
    assert_eq!(split_word("src/main.rs -la"), ("src/main.rs", " -la"));
}

#[test]
fn splitter_consumes_a_lone_word_entirely() {
    assert_eq!(split_word(" -la"), (" -la", ""));
}

// --- the tint ---

#[test]
fn ghost_color_is_the_fg_bg_channel_average_never_the_background() {
    let mut colors = Colors::default();
    colors[NamedColor::Foreground as usize] = Some(Rgb {
        r: 200,
        g: 100,
        b: 50,
    });
    colors[NamedColor::Background as usize] = Some(Rgb { r: 0, g: 20, b: 40 });
    let ghost = ghost_color(&colors);
    assert_eq!(ghost.as_rgba(), [100, 60, 45, 255]);
    assert_ne!(ghost, cosmic_text::Color::rgb(0, 20, 40));
}
