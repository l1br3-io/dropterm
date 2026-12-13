use super::*;
// --- the live-prompt gates over the pty harness (rich-input RI-3;
// --- the overlay lane's from suggest-overlay SO-7) ---

#[test]
fn the_options_default_mode_stays_native() {
    // The no-regression ruling, restated at the engine's edge where
    // the routing reads it: default options never open the lane.
    assert_eq!(TerminalOptions::default().input_mode, InputMode::Native);
}

#[test]
fn native_mode_never_opens_the_lane() {
    // The bare-mode pin: with every live-prompt gate passing (a real
    // /bin/sh prompt, focused, at the bottom), `native`'s overlays
    // are still never live — the lane stays dark and keys forward
    // verbatim.
    let mut terminal = autosuggest_terminal();
    drive_to_a_bottom_prompt(&mut terminal);
    poll_update_until(
        &mut terminal,
        |t| suggest::overlays_live(&t.overlay_gates()),
        "a live prompt with every gate passing",
    );
    assert!(!terminal.overlays_live());
}

#[test]
fn rich_mode_is_live_at_a_live_prompt() {
    let mut terminal = rich_terminal();
    drive_to_a_bottom_prompt(&mut terminal);
    poll_update_until(
        &mut terminal,
        Terminal::overlays_live,
        "the overlays to go live",
    );
}

/// The pin's own stage, asserted so the claim below cannot pass on
/// an accident: the screen is unfinished — the cursor sits above the
/// bottom row, exactly where a new tab's first prompt leaves it.
fn assert_cursor_above_the_bottom_row(terminal: &Terminal) {
    let term = terminal.term.lock();
    let grid = term.grid();
    assert_ne!(
        grid.cursor.point.line,
        grid.bottommost_line(),
        "the pin's own stage: an unfinished screen, the cursor off the bottom row"
    );
}

#[test]
fn rich_mode_is_live_at_the_boot_prompt_of_an_unfinished_screen() {
    // The 2026-10-24 fresh-terminal ruling, the overlays' too: a
    // new tab's first prompt sits at the top of an empty screen, and
    // the overlays are live there all the same. The ghost lane
    // dropped its bottom-row requirement for this exact screen, and
    // the gates read the scrollback, never the cursor's row. The
    // shell's own mark speaks first here: an integrated bash reports
    // A for its boot prompt, so no grid-read is involved.
    let mut terminal = rich_terminal();
    terminal.note_prompt_start();
    poll_update_until(
        &mut terminal,
        Terminal::overlays_live,
        "the overlays to go live at the boot prompt",
    );
    assert_cursor_above_the_bottom_row(&terminal);
}

#[test]
fn the_grid_read_makes_the_boot_prompt_of_an_unfinished_screen_live() {
    // The same screen with no mark to speak (the kill switch, a
    // shell without an emitter): the settle path adopts the first
    // prompt as the grid-read's anchor, and that verdict keeps the
    // overlays live where the cursor stands.
    let mut terminal = rich_terminal();
    terminal.arm_spawn_grid_next_resize();
    resize_cols(&mut terminal, 100);
    poll_update_until(
        &mut terminal,
        Terminal::overlays_live,
        "the grid read to make the boot prompt live",
    );
    assert_cursor_above_the_bottom_row(&terminal);
}

#[test]
fn a_scrolled_back_view_still_stands_the_overlays_aside() {
    // The half of the viewport gate that stays: an unfinished screen
    // is owned, a viewport scrolled into its history is not.
    let mut terminal = rich_terminal();
    drive_to_a_bottom_prompt(&mut terminal);
    poll_update_until(&mut terminal, Terminal::overlays_live, "a live prompt");

    terminal.scroll(TerminalScroll::Delta(1));
    assert!(
        !terminal.overlays_live(),
        "a viewport scrolled back stands the overlays aside"
    );

    terminal.scroll(TerminalScroll::Bottom);
    assert!(
        terminal.overlays_live(),
        "back at the bottom the overlays are live again"
    );
}

#[test]
fn an_unknown_prompt_maps_to_unsure_and_a_read_one_to_live() {
    // The engine's prompt-truth mapping (OQ-4): no adopted anchor is
    // Unsure (the pure gates' default-hide pin owns the decision
    // itself); a prompt the grid read adopts is Live. The pre-drive
    // look is deterministic — no update has run, so nothing has been
    // read yet.
    let mut terminal = rich_terminal();
    assert_eq!(
        terminal.overlay_gates().prompt_detection,
        suggest::PromptDetection::Unsure
    );
    drive_to_a_bottom_prompt(&mut terminal);
    poll_update_until(
        &mut terminal,
        |t| t.overlay_gates().prompt_detection == suggest::PromptDetection::Live,
        "the prompt to be read",
    );
}

