use super::*;
// --- the generator runner's spawn contract (suggest-generators) ---

#[test]
fn generator_command_pins_the_spawn_contract() {
    // The contract in full: argv[0] is the absolutely-resolved
    // binary (never an ambient PATH lookup at exec time), the tab's
    // /proc cwd, env_clear with HOME (the spawn-time truth the pty
    // exec inherited) and LANG — pinned to C so git's noise markers
    // are the English bytes the post-filter pins, whatever the
    // desktop locale would have localized them into. Nothing else
    // of DropTerm's environment inherits.
    let command = generator_command(
        GIT_BRANCHES,
        Path::new("/opt/git/bin/git"),
        Path::new("/home/jpt/repo"),
        Some("/home/jpt"),
    );
    assert_eq!(command.get_program(), "/opt/git/bin/git");
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        [
            "--no-optional-locks",
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:short)|%(objectname:short)|%(subject)",
            "refs/heads/",
        ]
    );
    assert_eq!(
        command.get_current_dir(),
        Some(Path::new("/home/jpt/repo")),
        "the tab's /proc cwd is the spawn's working directory"
    );
    let mut env: Vec<String> = command
        .get_envs()
        .map(|(key, value)| {
            format!(
                "{}={}",
                key.to_string_lossy(),
                value.map(|v| v.to_string_lossy()).unwrap_or_default()
            )
        })
        .collect();
    env.sort();
    assert_eq!(
        env,
        vec!["HOME=/home/jpt".to_string(), "LANG=C".to_string()]
    );
}

#[test]
fn generator_command_inherits_nothing_but_its_two_inputs() {
    // env(1) prints the environment it ran with — the scrub's own
    // behavioral proof, beyond the explicitly-set pair: whatever
    // DropTerm's process environment carries (a PATH, a USER, a
    // desktop locale), the spawned generator sees none of it.
    let mut command = generator_command(
        &["env"],
        Path::new("/usr/bin/env"),
        Path::new("/"),
        Some("/home/jpt"),
    );
    let output = command.output().expect("env(1) runs");
    let mut printed: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    printed.sort();
    assert_eq!(
        printed,
        vec!["HOME=/home/jpt".to_string(), "LANG=C".to_string()]
    );
}

#[test]
fn generator_command_without_home_sets_only_lang() {
    // A tab with no spawn-time HOME (the options default): the
    // scrubbed env carries LANG alone — git reads no user config it
    // cannot find, and the spawn stays reproducible.
    let command = generator_command(
        GIT_FILES,
        Path::new("/usr/bin/git"),
        Path::new("/repo"),
        None,
    );
    let env: Vec<String> = command
        .get_envs()
        .map(|(key, _)| key.to_string_lossy().into_owned())
        .collect();
    assert_eq!(env, vec!["LANG".to_string()]);
}

