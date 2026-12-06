use super::*;
// --- the WSL live harness (windows-wsl, task 7) ---
//
// One test under the real Windows PTY: the add-on and the engine
// together inside a distribution, the shell's own marks arriving as
// events. Ignored everywhere WSL is not — the shape windows-tests
// gives its skips — the CI job's plain `cargo test --locked` runs it,
// so no CI line changes. Its red cannot be seen here; its first
// execution is the owner's CI run.

/// The WSL harness's poll helper for the prompt's `A` mark, 30 s —
/// the chunk's deadline for a cold distribution start.
fn poll_until_wsl_prompt(rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::PromptStart = event {
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the prompt start: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// The WSL harness's poll helper for the folder report: the url's
/// path, in the distribution's own Linux form, must root at `/`.
fn poll_until_linux_folder(rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::CurrentDirectory(url) = event {
                let report = ReportedCwd::parse(&url).expect("a report the parser accepts");
                assert!(
                    report.path.starts_with('/'),
                    "the folder report is a Linux path: {what}"
                );
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the folder report: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg_attr(
    not(target_os = "windows"),
    ignore = "windows-tests: windows-wsl's live harness needs WSL and runs on Windows only (task 7)"
)]
#[test]
fn wsl_harness_reports_a_prompt_and_a_linux_folder() {
    use crate::core::config::DropTermConfig;
    use crate::core::spawn::SpawnCommand;
    use alacritty_terminal::tty::Shell as PtyShell;

    // The list read; no distribution installed is the harness's own
    // silence, named for the run's log.
    crate::core::wsl::refresh_list();
    let Some(name) = crate::core::wsl::listed().into_iter().next() else {
        println!("wsl harness: no distribution installed; nothing to spawn");
        return;
    };
    // The distribution's facts name the inner shell; one the add-on
    // does not integrate stops before any spawn.
    let Some(facts) = crate::core::wsl::facts(&name) else {
        println!("wsl harness: {name} answered no facts in time; nothing to spawn");
        return;
    };
    println!("wsl harness: {name}'s inner shell is {:?}", facts.inner);
    if facts.inner == crate::core::wsl::InnerShell::Other {
        println!("wsl harness: {name}'s default shell takes no add-on; stopping before the spawn");
        return;
    }

    // The line through the spawn resolution and the decision, never
    // by hand: the tab's folder rides `--cd`, the PTY gets none.
    let config = DropTermConfig {
        shell: Some(format!("wsl.exe -d {name}")),
        ..DropTermConfig::default()
    };
    let command = SpawnCommand::Shell(config.shell.clone().expect("the configured value"));
    let decision = crate::core::shell_integration::decide_in(
        &command,
        &crate::core::spawn::spawn_parts(&command, &config),
        &config,
        Some(std::path::PathBuf::from("/tmp")),
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    let terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new(
                decision.parts.program,
                decision.parts.trailing,
            )),
            drain_on_exit: true,
            // The production spawn's own field (view.rs's P77 note):
            // the escaper quotes the raw words on Windows.
            #[cfg(target_os = "windows")]
            escape_args: true,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn the WSL harness terminal");

    poll_until_wsl_prompt(&mut rx, "the first prompt's A mark");
    poll_until_linux_folder(&mut rx, "the folder report is the distribution's /tmp");

    drop(terminal);
}

#[test]
fn read_sorted_entries_lists_the_directorys_own_entries_only() {
    // A listing is the directory's own entries, sorted
    // (suggest-overlay spec, SO-1): `./` and `../` are never rows.
    // A token typed `../` reaches its parent through the token's own
    // prefix, never through a listed entry.
    let dir = std::env::temp_dir().join(format!("dropterm-listing-test-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create the listing test dir");
    fs::write(dir.join("a-file"), b"x").expect("seed one entry");
    fs::write(dir.join(".hidden"), b"x").expect("seed a dotfile");
    let entries = read_sorted_entries(&dir);
    assert_eq!(
        entries
            .iter()
            .map(|(name, is_dir)| (name.as_str(), *is_dir))
            .collect::<Vec<_>>(),
        vec![(".hidden", false), ("a-file", false)],
        "the directory's own entries sorted by name, no `.` and no `..`"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_directory_lists_nothing() {
    // The ghost's half of the path rows (suggest-overlay spec, SO-1):
    // `~/..` ghosts nothing over an empty directory, because its
    // listing carries nothing to match the `..`.
    let dir = path_fixture("empty");
    assert!(
        read_sorted_entries(&dir).is_empty(),
        "an empty directory's listing is empty"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_token_ending_in_dotdot_slash_still_lists_the_parent() {
    // `../` typed by hand keeps its listing (suggest-overlay spec,
    // SO-1): the parent is resolved from the token's prefix. Control:
    // the cwd's own entry stays out: the listing is the parent's.
    let base = path_fixture("dotdot");
    fs::write(base.join("main.rs"), b"").expect("fixture file");
    fs::create_dir_all(base.join("sub")).expect("fixture directory");
    fs::write(base.join("sub/inner.rs"), b"").expect("fixture file");
    let cwd = base.join("sub");
    let mut cache = PathListingCache::default();
    let parent = cache
        .listing_for(true, Some("../"), None, Some(&cwd))
        .expect("`../` resolves its parent against the cwd");
    assert!(
        parent.contains(&("main.rs".to_string(), false))
            && parent.contains(&("sub".to_string(), true)),
        "the parent's own entries list"
    );
    assert!(
        !parent.contains(&("inner.rs".to_string(), false)),
        "the cwd's own entry is not the parent's"
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn env_names_are_spawn_truth_never_rewritten_by_set_config() {
    // The env tier's name set (suggest-depth spec, LG4): copied
    // once at construction — the `spawn_path` contract — so a
    // mid-run config pass (a fresh pane_options over a changed
    // environment) cannot repaint what the tab spawned with.
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut options = isolated_options();
    options.spawn_env_names = Arc::from(vec!["SPAWN_TRUTH_NAME".to_string()]);
    let mut terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
            drain_on_exit: true,
            ..Options::default()
        },
        &options,
        &Colors::default(),
    )
    .expect("spawn the spawn-truth test terminal");

    let mut rewritten = isolated_options();
    rewritten.spawn_env_names = Arc::from(vec!["LATER_NAME".to_string()]);
    terminal.set_config(&rewritten, &Colors::default());

    assert_eq!(
        terminal.spawn_env_names.as_ref(),
        ["SPAWN_TRUTH_NAME".to_string()].as_slice(),
        "set_config never rewrites spawn truth"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}

#[test]
fn an_empty_osc_title_report_arrives_as_a_bare_title_event() {
    // The delivery half of the empty-report clear: OSC 0/2 with
    // an empty payload — a TUI's only way to retract a title it
    // set (opencode's Ctrl+C) — reaches the app as
    // `Title("")`, neither swallowed nor turned into
    // `ResetTitle`. The storage policy
    // (`tabs::shell_title_from_report`) is what maps that bare
    // event to the no-report state, so this delivery shape is
    // the contract it stands on.
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, mut rx) = mpsc::unbounded_channel();
    let terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
            drain_on_exit: true,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn a /bin/sh test terminal");

    // One printf, two reports: a set, then the empty clear.
    terminal.input_no_scroll(&b"printf '\\033]0;titled\\007\\033]0;\\007'\r"[..]);
    poll_until_title(&mut rx, "titled", "the set report arrives");
    poll_until_title(&mut rx, "", "the empty clear arrives as a bare Title");
}

#[test]
fn foreground_check_reads_false_without_a_master_handle() {
    // Fail-open pin (criterion 7): no dup'd fd → the check can
    // never trap a tab behind its own confirmation.
    assert!(!foreground_child_running(None, Some(1234)));
}

/// The first owner walk on the collapsed build (2026-11-16): every
/// toggle appended the shell prompt onto its own line — "PS1 PS1
/// PS1" — up to three copies. The suspects were the toggle-shaped
/// resize churn (each show's pane lays out at an intermediate size
/// before the final one), so this pin drives exactly that against a
/// real interactive bash on the engine's own PTY: spawn with a
/// deterministic PS1, wait for the first prompt, then three
/// shrink-grow cycles at the engine's own cell arithmetic, and
/// demand the prompt print exactly once. Bash's own reaction to the
/// churn (readline redraws, SIGWINCH reprints) lands in the grid
/// through the same pty loop the app rides, so a regression here
/// reproduces the walk's symptom headlessly.
#[test]
fn toggle_shaped_resizes_never_reprint_the_bash_prompt() {
    use alacritty_terminal::tty::Shell as PtyShell;
    use std::collections::HashMap;

    let (tx, mut rx) = mpsc::unbounded_channel();
    // Deterministic by construction: a fixed PS1 survives --norc (an
    // inherited PS1 is only replaced when bash's own rc machinery
    // runs), so the marker is stable on every box.
    let mut env = HashMap::new();
    env.insert("PS1".to_string(), "P$ ".to_string());
    let mut terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new(
                "/bin/bash".to_owned(),
                vec!["--norc".to_owned(), "-i".to_owned()],
            )),
            drain_on_exit: true,
            env,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn an interactive bash");

    // The first prompt must land before the churn starts: poll the
    // grid (output arrives through the pty loop's wakeup channel).
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    while !visible_text(&terminal).contains("P$") {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for bash's first prompt; grid so far: {:?}",
            visible_text(&terminal)
        );
        while rx.try_recv().is_ok() {}
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // Three toggle-shaped cycles: the pane's bounds pass through a
    // degenerate intermediate before the final size (the show ramp's
    // own shape), each distinct size landing one engine resize —
    // exactly what a real toggle drives.
    let size = terminal.size();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cell px are positive and far below u32::MAX; ceil keeps a partial cell whole"
    )]
    let (small_w, small_h) = (
        (4.0 * size.cell_width).ceil() as u32,
        (2.0 * size.cell_height).ceil() as u32,
    );
    let (full_w, full_h) = (size.width, size.height);
    let mut pty_writes = Vec::new();
    for _ in 0..3 {
        terminal.resize(small_w, small_h);
        std::thread::sleep(std::time::Duration::from_millis(80));
        terminal.resize(full_w, full_h);
        std::thread::sleep(std::time::Duration::from_millis(180));
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::PtyWrite(text) = event {
                pty_writes.push(text);
            }
        }
    }

    let text = visible_text(&terminal);
    let prompts = text.matches("P$").count();
    assert_eq!(
        prompts, 1,
        "the prompt reprinted across toggle-shaped resizes; grid:\n{text}\npty writes the \
         engine handed bash: {pty_writes:?}"
    );
}

#[test]
fn foreground_check_reads_false_without_a_shell_pid() {
    // Fail-open pin (criterion 7): nothing to compare the
    // foreground pgrp against reads as "no process".
    let master = fs::File::open("/dev/null").expect("open a non-pty fd");
    assert!(!foreground_child_running(Some(&master), None));
}

#[test]
fn foreground_check_reads_false_without_either_input() {
    assert!(!foreground_child_running(None, None));
}

#[test]
fn foreground_check_tracks_a_live_pty_from_idle_to_child_and_back() {
    // The heaviest test in this module — the second in the
    // codebase to construct a real Terminal (a real /bin/sh PTY) —
    // because the point under test is exactly the kernel pty
    // state the dup'd master fd observes: an idle shell holds the
    // foreground itself (criterion 2), a foreground child takes
    // it, and both SIGINT and the shell's own exit hand it back
    // or take it away (detection must agree with the never-gated
    // TermEvent::Exit close).
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
            drain_on_exit: true,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn a /bin/sh test terminal");

    // Idle at the prompt: the shell's own pgrp holds the foreground.
    assert!(!terminal.foreground_child_running());

    // A foreground child (interactive dash job-controls it into
    // its own pgrp) takes the tty's foreground.
    terminal.input_no_scroll(&b"sleep 30\r"[..]);
    poll_until_foreground(&terminal, true, "foreground child takes the foreground");

    // The interrupt's precondition, the one every stage shares
    // ([`a_foreign_image_holds_the_foreground`]): a bare group
    // switch can still be the shell's forked image, and a ^C there
    // is lost at the exec.
    poll_update_until(
        &mut terminal,
        a_foreign_image_holds_the_foreground,
        "the command's own image takes the foreground",
    );

    // SIGINT returns the foreground to the shell.
    terminal.input_no_scroll(&b"\x03"[..]);
    poll_until_foreground(
        &terminal,
        false,
        "SIGINT returns the foreground to the shell",
    );

    // The shell's own exit leaves nothing to confirm.
    terminal.input_no_scroll(&b"exit\r"[..]);
    poll_until_foreground(&terminal, false, "shell exit reads as no process");
}

#[test]
fn grid_floors_the_live_pixel_size_into_cells() {
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
            drain_on_exit: true,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn a /bin/sh test terminal");

    // The constructor sizes the default grid at 80x24 cells.
    assert_eq!(terminal.grid(), (80, 24));

    // Non-whole cells floor: ten columns' worth of pixels plus
    // nine-tenths of a column is still ten columns.
    let cell = terminal.size().cell_width;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "px under a u32 ceiling, far below u32::MAX"
    )]
    let width = (cell * 10.9).ceil() as u32;
    terminal.resize(width, terminal.size().height);
    assert_eq!(terminal.grid().0, 10);

    // The one-cell minimum holds: a zero resize clamps before
    // the floor-division ever sees a sub-cell size.
    terminal.resize(0, 0);
    assert_eq!(terminal.grid(), (1, 1));
}