#[test]
fn the_prompt_zone_starts_unfed_and_the_grid_read_decides() {
    // The integration's inertness before any mark arrives (the
    // fallback pin): a fresh terminal is Unfed, and the gates read
    // exactly today's verdict — the grid-read's Unsure, no anchor
    // adopted, nothing reported.
    let terminal = rich_terminal();
    assert_eq!(terminal.prompt_zone(), PromptZone::Unfed);
    assert_eq!(
        terminal.overlay_gates().prompt_detection,
        suggest::PromptDetection::Unsure
    );
}

#[test]
fn a_prompt_start_mark_flips_the_zone_and_lives_without_a_grid_read() {
    // The integration arm's whole point (the spec's OQ-4 narrowing):
    // one 133;A — the shell's own word, no grid-read at all — and
    // the previously-unsure verdict flips to Live. The terminal
    // never drives to a prompt, so no suggest anchor exists; only
    // the zone can be speaking.
    let mut terminal = rich_terminal();
    assert_eq!(
        terminal.overlay_gates().prompt_detection,
        suggest::PromptDetection::Unsure
    );
    terminal.note_prompt_start();
    assert_eq!(terminal.prompt_zone(), PromptZone::InPrompt);
    assert_eq!(
        terminal.overlay_gates().prompt_detection,
        suggest::PromptDetection::Live
    );
}

#[test]
fn a_command_start_mark_stands_aside_to_the_grid_read() {
    // C means a program runs: the zone stands the integration arm
    // down and the verdict returns to the grid-read's — Unsure
    // without an anchor, byte-identical to today.
    let mut terminal = rich_terminal();
    terminal.note_prompt_start();
    terminal.note_command_start();
    assert_eq!(terminal.prompt_zone(), PromptZone::InCommand);
    assert_eq!(
        terminal.overlay_gates().prompt_detection,
        suggest::PromptDetection::Unsure
    );
}

#[test]
fn a_command_start_after_a_grid_read_leaves_the_read_verdict_standing() {
    // InCommand does not force Unsure either — the arm defers to
    // the grid-read verdict whatever it is (the byte-identical
    // fallback): a grid-read Live stays Live until the marks say
    // otherwise. Driven to a real prompt first, so the anchor
    // stands.
    let mut terminal = rich_terminal();
    drive_to_a_bottom_prompt(&mut terminal);
    assert_eq!(
        terminal.overlay_gates().prompt_detection,
        suggest::PromptDetection::Live
    );
    terminal.note_command_start();
    assert_eq!(
        terminal.overlay_gates().prompt_detection,
        suggest::PromptDetection::Live
    );
}

#[test]
fn a_prompt_exit_mark_flips_nothing() {
    // D is a report, not a transition (the spec's rule): the
    // command finished, and the next A confirms the prompt — the
    // zone keeps InPrompt through the exit report.
    let mut terminal = rich_terminal();
    terminal.note_prompt_start();
    terminal.note_prompt_exit(7);
    assert_eq!(terminal.prompt_zone(), PromptZone::InPrompt);
}

#[test]
fn a_terminal_reset_returns_the_zone_to_unfed() {
    // RIS clears the shell's marks with everything else (the
    // 7501-status discipline): back to Unfed, the grid-read
    // deciding again exactly as at boot.
    let mut terminal = rich_terminal();
    terminal.note_prompt_start();
    terminal.note_terminal_reset();
    assert_eq!(terminal.prompt_zone(), PromptZone::Unfed);
    assert_eq!(
        terminal.overlay_gates().prompt_detection,
        suggest::PromptDetection::Unsure
    );
}

#[test]
fn the_fresh_prompt_latch_stands_across_an_empty_line_and_spends_on_the_first() {
    // The finish edge's own update can land on the empty line a
    // command's output leaves before its prompt, a frame ahead of it
    // (a timing hazard, not the reproduced trigger — that one is the
    // prompt-start mark's, pinned above): the moment stands over
    // that line and is the prompt's own update. It ends there,
    // whatever the prompt is worth — a line that does not qualify
    // spends it all the same, so nothing the user types later can
    // become the anchor.
    let mut latch = PromptLatch::default();
    assert!(!latch.moment("/tmp$ "), "unarmed: no moment");

    latch.arm();
    assert!(
        latch.moment(""),
        "armed, over the empty line before the prompt: the moment stands"
    );
    assert!(latch.moment(""), "and stands while the line stays empty");
    assert!(
        latch.moment("/tmp$ "),
        "the first non-empty line is the moment: the prompt's own update"
    );
    assert!(
        !latch.moment("/tmp$ "),
        "spent: the prompt's later updates are no moment"
    );
    assert!(
        !latch.moment(""),
        "and an empty line after it re-arms nothing"
    );

    latch.arm();
    assert!(
        latch.moment("foo"),
        "a first line that does not qualify is still the moment's end"
    );
    assert!(
        !latch.moment("foo$ "),
        "spent on it: the prompt behind it is no moment"
    );

    latch.arm();
    latch.disarm();
    assert!(
        !latch.moment("/tmp$ "),
        "a spent latch (a child, the command mark, a reset) reads no moment"
    );
}