// `mark_executable`'s fixture: Unix's (windows-build, W8); on Windows the catalog
// is empty and no binary resolves.
#[cfg(unix)]
#[test]
fn the_generator_binary_resolves_against_the_spawn_path() {
    // First-hit resolution over the spawn-time snapshot — the
    // catalog walk's own executable check (regular file, exec bit,
    // symlinks followed), never the ambient PATH a mid-session
    // re-export could move. No snapshot or no git anywhere on it is
    // silence.
    let dir = catalog_fixture("gen-binary");
    std::fs::write(dir.join("git"), b"").expect("fixture file");
    mark_executable(&dir.join("git"));
    let path = dir.to_string_lossy().into_owned();
    assert_eq!(
        resolve_generator_binary(Some(&path), "git"),
        Some(dir.join("git")),
        "the first executable hit on the snapshot wins"
    );
    assert_eq!(resolve_generator_binary(None, "git"), None);
    assert_eq!(
        resolve_generator_binary(Some("/nonexistent-anywhere"), "git"),
        None
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// --- the generator runner: deadline + stale-while-revalidate (suggest-generators, Task 3) ---

/// Resolves the test environment's own git — `None` skips the
/// git-backed pins (the chunk's skip-if-no-git marker: the suite
/// stays green where git is absent).
fn test_git() -> Option<std::path::PathBuf> {
    resolve_generator_binary(std::env::var("PATH").ok().as_deref(), "git")
}

/// A git fixture repository: fresh directory, then each setup step
/// run through the test's own environment (setup, not the
/// generator contract).
fn git_fixture(name: &str, setup: &[&str]) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dropterm-generator-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture directory");
    let git = test_git().expect("git present — the skip guard ran");
    for step in setup {
        let status = std::process::Command::new(&git)
            .args(step.split_whitespace())
            .current_dir(&dir)
            .status()
            .expect("fixture git step runs");
        assert!(status.success(), "fixture step failed: {step}");
    }
    dir
}

/// An eligible runner over the test environment's own PATH, waking
/// a drained channel nobody reads.
fn test_runner() -> GeneratorRunner {
    GeneratorRunner::new(
        "/bin/sh",
        std::env::var("PATH").ok().as_deref(),
        None,
        TabId(0),
        mpsc::unbounded_channel().0,
    )
}

/// Polls the runner's cached sets for `dir` until they exist —
/// bounded at 10s (the fetch deadline's own cap plus slack).
fn poll_generator_sets(runner: &GeneratorRunner, dir: &Path) -> GenCached {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(sets) = runner.sets_for(Some(dir)) {
            return sets;
        }
        assert!(Instant::now() < deadline, "generator fetch never landed");
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn a_two_branch_repo_yields_both_names_after_revalidation() {
    let Some(_git) = test_git() else {
        return;
    };
    let dir = git_fixture(
        "branches",
        &[
            "init -b main",
            "-c user.email=t@t -c user.name=t commit --allow-empty -m x",
            "branch feature/x",
        ],
    );
    let runner = test_runner();
    assert!(
        runner.sets_for(Some(&dir)).is_none(),
        "nothing cached before the first trigger"
    );
    let spawns_before = runner.lock_generator_state().spawns;
    runner.revalidate(Some(&dir));
    // The SWR bookkeeping: one worker dispatched per argv (read off
    // the spawn counter — a worker whose fetch lands quickly has
    // already retired its in-flight mark by the time this thread
    // takes the lock), none left in flight when the fetches land.
    {
        let state = runner.lock_generator_state();
        assert_eq!(state.spawns - spawns_before, 3, "one worker per argv");
    }
    poll_generator_sets(&runner, &dir);
    // The three workers land independently: the first cached set can
    // beat the others' retirement (observed as a full-suite flake
    // under load), so the SWR bookkeeping asserts after a bounded
    // drain — the poll's own shape — not at the first landing.
    {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let settled = {
                let state = runner.lock_generator_state();
                state.in_flight.is_empty() && state.cache.len() == 3
            };
            if settled {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "landed workers retire (and cache once per argv)"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
        let state = runner.lock_generator_state();
        assert!(state.in_flight.is_empty(), "landed workers retire");
        assert_eq!(state.cache.len(), 3, "one cache entry per argv");
    }
    // The drain's lesson read end-to-end: the first landing's sets
    // can predate a slow argv worker, so the content asserts read
    // the post-drain cache — the settled whole, never a partial
    // first set.
    let sets = runner
        .sets_for(Some(&dir))
        .expect("the drained cache holds the dir's sets");
    assert!(sets.branches.iter().any(|name| name == "main"));
    assert!(sets.branches.iter().any(|name| name == "feature/x"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_repo_and_a_non_repo_are_silence() {
    let Some(_git) = test_git() else {
        return;
    };
    let empty = git_fixture("empty", &["init -b main"]);
    let runner = test_runner();
    runner.revalidate(Some(&empty));
    let sets = poll_generator_sets(&runner, &empty);
    assert!(
        sets.branches.is_empty() && sets.tags.is_empty() && sets.files.is_empty(),
        "an unborn repo carries no refs, no tags, no changes"
    );
    let plain = catalog_fixture("gen-nonrepo");
    runner.revalidate(Some(&plain));
    let sets = poll_generator_sets(&runner, &plain);
    assert!(
        sets.branches.is_empty() && sets.tags.is_empty() && sets.files.is_empty(),
        "fatal output degrades to the cached empty set — silence"
    );
    let _ = std::fs::remove_dir_all(&empty);
    let _ = std::fs::remove_dir_all(&plain);
}

#[test]
fn a_slow_generator_times_out_to_silence() {
    // The deadline path itself, through the test's own slow argv
    // (never a shipped constant) at a test-shortened 300ms: a 30s
    // sleep dies at the deadline, its output discarded.
    let mut command = std::process::Command::new("sleep");
    command.arg("30");
    assert!(run_under_deadline(command, Duration::from_millis(300)).is_none());
    // And the clean path for contrast: a fast child's stdout rides
    // home whole.
    let mut command = std::process::Command::new("echo");
    command.arg("main|abc|subject");
    assert_eq!(
        run_under_deadline(command, Duration::from_secs(5)).as_deref(),
        Some("main|abc|subject\n")
    );
}

#[test]
fn sets_for_is_the_spawn_free_hot_path() {
    // The update path's read serves stale-instantly and spawns
    // nothing: no in-flight worker, no cache write, no spawn count
    // — the fact the typing path's pin stands on.
    let runner = test_runner();
    let _ = runner.sets_for(Some(Path::new("/")));
    let state = runner.lock_generator_state();
    assert_eq!(state.spawns, 0);
    assert!(state.in_flight.is_empty());
    assert!(state.cache.is_empty());
}

#[test]
fn an_ineligible_tab_never_spawns() {
    // The standing ssh gate, engine-side: a tab spawned as ssh (or
    // any non-shell program) blocks the trigger before any spawn,
    // whatever the cwd would say.
    let runner = GeneratorRunner::new(
        "ssh",
        std::env::var("PATH").ok().as_deref(),
        None,
        TabId(0),
        mpsc::unbounded_channel().0,
    );
    runner.revalidate(Some(Path::new("/")));
    let state = runner.lock_generator_state();
    assert_eq!(state.spawns, 0);
    assert!(state.in_flight.is_empty());
}

#[test]
fn a_tab_without_git_on_its_spawn_path_never_spawns() {
    // No resolvable binary is the runner's own silence: the spawn
    // PATH carried no git, so no trigger ever forks.
    let runner = GeneratorRunner::new(
        "/bin/sh",
        Some("/nonexistent-generator-path"),
        None,
        TabId(0),
        mpsc::unbounded_channel().0,
    );
    runner.revalidate(Some(Path::new("/")));
    let state = runner.lock_generator_state();
    assert_eq!(state.spawns, 0);
    assert!(state.in_flight.is_empty());
}

/// One live terminal spawned inside `dir` with git resolvable on
/// its spawn PATH — the engine-level generator harness: construction
/// pre-warms, updates serve from cache, typing must spawn nothing.
/// The `PS1`-pinned prompt harness (`autosuggest_terminal`'s ruling)
/// keeps the shell settle deterministic on every unix.
fn generator_terminal(dir: &Path) -> Terminal {
    use alacritty_terminal::tty::Shell as PtyShell;
    use std::collections::HashMap;

    let (tx, _rx) = mpsc::unbounded_channel();
    Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
            working_directory: Some(dir.to_path_buf()),
            drain_on_exit: true,
            env: HashMap::from([("PS1".to_string(), "$ ".to_string())]),
            // The Windows shell's arguments escape by the C runtime's
            // rules (windows-boot's Amendment 1, P77); the field is
            // Windows-only.
            #[cfg(target_os = "windows")]
            escape_args: true,
        },
        &TerminalOptions {
            spawned_program: "/bin/sh".to_owned(),
            spawn_path: std::env::var("PATH").ok(),
            ..isolated_options()
        },
        &Colors::default(),
    )
    .expect("spawn a generator test terminal")
}

/// Waits until the construction pre-warm has fully landed — no
/// worker in flight, all three argv cached — bounded at 10s.
fn wait_for_generator_prewarm(terminal: &Terminal) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        // The guard drops before the sleep — held across it, the
        // poller starves the very workers it waits on (Linux's
        // mutex is not fair).
        let (done, spawns) = {
            let state = terminal.generator.lock_generator_state();
            (
                state.in_flight.is_empty() && state.cache.len() == 3,
                state.spawns,
            )
        };
        if done {
            return spawns;
        }
        assert!(Instant::now() < deadline, "pre-warm never landed");
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn plain_typing_never_spawns_a_generator() {
    // The hot path's own pin (the standing rule: spawns never on
    // plain typing): the construction pre-warm lands its three, and
    // keystrokes driven through full updates spawn nothing more.
    let Some(_git) = test_git() else {
        return;
    };
    let dir = git_fixture(
        "typing",
        &[
            "init -b main",
            "-c user.email=t@t -c user.name=t commit --allow-empty -m x",
            "branch feature/x",
        ],
    );
    let mut terminal = generator_terminal(&dir);
    let prewarm_spawns = wait_for_generator_prewarm(&terminal);
    assert_eq!(prewarm_spawns, 3, "one spawn per argv at eligibility onset");
    for key in [b"g", b"i", b"t", b" ", b"c", b"h"] {
        terminal.input_no_scroll(key);
        terminal.update();
        std::thread::sleep(Duration::from_millis(10));
    }
    let state = terminal.generator.lock_generator_state();
    assert_eq!(
        state.spawns, prewarm_spawns,
        "plain typing drove updates and spawned nothing"
    );
    terminal.input_no_scroll(&b"\x03"[..]);
    terminal.input_no_scroll(&b"exit\r"[..]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn menu_open_revalidates_the_generator_cache() {
    // The menu's open moment is the ruled trigger: with the pre-warm
    // landed and no worker in flight, a Ctrl+Space open re-fires all
    // three argv — stale served in the rows it collects, the fresh
    // sets landing for the updates that follow.
    let Some(_git) = test_git() else {
        return;
    };
    let dir = git_fixture(
        "menu-open",
        &[
            "init -b main",
            "-c user.email=t@t -c user.name=t commit --allow-empty -m x",
            "branch feature/x",
        ],
    );
    let mut terminal = generator_terminal(&dir);
    let prewarm_spawns = wait_for_generator_prewarm(&terminal);
    terminal.update();
    let _ = terminal.menu_open();
    let state = terminal.generator.lock_generator_state();
    assert_eq!(
        state.spawns,
        prewarm_spawns + 3,
        "the menu's open revalidates every argv for the tab's cwd"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
    let _ = std::fs::remove_dir_all(&dir);
}
