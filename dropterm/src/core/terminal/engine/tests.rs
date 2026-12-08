// SPDX-License-Identifier: GPL-3.0-only

//! The engine's unit pins — the foreground-check harness (live-PTY), the
//! grid flooring, the spawn-grid settle, and the autosuggest live
//! pins (the `foreground_check` precedent).

use super::*;

use crate::core::terminal::PlainHost;

/// Terminal options with an isolated history store (suggest-depth
/// spec, OQ-2): the state-seat path points at a never-existing temp
/// file unique to this call, so no test reads the real seat's
/// history and no committed test typing ever writes it — the suites
/// stay hermetic whatever the owner's `DropTerm` has been running.
fn isolated_options() -> TerminalOptions {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    TerminalOptions {
        history_state_path: Some(std::env::temp_dir().join(format!(
            "dropterm-history-test-{}-{seq}.ron",
            std::process::id()
        ))),
        ..TerminalOptions::default()
    }
}

#[test]
fn tagged_event_proxy_stamps_events_with_tab_id() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let proxy = TaggedEventProxy {
        tab_id: TabId(7),
        tx,
    };

    proxy.send_event(Event::Wakeup);

    let (tab_id, event) = rx.try_recv().expect("tagged event should arrive");
    assert_eq!(tab_id, TabId(7));
    assert!(matches!(event, Event::Wakeup));
}