#[test]
fn the_command_mark_and_the_reset_spend_the_fresh_prompt_latch() {
    // The event surface's hold on the latch: A arms it (the prompt is
    // due), C and RIS spend it (the prompt is over, or the screen is
    // new) — the facts the pure latch's own pin above reads through
    // the notes.
    let mut terminal = rich_terminal();
    assert!(
        !terminal.prompt_latch.armed,
        "a fresh terminal owes nothing until the settle closes"
    );
    terminal.note_prompt_start();
    assert!(terminal.prompt_latch.armed, "A: a prompt is due");
    terminal.note_command_start();
    assert!(!terminal.prompt_latch.armed, "C: the prompt is over");
    terminal.note_prompt_start();
    terminal.note_terminal_reset();
    assert!(!terminal.prompt_latch.armed, "RIS: spent with the marks");
}

#[test]
fn a_foreground_child_stands_the_overlays_aside() {
    let mut terminal = rich_terminal();
    drive_to_a_bottom_prompt(&mut terminal);
    poll_update_until(
        &mut terminal,
        Terminal::overlays_live,
        "a live prompt first",
    );
    terminal.input_no_scroll(&b"sleep 5\n"[..]);
    poll_update_until(
        &mut terminal,
        |t| !t.overlays_live(),
        "the foreground child to take the screen",
    );
}

#[test]
#[cfg(unix)]
fn a_direct_shell_profile_spawn_is_live_in_rich_mode_and_tracks_cwd_changes() {
    use crate::core::config::DropTermConfig;
    use crate::core::spawn::{SpawnCommand, spawn_parts};
    use alacritty_terminal::tty::Shell as PtyShell;

    let config = DropTermConfig {
        shell: Some("/bin/bash".to_owned()),
        ..DropTermConfig::default()
    };
    let parts = spawn_parts(
        &SpawnCommand::Profile {
            name: "Sandbox".to_owned(),
            command: "/bin/bash --norc --noprofile".to_owned(),
            cwd: None,
            env: None,
        },
        &config,
    );

    let start_dir = std::env::temp_dir().join(format!(
        "dropterm-rich-profile-start-{}",
        std::process::id()
    ));
    let next_dir =
        std::env::temp_dir().join(format!("dropterm-rich-profile-next-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&start_dir);
    let _ = std::fs::remove_dir_all(&next_dir);
    std::fs::create_dir_all(&start_dir).expect("start dir");
    std::fs::create_dir_all(&next_dir).expect("next dir");

    let mut env = parts.env;
    env.insert("PS1".to_owned(), "$ ".to_owned());
    let pty_options = Options {
        shell: Some(PtyShell::new(parts.program, parts.trailing)),
        working_directory: Some(start_dir.clone()),
        drain_on_exit: true,
        env,
    };
    let options = TerminalOptions {
        input_mode: InputMode::Rich,
        autosuggestions_enabled: true,
        autosuggestions_menu_enabled: true,
        spawned_program: "/bin/bash".to_owned(),
        ..isolated_options()
    };
    let (tx, _rx) = mpsc::unbounded_channel();
    let mut terminal = Terminal::with_path_stat(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &pty_options,
        &options,
        &Colors::default(),
        None,
    )
    .expect("spawn profile bash terminal");

    drive_to_a_bottom_prompt(&mut terminal);
    poll_update_until(
        &mut terminal,
        |t| !t.foreground_child_running() && t.overlays_live(),
        "a direct shell profile to be idle and live in rich mode",
    );

    let cd_command = format!("cd '{}'\r", next_dir.display());
    terminal.input_no_scroll(cd_command.into_bytes());
    let expected = std::fs::canonicalize(&next_dir).expect("canonical next dir");
    poll_update_until(
        &mut terminal,
        |t| {
            t.working_directory()
                .and_then(|dir| std::fs::canonicalize(dir).ok())
                .as_deref()
                == Some(expected.as_path())
        },
        "the profile shell's working directory to follow cd",
    );

    drop(terminal);
    let _ = std::fs::remove_dir_all(&start_dir);
    let _ = std::fs::remove_dir_all(&next_dir);
}
