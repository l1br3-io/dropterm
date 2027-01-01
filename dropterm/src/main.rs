// SPDX-License-Identifier: GPL-3.0-only

// Pedantic lint table: `just clippy` runs with -D warnings, so every
// warn below is a build error. `standing:` entries are owner-approved
// exceptions (OQ rulings); a standing entry appears only in roots
// where it fires, for the same reason as the root crate's table.
#![warn(clippy::pedantic)]
#![cfg_attr(test, allow(clippy::float_cmp))]
// OQ-1: tests assert exact constructed values
// The is_empty assert allow rides clippy's rename — see lib.rs's
// table note.
#![cfg_attr(
    test,
    allow(unknown_lints, clippy::assert_is_empty, clippy::const_is_empty)
)]
// tests read better asserting is_empty
// mb-2: on non-Linux the portable view tree below has no caller — the
// shell that boots it is Linux-gated and macos-surface owns the
// un-gating — so dead-code stays allowed there instead of a per-module
// attr on every view file. Removed with the stub.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]
// A GUI program in release builds (windows-release, P71): no console
// window follows the terminal, the tray, or the login entry. Debug
// builds keep theirs. A verb attaches to the parent's console at
// the top of main, before the first print, so the CLI keeps its
// output and its exit codes.
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

//! `dropterm` — `DropTerm`'s GPUI frontend (gpui-scaffold spec).
//!
//! Phase 3's second binary beside the libcosmic one: it owns the same
//! runtime identity ([`dropterm::core::APP_ID`]) and serves the same
//! contract, on the ruled gpui-pre pin. Ships nothing until cutover —
//! the release boundary holds.
//!
//! The module gates are macos-build mb-2: the layer-shell frontend
//! (executor, shell, drawer, harnesses, the served loop) compiles on
//! Linux only, where the backend exists; mac boots the `PopUp`
//! frontend (macos-surface ms-2), and Windows boots its own
//! (windows-surface task 3, the boot ruling — the mac one minus the
//! control socket, `windows-transport`'s later phase). The portable
//! view tree below it stays compiled so the parity modules inherit
//! it rather than re-growing it.

// The layer-shell frontend, Linux-only (mb-2): the two harnesses
// boot the shell. The shell and drawer themselves compile everywhere
// (macos-surface ms-2's un-gating: the shell is toolkit-level, its
// executor and apply sites cfg-split inside); the executor module
// dispatches to the layer-shell translation on Linux and the PopUp
// translation on mac. The served loop rides both OSes
// (macos-transport mt-2): the D-Bus loop is Linux's, the control
// socket's p2p arm is the mac's.
mod app_shell;
mod band;
mod context_menu;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod dbus;
mod dialog_slot;
mod executor;
mod fonts;
mod images_panel;
// Stays Linux-gated by decision (macos-surface ms-6): a dev harness
// bound to LayerShell scenarios — no mac port. The walk harnesses are
// the layer shell's (windows-build, W8): each boots a layer surface,
// and no layer shell exists off Linux.
#[cfg(target_os = "linux")]
mod kit_check;
// The mac summon-hotkey registration shell (macos-hotkey): the
// portable parser lives in core; this module converts onto the
// Carbon-backed binding crate and feeds the toggle. mh-2 seats the
// hand-run registration probe here; the shell itself lands mh-3.
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod hotkey;
// The login entry (windows-hotkey P57, mac-login): the Windows half
// is the only registry code and the mac half the only plist code; a
// Linux test build compiles the module for the pins' fake and the mac
// backend's injected root, a Linux release build compiles none of it.
mod notify;
#[cfg(any(target_os = "windows", target_os = "macos", test))]
mod start_at_login;
// The setup wizard walks every desktop's pages (desktop-onboarding):
// the summon key's page is Linux's road alone inside the module, so
// macOS and Windows walk Suggestions, Plugins, and their login page.
mod onboarding;
mod palette;
mod panel_float;
mod panels;
mod pickers;
mod settings;
mod startup;
mod tab_bar;
mod terminal;
// Stays Linux-gated by decision (macos-surface ms-6): a dev harness
// bound to LayerShell scenarios — no mac port.
#[cfg(target_os = "linux")]
mod terminal_walk;
// The carried C4 generator (gpui-theme planning ruling: verbatim-plus-
// compile — the file stays byte-identical to the spike's apart from
// the SPDX header). The allows below are the compile adaptation, not
// mapping changes: the doc prose and closure shapes predate the
// pedantic table, and `dropterm_dark` stays test-only by design (the
// C4 fixture scheme; Task 2 wired the generator itself into the apply
// path).
#[allow(
    clippy::doc_markdown,
    unused_mut,
    dead_code,
    reason = "carried verbatim from the spike; only the test fixture stays unused"
)]
mod theme_gen;
mod tray;

#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::sync::Arc;

use clap::Parser;

use dropterm::core::dbus_state;
#[cfg(target_os = "macos")]
use dropterm::core::transport;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use dropterm::core::transport::ForwardOutcome;
#[cfg(target_os = "macos")]
use dropterm::core::transport::SocketProbe;
#[cfg(target_os = "linux")]
use dropterm::core::transport::Verdict;
#[cfg(target_os = "linux")]
use dropterm::core::transport::{self, BusName};

// The CLI surface — surface verbs and tab verbs alike — lives in
// `cli` (py-5): one clap truth the launch, the forward encoder, and
// the dbus decode all share.
mod cli;

/// The env-selected scenario the scaffold can boot besides the shell —
/// the carried patch's verification harness (`DROPTERM_CHECK`).
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckMode {
    /// kit-pass C2b: Root + Kit overlays through the reshape cadence.
    /// The harnesses are Linux's (windows-build, W8).
    #[cfg(target_os = "linux")]
    KitC2b,
    /// gpui-terminal Task 1: the live pane's render + resize walk.
    #[cfg(target_os = "linux")]
    TerminalGrid,
}

/// `DROPTERM_CHECK`'s parse: unset or empty boots the real shell; only
/// the exact scenario name arms its harness (a typo falls back to the
/// shell, whose evidence lines name no scenario — visibly wrong in a
/// walk log, never silently half-armed).
#[cfg(target_os = "linux")]
fn check_mode_from_env(raw: Option<&str>) -> Option<CheckMode> {
    match raw?.trim() {
        // Windows has no harness to arm: the enum is empty there.
        #[cfg(target_os = "linux")]
        "kit-c2b" => Some(CheckMode::KitC2b),
        #[cfg(target_os = "linux")]
        "terminal-grid" => Some(CheckMode::TerminalGrid),
        _ => None,
    }
}

/// Pin glibc's trim threshold before any heavy allocation lands (the
/// F12 ratchet fix, measured 2026-11-16): every show/hide cycle tears
/// down and rebuilds two GPUI windows (the measuring pass plus the
/// swap on show, the slide-out destroy on hide), and the freed heap —
/// fonts, scenes, grids — piles onto the arena's top chunk. glibc's
/// *default* threshold is also 128 KiB, but it self-adjusts upward
/// after large frees, so the top never comes back down and RSS
/// ratchets by a sustained ~50 kB per toggle, unbounded (the VM
/// probe: every kB of the +3 MB growth over 100 toggles landed in
/// `[heap]`; the same probe with the threshold pinned ran flat).
/// Setting it explicitly disables that
/// dynamic adjustment, so each cycle's churn returns to the OS.
fn pin_malloc_trim_threshold() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: mallopt only adjusts allocator parameters; it touches
    // no memory the program owns. Called before any thread that
    // allocates has started, so the parameter applies process-wide.
    unsafe {
        libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
    }
}

/// The pane environment's one boot-time truth (the hidden-paste
/// fix): a terminal emulator advertises its own emulation — the pty
/// runs THIS VTE, never the launching terminal's. Without it the
/// panes inherit the launching env's `TERM`: a desktop-launched
/// drop-down (`autostart`, `DBus` activation) inherits a GUI session
/// with no `TERM` at all, and the shell's line editor degrades —
/// bracketed paste turns off, so a paste arrives as raw typing and
/// readline's scrolled redraw hides the pasted line's head until a
/// backspace forces a rewrite (the user's report). The vendored
/// alacritty-terminal's own answer, called exactly where alacritty
/// calls it: `TERM=alacritty` when the system carries that terminfo,
/// else `xterm-256color`, plus `COLORTERM=truecolor`.
fn setup_pane_env() {
    alacritty_terminal::tty::setup_env();
}

/// The launch's first log line. It is printed once the startup
/// dispatch has decided, so that it can name the surface strategy the
/// launch boots under. A `--is-visible` query exits before that point
/// and prints nothing but its answer. Compiled for Linux (the verdict
/// names a Linux session's strategy) and for tests; the popup backend
/// prints its own platform line instead — mac's verdict is an inert
/// thread (macos-surface ms-3), so `boot_line` would name the wrong
/// surface there.
#[cfg(target_os = "linux")]
fn boot_line(verdict: transport::Verdict) -> String {
    format!("dropterm: booting on the gpui-pre 0.3.12 pin ({verdict:?})")
}

