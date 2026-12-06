use super::*;
// --- the ssh stand-in's getter (status-remote spec) ---
//
// The live pins ride the same foreground harness as the comm read:
// a real /bin/sh PTY whose foreground the dup'd master observes.
// The getter's own gate is the pin — only the `ssh` comm reaches a
// cmdline read — so the positive path renames a copy of sleep into
// an `ssh`-comm'd foreground without any network.

#[test]
fn ssh_destination_reads_none_without_inputs() {
    // The fail-open shape, mirrored from the name read: missing
    // inputs read as "nothing to stand in" — the local path stands.
    assert_eq!(foreground_ssh_destination(None, Some(1234)), None);
    let master = fs::File::open("/dev/null").expect("open a non-pty fd");
    assert_eq!(foreground_ssh_destination(Some(&master), None), None);
}

#[test]
fn a_non_ssh_foreground_comm_yields_no_destination() {
    // The getter's gate (status-remote criterion 3): a live
    // non-ssh foreground — here `sleep`, the harness's own child —
    // never reaches the cmdline read, and an idle shell has no
    // foreground to read at all.
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, _rx) = mpsc::unbounded_channel();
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

    assert_eq!(terminal.ssh_destination(), None);

    terminal.input_no_scroll(&b"sleep 30\r"[..]);
    poll_until_process_name(&terminal, Some("sleep"), "the child's comm names it");
    assert_eq!(
        terminal.ssh_destination(),
        None,
        "a non-ssh comm never reads cmdline"
    );

    terminal.input_no_scroll(&b"\x03"[..]);
    poll_until_process_name(
        &terminal,
        None,
        "SIGINT returns the foreground to the shell",
    );
    assert_eq!(terminal.ssh_destination(), None);
}

#[test]
fn a_live_ssh_comm_reads_its_cmdline_destination() {
    // The positive path: a foreground process whose kernel comm is
    // `ssh` — a copy of sleep renamed, so the name is the kernel's
    // own, no network — reaches the cmdline read, and the pure
    // parser's token stands in. argv ["<path>/ssh", "30"] yields
    // the operand "30".
    use alacritty_terminal::tty::Shell as PtyShell;

    let dir = std::env::temp_dir().join(format!("dropterm-ssh-pin-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("make the pin's temp dir");
    let ssh = dir.join("ssh");
    fs::copy("/bin/sleep", &ssh).expect("copy sleep as an ssh-named binary");
    // arm64 macOS kills a relocated copy of a platform binary at
    // exec (signature validation), so the fixture re-signs its copy
    // ad-hoc — the only OS where a copied binary needs it; the
    // kernel still names the process by its path, which is the
    // fixture's whole point.
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("codesign")
            .args(["--force", "--sign", "-"])
            .arg(&ssh)
            .status()
            .expect("run codesign on the copy");
        assert!(status.success(), "ad-hoc re-sign the ssh copy");
    }

    let (tx, _rx) = mpsc::unbounded_channel();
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

    let launch = format!("{} 30\r", ssh.display());
    terminal.input_no_scroll(launch.into_bytes());
    poll_until_ssh_destination(&terminal, Some("30"), "the ssh comm's argv token stands in");

    terminal.input_no_scroll(&b"\x03"[..]);
    poll_until_process_name(
        &terminal,
        None,
        "SIGINT returns the foreground to the shell",
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
    poll_until_process_name(&terminal, None, "shell exit reads as no process");
    fs::remove_dir_all(&dir).expect("clean the pin's temp dir");
}

/// Poll a live terminal's ssh stand-in until it reads `want`,
/// bounded at 10s (the foreground harness's own flake guard).
fn poll_until_ssh_destination(terminal: &Terminal, want: Option<&str>, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if terminal.ssh_destination().as_deref() == want {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the destination to read {want:?}: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

// The macOS read arms' own-process fixtures (mp-2): the same-user
// scope libproc allows is exactly this — the test binary's own pid,
// readable by construction.
#[cfg(target_os = "macos")]
#[test]
fn the_macos_name_read_names_the_own_process() {
    let pid = i32::try_from(std::process::id()).expect("the own pid fits c_int");
    let name = super::read_comm(pid).expect("the own process is readable");
    assert!(
        name.starts_with("dropterm"),
        "the test binary's pidpath basename: {name}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn the_macos_argv_read_returns_the_own_process_argv() {
    let pid = i32::try_from(std::process::id()).expect("the own pid fits c_int");
    let argv = super::read_cmdline_argv(pid).expect("the own process is readable");
    let argv0 = argv.first().expect("argc > 0 keeps argv[0]");
    assert!(
        argv0.contains("dropterm"),
        "the test binary's own argv[0]: {argv0}"
    );
}

#[test]
fn the_live_cwd_read_follows_a_cd() {
    // The suggest engine's live-cwd feed (path-suggest spec): the
    // shell's own working directory read from the kernel's per-pid
    // truth — `/proc/<pid>/cwd` on Linux, `PROC_PIDVNODEPATHINFO` on
    // macOS — follows a cd within the poll bound.
    let dir = std::env::temp_dir().join(format!("dropterm-cwd-pin-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("make the pin's temp dir");
    // macOS's temp dir is a symlink (/var → /private/var): the
    // kernel's cwd truth is the resolved path, so the pin cds to the
    // canonical form — the one both OSes report.
    let dir = dir.canonicalize().expect("canonicalize the pin's dir");
    let mut terminal = autosuggest_terminal();
    let go = format!("cd {}\r", dir.display());
    terminal.input_no_scroll(go.into_bytes());
    poll_update_until(
        &mut terminal,
        |t| t.working_directory() == Some(dir.clone()),
        "the live cwd follows the cd",
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
    let _ = fs::remove_dir_all(&dir);
}
