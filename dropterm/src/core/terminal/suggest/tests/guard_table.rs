use super::*;
// --- the guard table: each guard alone yields None ---

#[test]
fn guard_config_off_yields_none() {
    let mut suggest = adopted();
    let o = Observation {
        enabled: false,
        ..obs()
    };
    assert_eq!(step(&o, &mut suggest), None);
}

#[test]
fn guard_unfocused_yields_none() {
    let mut suggest = adopted();
    let o = Observation {
        focused: false,
        ..obs()
    };
    assert_eq!(step(&o, &mut suggest), None);
}

#[test]
fn guard_foreground_child_yields_none() {
    let mut suggest = adopted();
    let o = Observation {
        foreground_child: true,
        ..obs()
    };
    assert_eq!(step(&o, &mut suggest), None);
}

#[test]
fn guard_scrolled_back_yields_none() {
    let mut suggest = adopted();
    let o = Observation {
        display_offset: 3,
        ..obs()
    };
    assert_eq!(step(&o, &mut suggest), None);
}

#[test]
fn guard_text_after_the_cursor_yields_none() {
    // The history-recall walk: Up brings a command back with the
    // cursor at line end, Left moves into the line. Fish's rule (and
    // this chain's documented geometry) is that a suggestion exists
    // only at line end; with text after the cursor the ghost would
    // draw at cursor+1 straight over it, and bare Right would accept
    // the suffix into the middle of the recalled line, duplicating
    // it. Nothing shows mid-line.
    let mut suggest = adopted();
    let o = Observation {
        after_cursor_blank: false,
        ..obs()
    };
    assert_eq!(step(&o, &mut suggest), None);
}

#[test]
fn a_prompt_above_the_bottom_row_still_suggests() {
    // The fresh-terminal ruling (hardware trace, 2026-10-24): a new
    // tab's first prompt sits near the TOP of an empty grid — the
    // cursor is nowhere near the bottom row until a screen of output
    // scrolls it there — and the widget draws the ghost at the
    // cursor's own row (cursor-relative, widget.rs), so the
    // bottom-row guard silenced every fresh (and `clear`-ed)
    // terminal for no drawing reason. The chain's real geometry
    // needs are the not-scrolled-back fact (display_offset) and the
    // cursor-at-line-end fact (after_cursor_blank), both checked.
    let mut suggest = adopted();
    let o = Observation {
        cursor_on_bottom_row: false,
        ..obs()
    };
    let shown = step(&o, &mut suggest).expect("a mid-grid prompt suggests");
    assert_eq!(shown.suffix, "t status");
}

#[test]
fn guard_unanchored_yields_none() {
    // A suggest that never adopted: no anchor, so no typed
    // segment can ever be carved out of the line.
    let mut suggest = Suggest::new();
    assert_eq!(step(&obs(), &mut suggest), None);
}

#[test]
fn guard_line_left_the_anchor_yields_none() {
    // The honest degradation for multi-line and right-side
    // prompts (and `read`-style prompts): the line no longer
    // starts with the adopted anchor, so nothing is certain.
    let mut suggest = adopted();
    let o = Observation {
        before_cursor: "root@host:~# gi",
        ..obs()
    };
    assert_eq!(step(&o, &mut suggest), None);
}

#[test]
fn guard_empty_typed_segment_yields_none() {
    let mut suggest = adopted();
    let o = Observation {
        before_cursor: "$ ",
        cursor_column: 2,
        ..obs()
    };
    assert_eq!(step(&o, &mut suggest), None);
}

#[test]
fn guard_no_history_match_yields_none() {
    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("vim notes".to_string());
    suggest.ring = ring;
    assert_eq!(step(&obs(), &mut suggest), None);
}

#[test]
fn guard_empty_suffix_yields_none() {
    // Typed equals the full most-recent entry: there is nothing
    // left to suggest.
    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("gi".to_string());
    suggest.ring = ring;
    assert_eq!(step(&obs(), &mut suggest), None);
}