fn main() {
    pin_malloc_trim_threshold();
    setup_pane_env();
    let mut args = cli::Args::parse();
    // P71: a launch that wants to print claims the parent's console
    // first — under the GUI subsystem a verb's stdout and exit code
    // would otherwise go nowhere. The gate is pure and ungated; only
    // the FFI call is Windows's, and on a GUI-subsystem debug build
    // (console kept) the attach is simply redundant, never wrong.
    if cli::wants_parent_console(&args) {
        #[cfg(target_os = "windows")]
        // SAFETY: `AttachConsole` attaches the process to its
        // parent's console; `ATTACH_PARENT_PROCESS` is the pseudo-id
        // for that parent. The call allocates nothing and fails
        // harmlessly (returns zero) when there is no parent console —
        // a GUI launch from the tray or the login entry — which the
        // verb path treats as "print nowhere", its honest answer.
        unsafe {
            use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    // The links another program sent (scheme-registration, door one):
    // the desktop hands a bare launch the words, and they become the
    // one action here. After the console gate, so a launch holding
    // only links claims no console; before the query and the boots,
    // so each sees one action or none. A word that is no link is
    // dropped inside, at one line; with no link left the launch stays
    // the bare one clap parsed.
    if let Some(links) = cli::uri_action(&args.uris) {
        args.action = Some(links);
    }
    // The query path exits before any bus-name attempt and before the
    // dispatch reads the environment: it creates no surfaces, and its
    // not-running answer is truthful because the dispatch keeps an
    // unbootable session from ever hosting an instance (the
    // frontend's ordering, kept). On mac the same query rides the
    // control socket (mt-3); every platform without a transport
    // answers the not-running `None` without asking anything.
    if args.is_visible {
        #[cfg(target_os = "linux")]
        let answer = transport::query_visibility();
        #[cfg(target_os = "macos")]
        let answer = match transport::socket_path_from_env() {
            Ok(path) => transport::query_visibility_socket(&path),
            Err(err) => {
                eprintln!("dropterm: control socket address refused: {err}");
                None
            }
        };
        // Windows has no bus to ask (windows-build, W8; the wire is
        // `windows-transport`'s): not running, `false` and exit 1, the
        // decision core's own answer for a stale or absent owner.
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let answer = None;
        let (visible, code) = dbus_state::is_visible_decision(answer);
        println!("{visible}");
        std::process::exit(i32::from(code));
    }
    // The offline plugin verbs (plugin-verbs chunk): they exit here,
    // beside the `--is-visible` query — before `surface_mode_or_exit()`
    // and before any bus-name attempt, so they run unchanged in a
    // session with no display server, where agents usually run. They
    // construct no surfaces and never enter the forward path; their
    // exit code is the check's contract, not the launch's.
    if let Some(cli::Action::Plugin { command }) = args.action.as_ref() {
        let (output, code) = run_plugin_verb(command);
        print!("{output}");
        std::process::exit(code);
    }
    // The startup dispatch, before any GPUI initialization — the
    // probe takes its connection from the environment before the
    // platform reads it, and a session that names no display server,
    // or names a Wayland display the probe cannot reach, never
    // reaches the toolkit. The verdict it returns is the surface
    // strategy the executor runs under. On mac the dispatch cannot
    // refuse (macos-surface ms-3: the backend is cfg-picked); every
    // platform without a backend still exits inside it.
    #[cfg(target_os = "linux")]
    {
        let surface_mode = startup::surface_mode_or_exit();
        println!("{}", boot_line(surface_mode));
        // The clipboard seam learns its backend here, once, from the same
        // verdict and before any pane exists, so no copy or paste can run
        // under the wrong one.
        terminal::clipboard::set_backend(terminal::clipboard::Backend::for_verdict(surface_mode));
        boot_frontend(args, surface_mode);
    }
    #[cfg(target_os = "macos")]
    {
        println!("dropterm: booting on the gpui-pre 0.3.12 pin (macos — popup backend)");
        popup_boot_frontend(args);
    }
    #[cfg(target_os = "windows")]
    {
        windows_boot_frontend(args);
    }
}

/// A launch beside a live owner (mac-login): a hidden one is already
/// satisfied — forwarding would show the terminal, the one thing a
/// hidden boot must not do — so it prints one line and answers the
/// exit code, and forwards nothing. Any other launch answers `None`
/// and takes the forward. The exit itself stays with the boot, which
/// owns the process; the line says nothing about the summon key,
/// which the desktop owns on Linux.
fn hidden_beside_a_live_owner(hidden: bool) -> Option<i32> {
    hidden.then(|| {
        println!("dropterm: an instance already runs; nothing to start");
        0
    })
}

/// The lines a first launch prints for the action it could not
/// forward: the tab verbs' starting-plain line, and, for a link
/// another program sent, one line a link (scheme-registration,
/// criterion 7): startup cannot promise the forward's bound, so the
/// link is dropped, never queued into a boot. The three boots print
/// the same lines.
fn print_startup_degradation(action: &cli::Action, startup: &cli::Action) {
    if startup != action {
        println!("dropterm: {action} with no running instance: starting plain");
    }
    if let cli::Action::OpenLinks { uris } = action {
        for uri in uris {
            println!(
                "dropterm: link dropped with no running instance: {}",
                dropterm::core::links::printable(uri)
            );
        }
    }
}

/// The offline plugin verbs' run (plugin-verbs chunk): the verb's
/// output text and its exit code — no surfaces, no bus, no boot.
/// `validate` prints each finding (the scan's lines verbatim, the
/// `dropterm: plugins:` namespace prefixed, the class in brackets) and
/// a one-line summary counting faults, warnings and advisory notes;
/// `docs` prints the vocabulary reference. Exit 0 means every dir
/// scans as a plugin and every script byte-compiles; warnings and
/// advisory notes never change the code.
fn run_plugin_verb(command: &cli::PluginCommand) -> (String, i32) {
    // The renderer's `write!` target is a `String`: infallible.
    use std::fmt::Write as _;
    match command {
        cli::PluginCommand::Validate { dir } => {
            // No DIR: the config dir's `plugins/` — the live host's
            // own plugins dir, so validate sees what the running
            // instance loads.
            let root = dir
                .clone()
                .unwrap_or_else(|| dropterm::core::config::store::store_dir().join("plugins"));
            let verdict = dropterm::core::plugins_check::check(&root);
            let mut output = String::new();
            for finding in &verdict.findings {
                writeln!(
                    output,
                    "dropterm: plugins: [{}] {}",
                    finding.class.label(),
                    finding.message
                )
                .expect("write to a String never fails");
            }
            writeln!(
                output,
                "dropterm: plugins: checked {} plugin(s) over {}: {} fault(s), {} warning(s), \
                 {} advisory note(s)",
                verdict.plugins,
                root.display(),
                verdict.fault_count(),
                verdict.warning_count(),
                verdict.advisory_count()
            )
            .expect("write to a String never fails");
            (output, verdict.exit_code())
        }
        cli::PluginCommand::Docs => (
            format!(
                "{}\n",
                dropterm::core::plugins_check::vocabulary_reference()
            ),
            0,
        ),
        cli::PluginCommand::Install {
            source,
            dir,
            link,
            force,
            yes,
            ref_,
        } => {
            // No DIR: the config dir's `plugins/` — the same root the
            // running instance loads from at its next launch.
            let root = dir
                .clone()
                .unwrap_or_else(|| dropterm::core::config::store::store_dir().join("plugins"));
            match dropterm::core::plugins_install::run_install(
                source,
                ref_.as_deref(),
                *link,
                *force,
                *yes,
                &root,
            ) {
                Ok(report) => (format!("{report}\n"), 0),
                Err(fault) => (format!("{}\n", fault.line().trim_end()), 1),
            }
        }
        cli::PluginCommand::List { dir } => {
            let root = dir
                .clone()
                .unwrap_or_else(|| dropterm::core::config::store::store_dir().join("plugins"));
            (
                format!(
                    "{}\n",
                    dropterm::core::plugins_install::list(&root).trim_end()
                ),
                0,
            )
        }
        cli::PluginCommand::Uninstall { id, dir, yes } => {
            let root = dir
                .clone()
                .unwrap_or_else(|| dropterm::core::config::store::store_dir().join("plugins"));
            match dropterm::core::plugins_install::run_uninstall(id, &root, *yes) {
                Ok(report) => (format!("{report}\n"), 0),
                Err(fault) => (format!("{}\n", fault.line().trim_end()), 1),
            }
        }
    }
}

/// The Linux frontend boot (mb-2 extraction): everything past the
/// dispatch — the control-bus launch half, the served loop, and the
/// GPUI run — compiled only where the layer-shell backend exists. The
/// dispatch's verdict rides in as `surface_mode` (the strategy the
/// executor runs under). On non-Linux the dispatch has already
/// exited; this function does not exist there at all.
#[cfg(target_os = "linux")]
fn boot_frontend(args: cli::Args, surface_mode: Verdict) {
    // The control bus's launch half: on a throwaway connection decide
    // whether this launch is the instance (the ownership itself is
    // taken by the served loop, on its own runtime).
    let action = args.action.unwrap_or_default();
    if !transport::single_instance_disabled() {
        match transport::bus_name_status() {
            BusName::Unowned | BusName::NoBus => {}
            BusName::OwnedByAnother => {
                // A hidden launch beside a live owner is already
                // satisfied: exit 0 without forwarding (the delivered
                // forward's own contract).
                if let Some(code) = hidden_beside_a_live_owner(args.hidden) {
                    std::process::exit(code);
                }
                // The payload words are owned here (a `--cwd` path, a
                // `--cmd` line, a profile name): borrowed for the one
                // forward, then dropped with the launch.
                let words = cli::forward_words(&action);
                let word_refs: Vec<&str> = words.iter().map(String::as_str).collect();
                match transport::forward_outcome(&transport::forward_to_running(
                    &action.to_string(),
                    word_refs,
                )) {
                    // The running instance applied the verb; a second
                    // surface must never appear. Today's contract: the
                    // forwarding launch exits 0.
                    ForwardOutcome::Delivered => std::process::exit(0),
                    // The name is owned but nobody answered — a stale
                    // binary mid-upgrade. Refuse, never a duplicate
                    // instance (the frontend's wording, kept).
                    ForwardOutcome::Refused => {
                        eprintln!(
                            "dropterm: another instance owns the bus name but did not \
                             answer (stale binary?); refusing to start a second instance"
                        );
                        std::process::exit(1);
                    }
                }
            }
        }
    }

    // A quit with nothing to forward into (tray Task T2, the tray
    // spec's ruling): no instance exists, so the quit is already
    // satisfied — one line, exit 0, never a boot and never a
    // fabricated start. The query path above is the early-exit
    // precedent.
    if cli::first_launch_exits_zero(&action) {
        println!("dropterm: no running instance to quit");
        return;
    }

    let served = dbus::spawn_service();
    // The tray (tray Task T3), spawned beside the control bus: the
    // channel is the only bridge — the backend hands activations to
    // the render loop's verb funnel, the render loop never calls into
    // the tray. Linux only (SNI is the Linux desktops' tray
    // protocol); the receiver drains empty everywhere else.
    #[cfg(target_os = "linux")]
    let tray_actions = {
        let (tx, rx) = std::sync::mpsc::channel();
        tray::spawn_linux(tx);
        rx
    };
    #[cfg(not(target_os = "linux"))]
    let tray_actions = std::sync::mpsc::channel::<tray::TrayAction>().1;
    let exit_after =
        app_shell::exit_after_from_env(std::env::var("DROPTERM_EXIT_AFTER_MS").ok().as_deref());
    let check = check_mode_from_env(std::env::var("DROPTERM_CHECK").ok().as_deref());
    // First launch has no running state to act on remotely: the tab
    // verbs degrade to a plain start through `startup_action` (the
    // degradation logged the libcosmic way); the surface verbs and a
    // `new-tab` keep startup application — the boot applies them. A
    // `--hidden` launch applies nothing: the surface rests Hidden and
    // only the summon key shows it, and it has no degradation line to
    // print — it takes no second word.
    let startup = cli::startup_application(args.hidden, &action);
    if let Some(startup) = startup.as_ref() {
        print_startup_degradation(&action, startup);
    }
    let phase = Arc::clone(&served.phase);
    let tabs = Arc::clone(&served.tabs);
    let placement = Arc::clone(&served.placement);
    let verbs = served.verbs;
    // Explicit quit only: the app's lifetime is its own, never the
    // windows'. GPUI's default mode on Linux quits when the last
    // window closes — correct for an editor, wrong for a single-
    // instance daemon that boots hidden (zero windows) and hides by
    // destroying its surface (momentarily zero windows again while a
    // swap or a hide runs; the first walk caught the swap's
    // destroy-before-create frame quitting the whole instance).
    gpui_platform::application()
        // The Kit's icon bundle: every path-based icon the components
        // draw (the settings accordion's chevron, menu checkmarks)
        // resolves through the app's AssetSource, and without a
        // source those paths paint nothing. gpui-kit-assets is the
        // sanctioned carrier — the graph pin forbids only the
        // gpui-kit / gpui-shell aggregates.
        .with_assets(gpui_kit_assets::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut gpui::App| {
            // The bundled default family registers before any pane
            // resolves (fonts.rs, gnome-window Task 5): every boot
            // mode passes through this one closure, so the resolver's
            // terminal fallback is held by construction — the bare-rig
            // walk's `fc-list` empty row closes here.
            fonts::register_bundled_fonts(cx);
            // The missing-glyph log rides the app's lifetime: a
            // dropped subscription disables the reporting, so the
            // boot forgets it deliberately (fonts.rs's hardening —
            // tofu lands in the log instead of a walk's blind spot).
            std::mem::forget(fonts::wire_missing_glyph_log(cx));
            match check {
                #[cfg(target_os = "linux")]
                Some(CheckMode::KitC2b) => kit_check::boot(cx, exit_after),
                #[cfg(target_os = "linux")]
                Some(CheckMode::TerminalGrid) => terminal_walk::boot(cx, exit_after),
                None => app_shell::boot(
                    cx,
                    exit_after,
                    &phase,
                    &tabs,
                    &placement,
                    verbs,
                    startup,
                    surface_mode,
                    tray_actions,
                ),
            }
        });
    println!("dropterm: event loop exited cleanly");
}

/// The mac frontend boot (macos-surface ms-3, grown by
/// macos-transport mt-2/mt-3): the Linux boot's own shape with the
/// control socket standing in for the bus — the probe's bind is the
/// ownership ask, the served loop rides the probe's bound listener,
/// a live owner takes the forward (same members, same exit codes),
/// and a stale socket is unlinked and retaken before serving. The
/// tray receiver drains empty (SNI is the Linux desktops' tray
/// protocol). The startup verb's degradations are the Linux boot's
/// own twins.
#[cfg(target_os = "macos")]
fn popup_boot_frontend(args: cli::Args) {
    let action = args.action.unwrap_or_default();
    // The launch decision, the Linux boot's own order: own or forward
    // first, the quit-with-no-instance check after — a quit against a
    // live owner belongs to the forward path (mt-3).
    let owned = if transport::single_instance_disabled() {
        // The debug escape (Linux's own rule): a plain instance owns
        // no control channel and forwards to nobody.
        None
    } else {
        let path = match transport::socket_path_from_env() {
            Ok(path) => path,
            Err(err) => {
                eprintln!("dropterm: control socket address refused: {err}");
                std::process::exit(1);
            }
        };
        match transport::probe_socket(&path) {
            Ok(SocketProbe::Owner(listener)) => Some((path, listener)),
            Ok(SocketProbe::Live) => {
                // A hidden launch beside a live owner is already
                // satisfied: exit 0 without forwarding (the delivered
                // forward's own contract).
                if let Some(code) = hidden_beside_a_live_owner(args.hidden) {
                    std::process::exit(code);
                }
                // The second launch's half, the Linux boot's own
                // wording with the socket in the bus name's place:
                // the payload words are owned here, borrowed for the
                // one forward, then dropped with the launch.
                let words = cli::forward_words(&action);
                let word_refs: Vec<&str> = words.iter().map(String::as_str).collect();
                match transport::forward_outcome(&transport::forward_to_running_socket(
                    &path,
                    &action.to_string(),
                    word_refs,
                )) {
                    ForwardOutcome::Delivered => std::process::exit(0),
                    ForwardOutcome::Refused => {
                        eprintln!(
                            "dropterm: another instance owns the control socket but did \
                             not answer (stale binary?); refusing to start a second instance"
                        );
                        std::process::exit(1);
                    }
                }
            }
            Ok(SocketProbe::Stale) => {
                // The crashed owner's row (SPEC decision 3): the file
                // lingers, nobody answers — take the slot back and
                // serve on it like a first launch.
                match transport::recover_stale_socket(&path) {
                    Ok(listener) => Some((path, listener)),
                    Err(err) => {
                        eprintln!("dropterm: stale control socket recovery failed: {err}");
                        std::process::exit(1);
                    }
                }
            }
            Err(err) => {
                eprintln!("dropterm: control socket probe failed: {err}");
                std::process::exit(1);
            }
        }
    };
    if cli::first_launch_exits_zero(&action) {
        println!("dropterm: no running instance to quit");
        // A bound-but-not-served launch leaves the file behind for
        // the next launch to trip over — take it with us.
        if let Some((path, _listener)) = owned {
            let _ = std::fs::remove_file(path);
        }
        return;
    }
    let startup = cli::startup_application(args.hidden, &action);
    if let Some(startup) = startup.as_ref() {
        print_startup_degradation(&action, startup);
    }
    let surface_mode = startup::surface_mode_or_exit();
    let served = match owned {
        Some((_path, listener)) => dbus::spawn_socket_service(listener),
        None => dbus::plain_served(),
    };
    let phase = Arc::clone(&served.phase);
    let tabs = Arc::clone(&served.tabs);
    let placement = Arc::clone(&served.placement);
    let reopen_verbs = served.verbs_tx.clone();
    let verbs = served.verbs;
    let (_tray_tx, tray_actions) = std::sync::mpsc::channel::<tray::TrayAction>();
    let exit_after =
        app_shell::exit_after_from_env(std::env::var("DROPTERM_EXIT_AFTER_MS").ok().as_deref());
    let app = gpui_platform::application()
        // The Kit's icon bundle, the Linux boot's own reason.
        .with_assets(gpui_kit_assets::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        // Set ActivationPolicy::Accessory before NSApplication::run so macOS
        // keeps DropTerm out of the Dock and Cmd+Tab while it lives in the
        // background. gpui-pre-macos maps WindowingRequest::Headless to
        // Accessory without disabling GUI windows.
        .with_windowing(gpui::WindowingRequest::Headless);
    app.on_reopen(move |_cx| {
        let _ = reopen_verbs.send(cli::Action::Show);
    });
    app.run(move |cx: &mut gpui::App| {
        app_shell::boot(
            cx,
            exit_after,
            &phase,
            &tabs,
            &placement,
            verbs,
            startup,
            surface_mode,
            tray_actions,
        );
    });
    println!("dropterm: event loop exited cleanly");
}

/// The Windows frontend (windows-surface task 3, the boot ruling):
/// the drop-down's own boot — the mac one minus the control socket.
/// The socket road (the single-instance probe, the forward, the
/// serve loop) is `windows-transport`'s, a later phase on the same
/// branch; until it lands the verbs channel has no sender and a
/// second bare launch is a second instance. The startup action's
/// own first Toggle is the show the Phase A walk drives, and the
/// hotkey, the tray, and the socket verbs arrive with their modules.
#[cfg(target_os = "windows")]
fn windows_boot_frontend(args: cli::Args) {
    let action = args.action.unwrap_or_default();
    let startup = cli::startup_application(args.hidden, &action);
    if let Some(startup) = startup.as_ref() {
        print_startup_degradation(&action, startup);
    }
    let surface_mode = startup::surface_mode_or_exit();
    // The arcs the shell shares with the served mirror, standing in
    // for `dbus::plain_served`'s (dbus_state's types, core's): no
    // mirror serves them yet — the socket road is transport's.
    let phase = std::sync::Arc::new(std::sync::Mutex::new(
        dropterm::core::dbus_state::SurfacePhase::Hidden,
    ));
    let tabs = std::sync::Arc::new(std::sync::Mutex::new(0_u32));
    let placement = std::sync::Arc::new(std::sync::Mutex::new(
        dropterm::core::dbus_state::Placement::default(),
    ));
    let (_verbs_tx, verbs) = std::sync::mpsc::channel::<cli::Action>();
    let (tray_tx, tray_actions) = std::sync::mpsc::channel::<tray::TrayAction>();
    let exit_after =
        app_shell::exit_after_from_env(std::env::var("DROPTERM_EXIT_AFTER_MS").ok().as_deref());
    gpui_platform::application()
        // The Kit's icon bundle, the Linux boot's own reason.
        .with_assets(gpui_kit_assets::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut gpui::App| {
            // The bundled default family registers before any pane
            // resolves (the Linux boot's own reason): the Windows
            // fallback chain ends in the bundled Noto faces
            // (configuration.md's font_name row), and the
            // missing-glyph log rides the app's lifetime.
            fonts::register_bundled_fonts(cx);
            std::mem::forget(fonts::wire_missing_glyph_log(cx));
            // The tray (windows-desktop, P69): the crate wants the
            // thread that runs the message loop, and GPUI owns that
            // thread, so the icon is created inside the run callback
            // and its events are drained by the shell's pump, never
            // by a window.
            tray::spawn_windows(tray_tx);
            app_shell::boot(
                cx,
                exit_after,
                &phase,
                &tabs,
                &placement,
                verbs,
                startup,
                surface_mode,
                tray_actions,
            );
        });
    println!("dropterm: event loop exited cleanly");
}

#[cfg(test)]
mod tests {
    // The manifest/graph pins (gpui-scaffold Task 1): the ruled pin is
    // exact with both Linux backends, and the dependency graph never
    // grows an edge to the Kit's aggregates — so a careless bump fails
    // `just check` instead of shipping.

    // The one pin it feeds is Linux's (windows-build, W8).
    #[cfg(target_os = "linux")]
    use super::check_mode_from_env;
    use super::cli;
    use super::hidden_beside_a_live_owner;
    use super::setup_pane_env;

    /// A hidden launch beside a live owner is already satisfied: it
    /// answers exit 0 and forwards nothing (mac-login). Any other
    /// launch answers `None` and takes the forward.
    #[test]
    fn a_hidden_launch_beside_a_live_owner_answers_exit_zero_alone() {
        assert_eq!(hidden_beside_a_live_owner(true), Some(0));
        assert_eq!(hidden_beside_a_live_owner(false), None);
    }
    #[cfg(target_os = "linux")]
    use std::process::Command;

    #[test]
    fn boot_advertises_the_terms_the_ptys_inherit() {
        // The hidden-paste fix's own pin (the covering report): a
        // pane's shell must see a real TERM — with none, readline
        // degrades (bracketed paste off, conservative redraws) and a
        // paste arrives as raw typing that hides until a backspace
        // redraws. The boot's one call carries the vendored
        // alacritty-terminal's own answer: TERM=alacritty when the
        // system carries that terminfo, else xterm-256color, plus
        // COLORTERM=truecolor. The pane-level render half of the
        // guard is the ignored live-PTY test in terminal::view.
        let restore_term = std::env::var_os("TERM");
        let restore_colorterm = std::env::var_os("COLORTERM");
        // SAFETY: single-threaded within this test's critical
        // section; the process-global writes are restored below and
        // no parallel test of this crate reads TERM.
        unsafe {
            std::env::remove_var("TERM");
            std::env::remove_var("COLORTERM");
        }
        setup_pane_env();
        let term = std::env::var("TERM").unwrap_or_default();
        assert!(
            term == "alacritty" || term == "xterm-256color",
            "TERM must be the emulation this VTE owns, got {term:?}"
        );
        assert_eq!(
            std::env::var("COLORTERM").unwrap_or_default(),
            "truecolor",
            "COLORTERM advertises the 24-bit pipeline"
        );
        // SAFETY: as above — restoring what the process carried.
        unsafe {
            match restore_term {
                Some(value) => std::env::set_var("TERM", value),
                None => std::env::remove_var("TERM"),
            }
            match restore_colorterm {
                Some(value) => std::env::set_var("COLORTERM", value),
                None => std::env::remove_var("COLORTERM"),
            }
        }
    }

    /// This crate's own manifest text.
    fn manifest() -> String {
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
            .expect("crate manifest beside the crate root")
    }

    /// The validate verb's output carries the three classes: one
    /// `[advisory]` line per note, then a summary counting faults,
    /// warnings and advisory notes, in that order.
    #[test]
    fn plugin_validate_summary_counts_the_three_classes() {
        let root = std::env::temp_dir().join(format!(
            "dropterm-plugin-verb-summary-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let plugin = root.join("railed");
        std::fs::create_dir_all(&plugin).expect("create the fixture plugin dir");
        std::fs::write(plugin.join("plugin.json"), r#"{ "name": "Railed" }"#)
            .expect("write the manifest");
        std::fs::write(
            plugin.join("plugin.lua"),
            "dropterm.panel_view({ id = 'rail', container = 'right-rail' })\n",
        )
        .expect("write the script");

        let (output, code) = super::run_plugin_verb(&crate::cli::PluginCommand::Validate {
            dir: Some(root.clone()),
        });
        assert_eq!(code, 0, "{output}");
        assert_eq!(
            output.lines().collect::<Vec<_>>(),
            vec![
                "dropterm: plugins: [advisory] railed: advisory vocabulary word 'right-rail' \
                 used in plugin.lua - advisory names are noted, never fail; the word is legal",
                &format!(
                    "dropterm: plugins: checked 1 plugin(s) over {}: 0 fault(s), 0 warning(s), \
                     1 advisory note(s)",
                    root.display()
                ),
            ],
            "the whole output, in order"
        );
    }

    // The pin and graph tests stay Linux-side (mb-2): they pin the
    // Linux gate's manifest and graph invariants, and `cargo tree`
    // resolves the host target — the mac graph is the apple backend's
    // and is not this table's subject.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_ruled_gpui_pins_are_exact_with_both_backends() {
        let text = manifest();
        // The pin (plan open question item 8, ruled 2026-11-13):
        // published crates, never a zed git pin — gpui-pre exact at
        // 0.3.12, default features off. The feature set is ruling S3's
        // (2026-11-27) over that ruling's "wayland only": the x11
        // backend is compiled in beside wayland, so an X11 session
        // boots window mode. Each list is pinned whole, so a dropped
        // word and a stray one fail alike — and the stray one to keep
        // out is `windows-manifest`, which gpui-pre's default set
        // carries.
        let gpui = text
            .lines()
            .find(|l| l.contains("package = \"gpui-pre\""))
            .expect("a gpui-pre dependency line in the manifest");
        assert!(
            gpui.contains("version = \"=0.3.12\""),
            "pin is exact: {gpui}"
        );
        assert!(
            gpui.contains("default-features = false"),
            "defaults off (the default set carries windows-manifest): {gpui}"
        );
        assert!(
            gpui.contains("features = [\"wayland\", \"x11\", \"font-kit\"]"),
            "wayland + x11 + font-kit, the whole list and nothing else: {gpui}"
        );
        let platform = text
            .lines()
            .find(|l| l.contains("package = \"gpui-pre-platform\""))
            .expect("a gpui-pre-platform dependency line in the manifest");
        assert!(
            platform.contains("version = \"=0.3.12\""),
            "platform pin rides the same exact version: {platform}"
        );
        assert!(
            platform.contains("features = [\"wayland\", \"x11\", \"font-kit\"]"),
            "all three platform switches are selected — wayland + x11 on Linux, font-kit on macOS: {platform}"
        );
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_boot_line_names_the_verdict_the_launch_boots_under() {
        // The launch's first log line says which surface strategy this
        // launch runs, on every desktop, because it is printed once
        // the dispatch has decided.
        use dropterm::core::transport::Verdict;
        assert_eq!(
            super::boot_line(Verdict::LayerShell),
            "dropterm: booting on the gpui-pre 0.3.12 pin (LayerShell)"
        );
        assert_eq!(
            super::boot_line(Verdict::PlainWindow),
            "dropterm: booting on the gpui-pre 0.3.12 pin (PlainWindow)"
        );
        assert_eq!(
            super::boot_line(Verdict::X11Window),
            "dropterm: booting on the gpui-pre 0.3.12 pin (X11Window)"
        );
        assert_eq!(
            super::boot_line(Verdict::Windows),
            "dropterm: booting on the gpui-pre 0.3.12 pin (Windows)"
        );
    }

    // It names the two harness scenarios: Linux's (windows-build, W8).
    #[cfg(target_os = "linux")]
    #[test]
    fn check_mode_arms_only_the_exact_scenario_name() {
        use super::CheckMode;
        assert_eq!(
            check_mode_from_env(Some("kit-c2b")),
            Some(CheckMode::KitC2b)
        );
        assert_eq!(
            check_mode_from_env(Some(" kit-c2b ")),
            Some(CheckMode::KitC2b)
        );
        assert_eq!(
            check_mode_from_env(Some("terminal-grid")),
            Some(CheckMode::TerminalGrid)
        );
        // Unset, empty, and every misspelling boot the real shell;
        // surrounding whitespace is not a misspelling.
        assert_eq!(check_mode_from_env(None), None);
        assert_eq!(check_mode_from_env(Some("")), None);
        assert_eq!(check_mode_from_env(Some("KIT-C2B")), None);
        assert_eq!(check_mode_from_env(Some("kitc2b")), None);
        assert_eq!(check_mode_from_env(Some("terminal_grid")), None);
    }

    #[test]
    fn the_ci_windows_job_builds_and_hands_the_exe_to_the_walks() {
        // The Windows gate (windows-build, P21) as text: the job
        // builds and uploads the exe the owner's walks use. The
        // lints, the suite, and the hotkey probe are deferred, not
        // gone: Task 1's ruling (2026-12-02) made this pin require
        // them, and the owner deferred them on 2026-12-05 after both
        // runs of that day went red on the runner (Clippy (x86_64)
        // first, the wedged Test shape of 2026-12-04 behind it). The
        // pin now holds the deferral open and dated: the steps can
        // neither quietly stay away nor quietly come back without
        // the comment saying why.
        let path = format!("{}/../.github/workflows/ci.yml", env!("CARGO_MANIFEST_DIR"));
        let ci = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let lines: Vec<&str> = ci.lines().map(str::trim_end).collect();
        let start = lines
            .iter()
            .position(|line| *line == "  windows:")
            .expect("a `windows:` job");
        let end = lines[start + 1..]
            .iter()
            .position(|line| {
                !line.is_empty() && !line.starts_with("    ") && !line.trim_start().starts_with('#')
            })
            .map_or(lines.len(), |offset| start + 1 + offset);
        let job = &lines[start..end];
        assert!(
            job.iter()
                .any(|line| line.trim() == "run: cargo build --locked"),
            "the windows job builds"
        );
        assert!(
            job.iter().any(|line| line.contains("Deferred 2026-12-05")),
            "the lints-and-suite deferral stands, dated"
        );
        for command in [
            "cargo test --locked",
            "cargo test --locked hotkey::probe -- --ignored",
            "cargo clippy --all-targets --workspace --locked -- -D warnings",
            "cargo clippy --all-targets -p dropterm --locked --features dev-identity -- -D warnings",
        ] {
            let step = format!("run: {command}");
            assert!(
                !job.iter().any(|line| line.trim() == step),
                "the deferred `{command}` runs nowhere until the deferral lifts"
            );
        }
        assert!(
            job.iter()
                .any(|line| line.trim().starts_with("uses: actions/upload-artifact@")),
            "the job uploads the exe"
        );
        assert!(
            job.iter()
                .any(|line| line.trim() == "path: target/debug/dropterm.exe"),
            "the artifact is the debug exe"
        );
        assert!(
            job.iter()
                .any(|line| line.trim() == "if-no-files-found: error"),
            "a missing exe fails the job"
        );
    }

    /// The CI macos job defers its suite, dated.
    #[test]
    fn the_ci_macos_suite_defers_until_root_cause() {
        // The mac gate (macos-build mb-4) keeps the build, both
        // clippies, and the x86_64 check; the suite is deferred
        // (2026-12-05, owner direction) after both runs of that day
        // went red on the runner's keymap pair, with the same suite
        // green locally on Linux. The pin holds the deferral open
        // and dated until the runner-side failures are root-caused.
        let path = format!("{}/../.github/workflows/ci.yml", env!("CARGO_MANIFEST_DIR"));
        let ci = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let lines: Vec<&str> = ci.lines().map(str::trim_end).collect();
        let start = lines
            .iter()
            .position(|line| *line == "  macos:")
            .expect("a `macos:` job");
        let end = lines[start + 1..]
            .iter()
            .position(|line| {
                !line.is_empty() && !line.starts_with("    ") && !line.trim_start().starts_with('#')
            })
            .map_or(lines.len(), |offset| start + 1 + offset);
        let job = &lines[start..end];
        for step in [
            "run: cargo build --locked --verbose",
            "run: cargo clippy --all-targets --workspace --locked -- -D warnings",
            "run: cargo clippy --all-targets -p dropterm --locked --features dev-identity -- -D warnings",
            // The x86_64 check is a multi-line `run: |` block: its
            // command stands on its own line under the step.
            "cargo check --locked --target x86_64-apple-darwin",
        ] {
            assert!(
                job.iter().any(|line| line.trim() == step),
                "the macos job keeps `{step}`"
            );
        }
        assert!(
            job.iter().any(|line| line.contains("Deferred 2026-12-05")),
            "the suite's deferral stands, dated"
        );
        assert!(
            !job.iter()
                .any(|line| line.trim() == "run: cargo test --locked"),
            "the deferred suite runs nowhere until the deferral lifts"
        );
    }

    #[test]
    fn the_kit_enters_component_only_at_the_ruled_version() {
        // kit-pass C3 + plan item 7's ruling: gpui-component exact at
        // 0.9.1, component-only (default-features = false) — the
        // gpui-kit aggregate never enters by our hand, and the graph
        // side of that fence is the no-aggregate-edges test below.
        let text = manifest();
        let kit = text
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("gpui-component"))
            .expect("a gpui-component dependency line in the manifest");
        assert!(
            kit.contains("version = \"=0.9.1\""),
            "the Kit is exact-pinned: {kit}"
        );
        assert!(
            kit.contains("default-features = false"),
            "component-only, no aggregate features: {kit}"
        );
    }

    #[test]
    fn the_platform_switches_arm_both_backends() {
        // The mpar-6 lesson (the owner's first mac walk): gpui-pre's
        // own `font-kit` feature is an empty marker — the
        // consumer-side switches the backends actually read live on
        // gpui-pre-platform, whose `wayland` enters the Linux wayland
        // backend and whose `font-kit` enters the mac crate's
        // CoreText text system. A platform line missing `font-kit`
        // compiles cleanly on every OS and boots a mac that holds no
        // fonts at all: every family "not held", no glyph ever
        // rasterized, and gpui's construction-time log::warn!
        // swallowed by the loggerless boot. Pinned here — on both
        // CI jobs, ungated — so the manifest cannot quietly drop a
        // switch again.
        let text = manifest();
        let platform = text
            .lines()
            .find(|l| l.contains("package = \"gpui-pre-platform\""))
            .expect("a gpui-pre-platform dependency line in the manifest");
        for switch in ["wayland", "font-kit"] {
            assert!(
                platform.contains(&format!("\"{switch}\"")),
                "the platform line must carry the {switch} switch: {platform}"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_carried_copy_is_the_patched_kit() {
        // The ruling (plan item 7): carried/gpui-component is the 0.9.1
        // source under [patch.crates-io] with exactly one const change
        // — the Linux SHADOW_SIZE zeroed, so a Client-decorated layer
        // surface negotiates its configured size instead of 2×20 px
        // larger. This drift-gates the copy: a bumped copy that
        // forgets the const fails `just check`.
        let toml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../carried/gpui-component/Cargo.toml"
        ))
        .expect("the carried copy's manifest");
        assert!(
            toml.contains("name = \"gpui-component\""),
            "the copy keeps the patch's identity"
        );
        assert!(
            toml.contains("version = \"0.9.1\""),
            "the copy is the ruled 0.9.1 source"
        );
        let border = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../carried/gpui-component/src/window_border.rs"
        ))
        .expect("the carried copy's window_border.rs");
        assert!(
            !border.contains("px(20.0)"),
            "the 20 px shadow is gone from the carried source"
        );
        let linux_arm = border
            .lines()
            .zip(border.lines().skip(1))
            .find(|(cfg, _)| cfg.contains("cfg(target_os = \"linux\")"))
            .map(|(_, const_line)| const_line.to_string())
            .expect("the Linux const arm");
        assert!(
            linux_arm.contains("SHADOW_SIZE: Pixels = px(0.0)"),
            "the one-const change stands: {linux_arm}"
        );
        let root = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.toml"))
            .expect("the workspace manifest");
        assert!(
            root.contains("gpui-component = { path = \"carried/gpui-component\" }"),
            "the [patch.crates-io] entry points at the copy"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_carried_linux_backend_fixes_zero_size_layer_shells() {
        // Drift-gates carried/gpui-pre-linux (zed-industries/zed#61368):
        // compositor-assigned 0-size layer surfaces must keep a positive
        // internal drawable floor so early wp_fractional_scale_v1 events
        // at non-1.0 scales do not send wp_viewport.set_destination(0, 0).
        let toml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../carried/gpui-pre-linux/Cargo.toml"
        ))
        .expect("the carried gpui-pre-linux manifest");
        assert!(
            toml.contains("name = \"gpui-pre-linux\""),
            "the copy keeps the patch's identity"
        );
        assert!(
            toml.contains("version = \"0.3.12\""),
            "the copy matches the pinned gpui-pre 0.3.12 version"
        );
        let window = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../carried/gpui-pre-linux/src/linux/wayland/window.rs"
        ))
        .expect("the carried Wayland window module");
        assert!(
            window.contains("fn layer_shell_protocol_size"),
            "zero-size protocol helper from zed#61368 stands"
        );
        assert!(
            window.contains(".max(1.0)"),
            "layer-shell drawable floor from zed#61368 stands"
        );
        assert!(
            window.contains("WaylandSurfaceState::LayerShell(_) => {}"),
            "set_geometry leaves layer-shell requested size intact"
        );
        let root = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.toml"))
            .expect("the workspace manifest");
        assert!(
            root.contains("gpui-pre-linux = { path = \"carried/gpui-pre-linux\" }"),
            "the [patch.crates-io] entry points at the carried copy"
        );
    }

    /// The families of the carried cosmic-text's Unix `common_fallback()`
    /// list, in list order: the string literals between that function's
    /// `&[` and its closing `]`.
    #[cfg(target_os = "linux")]
    fn unix_common_fallback_families(source: &str) -> Vec<&str> {
        let list = source
            .split("const fn common_fallback()")
            .nth(1)
            .expect("common_fallback in the carried unix.rs")
            .split("&[")
            .nth(1)
            .expect("the list literal");
        let list = list.split(']').next().expect("the list's end");
        list.lines()
            .filter_map(|line| line.trim().strip_prefix('"'))
            .map(|literal| literal.trim_end_matches([',', '"']))
            .collect()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_carried_text_shaper_tries_the_color_emoji_font_before_the_monochrome_families() {
        // Drift-gates carried/cosmic-text (l1br3-io/dropterm#7,
        // pop-os/cosmic-text#327): the Unix common fallback list must
        // offer "Noto Color Emoji" before every family that ships
        // monochrome glyphs for emoji codepoints. Listed last, as
        // published, a terminal font without emoji (the bundled Noto
        // Sans Mono) renders most emoji in black and white: shape_run
        // hands each missing cluster to the first covering family in
        // list order. And the emoji font must stay behind "Noto Sans":
        // listed first, it becomes the base font wherever the primary is
        // unheld and takes the digits and the space
        // (pop-os/cosmic-text#68). The invariant is pinned, not the
        // literal list, so a bumped copy may add families.
        let toml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../carried/cosmic-text/Cargo.toml"
        ))
        .expect("the carried cosmic-text manifest");
        assert!(
            toml.contains("name = \"cosmic-text\""),
            "the copy keeps the patch's identity"
        );
        assert!(
            toml.contains("version = \"0.19.0\""),
            "the copy is the ruled 0.19.0 source"
        );
        let unix = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../carried/cosmic-text/src/font/fallback/unix.rs"
        ))
        .expect("the carried Unix fallback list");
        let families = unix_common_fallback_families(&unix);
        let position = |family: &str| {
            families
                .iter()
                .position(|listed| *listed == family)
                .unwrap_or_else(|| panic!("{family:?} left the common fallback list: {families:?}"))
        };
        assert_eq!(
            families
                .iter()
                .filter(|listed| **listed == "Noto Color Emoji")
                .count(),
            1,
            "the emoji font is listed exactly once: {families:?}"
        );
        let emoji = position("Noto Color Emoji");
        assert!(
            position("Noto Sans") < emoji,
            "the emoji font stays behind Noto Sans (pop-os/cosmic-text#68): {families:?}"
        );
        for monochrome in [
            "DejaVu Sans",
            "FreeSans",
            "FreeMono",
            "Noto Sans Symbols",
            "Noto Sans Symbols2",
        ] {
            assert!(
                emoji < position(monochrome),
                "the emoji font must be tried before {monochrome:?}, which ships monochrome emoji: {families:?}"
            );
        }
        let root = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.toml"))
            .expect("the workspace manifest");
        assert!(
            root.contains("cosmic-text = { path = \"carried/cosmic-text\" }"),
            "the [patch.crates-io] entry points at the carried copy"
        );
    }

    #[test]
    fn the_shipped_desktop_entry_lists_the_icon_and_pins_identity() {
        // The icon-activation contract (Task I1): the shipped entry is
        // what a launcher clicks. It may never silently regress to
        // hidden — NoDisplay is the "icon does not work" bug in one
        // line — nor to an identity the surface never claims: without
        // StartupWMClass matching the surface's app id, a launcher
        // cannot associate the booted windowless process back to its
        // icon. Exec stays the bare verb, behind a launcher's `%U`: a
        // click hands no word, so a cold click boots-and-shows through
        // the default startup action and a warm click forwards
        // `toggle`, exiting at the single-instance seam. A
        // `dropterm://` link the launcher opens hands its address
        // instead (scheme-registration Task 6).
        let entry = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../res/io.github.l1br3_io.dropterm.desktop"
        ))
        .expect("the shipped desktop entry beside the workspace root");
        assert!(
            !entry.lines().any(|l| l.starts_with("NoDisplay")),
            "the entry must list in launchers — NoDisplay has no business here:\n{entry}"
        );
        for field in [
            "Exec=dropterm %U",
            "Type=Application",
            "Terminal=false",
            "StartupWMClass=io.github.l1br3_io.dropterm",
        ] {
            assert!(
                entry.lines().any(|l| l == field),
                "the entry must carry {field}:\n{entry}"
            );
        }
        // The identity half of the pin runs in the release feature set
        // only: under dev-identity APP_ID flips to the `.Dev` slot
        // while this shipped entry keeps describing the release (the
        // justfile's dev generator rewrites its own copy's WMClass).
        #[cfg(not(feature = "dev-identity"))]
        assert_eq!(
            dropterm::core::APP_ID,
            "io.github.l1br3_io.dropterm",
            "the entry's StartupWMClass and the surface app id have drifted apart"
        );
    }

    #[test]
    fn the_desktop_file_registers_the_dropterm_scheme() {
        // Scheme registration (scheme-registration Task 6): the
        // installed release is the one handler of `dropterm://`, and
        // both halves live in this one file. `MimeType` is what the
        // desktop database offers the address to, and `%U` is what
        // hands the address to the launch, the words door one reads.
        // Either line alone registers nothing that opens, so neither
        // can drift.
        let path = format!(
            "{}/../res/io.github.l1br3_io.dropterm.desktop",
            env!("CARGO_MANIFEST_DIR")
        );
        let entry = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let missing: Vec<&str> = ["MimeType=x-scheme-handler/dropterm;", "Exec=dropterm %U"]
            .into_iter()
            .filter(|line| !entry.lines().any(|l| l == *line))
            .collect();
        assert!(
            missing.is_empty(),
            "the shipped desktop entry must carry each of these, and lacks {missing:?}:\n{entry}"
        );
    }

    // --- the GNOME Shell extension's words (gnome-extension Task 5) ---
    //
    // The extension is a separate program that reads DropTerm's words
    // off the bus and matches its window by title. Those words live in
    // three files under gnome-extension/; the pins below hold them to
    // the binary's own constants, so the two sides cannot drift apart
    // unnoticed.

    /// A file of the extension's tree, beside the workspace root.
    fn extension_file(name: &str) -> String {
        let path = format!("{}/../gnome-extension/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"))
    }

    /// The one object literal of `contract.js`, member by member. The
    /// file is read by its shape: the text between its first brace and
    /// its last, one `key: 'value',` a line. Any other shape fails
    /// here, by design.
    fn extension_contract() -> std::collections::HashMap<String, String> {
        let text = extension_file("contract.js");
        let open = text.find('{').expect("contract.js opens an object literal");
        let close = text
            .rfind('}')
            .expect("contract.js closes an object literal");
        text[open + 1..close]
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| {
                let member = line.strip_suffix(',').unwrap_or(line);
                let (key, value) = member.split_once(": '").unwrap_or_else(|| {
                    panic!("contract.js: a member reads `key: 'value',`, found {line:?}")
                });
                let value = value.strip_suffix('\'').unwrap_or_else(|| {
                    panic!("contract.js: a value closes its quote, found {line:?}")
                });
                (key.to_string(), value.to_string())
            })
            .collect()
    }

    /// `metadata.json`, parsed.
    fn extension_metadata() -> serde_json::Value {
        serde_json::from_str(&extension_file("metadata.json")).expect("metadata.json parses")
    }

    /// The object path a bus name is served at: the name's dots become
    /// slashes, under a leading slash.
    fn slash_form(bus_name: &str) -> String {
        format!("/{}", bus_name.replace('.', "/"))
    }

    /// Both identities as this build names them, as `(bus name, object
    /// path)`: the release app, then its `.Dev` twin. Whichever feature
    /// set is on, the active one is the crate's own constant.
    fn extension_identities() -> [(String, String); 2] {
        let active = dropterm::core::APP_ID;
        let (release, dev) = if cfg!(feature = "dev-identity") {
            let release = active
                .strip_suffix(".Dev")
                .expect("the dev identity is the release one with a `.Dev` suffix");
            (release.to_string(), active.to_string())
        } else {
            (active.to_string(), format!("{active}.Dev"))
        };
        [
            (release.clone(), slash_form(&release)),
            (dev.clone(), slash_form(&dev)),
        ]
    }

    #[test]
    fn extension_contract_carries_exactly_the_seven_words() {
        let contract = extension_contract();
        let mut keys: Vec<&str> = contract.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "appId",
                "devAppId",
                "devObjectPath",
                "interface",
                "objectPath",
                "slideDurationMs",
                "terminalTitle",
            ]
        );
    }

    #[test]
    fn extension_contract_pins_the_slide_duration_to_the_app() {
        // The extension slides the window by the number the app's own
        // slide model runs on, so the two desktops move alike. The
        // contract carries it as a string, the one shape its parser
        // reads.
        let contract = extension_contract();
        let duration: u64 = contract["slideDurationMs"]
            .parse()
            .expect("slideDurationMs is a whole number");

        assert_eq!(duration, dropterm::core::slide::SLIDE_DURATION_MS);
    }

    #[test]
    fn extension_contract_pins_both_identities_to_the_binary() {
        let contract = extension_contract();
        let [(release, release_path), (dev, dev_path)] = extension_identities();

        assert_eq!(contract["appId"], release, "the release bus name");
        assert_eq!(contract["devAppId"], dev, "the dev bus name");
        assert_eq!(
            contract["objectPath"], release_path,
            "the release object path"
        );
        assert_eq!(contract["devObjectPath"], dev_path, "the dev object path");
        // The active identity's path is the served one, under whichever
        // feature set this leg runs.
        let served = dropterm::core::dbus_state::OBJECT_PATH;
        if cfg!(feature = "dev-identity") {
            assert_eq!(contract["devObjectPath"], served);
        } else {
            assert_eq!(contract["objectPath"], served);
        }
    }

    #[test]
    fn extension_contract_justfile_names_the_uuid_once() {
        // The install path derives from one variable, and nothing else
        // in the justfile spells the uuid. A second spelling could
        // drift from the first, and the Shell loads an extension only
        // from a directory named exactly as `metadata.json` says.
        let path = format!("{}/../justfile", env!("CARGO_MANIFEST_DIR"));
        let justfile = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let assigned: Vec<&str> = justfile
            .lines()
            .map(str::trim_start)
            .filter_map(|line| line.strip_prefix("ext-uuid := '"))
            .collect();
        assert_eq!(assigned.len(), 1, "the justfile assigns `ext-uuid` once");
        let uuid = assigned[0]
            .strip_suffix('\'')
            .expect("the uuid's closing quote");

        let metadata = extension_metadata();
        assert_eq!(
            uuid,
            metadata["uuid"].as_str().expect("uuid is a string"),
            "the justfile's uuid and metadata.json's have drifted apart"
        );
        let elsewhere = justfile
            .lines()
            .filter(|line| !line.trim_start().starts_with("ext-uuid :=") && line.contains(uuid))
            .count();
        assert_eq!(
            elsewhere, 0,
            "the uuid is spelled nowhere else in the justfile"
        );
    }

    #[test]
    fn check_windows_recipe_cross_checks_every_target_outside_check() {
        // The Windows cross-check recipe (windows-build, W9): checks
        // every target for `x86_64-pc-windows-gnu` and stays out of
        // `check` so the Linux gate never requires the cross tools.
        let path = format!("{}/../justfile", env!("CARGO_MANIFEST_DIR"));
        let justfile = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let lines: Vec<&str> = justfile.lines().map(str::trim_end).collect();
        let start = lines
            .iter()
            .position(|line| line.starts_with("check-windows:"))
            .expect("a `check-windows:` recipe");
        let end = lines[start + 1..]
            .iter()
            .position(|line| !line.is_empty() && !line.starts_with(' ') && !line.starts_with('\t'))
            .map_or(lines.len(), |offset| start + 1 + offset);
        let body = &lines[start + 1..end];
        assert!(
            body.iter().any(|line| {
                line.contains("--target x86_64-pc-windows-gnu") && line.contains("--all-targets")
            }),
            "the `check-windows` body names `--target x86_64-pc-windows-gnu` and `--all-targets`"
        );
        let check_line = lines
            .iter()
            .copied()
            .find(|line| line.starts_with("check:"))
            .expect("a `check:` recipe");
        assert!(
            !check_line.contains("check-windows"),
            "`check:` must not depend on `check-windows`: {check_line}"
        );
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn extension_contract_pins_the_interface_and_the_terminal_title() {
        let contract = extension_contract();

        assert_eq!(contract["interface"], dropterm::core::dbus_state::INTERFACE);
        assert_eq!(
            contract["terminalTitle"],
            crate::executor::TERMINAL_WINDOW_TITLE,
            "the extension matches the terminal window by this title"
        );
    }

    #[test]
    fn extension_contract_metadata_carries_the_five_keys() {
        let metadata = extension_metadata();
        let mut keys: Vec<&str> = metadata
            .as_object()
            .expect("metadata.json is an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "description",
                "name",
                "shell-version",
                "uuid",
                "version-name"
            ]
        );
    }

    #[test]
    fn extension_contract_metadata_pins_the_uuid() {
        let metadata = extension_metadata();
        let uuid = metadata["uuid"].as_str().expect("uuid is a string");

        assert_eq!(uuid, "dropterm@l1br3-io.github.io");
        // The Shell enforces no charset of its own. This is the
        // published rule (gjs.guide, Anatomy of an Extension): two
        // non-empty parts around one `@`, each of letters, digits,
        // period, underscore, and hyphen.
        let (id, namespace) = uuid.split_once('@').expect("the uuid reads `id@namespace`");
        for part in [id, namespace] {
            assert!(!part.is_empty(), "a part of the uuid is empty");
            assert!(
                part.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)),
                "{part} carries a character outside letters, digits, period, underscore, and hyphen"
            );
        }
    }

    #[test]
    fn extension_contract_metadata_pins_the_shell_version_and_the_version_name() {
        let metadata = extension_metadata();

        assert_eq!(metadata["shell-version"], serde_json::json!(["48"]));
        let version_name = metadata["version-name"]
            .as_str()
            .expect("version-name is a string");
        assert_eq!(
            version_name,
            env!("CARGO_PKG_VERSION"),
            "the version the Shell reports is compared after an in-place upgrade"
        );
        // The Shell's rule for the field (same page): 1 to 16
        // characters of letters, digits, space, and period, with at
        // least one letter or digit.
        assert!(
            (1..=16).contains(&version_name.len())
                && version_name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " .".contains(c))
                && version_name.chars().any(|c| c.is_ascii_alphanumeric()),
            "{version_name:?} is not a version the Shell accepts"
        );
    }

    /// Every `(package, version)` pair in this crate's normal
    /// dependency graph, deduplicated — `cargo tree --prefix none`
    /// emits one `name vX.Y.Z (source)` per node.
    #[cfg(target_os = "linux")]
    fn graph_packages() -> Vec<(String, String)> {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let out = Command::new(cargo)
            .args([
                "tree",
                "-p",
                env!("CARGO_PKG_NAME"),
                "-e",
                "normal",
                "--locked",
                "--prefix",
                "none",
            ])
            .output()
            .expect("cargo tree runs");
        assert!(
            out.status.success(),
            "cargo tree failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut pkgs: Vec<(String, String)> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                let name = fields.next()?;
                let version = fields.next()?.strip_prefix('v')?;
                Some((name.to_string(), version.to_string()))
            })
            .collect();
        pkgs.sort_unstable();
        pkgs.dedup();
        pkgs
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_graph_resolves_the_gpui_family_at_the_pin() {
        let pkgs = graph_packages();
        // Non-vacuous: the family must be present at all — an emptied
        // manifest would otherwise pass every version check below. The
        // prefix is gpui-pre (the snapshot family); the Kit's own
        // crates (gpui-component, gpui-base, 0.9.x) ride their own
        // line and are not held to this pin.
        let family: Vec<&(String, String)> = pkgs
            .iter()
            .filter(|(name, _)| name.starts_with("gpui-pre"))
            .collect();
        assert!(
            !family.is_empty(),
            "the gpui-pre snapshot family is in the graph at all"
        );
        for (name, version) in &family {
            // gpui-pre-reqwest rides its own 0.12 line (its semver
            // universe); every other family crate is a 0.3.12 snapshot
            // cut.
            assert!(
                version == "0.3.12" || name == "gpui-pre-reqwest",
                "{name} resolved at {version}, not the ruled 0.3.12 snapshot"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_graph_has_no_kit_aggregate_edges() {
        // C3 (kit-pass): the Kit enters component-only — gpui-component
        // brings gpui-base, never the gpui-kit aggregate, never
        // gpui-shell. Exact names: gpui-kit-assets is a different
        // crate and gpui-base is expected.
        let pkgs = graph_packages();
        for forbidden in ["gpui-shell", "gpui-kit"] {
            assert!(
                !pkgs.iter().any(|(name, _)| name == forbidden),
                "{forbidden} entered the graph — the Kit must stay component-only"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_lock_reconciles_unicode_properties_at_the_spike_pin() {
        // Check 14's one reconciliation (gs-8): gpui_web exact-pins
        // unicode-properties =0.1.3 while libcosmic's chain accepts any
        // 0.1.x, so the one shared lockfile settles at 0.1.3 — and
        // both trees built green there. Pinned here so a future
        // resolution drift fails the gate instead of silently forking
        // or moving the shared version.
        let pkgs = graph_packages();
        let seen: Vec<&(String, String)> = pkgs
            .iter()
            .filter(|(name, _)| name == "unicode-properties")
            .collect();
        assert_eq!(
            seen,
            vec![&("unicode-properties".to_string(), "0.1.3".to_string())],
            "unicode-properties must resolve once, at 0.1.3"
        );
    }

    // --- the Windows exe's resource (windows-release Task 1) ---
    //
    // The exe's icon and version info ride a build script and an
    // .ico built once from the tray PNGs (P70). The pins hold the
    // artifacts to the spec's own words, so a rebuilt icon or a
    // misplaced table fails the gate instead of shipping.

    /// The packed icon: two entries, the tray PNGs' own bytes.
    #[test]
    fn the_windows_icon_is_an_ico_of_the_tray_pngs() {
        // P70/P68: the .ico is built once from the two PNGs the tray
        // rasterizes, packed not re-encoded — each directory entry
        // carries the PNG file's own bytes, so the taskbar and the
        // Alt-Tab list draw exactly what the notification area does.
        let icon_path = format!("{}/../res/icons/dropterm.ico", env!("CARGO_MANIFEST_DIR"));
        let icon = std::fs::read(&icon_path).unwrap_or_else(|err| panic!("{icon_path}: {err}"));
        assert!(icon.len() >= 6, "the .ico holds an ICONDIR: {icon_path}");
        let u16_at = |offset: usize| u16::from_le_bytes([icon[offset], icon[offset + 1]]);
        assert_eq!(u16_at(0), 0, "the ICONDIR's reserved field is zero");
        assert_eq!(u16_at(2), 1, "the ICONDIR's type field is icon (1)");
        assert_eq!(u16_at(4), 2, "the .ico holds two entries, 16 and 32");
        for (entry, (png_name, side)) in [
            (0usize, ("dropterm-16.png", 16u8)),
            (1, ("dropterm-32.png", 32u8)),
        ] {
            let base = 6 + entry * 16;
            assert_eq!(icon[base], side, "entry {entry}'s width byte is {side}");
            assert_eq!(
                icon[base + 1],
                side,
                "entry {entry}'s height byte is {side}"
            );
            assert_eq!(
                icon[base + 2],
                0,
                "entry {entry} is a PNG entry: no palette count"
            );
            assert_eq!(icon[base + 3], 0, "entry {entry}'s reserved byte is zero");
            let bytes_in_res =
                u32::from_le_bytes(icon[base + 8..base + 12].try_into().expect("16-byte entry"));
            let image_offset = u32::from_le_bytes(
                icon[base + 12..base + 16]
                    .try_into()
                    .expect("16-byte entry"),
            ) as usize;
            let png_path = format!("{}/../res/icons/{png_name}", env!("CARGO_MANIFEST_DIR"));
            let png = std::fs::read(&png_path).unwrap_or_else(|err| panic!("{png_path}: {err}"));
            assert_eq!(
                bytes_in_res as usize,
                png.len(),
                "entry {entry} carries {png_name}'s own byte count"
            );
            let end = image_offset + bytes_in_res as usize;
            assert!(
                icon.len() >= end,
                "entry {entry}'s image lies inside the file"
            );
            assert_eq!(
                &icon[image_offset..end],
                png.as_slice(),
                "entry {entry}'s bytes are {png_name}'s own, not a re-encoding"
            );
        }
    }

    /// The resource step is the Windows target's alone, through the
    /// named build dependency.
    #[test]
    fn embed_resource_builds_the_windows_target_alone() {
        // P70: the build dependency is the one resource mechanism,
        // declared once under `[build-dependencies]` — the toolkit's
        // own shape (`gpui-pre-0.3.12` declares it ungated and gates
        // the call), since cargo compiles build scripts with the
        // host's cfg and a target-gated table can never feed a cross
        // build. The call itself sits behind the runtime target
        // check, so the Linux build runs no resource step; no
        // target-gated build-dependencies table declares it twice.
        let path = format!("{}/Cargo.toml", env!("CARGO_MANIFEST_DIR"));
        let manifest = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let start = manifest
            .lines()
            .position(|line| line.trim() == "[build-dependencies]")
            .expect("the manifest names a [build-dependencies] table");
        let table: Vec<&str> = manifest
            .lines()
            .skip(start + 1)
            .take_while(|line| {
                let trimmed = line.trim();
                !trimmed.is_empty() && !trimmed.starts_with('[')
            })
            .collect();
        assert!(
            table
                .iter()
                .any(|line| line.trim() == "embed-resource = \"3\""),
            "the [build-dependencies] table names embed-resource = \"3\": {table:?}"
        );
        let target_gated: Vec<&str> = manifest
            .lines()
            .filter(|line| {
                let trimmed = line.trim();
                trimmed.starts_with('[')
                    && trimmed.ends_with(']')
                    && trimmed.contains(".build-dependencies]")
            })
            .collect();
        assert!(
            target_gated.is_empty(),
            "no target-gated build-dependencies table beside the one: {target_gated:?}"
        );
    }

    // --- the Windows exe's console (windows-release Task 2) ---
    //
    // P71: one dropterm.exe, a GUI program in release builds that
    // attaches to the parent's console for a verb. The pins hold the
    // two halves to the spec's words: the gate over the CLI's fields,
    // and the one crate-level attribute, conditioned so no Linux or
    // debug build compiles it.

    /// A verb or the visibility query attaches to the parent console.
    #[test]
    fn a_verb_or_the_visibility_query_attaches_to_the_parent_console() {
        // P71's gate: the bare launch (double-click, the tray, the
        // login entry) must stay console-free — only a launch that
        // wants to print (`--is-visible`, or any verb) may claim the
        // parent's console.
        let bare = cli::Args {
            is_visible: false,
            hidden: false,
            uris: Vec::new(),
            action: None,
        };
        let query = cli::Args {
            is_visible: true,
            hidden: false,
            uris: Vec::new(),
            action: None,
        };
        let verb = cli::Args {
            is_visible: false,
            hidden: false,
            uris: Vec::new(),
            action: Some(cli::Action::Toggle),
        };
        // The links another program sent are words of their own until
        // `main` maps them, after this gate: a launch holding only
        // links claims no console.
        let links = cli::Args {
            is_visible: false,
            hidden: false,
            uris: vec!["dropterm://dropterm.toggle_status_bar".to_owned()],
            action: None,
        };
        // A login entry's launch (mac-login): the listener boots and
        // prints nothing to anyone, so it claims no console either.
        let hidden_launch = cli::Args {
            is_visible: false,
            hidden: true,
            uris: Vec::new(),
            action: None,
        };
        assert!(
            !cli::wants_parent_console(&hidden_launch),
            "a `--hidden` launch stays console-free"
        );
        assert!(
            !cli::wants_parent_console(&bare),
            "the bare launch stays console-free"
        );
        assert!(
            cli::wants_parent_console(&query),
            "`--is-visible` attaches to the parent console"
        );
        assert!(
            cli::wants_parent_console(&verb),
            "a verb attaches to the parent console"
        );
        assert!(
            !cli::wants_parent_console(&links),
            "a launch holding only links stays console-free"
        );
    }

    /// The Windows release build is a GUI program.
    #[test]
    fn the_windows_release_build_is_a_gui_program() {
        // P71: the subsystem attribute is the one crate-level line,
        // conditioned on the windows release build — no Linux or
        // debug build compiles it, so a debug run keeps its console
        // and the Linux binary never hears of the subsystem. The
        // read stops at the test module, whose own text names the
        // attribute; `cargo fmt` may split the attribute over lines,
        // so the shape is checked on the block, not the line.
        let path = format!("{}/src/main.rs", env!("CARGO_MANIFEST_DIR"));
        let source = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let source = source.split("mod tests").next().expect("main.rs's items");
        let all: Vec<&str> = source.lines().collect();
        let value_lines: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, line)| line.contains("windows_subsystem"))
            .map(|(index, _)| index)
            .collect();
        assert_eq!(
            value_lines.len(),
            1,
            "main.rs sets the windows_subsystem attribute exactly once: {value_lines:?}"
        );
        let value = value_lines[0];
        let opener = all[..value]
            .iter()
            .rposition(|line| line.trim_start().starts_with("#![cfg_attr("))
            .unwrap_or_else(|| {
                panic!("the attribute is a cfg_attr, so a non-matching build compiles nothing")
            });
        let block = all[opener..=value].join("\n");
        assert!(
            block.contains("all(target_os = \"windows\", not(debug_assertions))"),
            "only the windows release build compiles the attribute: {block}"
        );
        assert!(
            all[value].contains("windows_subsystem = \"windows\""),
            "the subsystem is \"windows\", the GUI program: {}",
            all[value]
        );
        assert!(
            all[value].trim().ends_with(")]")
                || all.get(value + 1).is_some_and(|line| line.trim() == ")]"),
            "the attribute closes: {}",
            all.get(value + 1).copied().unwrap_or(all[value])
        );
    }

    // --- the Windows installer's words (windows-release Task 3) ---
    //
    // P73, P74: Inno Setup 6, per user, no login question, the Run
    // value removed on uninstall, the extended completions written
    // where the binary reads them. The script is not unit-testable;
    // its inputs are pinned instead, in the order the spec reads
    // them, so the dry run assembles what the pin read.

    /// The installer is per user and removes its own entries.
    #[test]
    fn the_windows_installer_is_per_user_and_removes_its_own_entries() {
        let path = format!(
            "{}/../res/packaging/windows/dropterm.iss",
            env!("CARGO_MANIFEST_DIR")
        );
        let script = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let at = |needle: &str| {
            script
                .find(needle)
                .unwrap_or_else(|| panic!("the installer script names {needle}"))
        };
        // The spec's read, in order: per user; into the user's
        // Programs folder; the workflow's version token in the output
        // name; the Start-menu entry; the Run value removed on
        // uninstall; the completions file carried to where the
        // binary reads it.
        let mut order = Vec::new();
        order.push(at("PrivilegesRequired=lowest"));
        order.push(at("{localappdata}\\Programs\\DropTerm"));
        order.push(at("DropTerm-Setup-"));
        assert!(
            script.contains("{#DropTermVersion}"),
            "the version is the workflow's preprocessor token"
        );
        order.push(at("{group}"));
        order.push(at("Software\\Microsoft\\Windows\\CurrentVersion\\Run"));
        assert!(
            script.contains("ValueName: \"DropTerm\""),
            "the login entry's value is DropTerm, the name windows-hotkey writes"
        );
        assert!(
            script.contains("uninsdeletevalue"),
            "the Run value is removed on uninstall"
        );
        order.push(at("completions-extended.toml"));
        order.push(at("{localappdata}\\io.github.l1br3_io.dropterm"));
        assert!(
            order.windows(2).all(|pair| pair[0] < pair[1]),
            "the script reads in the spec's order: {order:?}"
        );
        // It removes the files it wrote and nothing else: no
        // UninstallDelete section, no flag that wipes trees.
        assert!(
            !script.contains("[UninstallDelete]"),
            "no [UninstallDelete] section: the settings and the session stay"
        );
        for flag in ["uninsdeletekey", "uninsdeleteifempty", "recursedelete"] {
            assert!(
                !script.contains(flag),
                "no {flag} flag: the uninstaller removes its own entries only"
            );
        }
    }

    // --- the release workflow's Windows half (windows-release Task 4) ---
    //
    // P72, P74: the release workflow builds the installer and the
    // zip on a Windows runner, and the release job waits for them —
    // a tag push must never publish without the Windows assets. The
    // pins read the two workflows as text; the Linux jobs stay
    // byte-identical but for the one `needs` word.

    /// The release workflow builds the Windows assets.
    #[test]
    fn the_release_workflow_builds_the_windows_assets() {
        let path = format!(
            "{}/../.github/workflows/release.yml",
            env!("CARGO_MANIFEST_DIR")
        );
        let yml = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let lines: Vec<&str> = yml.lines().map(str::trim_end).collect();
        // The job: image and toolchain of ci.yml's windows job, the
        // locked release build, the installer compile with the
        // version define, the zip, the upload that fails on no file.
        let start = lines
            .iter()
            .position(|line| line.trim_end() == "  build-windows:")
            .expect("a `build-windows:` job beside `build`");
        let end = lines[start + 1..]
            .iter()
            .position(|line| {
                !line.is_empty() && !line.starts_with("    ") && !line.trim_start().starts_with('#')
            })
            .map_or(lines.len(), |offset| start + 1 + offset);
        let job = &lines[start..end];
        assert!(
            job.iter()
                .any(|line| line.trim() == "runs-on: windows-latest"),
            "the job runs on the ci.yml windows image"
        );
        assert!(
            job.iter()
                .any(|line| line.trim() == "run: cargo build --release --locked -p dropterm"),
            "the release build is locked, no just: {job:?}"
        );
        assert!(
            job.iter().any(|line| line.contains("dropterm.iss")),
            "the compile step names the script"
        );
        assert!(
            job.iter().any(|line| line.contains("DropTermVersion")),
            "the compile step carries the version define"
        );
        assert!(
            job.iter().any(|line| line.contains("x86_64-windows.zip")),
            "a step names the zip's pattern"
        );
        let upload = job
            .iter()
            .position(|line| line.trim().ends_with("uses: actions/upload-artifact@v4"))
            .unwrap_or_else(|| panic!("the job uploads the assets"));
        assert!(
            job[upload..]
                .iter()
                .skip(1)
                .take_while(|line| !line.trim().starts_with("- name:")
                    && !line.trim().starts_with("- uses:"))
                .any(|line| line.trim() == "if-no-files-found: error"),
            "a missing asset fails the job"
        );
        // The release job waits for the Windows build: a tag push
        // never publishes without the assets.
        let needs = lines
            .iter()
            .find(|line| line.trim().starts_with("needs:") && line.contains("build-windows"))
            .unwrap_or_else(|| panic!("the release job's needs names build-windows"));
        assert!(
            needs.contains("vendor") && needs.contains("build") && needs.contains("test"),
            "the needs line keeps its Linux jobs: {needs}"
        );
    }

    /// The CI windows job hands the exe to the walks.
    #[test]
    fn the_ci_windows_job_hands_the_exe_to_the_walks() {
        // The walks install from a build the job uploaded
        // (windows-build's approved default): the debug exe rides
        // every run, and a job whose exe went missing fails there,
        // not in the owner's VM. Green when written — the step is
        // `windows-build`'s already; its red proof is the step's
        // removal, run before this pin landed in the module's
        // history.
        let path = format!("{}/../.github/workflows/ci.yml", env!("CARGO_MANIFEST_DIR"));
        let yml = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let lines: Vec<&str> = yml.lines().map(str::trim_end).collect();
        let start = lines
            .iter()
            .position(|line| line.trim_end() == "  windows:")
            .expect("a `windows:` job");
        let end = lines[start + 1..]
            .iter()
            .position(|line| {
                !line.is_empty() && !line.starts_with("    ") && !line.trim_start().starts_with('#')
            })
            .map_or(lines.len(), |offset| start + 1 + offset);
        let job = &lines[start..end];
        let upload = job
            .iter()
            .position(|line| line.trim() == "uses: actions/upload-artifact@v4")
            .unwrap_or_else(|| panic!("the windows job uploads the exe"));
        assert!(
            job[upload..]
                .iter()
                .any(|line| line.contains("dropterm.exe")),
            "the artifact is the exe"
        );
        assert!(
            job[upload..]
                .iter()
                .take_while(|line| !line.trim().starts_with("- name:")
                    && !line.trim().starts_with("- uses:"))
                .any(|line| line.trim() == "if-no-files-found: error"),
            "a missing exe fails the job"
        );
    }

    // --- README's Windows words (windows-release Task 5) ---
    //
    // The docs say Windows is available and how, and stop planning
    // it. The pins read README and the two site pages; every claim
    // in the section is one a WR row or a marked row names, and
    // none names a walk result or a version.

    /// README carries its Windows section.
    #[test]
    fn the_readme_carries_its_windows_section() {
        let path = format!("{}/../README.md", env!("CARGO_MANIFEST_DIR"));
        let readme = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let installing = readme
            .find("## Installing")
            .expect("README's Installing section");
        let next_section = readme[installing + 1..]
            .find("\n## ")
            .map_or(readme.len(), |offset| installing + 1 + offset);
        readme[installing..next_section]
            .find("### On Windows")
            .expect("an `### On Windows` section inside Installing");
        // The two asset names, the installer's and the zip's.
        assert!(
            readme.contains("DropTerm-Setup-"),
            "README names the installer asset"
        );
        assert!(
            readme.contains("x86_64-windows.zip"),
            "README names the zip asset"
        );
        // The shortcut section names the constraint (windows-hotkey's
        // narrowing, kept here so it cannot revert): no built-in Linux
        // registration; the bind is the user's, macOS and Windows
        // register their own.
        let shortcut = readme
            .find("## Setting up the shortcut")
            .expect("README's Setting up the shortcut section");
        assert!(
            readme[shortcut..].contains("COSMIC has no global-hotkey portal"),
            "the shortcut section names the missing portal, the bind yours"
        );
        assert!(
            readme[shortcut..]
                .contains("on macOS and Windows DropTerm registers its own summon key"),
            "the shortcut section keeps Windows's own registration beside it"
        );
    }

    /// No doc says Windows is still planned.
    #[test]
    fn no_doc_says_windows_is_planned() {
        // The Windows port ships with this module (W17's
        // Linux-only releases end when every module has merged):
        // the availability pages stop planning it. The macOS half
        // stays — the Mac work is the owner's (W4).
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        for (name, path) in [
            ("README", "README.md"),
            ("the FAQ", "docs/docs/faq.md"),
            ("the index", "docs/docs/index.mdx"),
        ] {
            let full = format!("{root}/{path}");
            let text = std::fs::read_to_string(&full).unwrap_or_else(|err| panic!("{full}: {err}"));
            let lowered = text.to_lowercase();
            for phrase in ["windows is planned", "windows are planned"] {
                assert!(!lowered.contains(phrase), "{name} still says `{phrase}`");
            }
        }
    }

    // --- the parity pass's marks (windows-release Task 7) ---
    //
    // Every checklist row carries its Windows mark, so a Windows
    // walker reads the page as a work list and nothing promises what
    // the port has not. The pin scopes to the quick pass first and
    // widens to the whole file before the commit.

    /// Every testing row carries its Windows mark.
    #[test]
    fn every_testing_row_carries_its_windows_mark() {
        let path = format!("{}/../docs/docs/testing.md", env!("CARGO_MANIFEST_DIR"));
        let page = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        // The quick pass first (the chunk's staging); the whole file
        // before the commit.
        let unmarked: Vec<String> = page
            .lines()
            .enumerate()
            // The site rows' Windows mark is deferred to the owner's own
            // later decision (ruling at the windows-release merge,
            // 2026-12-03); they sit outside the parity pass until then.
            .filter(|(_, line)| !line.contains("SITE-w"))
            .filter(|(_, line)| line.trim_start().starts_with("- ["))
            .filter(|(_, line)| {
                !(line.contains("[Windows: applies]")
                    || line.contains("[Windows: not applicable]")
                    || line.contains("[Windows: known gap: "))
            })
            .map(|(index, line)| format!("line {}: {line}", index + 1))
            .collect();
        assert!(
            unmarked.is_empty(),
            "rows without a Windows mark: {}",
            unmarked.join(" | ")
        );
    }

    // --- the release ritual's winget step (winget-package Task 1) ---
    //
    // The doc is the reference and the skill mirrors it, so one pin
    // reads both: a step in one file alone is the drift the skill's
    // contract forbids. The two commands are wingetcreate's two
    // forms, the first submission and every release after, and each
    // points at the installer the release ships.

    /// The release ritual hands over the winget step.
    #[test]
    fn the_release_ritual_hands_over_the_winget_step() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        for (name, path) in [
            ("the doc", "docs/docs/development.md"),
            ("the skill", ".agents/skills/dropterm-release/SKILL.md"),
        ] {
            let full = format!("{root}/{path}");
            let text = std::fs::read_to_string(&full).unwrap_or_else(|err| panic!("{full}: {err}"));
            for needle in [
                "wingetcreate new",
                "wingetcreate update l1br3-io.DropTerm",
                "--submit",
                "DropTerm-Setup-<version>.exe",
            ] {
                assert!(text.contains(needle), "{name} carries `{needle}`");
            }
        }
    }
}
