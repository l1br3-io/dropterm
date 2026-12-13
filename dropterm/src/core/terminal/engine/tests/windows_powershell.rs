use super::*;
// --- the PowerShell live harness (windows-powershell, P35) ---
//
// One test under the real Windows PTY: the add-on and the engine
// together, the shell's own marks arriving as events. Ignored on
// Linux with its reason, the shape windows-tests gives its skips —
// the CI job's plain `cargo test --locked` runs it, so no CI line
// changes. Its red cannot be seen here; its first execution is the
// owner's CI run.

/// The harness's poll helper for the prompt's `A` mark, 60 s
/// deadline — a cold PowerShell start on CI is slow. The `PromptExit`
/// a cold start's first `133;D` emits before the first prompt is
/// skipped, never asserted.
fn poll_until_prompt_start(rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_mins(1);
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

/// The harness's poll helper for the folder report: the url's path,
/// in Windows form, must name the working folder.
fn poll_until_cwd_is(rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>, want: &Path, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_mins(1);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::CurrentDirectory(url) = event {
                let report = ReportedCwd::parse(&url).expect("a report the parser accepts");
                assert_eq!(
                    ReportedCwd::windows_form(&report.path),
                    want.to_string_lossy().as_ref(),
                    "{what}"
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

/// The harness's poll helper for the command's `C` mark.
fn poll_until_command_start(rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_mins(1);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::CommandStart = event {
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the command start: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// The harness's poll helper for the finished command's `D` mark and
/// its code.
fn poll_until_prompt_exit(rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>, want: u32, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_mins(1);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::PromptExit(code) = event {
                assert_eq!(code, want, "{what}");
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the prompt exit {want}: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg_attr(
    not(target_os = "windows"),
    ignore = "windows-tests: windows-powershell's live harness runs on Windows only (P35)"
)]
#[test]
fn powershell_reports_its_marks_under_the_windows_pty() {
    use crate::core::shell_integration::{Injection, decide_against_seat, materialize_into};
    use crate::core::spawn::{SpawnCommand, SpawnParts};
    use alacritty_terminal::tty::Shell as PtyShell;
    use std::collections::HashMap;

    // The temp seat: the scripts stand here and nowhere else — never
    // the user's own seat.
    let seat = std::env::temp_dir().join(format!("dropterm-ps1-harness-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&seat);
    std::fs::create_dir_all(&seat).expect("the temp seat dir");
    materialize_into(&seat);

    // The shell line through the decision, never by hand: the plain
    // spawn of the name every Windows has.
    let command = SpawnCommand::Shell("powershell.exe".to_owned());
    let parts = SpawnParts {
        program: "powershell.exe".to_owned(),
        trailing: Vec::new(),
        profile_id: None,
        env: HashMap::new(),
        wrapped: false,
    };
    let Injection::Injected(integrated) = decide_against_seat(&command, &parts, &seat) else {
        panic!("a plain PowerShell spawn integrates");
    };

    // The working folder: the report must name it, in Windows form.
    let cwd = std::env::temp_dir().join(format!("dropterm-ps1-harness-cwd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cwd);
    std::fs::create_dir_all(&cwd).expect("the temp working dir");

    let (tx, mut rx) = mpsc::unbounded_channel();
    let terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new(integrated.program, integrated.trailing)),
            working_directory: Some(cwd.clone()),
            drain_on_exit: true,
            // The production spawn's own field (view.rs's P77 note):
            // the escaper quotes the raw dot-source word on Windows.
            #[cfg(target_os = "windows")]
            escape_args: true,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn the PowerShell harness terminal");

    poll_until_prompt_start(&mut rx, "the first prompt's A mark");
    poll_until_cwd_is(&mut rx, &cwd, "the folder report names the temp folder");
    terminal.input_no_scroll(&b"echo hi\r"[..]);
    poll_until_command_start(&mut rx, "the command's C mark");
    poll_until_prompt_exit(&mut rx, 0, "echo exits clean");

    drop(terminal);
    let _ = std::fs::remove_dir_all(&seat);
    let _ = std::fs::remove_dir_all(&cwd);
}

// --- the PowerShell zone and folder rules (windows-powershell) ---
//
// Two pure rules, pinned here so their pins run on Linux; the
// Windows arms of `foreground_child_running` and `working_directory`
// read them (P39, P40, P44). The method-level proof is the
// cfg(windows) pin that follows — CI's first run is its green of
// record.

#[test]
fn in_command_is_the_only_running_zone() {
    // "A command is running" on Windows is the prompt zone
    // (windows-powershell, P39): `InCommand` alone. `InPrompt` and
    // the unfed shell never read as running (P12).
    assert!(zone_is_running(PromptZone::InCommand));
    assert!(!zone_is_running(PromptZone::InPrompt));
    assert!(!zone_is_running(PromptZone::Unfed));
}

#[test]
fn a_drive_report_takes_its_windows_form_and_every_other_path_stays() {
    // The folder is the report, in Windows form (windows-powershell,
    // P44): a `/X:` head loses its slash and gains backslashes; a
    // Linux path, a slash without the colon, and the empty path are
    // returned as they are.
    assert_eq!(ReportedCwd::windows_form("/C:/Users/x"), r"C:\Users\x");
    assert_eq!(ReportedCwd::windows_form("/c:/Users/a b"), r"c:\Users\a b");
    assert_eq!(ReportedCwd::windows_form("/home/u"), "/home/u");
    assert_eq!(ReportedCwd::windows_form("/C/x"), "/C/x");
    assert_eq!(ReportedCwd::windows_form(""), "");
}

/// A PowerShell terminal for the Windows-arms pin — the same shape
/// as [`latch_terminal`], the shell every Windows has.
#[cfg(target_os = "windows")]
fn powershell_zone_terminal() -> Terminal {
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, _rx) = mpsc::unbounded_channel();
    Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("powershell.exe".to_owned(), Vec::new())),
            drain_on_exit: true,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn a PowerShell zone test terminal")
}

#[cfg(target_os = "windows")]
#[test]
fn the_windows_arms_read_the_zone_and_the_report() {
    // The method-level proof, on Windows only (windows-powershell,
    // P39/P40): after `note_command_start` the terminal reads
    // running, after `note_prompt_start` it does not; a fed drive
    // report answers `working_directory` in Windows form; a fresh
    // terminal reads `None`.
    let mut terminal = powershell_zone_terminal();
    terminal.note_command_start();
    assert!(
        terminal.foreground_child_running(),
        "InCommand reads as running"
    );
    terminal.note_prompt_start();
    assert!(
        !terminal.foreground_child_running(),
        "InPrompt reads as not running"
    );
    terminal.note_current_directory("file://HOST/C:/Users/x");
    assert_eq!(
        terminal.working_directory(),
        Some(PathBuf::from(r"C:\Users\x"))
    );
    let fresh = powershell_zone_terminal();
    assert_eq!(fresh.working_directory(), None);
}

/// A `/bin/sh` terminal for the OSC 7 seat pins — the same shape as
/// [`latch_terminal`]: the report dies with the terminal that owns
/// it, so a respawn starts clean by construction.
fn cwd_report_terminal() -> Terminal {
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, _rx) = mpsc::unbounded_channel();
    Terminal::new(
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
    .expect("spawn a /bin/sh cwd-report test terminal")
}

#[test]
fn a_fresh_terminal_carries_no_reported_cwd() {
    // Respawned/restored tabs start clean by construction — the
    // report dies with the terminal that owns it.
    let terminal = cwd_report_terminal();
    assert_eq!(terminal.reported_cwd(), None);
}

#[test]
fn a_valid_report_lands_parsed_into_host_and_path() {
    let mut terminal = cwd_report_terminal();
    terminal.note_current_directory("file://workstation/home/u");
    let report = terminal.reported_cwd().expect("the report stands");
    assert_eq!(report.host.as_deref(), Some("workstation"));
    assert_eq!(report.path, "/home/u");
}

#[test]
fn an_empty_host_report_reads_as_local() {
    let mut terminal = cwd_report_terminal();
    terminal.note_current_directory("file:///home/u");
    let report = terminal.reported_cwd().expect("the report stands");
    assert_eq!(report.host, None);
    assert_eq!(report.path, "/home/u");
}

#[test]
fn percent_escapes_decode_in_the_path() {
    let mut terminal = cwd_report_terminal();
    terminal.note_current_directory("file://h/home/a%20b%2Fc");
    let report = terminal.reported_cwd().expect("the report stands");
    assert_eq!(report.path, "/home/a b/c");
}

#[test]
fn a_malformed_report_never_replaces_a_standing_one() {
    // Each malformed shape is ignored whole — a mangled report never
    // replaces a live truth.
    let mut terminal = cwd_report_terminal();
    terminal.note_current_directory("file://h/home");
    for url in ["gopher://h/x", "file://h/%zz", "file://h", ""] {
        terminal.note_current_directory(url);
        let report = terminal
            .reported_cwd()
            .expect("the standing report survives");
        assert_eq!(report.path, "/home", "url {url:?} must not disturb it");
    }
}

#[test]
fn a_newer_report_replaces_the_standing_one() {
    let mut terminal = cwd_report_terminal();
    terminal.note_current_directory("file://h/one");
    terminal.note_current_directory("file://h/two");
    let report = terminal.reported_cwd().expect("the newer report stands");
    assert_eq!(report.path, "/two");
}

#[test]
fn reported_cwd_parse_rejects_malformed_urls() {
    let overlong = format!("file://h/{}", "a".repeat(4096));
    for url in [
        "",
        "file://",
        "file://h",
        "https://h/p",
        "file://h/%2",
        "file://h/%zz",
        // A `+` sign is not a hex digit, whatever from_str_radix
        // says — escapes are exactly two hex digits.
        "file://h/%+f",
        // An escape re-admitting a control character is a payload
        // lying about being text — rejected whole.
        "file://h/a%1Bb",
        // A bidirectional override is not a path character.
        "file://h/\u{202E}evil",
        // Past the payload cap — rejected whole, never truncated.
        overlong.as_str(),
    ] {
        assert_eq!(
            ReportedCwd::parse(url),
            None,
            "url {url:?} must be rejected"
        );
    }
}

/// Spawn a `/bin/sh` terminal for the OSC 9;4 progress-report
/// pins, with its event receiver — the `cwd_report_terminal`
/// shape (a real PTY: the delivery and handoff facts need the
/// real event loop, so the channel must reach the caller).
fn progress_report_terminal() -> (Terminal, mpsc::UnboundedReceiver<(TabId, Event)>) {
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, rx) = mpsc::unbounded_channel();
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
    .expect("spawn a /bin/sh progress-report test terminal");
    (terminal, rx)
}

/// Poll the tagged-event channel until the next `ProgressReport`
/// event arrives — skipping the wakeups that share the stream —
/// and pin its payload.
fn poll_until_progress(
    rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>,
    want: (u8, Option<u8>),
    what: &str,
) {
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::ProgressReport(state, value) = event {
                assert_eq!((state, value), want, "{what}");
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for progress {want:?}: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_fresh_terminal_carries_no_progress_report() {
    // Respawned/restored tabs start clean by construction — the
    // report dies with the terminal that owns it, deadline and all.
    let (terminal, _rx) = progress_report_terminal();
    assert_eq!(terminal.reported_progress(), None);
    assert_eq!(terminal.progress_decay_deadline(), None);
}

#[test]
fn progress_state_zero_clears_a_standing_report() {
    // The protocol's own invalidation (osc94-progress spec): state
    // 0 removes the report — a value riding it changes nothing —
    // and with it the decay deadline.
    let (mut terminal, _rx) = progress_report_terminal();
    terminal.note_progress_report(1, Some(42));
    assert_eq!(
        terminal.reported_progress().map(|r| (r.state, r.value)),
        Some((ProgressState::InProgress, Some(42)))
    );
    assert!(terminal.progress_decay_deadline().is_some());
    terminal.note_progress_report(0, None);
    assert_eq!(terminal.reported_progress(), None);
    assert_eq!(terminal.progress_decay_deadline(), None);
    // The clear is whole: a value on a state-0 report clears too.
    terminal.note_progress_report(2, Some(7));
    terminal.note_progress_report(0, Some(50));
    assert_eq!(terminal.reported_progress(), None);
}

#[test]
fn an_omitted_progress_value_keeps_the_standing_one() {
    // The protocol's leave-unchanged rule (osc94-progress spec): a
    // report may omit its value — states 2–4 do — and the standing
    // one survives the state change; with no value ever standing,
    // omitted stays absent.
    let (mut terminal, _rx) = progress_report_terminal();
    terminal.note_progress_report(1, Some(42));
    terminal.note_progress_report(2, None);
    assert_eq!(
        terminal.reported_progress().map(|r| (r.state, r.value)),
        Some((ProgressState::Error, Some(42)))
    );
    terminal.note_progress_report(4, None);
    assert_eq!(
        terminal.reported_progress().map(|r| (r.state, r.value)),
        Some((ProgressState::Paused, Some(42)))
    );
    terminal.note_progress_report(0, None);
    terminal.note_progress_report(3, None);
    assert_eq!(
        terminal.reported_progress().map(|r| (r.state, r.value)),
        Some((ProgressState::Indeterminate, None))
    );
}

#[test]
fn a_progress_report_expires_fifteen_seconds_after_its_last_refresh() {
    // The decay death (osc94-progress spec): Ghostty's hardcoded
    // ~15 s window, inherited by the record's rule — anchored at
    // the last refresh, so a refreshed report's clock restarts and
    // a dead reporter's last number cannot linger.
    let t0 = Instant::now();
    let standing = ReportedProgress::apply(None, 1, Some(42), t0).expect("the report stands");
    assert!(!standing.expired(t0 + Duration::from_secs(14)));
    assert!(standing.expired(t0 + Duration::from_secs(15)));
    // A refresh re-anchors the window.
    let refreshed = ReportedProgress::apply(Some(standing), 1, None, t0 + Duration::from_secs(10))
        .expect("the report still stands");
    assert!(!refreshed.expired(t0 + Duration::from_secs(24)));
    assert!(refreshed.expired(t0 + Duration::from_secs(25)));
}

#[test]
fn an_osc94_report_arrives_as_a_progress_report_event() {
    // The delivery half of the seat (osc94-progress spec): a
    // shell-emitted OSC 9;4 reaches the app as
    // `ProgressReport(state, value)` through the same tagged
    // stream the title rides — the fork arm's end-to-end pin on
    // the pinned revs, both the full and the omitted-value form.
    let (terminal, mut rx) = progress_report_terminal();

    terminal.input_no_scroll(&b"printf '\\033]9;4;1;42\\007\\033]9;4;3\\007'\r"[..]);
    poll_until_progress(&mut rx, (1, Some(42)), "the valued report arrives");
    poll_until_progress(&mut rx, (3, None), "the omitted-value report arrives");
}

#[test]
fn the_foreground_handoff_clears_a_standing_progress_report() {
    // The local edge (osc94-progress spec): the command that owned
    // the report finished — update()'s finish edge, the one the
    // timer already rides, clears the fact. The test stands in for
    // the app arm (event → engine note), then runs one real
    // foreground job that reports mid-run and exits: the handoff's
    // own update retires the number.
    let (mut terminal, mut rx) = progress_report_terminal();

    // One compound foreground job: report, then hold the
    // foreground long enough to witness it.
    terminal.input_no_scroll(&b"(printf '\\033]9;4;1;42\\007'; sleep 1)\r"[..]);
    poll_until_progress(&mut rx, (1, Some(42)), "the report arrives mid-command");
    terminal.note_progress_report(1, Some(42));

    // Witness the running state: the widget's draw is update()'s
    // driver in production (the duration tick wakes it for silent
    // runners — nothing else does), so the test stands in for the
    // render loop — one update while the job holds the foreground
    // records the state the finish edge needs, the timer's own
    // both-edges honesty rule.
    poll_until_foreground(&terminal, true, "the job takes the foreground");
    terminal.update();
    assert_eq!(
        terminal.reported_progress().map(|r| r.value),
        Some(Some(42)),
        "the report stands while its command owns the foreground"
    );

    // The job exits; one update after the handoff retires the
    // number — the prompt redraw's damage drives this update in
    // production.
    poll_until_foreground(&terminal, false, "the job hands the foreground back");
    terminal.update();
    assert_eq!(
        terminal.reported_progress(),
        None,
        "the handoff clears the standing report"
    );
}

/// Poll the tagged-event channel until the next `ProgramStatus`
/// event arrives — skipping the wakeups that share the stream — and
/// pin its payload.
fn poll_until_program_status(
    rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>,
    want: &str,
    what: &str,
) {
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::ProgramStatus(body) = event {
                assert_eq!(body, want, "{what}");
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for program status {want:?}: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_fresh_terminal_carries_no_program_status() {
    // Respawned/restored tabs start clean by construction — the
    // record dies with the terminal that owns it (osc7501-status
    // spec).
    let (terminal, _rx) = progress_report_terminal();
    assert_eq!(terminal.program_status(), None);
}

#[test]
fn program_status_pairs_parse_by_the_protocol_rules() {
    // The grammar (osc7501-status spec, the protocol's own rules):
    // pairs split on `:`, unknown keys ignored (the protocol's
    // extension path — `app`, `kind`, `title`, and `msg` ride it as
    // consumed-by-nothing), malformed pairs skipped, a repeated key's
    // last value winning.
    let standing = ProgramStatus {
        state: ProgramState::Done,
        progress: None,
    };
    // Unknown keys and ignored-by-design keys change nothing.
    assert_eq!(
        ProgramStatus::apply(
            Some(standing),
            "state=blocked:kind=permission:app=cargo:title=Rm9v:msg=YmFy:future=x"
        ),
        Some(ProgramStatus {
            state: ProgramState::Blocked,
            progress: None
        })
    );
    // Malformed pairs (no `=`) are skipped; the rest still parses.
    assert_eq!(
        ProgramStatus::apply(Some(standing), "state=working:progress=40:malformed"),
        Some(ProgramStatus {
            state: ProgramState::Working,
            progress: Some(40)
        })
    );
    // A repeated key's last value wins — state and progress alike.
    assert_eq!(
        ProgramStatus::apply(
            Some(standing),
            "state=working:state=error:progress=40:progress=70"
        ),
        Some(ProgramStatus {
            state: ProgramState::Error,
            progress: Some(70)
        })
    );
    // Each report replaces its record completely: an omitted progress
    // vanishes (no inheritance — the protocol's replace rule).
    assert_eq!(
        ProgramStatus::apply(
            Some(ProgramStatus {
                state: ProgramState::Working,
                progress: Some(40)
            }),
            "state=idle"
        ),
        Some(ProgramStatus {
            state: ProgramState::Idle,
            progress: None
        })
    );
    // A progress outside 0–100, or not an integer, is treated as
    // absent — the kind precedent for unrecognized values.
    assert_eq!(
        ProgramStatus::apply(Some(standing), "state=working:progress=101"),
        Some(ProgramStatus {
            state: ProgramState::Working,
            progress: None
        })
    );
    assert_eq!(
        ProgramStatus::apply(Some(standing), "state=working:progress=half"),
        Some(ProgramStatus {
            state: ProgramState::Working,
            progress: None
        })
    );
    assert_eq!(
        ProgramStatus::apply(Some(standing), "state=blocked:progress=100"),
        Some(ProgramStatus {
            state: ProgramState::Blocked,
            progress: Some(100)
        })
    );
}

#[test]
fn a_report_without_a_state_or_with_an_unrecognized_one_discards_whole() {
    // `state` is the protocol's one required key and an unrecognized
    // value discards the whole report — either way the standing
    // record is untouched (a mangled report never disturbs a live
    // truth).
    let standing = ProgramStatus {
        state: ProgramState::Done,
        progress: None,
    };
    assert_eq!(
        ProgramStatus::apply(Some(standing), "progress=40"),
        Some(standing)
    );
    assert_eq!(
        ProgramStatus::apply(Some(standing), "state=working:state=bogus"),
        Some(standing)
    );
    assert_eq!(
        ProgramStatus::apply(Some(standing), "state=bogus:state=working"),
        Some(standing)
    );
    // An over-long body rejects whole — the REPORTED_CWD_MAX
    // precedent, fail toward rejection.
    let long = format!("state=working:future={}", "x".repeat(5000));
    assert_eq!(ProgramStatus::apply(Some(standing), &long), Some(standing));
}

#[test]
fn id_records_are_not_the_band_s_narrator() {
    // Root-only (osc7501-status spec, OQ-2's locked default): one
    // disc, one name seat, the program's own summary — an id'd
    // report is a child record and is ignored whole, including an
    // id'd `clear` (it addresses the child, not the root).
    let standing = ProgramStatus {
        state: ProgramState::Working,
        progress: Some(40),
    };
    assert_eq!(
        ProgramStatus::apply(Some(standing), "id=us-east:state=blocked:progress=10"),
        Some(standing)
    );
    assert_eq!(
        ProgramStatus::apply(Some(standing), "state=clear:id=us-east"),
        Some(standing)
    );
    // The root `clear` removes the standing record — with anything
    // riding it.
    assert_eq!(ProgramStatus::apply(Some(standing), "state=clear"), None);
    assert_eq!(
        ProgramStatus::apply(Some(standing), "state=clear:progress=50"),
        None
    );
    // A `clear` for nothing standing stays nothing.
    assert_eq!(ProgramStatus::apply(None, "state=clear"), None);
}

#[test]
fn an_osc7501_report_arrives_as_a_program_status_event() {
    // The delivery half of the seat (osc7501-status spec): a
    // program-emitted OSC 7501 reaches the app as
    // `ProgramStatus(body)` through the same tagged stream — the
    // fork arm's end-to-end pin on the pinned revs, the body
    // verbatim.
    let (terminal, mut rx) = progress_report_terminal();

    terminal.input_no_scroll(&b"printf '\\033]7501;state=working:progress=40\\007'\r"[..]);
    poll_until_program_status(&mut rx, "state=working:progress=40", "the report arrives");
}

#[test]
fn the_foreground_handoff_drops_working_and_blocked_only() {
    // The local edge (osc7501-status spec): the program ended —
    // DropTerm watches it happen — so its `working`/`blocked`
    // reports die with it; `done` and `error` persist (their own
    // honest channels narrate finishes, and the protocol says they
    // survive). Three short jobs: a working report dies at the first
    // handoff, a blocked one at the second, a done one survives the
    // third.
    let (mut terminal, mut rx) = progress_report_terminal();

    // Job one: report `working` mid-run, then finish.
    terminal
        .input_no_scroll(&b"(printf '\\033]7501;state=working:progress=40\\007'; sleep 1)\r"[..]);
    poll_until_program_status(
        &mut rx,
        "state=working:progress=40",
        "the working report arrives",
    );
    terminal.note_program_status("state=working:progress=40");
    poll_until_foreground(&terminal, true, "job one takes the foreground");
    terminal.update();
    assert_eq!(
        terminal.program_status().map(|status| status.state),
        Some(ProgramState::Working),
        "the report stands while its program owns the foreground"
    );
    poll_until_foreground(&terminal, false, "job one hands the foreground back");
    terminal.update();
    assert_eq!(
        terminal.program_status(),
        None,
        "the handoff drops the working report"
    );

    // Job two: stand a blocked report (the program is waiting on the
    // user), run an unrelated job, and the handoff drops it too.
    terminal.note_program_status("state=blocked:kind=permission");
    assert_eq!(
        terminal.program_status().map(|status| status.state),
        Some(ProgramState::Blocked)
    );
    terminal.input_no_scroll(&b"sleep 1\r"[..]);
    poll_until_foreground(&terminal, true, "job two takes the foreground");
    terminal.update();
    poll_until_foreground(&terminal, false, "job two hands the foreground back");
    terminal.update();
    assert_eq!(
        terminal.program_status(),
        None,
        "the handoff drops the blocked report"
    );

    // Job three: a done report survives the handoff — finishes are
    // narrated by their own channels, and the record persists until
    // replaced, cleared, or respawned.
    terminal.note_program_status("state=done");
    terminal.input_no_scroll(&b"sleep 1\r"[..]);
    poll_until_foreground(&terminal, true, "job three takes the foreground");
    terminal.update();
    poll_until_foreground(&terminal, false, "job three hands the foreground back");
    terminal.update();
    assert_eq!(
        terminal.program_status().map(|status| status.state),
        Some(ProgramState::Done),
        "the done report persists through the handoff"
    );
}

#[test]
fn an_ris_arrives_as_a_full_reset_event_and_clears_the_record() {
    // RIS (osc7501-status spec, the protocol's MUST): a full reset
    // removes every record — the fork's FullReset event carries the
    // edge (sanctioned 2026-11-06), and the seat clears even the
    // persistent `done` on it. DECSTR and every other reset-shaped
    // sequence does not route through the fork's arm.
    let (mut terminal, mut rx) = progress_report_terminal();

    terminal.note_program_status("state=done");
    assert_eq!(
        terminal.program_status().map(|status| status.state),
        Some(ProgramState::Done)
    );

    terminal.input_no_scroll(&b"printf '\\033c'\r"[..]);
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if matches!(event, Event::FullReset) {
                terminal.note_terminal_reset();
                assert_eq!(
                    terminal.program_status(),
                    None,
                    "the full reset clears even the persistent record"
                );
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the RIS event"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_multibyte_escape_decodes_into_the_path() {
    let mut terminal = cwd_report_terminal();
    terminal.note_current_directory("file://h/home/%E4%BD%A0");
    let report = terminal
        .reported_cwd()
        .expect("the multibyte decode stands");
    assert_eq!(report.path, "/home/你");
}

#[test]
fn a_non_utf8_decode_rejects_without_disturbing_the_standing_report() {
    // `%FF` decodes to a byte sequence that is not UTF-8 — the
    // report rejects whole (the spec-named branch; fails toward
    // rejection).
    let mut terminal = cwd_report_terminal();
    terminal.note_current_directory("file://h/one");
    terminal.note_current_directory("file://h/%FF");
    let report = terminal
        .reported_cwd()
        .expect("the standing report survives");
    assert_eq!(report.path, "/one");
}

#[test]
fn a_root_path_report_stands() {
    let mut terminal = cwd_report_terminal();
    terminal.note_current_directory("file://h/");
    let report = terminal.reported_cwd().expect("the root is a path");
    assert_eq!(report.host.as_deref(), Some("h"));
    assert_eq!(report.path, "/");
}

#[test]
fn an_empty_host_report_never_names_a_remote_host() {
    let report = ReportedCwd::parse("file:///home/u").expect("parses");
    assert!(!report.names_remote_host(None));
    assert!(!report.names_remote_host(Some("laptop")));
}

#[test]
fn a_report_naming_our_host_is_local_case_insensitively() {
    let report = ReportedCwd::parse("file://Laptop/home/u").expect("parses");
    assert!(!report.names_remote_host(Some("laptop")));
}

#[test]
fn a_report_naming_another_host_is_remote() {
    let report = ReportedCwd::parse("file://workstation/home/u").expect("parses");
    assert!(report.names_remote_host(Some("laptop")));
    // No local name to compare against: a named host is taken at
    // its word.
    assert!(report.names_remote_host(None));
}

// ===== Inline images (iterm-images spec) =====

/// A synthetic size for the pure resolver pins: 8×16 px cells in an
/// 800×480 session — every expected value below is exact arithmetic
/// on those numbers.
fn resolver_size() -> Size {
    Size {
        width: 800,
        height: 480,
        cell_width: 8.0,
        cell_height: 16.0,
    }
}

#[test]
fn size_unit_parses_every_documented_form() {
    use super::SizeUnit;

    assert_eq!(SizeUnit::parse(b"12"), Some(SizeUnit::Cells(12)));
    assert_eq!(SizeUnit::parse(b"12px"), Some(SizeUnit::Pixels(12)));
    assert_eq!(SizeUnit::parse(b"50%"), Some(SizeUnit::Percent(50)));
    assert_eq!(SizeUnit::parse(b"auto"), Some(SizeUnit::Auto));
    assert_eq!(SizeUnit::parse(b"AUTO"), Some(SizeUnit::Auto));
    // Malformed values read as absent, never a panic.
    assert_eq!(SizeUnit::parse(b"garbage"), None);
    assert_eq!(SizeUnit::parse(b"-3"), None);
    assert_eq!(SizeUnit::parse(b""), None);
}

#[test]
fn args_parse_the_placement_grammar_and_ignore_the_rest() {
    let (args, payload) = super::parse_image_args(&[
        b"File=inline=1".to_vec(),
        b"size=428".to_vec(),
        b"name=aGk=".to_vec(),
        b"width=2px".to_vec(),
        b"unknown=zzz".to_vec(),
    ]);

    assert!(args.inline);
    assert!(args.preserve_aspect);
    assert_eq!(args.width, Some(super::SizeUnit::Pixels(2)));
    assert_eq!(args.height, None);
    assert_eq!(payload, None, "no colon on the wire, no payload");
}

#[test]
fn legacy_payload_splits_at_the_first_colon() {
    let (args, payload) = super::parse_image_args(&[
        b"File=inline=1".to_vec(),
        b"name=aGk=:cGF5bG9hZA==".to_vec(),
    ]);

    assert!(args.inline);
    assert_eq!(payload, Some(b"cGF5bG9hZA==".to_vec()));
}

#[test]
fn preserve_aspect_zero_parses_as_off() {
    // The chunked header reaches the parser already split by vte —
    // each arg its own slice.
    let (args, _) = super::parse_image_args(&[
        b"MultipartFile=inline=1".to_vec(),
        b"preserveAspectRatio=0".to_vec(),
    ]);
    assert!(args.inline);
    assert!(!args.preserve_aspect);
}

#[test]
fn resolver_auto_auto_leaves_the_image_inherent() {
    let args = super::ImageArgs::default();
    assert_eq!(
        super::resolve_placement(&args, (64.0, 32.0), &resolver_size()),
        (8, 2)
    );
}

#[test]
fn resolver_cells_unit_scales_the_other_axis_along() {
    let args = super::ImageArgs {
        width: Some(super::SizeUnit::Cells(4)),
        ..Default::default()
    };
    // 4 cells = 32px; the 64px-wide image halves, carrying its 32px
    // height to 16px = exactly one row.
    assert_eq!(
        super::resolve_placement(&args, (64.0, 32.0), &resolver_size()),
        (4, 1)
    );
}

#[test]
fn resolver_pixels_unit_resolves_through_the_cell_size() {
    let args = super::ImageArgs {
        height: Some(super::SizeUnit::Pixels(64)),
        ..Default::default()
    };
    // 64px tall = 4 rows; the 32px-tall image doubles, its width to
    // 128px = 16 cols.
    assert_eq!(
        super::resolve_placement(&args, (64.0, 32.0), &resolver_size()),
        (16, 4)
    );
}

#[test]
fn resolver_percent_unit_resolves_against_the_session() {
    let args = super::ImageArgs {
        width: Some(super::SizeUnit::Percent(25)),
        ..Default::default()
    };
    // 25% of 800px = 200px wide; scale 200/64 = 3.125, height 100px =
    // 6.25 rows -> 6.
    assert_eq!(
        super::resolve_placement(&args, (64.0, 32.0), &resolver_size()),
        (25, 6)
    );
}

#[test]
fn resolver_both_given_fits_within_preserving_aspect() {
    let args = super::ImageArgs {
        width: Some(super::SizeUnit::Cells(10)),
        height: Some(super::SizeUnit::Cells(2)),
        ..Default::default()
    };
    // Box 80x32px; height binds (scale 1.0 vs width's 1.25).
    assert_eq!(
        super::resolve_placement(&args, (64.0, 32.0), &resolver_size()),
        (8, 2)
    );
}

#[test]
fn resolver_zero_aspect_honors_both_axes_exactly() {
    let args = super::ImageArgs {
        width: Some(super::SizeUnit::Cells(10)),
        height: Some(super::SizeUnit::Cells(2)),
        preserve_aspect: false,
        ..Default::default()
    };
    assert_eq!(
        super::resolve_placement(&args, (64.0, 32.0), &resolver_size()),
        (10, 2)
    );
}

#[test]
fn resolver_never_returns_zero_cells() {
    let args = super::ImageArgs::default();
    assert_eq!(
        super::resolve_placement(&args, (1.0, 1.0), &resolver_size()),
        (1, 1)
    );
}

#[test]
fn image_caps_are_the_documented_defaults() {
    assert_eq!(super::IMAGE_PAYLOAD_CAP, 32 * 1024 * 1024);
    assert_eq!(super::IMAGE_MAX_DIMENSION, 8192);
    assert_eq!(super::IMAGE_MAX_ALLOC, 64 * 1024 * 1024);
    assert_eq!(super::IMAGE_STORE_BUDGET, 320 * 1024 * 1024);
}

#[test]
fn legacy_single_shot_places_diced_cells_and_stores_pixels() {
    let mut terminal = image_terminal();
    let wire = b64(&png_bytes(8, 8));
    let mut name = b"name=aGk=".to_vec();
    name.push(b':');
    name.extend_from_slice(&wire);
    let params = vec![
        b"File=inline=1".to_vec(),
        b"width=4".to_vec(),
        b"height=4".to_vec(),
        // The live grid's cell shape is font-measured, so the pin
        // forces exact cells; aspect pins live on the pure resolver.
        b"preserveAspectRatio=0".to_vec(),
        name,
    ];

    terminal.note_inline_image(&params);

    // The placement is diced across exactly the requested cells.
    for line in 0..4 {
        for col in 0..4 {
            assert_eq!(
                cell_image(&terminal, line, col),
                Some(1),
                "cell ({line},{col})"
            );
        }
    }
    assert_eq!(cell_image(&terminal, 4, 0), None, "the line below is fresh");
    // The cursor landed below the placement.
    assert_eq!(
        terminal.term.lock().grid().cursor.point.line.0,
        4,
        "cursor below the placement"
    );
    // The store holds the decoded pixels.
    let store = terminal.images.lock().unwrap();
    assert_eq!(store.get(1).map(image::RgbaImage::dimensions), Some((8, 8)));
}

#[test]
fn chunked_session_accumulates_parts_until_the_end() {
    let mut terminal = image_terminal();
    let wire = b64(&png_bytes(8, 8));
    // Split at a 4-character base64 boundary so each part decodes
    // standalone, exactly like imgcat's chunks.
    let split = (wire.len() / 2) & !3;
    let (head, tail) = wire.split_at(split);

    let header = vec![
        b"MultipartFile=inline=1".to_vec(),
        b"width=2".to_vec(),
        b"height=2".to_vec(),
        b"preserveAspectRatio=0".to_vec(),
    ];
    terminal.note_inline_image(&header);
    terminal.note_inline_image(&[
        format!("FilePart={}", std::str::from_utf8(head).unwrap()).into_bytes()
    ]);
    terminal.note_inline_image(&[
        format!("FilePart={}", std::str::from_utf8(tail).unwrap()).into_bytes()
    ]);
    terminal.note_inline_image(&[b"FileEnd".to_vec()]);

    for line in 0..2 {
        for col in 0..2 {
            assert_eq!(
                cell_image(&terminal, line, col),
                Some(1),
                "cell ({line},{col})"
            );
        }
    }
    assert_eq!(
        terminal
            .images
            .lock()
            .unwrap()
            .get(1)
            .map(image::RgbaImage::dimensions),
        Some((8, 8))
    );
}