#[test]
fn a_suffix_crossing_the_line_end_clips_to_fit_with_an_ellipsis() {
    // Five columns remain after the cursor; "t status" needs eight.
    // Fish's exact rule (ghost-fit spec): the display clips to the
    // longest prefix fitting free-minus-two — "t s" at three cells —
    // then the two-cell `…`, and the accept still writes the whole
    // suffix. The old drop rule never survives this test.
    let mut suggest = adopted();
    let o = Observation {
        columns: 10,
        ..obs()
    };
    let shown = step(&o, &mut suggest).expect("a too-wide suffix still shows, clipped");
    assert_eq!(shown.suffix, "t status");
    assert_eq!(shown.visible, "t s…");
}

#[test]
fn below_three_free_columns_nothing_draws_but_the_showing_survives_for_accept() {
    // Two columns remain: below fish's three-column threshold the
    // ghost renders not at all (a cut with no marker is never
    // shipped), yet the showing stays alive — Right still writes the
    // full suffix; the widget skips the empty fill.
    let mut suggest = adopted();
    let o = Observation {
        columns: 7,
        ..obs()
    };
    let shown = step(&o, &mut suggest).expect("the showing survives below the draw threshold");
    assert_eq!(shown.suffix, "t status");
    assert_eq!(shown.visible, "");
    assert_eq!(suggest.take_suffix().as_deref(), Some("t status"));
}

#[test]
fn an_accept_stays_whole_when_only_a_prefix_renders() {
    // The clip is display-only: with the visible part truncated,
    // `take_suffix` still answers the full suffix and the word
    // splitter splits the real one — Right writes everything, and
    // Alt+Right takes a fish-shaped word of what is actually there.
    let mut suggest = adopted();
    let o = Observation {
        columns: 10,
        ..obs()
    };
    let shown = step(&o, &mut suggest).expect("the clipped showing exists");
    assert_eq!(shown.visible, "t s…");
    assert_eq!(suggest.take_suffix().as_deref(), Some("t status"));
    assert_eq!(split_word("t status"), ("t", " status"));
}

#[test]
fn clear_case_yields_the_most_recent_match_suffix() {
    let mut suggest = adopted();
    let showing = step(&obs(), &mut suggest).expect("the clear case shows");
    // "git status" is the most recent match, not "git push".
    assert_eq!(showing.suffix, "t status");
    assert_eq!(showing.source, SuggestionSource::History);
}

#[test]
fn suffix_fit_measures_grid_cells_not_chars() {
    // "中文" is two chars but four cells: it fits four remaining
    // columns whole — and at three the clip's budget is one cell, so
    // the two-cell 中 drops whole rather than half-drawn: the
    // visible is the two-cell `…` alone, and the accept still
    // carries both characters. (In-run ruling: this test's drops
    // case is the third flip beyond the chunk's two — its remaining
    // columns sit at exactly three, where the ruled clip draws the
    // marker instead of nothing.)
    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("echo中文".to_string());
    suggest.ring = ring;
    let typing = Observation {
        before_cursor: "$ echo",
        cursor_column: 6,
        ..obs()
    };
    let fits = Observation {
        columns: 11,
        ..typing
    };
    let clips = Observation {
        columns: 10,
        ..typing
    };
    let whole = step(&fits, &mut suggest).expect("four cells fit four columns");
    assert_eq!(whole.suffix, "中文");
    assert_eq!(
        whole.visible, "中文",
        "an exact fit draws whole, marker-free"
    );
    let clipped = step(&clips, &mut suggest).expect("a too-wide suffix still shows, clipped");
    assert_eq!(clipped.suffix, "中文");
    assert_eq!(clipped.visible, "…");
}

#[test]
fn take_suffix_yields_once_and_clears_the_showing_state() {
    // The accept-once contract: an accept key writes the bytes
    // exactly once; what shows next is re-derived by the next
    // step, never re-read from a stale suffix.
    let mut suggest = adopted();
    let shown = step(&obs(), &mut suggest).expect("the clear case shows");
    assert_eq!(
        suggest.showing().map(|s| s.suffix.as_str()),
        Some("t status")
    );
    assert_eq!(suggest.take_suffix().as_deref(), Some("t status"));
    assert_eq!(suggest.take_suffix(), None, "the suffix is spent");
    assert_eq!(suggest.showing(), None);
    assert_eq!(shown.suffix, "t status");
}