/// Poll the tagged-event channel until the next `Title` event
/// arrives — skipping the wakeups and redraw requests that
/// share the stream — and pin its payload.
fn poll_until_title(rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>, want: &str, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::Title(title) = event {
                assert_eq!(title, want, "{what}");
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for title {want:?}: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Poll the tagged-event channel until the next `CurrentDirectory`
/// event arrives — skipping the wakeups that share the stream — and
/// pin its payload.
fn poll_until_cwd(rx: &mut mpsc::UnboundedReceiver<(TabId, Event)>, want: &str, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        while let Ok((_, event)) = rx.try_recv() {
            if let Event::CurrentDirectory(url) = event {
                assert_eq!(url, want, "{what}");
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for cwd {want:?}: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn an_osc7_report_arrives_as_a_current_directory_event() {
    // The delivery half of the seat (osc7-cwd spec): a shell-emitted
    // OSC 7 reaches the app as `CurrentDirectory(url)` through the
    // same tagged stream the title rides — the fork arm's
    // end-to-end pin on the pinned revs.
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
    .expect("spawn a /bin/sh cwd test terminal");

    terminal.input_no_scroll(&b"printf '\\033]7;file://workstation/home\\007'\r"[..]);
    poll_until_cwd(
        &mut rx,
        "file://workstation/home",
        "the OSC 7 report arrives",
    );
}

// --- the history seed's one-time read (history-seed) ---

#[test]
fn the_history_seed_reads_the_shells_default_file_under_home() {
    let home = catalog_fixture("histfile");
    std::fs::write(home.join(".bash_history"), "old\n#1234\ngit status\n")
        .expect("fixture history");
    assert_eq!(
        shell_history_seed("bash", Some(home.to_string_lossy().as_ref())),
        ["old".to_string(), "git status".to_string()],
        "the default location under HOME, parsed by the shell's format"
    );
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_history_seed_silences_on_unknown_shell_no_home_or_missing_file() {
    // Never a guess: a shell without a standard history file, no
    // HOME to join onto, or a file that does not read — all empty.
    let home = catalog_fixture("histfile-silent");
    assert!(shell_history_seed("ssh", Some(home.to_string_lossy().as_ref())).is_empty());
    assert!(shell_history_seed("bash", None).is_empty());
    assert!(
        shell_history_seed("bash", Some(home.join("absent").to_string_lossy().as_ref())).is_empty()
    );
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_powershell_history_file_is_never_read_under_home() {
    // The PSReadLine file lives under %APPDATA% on Windows
    // (windows-powershell, P42), never under the spawn-time HOME: a
    // PowerShell 7 file standing under HOME seeds nothing, here and
    // on every non-Windows system.
    let home = catalog_fixture("ps-histfile");
    let ps7 = home.join("Microsoft/PowerShell/PSReadLine");
    std::fs::create_dir_all(&ps7).expect("fixture PSReadLine dir");
    std::fs::write(
        ps7.join("ConsoleHost_history.txt"),
        "Get-Date\nGet-Location\n",
    )
    .expect("fixture history");
    assert!(
        shell_history_seed("pwsh.exe", Some(home.to_string_lossy().as_ref())).is_empty(),
        "the PowerShell file is not a HOME file"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// Whether an image other than the shell's own holds the tty
/// foreground: a process group other than the shell's leads it, and
/// its kernel comm differs from the shell's. The group switch alone
/// is not this. An interactive shell's parent hands the foreground
/// over right after `fork`, while the forked child still runs the
/// shell's image under the shell's SIGINT handler. A `^C` landing in
/// that window is lost at the `exec`, and the command then runs to
/// its own end past every poll bound (measured 2026-12-01 on macOS,
/// `/bin/sh` forking `sleep`: 22% of the `^C`s written at the
/// switch's instant were lost on an idle machine, against 0 of 200
/// written after the exec; the suite's parallel load widens the
/// window, and its stages lost 5 of 800 under four-way load). The
/// comm flips with the `exec` itself, so this reading is exactly
/// "the command's image, and nothing earlier, receives the
/// interrupt".
///
/// Both names are read, never spelled. The kernel names a process
/// by its resolved executable: `/bin/sh` is a launcher that execs
/// `/bin/bash` on macOS (Linux's `comm` says `sh`), and a
/// multiply-linked executable goes by whichever link was looked up
/// last, system-wide (a running `grep` reads `egrep` once that name
/// is exec'd). Comparing the leader against the shell's own reading
/// is immune to both; matching a spelled program name is not.
fn a_foreign_image_holds_the_foreground(terminal: &Terminal) -> bool {
    let Some(leader) = terminal.foreground_process_name() else {
        return false;
    };
    let shell_image = terminal
        .shell_pid
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(super::read_comm);
    shell_image.is_some_and(|shell_image| shell_image != leader)
}

/// The dash-family's terminal: /bin/sh with `PS1='$ '` pinned
/// through the environment — dash and mac's bash-as-sh honor an
/// inherited PS1 equally, so the family's `$ `-prompt pins hold
/// byte-identically on every unix (the PS1-harness ruling,
/// macos-process's testing amendment).
fn autosuggest_terminal() -> Terminal {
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
            drain_on_exit: true,
            env: HashMap::from([("PS1".to_string(), "$ ".to_string())]),
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn a /bin/sh test terminal")
}

/// Base64-encode wire bytes.
fn b64(data: &[u8]) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .encode(data)
        .into_bytes()
}

/// The buffer's last line text — where the echoed prompt line
/// lands.
fn bottom_line_text(terminal: &Terminal) -> String {
    terminal.with_buffer(|buffer| {
        buffer
            .lines
            .last()
            .map(|line| line.text().to_string())
            .unwrap_or_default()
    })
}

/// A fresh fixture directory under the temp root, unique per name —
/// the listing-cache fixture convention, std-only.
fn catalog_fixture(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("dropterm-catalog-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture directory");
    dir
}

/// The image id standing behind the cell at the given grid point, if
/// one was placed.
fn cell_image(terminal: &Terminal, line: i32, col: usize) -> Option<u64> {
    let term = terminal.term.lock();
    term.grid()[alacritty_terminal::index::Line(line)][alacritty_terminal::index::Column(col)]
        .image()
        .map(|cell| cell.image)
}

/// Clear the typed line back to the bare prompt (the tty's kill
/// character), its echo landed.
fn clear_the_line(terminal: &mut Terminal) {
    terminal.input_no_scroll(&b"\x15"[..]);
    poll_update_until(
        terminal,
        |t| prompt_line(t).trim_end() == "$",
        "the shell clears the line",
    );
}

/// Scroll the harness to a real prompt at the grid's foot — the
/// recording pin's own recipe: the settle path anchors the prompt
/// (arm the close, land the settling resize), then a scrolling
/// command pushes it to the bottom row. The drive is the pins that
/// read the bottom line (the recording, the anchor) — ownership
/// alone no longer needs it, see the unfinished-screen pins below.
fn drive_to_a_bottom_prompt(terminal: &mut Terminal) {
    terminal.arm_spawn_grid_next_resize();
    resize_cols(terminal, 100);
    poll_update_until(
        terminal,
        |t| t.suggest.anchored(),
        "the settle prompt anchors",
    );
    terminal.input_no_scroll(&b"seq 1 40\r"[..]);
    poll_update_until(
        terminal,
        |t| {
            bottom_line_text(t)
                .trim_start_matches('\u{2066}')
                .starts_with('$')
        },
        "the prompt lands on the bottom row",
    );
}

/// A test terminal whose pty never writes (the
/// `progress_report_terminal` precedent, but `/bin/cat` instead of
/// `/bin/sh`): the image pins assert exact cell coordinates, and an
/// interactive shell's prompt would have moved the cursor before the
/// placement — a silent pty keeps the grid pristine.
fn image_terminal() -> Terminal {
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, _rx) = mpsc::unbounded_channel();
    Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/cat".to_owned(), Vec::new())),
            drain_on_exit: true,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn a /bin/cat inline-image test terminal")
}

/// Marks `path` executable (0755) — `fs::write` creates 0644, and
/// the catalog walks only executables.
// The execute bit, a file mode, is a Unix notion (windows-build, W8).
#[cfg(unix)]
fn mark_executable(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("fixture exec bit");
}

/// Type `line` at the prompt, its echo landed, and ask the opener.
fn opener_over(terminal: &mut Terminal, line: &str) -> bool {
    type_at_prompt(terminal, line);
    terminal.menu_open()
}

/// An overlay-lane terminal: rich mode with the popup as given.
fn overlay_terminal(menu_auto: bool) -> Terminal {
    lane_terminal(InputMode::Rich, menu_auto)
}

/// A fresh fixture directory under the temp root, unique per name —
/// the spawn.rs fixture convention, std-only.
fn path_fixture(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dropterm-path-cache-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture directory");
    dir
}

/// A small solid-color PNG of the given dimensions, as wire bytes.
fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(width, height, image::Rgba([200, 60, 60, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("encode the test png");
    bytes.into_inner()
}

/// Poll a live terminal's foreground check until it reads `want`,
/// bounded at 10s (the chunk's flake guard).
fn poll_until_foreground(terminal: &Terminal, want: bool, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if terminal.foreground_child_running() == want {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for detection to read {want}: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Poll a live terminal's process name until it reads `want`,
/// bounded at 10s (the bool check's own flake guard).
fn poll_until_process_name(terminal: &Terminal, want: Option<&str>, what: &str) {
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if terminal.foreground_process_name().as_deref() == want {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the name to read {want:?}: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Drive `update()` until `want` holds — the echo and settle
/// races bounded at 10s (the `foreground_check` flake guard). Every
/// look is a full engine update, exactly the cadence the app's
/// Wakeup loop produces.
fn poll_update_until<F>(terminal: &mut Terminal, want: F, what: &str)
where
    F: Fn(&Terminal) -> bool,
{
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        terminal.update();
        if want(terminal) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the autosuggest state: {what} (the screen's last line reads {:?}; the suggestion reads {:?})",
            bottom_line_text(terminal).trim_end(),
            terminal.suggestion()
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// The bottom line's text without the shaper's isolator and the
/// grid's padding.
fn prompt_line(terminal: &Terminal) -> String {
    bottom_line_text(terminal)
        .trim_start_matches('\u{2066}')
        .trim_end()
        .to_string()
}

/// The recording recipe's tail (the recording pin's own): type a
/// command, let the echo land, run it, and SIGINT back to the
/// prompt — the run commits into the history the suggest state
/// carries.
fn record_command(terminal: &mut Terminal, command: &str) {
    terminal.input_no_scroll(command.as_bytes().to_vec());
    poll_update_until(
        terminal,
        |t| bottom_line_text(t).contains(command),
        "the typed line echoes",
    );
    run_and_interrupt_back_to_the_prompt(terminal);
    // The recipe's product is the ring entry, and the callers'
    // collects read the ring: read the entry back (2026-12-04, the
    // `a_tab_fill` pins red twice in a row while the recipe's own
    // polls were green). [`run_and_interrupt_back_to_the_prompt`]
    // holds the engine's witness before the `^C`, so the commit
    // stands by the prompt's return and this poll is the read-back.
    // It began as the repair, and as the repair it only renamed the
    // miss: a run that never committed waited here to the bound
    // (2026-12-05).
    poll_update_until(
        terminal,
        |t| t.suggest.has_committed(command),
        "the run commits into the history ring",
    );
}

/// Resize to exactly `cols` cells wide, keeping the current
/// height — the whole-cell multiple the floor division lands on.
fn resize_cols(terminal: &mut Terminal, cols: u32) {
    let cell = terminal.size().cell_width;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "test col counts and their px products are far below both u32::MAX and f32's mantissa"
    )]
    let width = (cell * cols as f32).ceil() as u32;
    let height = terminal.size().height;
    terminal.resize(width, height);
}

/// A rich-mode terminal over the same hermetic /bin/sh harness: the
/// mode truth rides the options, and the auto-pop lane stands armed
/// for the echo-handoff pin.
fn rich_terminal() -> Terminal {
    rich_terminal_over(|_options| {})
}

/// A rich-mode terminal whose options `tune` may shape (spawn truth
/// included: it is read once at construction), over the real path
/// worker.
fn rich_terminal_over(tune: impl FnOnce(&mut TerminalOptions)) -> Terminal {
    rich_terminal_over_stat(tune, Some(Arc::new(Path::exists))).0
}

/// [`rich_terminal_over`] over a chosen existence read, the path
/// worker's (path-links spec, criterion 3): `None` builds no worker.
/// The tagged event channel's receiver comes back too, since an answer
/// that confirms announces itself there.
fn rich_terminal_over_stat(
    tune: impl FnOnce(&mut TerminalOptions),
    stat: Option<PathStat>,
) -> (Terminal, mpsc::UnboundedReceiver<(TabId, Event)>) {
    use alacritty_terminal::tty::Shell as PtyShell;
    use std::collections::HashMap;
    let (tx, rx) = mpsc::unbounded_channel();
    let mut options = TerminalOptions {
        input_mode: InputMode::Rich,
        autosuggestions_menu_auto: true,
        ..isolated_options()
    };
    tune(&mut options);
    let terminal = Terminal::with_path_stat(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
            drain_on_exit: true,
            // The PS1 harness (the macos-process amendment): the
            // overlay pins read `$`-shaped prompts, and only a shell
            // honoring an inherited PS1 prints one everywhere — mac's
            // bash-as-sh defaults to `sh-3.2$`, dash to `$ `.
            env: HashMap::from([("PS1".to_string(), "$ ".to_string())]),
            ..Options::default()
        },
        &options,
        &Colors::default(),
        stat,
    )
    .expect("spawn a rich-mode /bin/sh test terminal");
    (terminal, rx)
}

/// [`rich_terminal_over_stat`] over `/bin/cat` instead of `/bin/sh`
/// (the [`image_terminal`] silent-pty precedent): the path-link pins
/// clear and write exact grid bytes through `feed_term` and never type
/// into a shell, so an interactive shell's startup `$ ` prompt could
/// land right after the fixture's last token (`/etc/hosts$ ` instead
/// of `/etc/hosts`). `/bin/cat` never writes a byte while keeping a
/// live child pid and inherited cwd for `working_directory()`.
fn silent_rich_terminal_over_stat(
    tune: impl FnOnce(&mut TerminalOptions),
    stat: Option<PathStat>,
) -> (Terminal, mpsc::UnboundedReceiver<(TabId, Event)>) {
    use alacritty_terminal::tty::Shell as PtyShell;
    let (tx, rx) = mpsc::unbounded_channel();
    let mut options = TerminalOptions {
        input_mode: InputMode::Rich,
        autosuggestions_menu_auto: true,
        ..isolated_options()
    };
    tune(&mut options);
    let terminal = Terminal::with_path_stat(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/cat".to_owned(), Vec::new())),
            drain_on_exit: true,
            ..Options::default()
        },
        &options,
        &Colors::default(),
        stat,
    )
    .expect("spawn a silent rich-mode /bin/cat test terminal");
    (terminal, rx)
}

/// The showing menu's row labels.
fn row_labels(terminal: &Terminal) -> Vec<String> {
    terminal
        .menu_rows()
        .iter()
        .map(|row| row.label.clone())
        .collect()
}

/// Enter on the typed line, then [`sigint_back_to_the_prompt`] behind
/// its two preconditions: the command's own image leads the foreground
/// ([`a_foreign_image_holds_the_foreground`]), and an update of the
/// engine's own has read the child running ([`Terminal::command_live`]).
/// One call, so no caller can send the interrupt without the Enter
/// that precedes it.
///
/// The second holds the run's commit, and every caller reads the ring
/// after this. The ring takes the typed line at the idle→running edge
/// inside `update`, so a run no update ever saw running is never
/// recorded. The look alone never vouched for it: it reads the kernel
/// after the update it rode, and that update's own read sits at its
/// top, right after the Enter's write and before the shell's fork. An
/// idle machine showed that order 120 of 120 (the one update before
/// the `^C` read `false`; the look read `true` a moment later): the
/// interrupt always went out against a ring not yet written, and the
/// commit fell to the next update's read racing the kill chain (`^C`
/// → SIGINT → the child gone → the shell's group back in front). Four
/// cores under twice their load lost 8 of 300 of this recipe's runs
/// (2026-12-05), and CI lost six of the family over three days
/// (12-03 to -05), every one the first read of the ring after this.
/// A poll for the entry after the `^C` only renamed the miss a
/// timeout.
///
/// The child holds the foreground until the `^C` below, so the update
/// that reads it running is a poll's step away, and the edge it
/// reports is the commit itself: the entry stands before the
/// interrupt (0 of 2,000 of the same runs under the same load, the
/// witness held).
fn run_and_interrupt_back_to_the_prompt(terminal: &mut Terminal) {
    terminal.input_no_scroll(&b"\r"[..]);
    poll_update_until(
        terminal,
        |t| t.command_live().0 && a_foreign_image_holds_the_foreground(t),
        "the engine reads the command's own image in the foreground",
    );
    sigint_back_to_the_prompt(terminal);
}

/// One `^C` through the pty, then the shell's group back in the
/// foreground. The caller holds the precondition (see
/// [`a_foreign_image_holds_the_foreground`]): the command's own
/// image is already the foreground's leader.
fn sigint_back_to_the_prompt(terminal: &mut Terminal) {
    terminal.input_no_scroll(&b"\x03"[..]);
    poll_update_until(
        terminal,
        |t| !t.foreground_child_running() && prompt_line(t).trim_end() == "$",
        "SIGINT returns the prompt",
    );
}

fn spawn_grid_terminal() -> Terminal {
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
    .expect("spawn a /bin/sh test terminal")
}

/// Type `text` at the prompt and let its echo land — and let the
/// suggest state's own carve of the line see it too: the menu's
/// collects read `before_cursor` scraped off the screen, not the
/// buffer's last line the echo poll checks, and under CI's load the
/// two reads can trail one update apart. The second fact is the
/// one [`Terminal::menu_toggle`] and [`Terminal::menu_tab`] press
/// against, so the poll holds it before the caller asks — the
/// carve's tail, because some callers type onto a line that
/// already stands (`"3"` onto `sleep `).
fn type_at_prompt(terminal: &mut Terminal, text: &str) {
    terminal.input_no_scroll(text.as_bytes().to_vec());
    poll_update_until(
        terminal,
        |t| prompt_line(t).ends_with(text) && t.typed_text().ends_with(text),
        "the typed text echoes into the suggest carve",
    );
}

/// The toggle-reprint repro's grid read: every visible row's text,
/// joined with `\n` — the engine's own `visible_rows`, the same
/// read the toggle-dump trace hands the log.
fn visible_text(terminal: &Terminal) -> String {
    terminal.visible_rows().join("\n")
}

/// One APC `G` payload as the fork delivers it: the `G`, the control
/// keys, and the base64 payload behind the first `;` (omitted when
/// empty, the empty-final-chunk wire shape).
/// zlib-compress bytes the `o=z` wire form arrives in.
fn zlib_bytes(data: &[u8]) -> Vec<u8> {
    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use std::io::Write;

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).expect("compress the test payload");
    encoder.finish().expect("finish the zlib stream")
}

/// A terminal on the screen-read lane in either mode, the popup as
/// given, driven to a live prompt on the grid's bottom row.
fn lane_terminal(mode: InputMode, menu_auto: bool) -> Terminal {
    lane_terminal_over(mode, menu_auto, |_options| {})
}

/// [`lane_terminal`] with the options `tune` may shape.
fn lane_terminal_over(
    mode: InputMode,
    menu_auto: bool,
    tune: impl FnOnce(&mut TerminalOptions),
) -> Terminal {
    let mut terminal = rich_terminal_over(tune);
    terminal.set_config(
        &TerminalOptions {
            input_mode: mode,
            autosuggestions_menu_auto: menu_auto,
            ..isolated_options()
        },
        &Colors::default(),
    );
    drive_to_a_bottom_prompt(&mut terminal);
    poll_update_until(
        &mut terminal,
        |t| suggest::overlays_live(&t.overlay_gates()),
        "a live prompt",
    );
    terminal
}

mod autosuggest;
mod command_catalog;
mod command_lifecycle;
mod command_timer;
mod custom_rules;
mod dropterm_link;
mod link_hover;
mod link_picker;
mod menu_toggle;
mod overlay_pins;
mod paste_image;
mod path_links;
mod path_suggest;
mod path_worker;
mod rich_input;
mod status_activity;
mod status_exit;
mod status_glance;
mod status_remote;
mod status_scrolled;
mod suggest_generators;
mod suggest_overlay;
mod tab_surface;
mod windows_powershell;
mod windows_wsl;
