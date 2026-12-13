use super::*;
use dropterm::core::links::LinkKind;
/// The gesture pins' stage: a pane under the strip, mounted the
/// drawer's way (through the Kit Root).
struct GestureStage {
    pane: Entity<TerminalPane>,
}

/// The probe window's root: gpui demands a Render entity.
struct PureApp;

/// Write bytes straight into the staged engine's term — the
/// engine-pin probe door (`terminal/grid.rs`'s): no PTY, no echo.
/// One `update()` afterwards rebuilds the spotted list the hover's
/// lookup reads.
fn feed_pane(terminal: &Arc<Mutex<Terminal>>, bytes: &[u8]) {
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
    let mut processor: Processor<StdSyncHandler> = Processor::new();
    let mut engine = terminal.lock().expect("engine lock");
    {
        let mut term = engine.term.lock();
        processor.advance(&mut *term, bytes);
    }
    engine.update();
}

/// One frame with the pane's pump stand-in ahead of it: the queued
/// engine events apply through the pane on this thread (the pump's
/// `Wakeup` → `needs_update` ride included), then the paint clock's
/// refresh-then-draw. The old `frame` closures parked so the pump
/// landed between frames; the drained frame is that landing, owned.
fn frame_drained(
    cx: &mut gpui::VisualTestContext,
    pane: &Entity<TerminalPane>,
    events: &mut mpsc::UnboundedReceiver<(TabId, TermEvent)>,
) {
    cx.update(|_, cx| {
        pane.update(cx, |pane, cx| pane.drain_deferred_events(events, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// The ghost's seat: a focused pane under the Kit Root over
/// [`prompt_then_cat`], `gi` typed, the engine showing a suggestion.
/// The caller owes `allow_parking`, the Kit's init, and the key bind.
fn ghost_showing(
    cx: &mut gpui::TestAppContext,
    name: &str,
    config: &dropterm::core::config::DropTermConfig,
) -> (
    Arc<Mutex<Terminal>>,
    std::path::PathBuf,
    Option<String>,
    gpui::VisualTestContext,
) {
    let sink = std::env::temp_dir().join(format!("dropterm-{name}-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&sink);
    let (terminal, _pane, mut visual) =
        pane_under_kit_root(cx, config, prompt_then_cat(&sink, config));
    let cx = &mut visual;
    // A fresh prompt sits at the top of an empty screen (the rows
    // below it stay blank), so the painted check is any row's.
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
        },
        "the prompt never painted",
    );
    // One frame past the paint: the prompt's update adopted it.
    paint_frame(cx);
    cx.simulate_keystrokes("g");
    cx.simulate_keystrokes("i");
    // The update computes the suggestion and the buffer together, so
    // a suggestion alone is not the typed prefix: the tty echoes the
    // two presses as separate reads, and the update that lands the
    // "g" already shows a suggestion for "g". Waiting for the row to
    // hold "gi" catches the update that adopted the whole prefix, and
    // the suffix read below is then the one for "gi".
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.suggestion().is_some()
                && engine.with_buffer(|buffer| {
                    buffer
                        .lines
                        .iter()
                        .any(|line| line.text().contains("P$ gi"))
                })
        },
        "the typed prefix never showed a suggestion",
    );
    let showing = terminal
        .lock()
        .expect("engine lock")
        .suggestion_suffix()
        .map(str::to_owned);
    (terminal, sink, showing, visual)
}

/// A window point over the pane's `row`th row, `cell` cells in plus
/// `fraction` of one — the fraction picks the cell's side, so a
/// press at 0.75 anchors after its character and a drag to 0.25
/// ends before its target's.
fn over_cell(pane: &TerminalPane, row: f32, cell: f32, fraction: f32) -> gpui::Point<Pixels> {
    let (width, height) = {
        let terminal = pane.terminal.lock().expect("engine lock");
        let size = terminal.size();
        (size.cell_width, size.cell_height)
    };
    let origin = *pane.viewport_origin.lock().expect("pane origin");
    point(
        origin.x + px((cell + fraction) * width),
        origin.y + px((row + 0.5) * height),
    )
}

/// One paint-clock frame: the pane's queued events land, then the
/// refresh-then-draw the engine's update rides.
fn paint_frame(cx: &mut gpui::VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// Paint frames until `ready` holds over the engine, ten seconds at
/// most; the pane's visible rows name a timeout.
fn paint_until(
    cx: &mut gpui::VisualTestContext,
    terminal: &Arc<Mutex<Terminal>>,
    ready: impl Fn(&Terminal) -> bool,
    what: &str,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !ready(&terminal.lock().expect("engine lock")) {
        paint_frame(cx);
        assert!(
            std::time::Instant::now() < deadline,
            "{what}: {:?}",
            terminal.lock().expect("engine lock").visible_rows()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Boot a pane in `config` over `argv` — its program the session
/// leader's own, so no child ever holds the foreground — in a window
/// 900 px wide and `height` tall, focused, with the visual context to
/// drive it. The boot rides the pump hand-off (pty-gate-harness): no
/// pump task exists, and the trayed receiver comes back with the pane
/// for the waits that drain it.
#[expect(
    clippy::type_complexity,
    reason = "the boot's whole return: the engine, the pane, its trayed event receiver, and the visual context — a param struct would hide the helper's one-shot shape"
)]
fn pane_over(
    cx: &mut gpui::TestAppContext,
    argv: &[&str],
    config: &dropterm::core::config::DropTermConfig,
    height: f32,
) -> (
    Arc<Mutex<Terminal>>,
    gpui::Entity<TerminalPane>,
    mpsc::UnboundedReceiver<(TabId, TermEvent)>,
    gpui::VisualTestContext,
) {
    cx.update(gpui_component::init);
    let _handoff = PanePumpHandoff::arm();
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: argv[0].to_string(),
                args: argv[1..].iter().map(|arg| (*arg).to_string()).collect(),
                cwd: None,
                env: std::collections::HashMap::default(),
                spawned_as: "sh".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let events = take_boot_events();
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(900.), px(height)),
                    })),
                    ..Default::default()
                },
                |_, _| pane.clone(),
            )
        })
        .expect("open the pane's window");
    let mut visual = gpui::VisualTestContext::from_window(handle.into(), cx);
    let cx = &mut visual;
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        window.focus(&pane.read(cx).focus_handle(), cx);
    });
    (terminal, pane, events, visual)
}

/// Boot `request` under the Kit Root, focus the pane, and hand back
/// the engine, the pane, and the visual context that drives it.
fn pane_under_kit_root(
    cx: &mut gpui::TestAppContext,
    config: &dropterm::core::config::DropTermConfig,
    request: PaneRequest,
) -> (
    Arc<Mutex<Terminal>>,
    gpui::Entity<TerminalPane>,
    gpui::VisualTestContext,
) {
    let (terminal, pane) = cx
        .update(|cx| boot_pane(cx, config, request, None, TabId(0), None))
        .expect("boot the pane");
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(600.), px(400.)),
                    })),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| gpui_component::Root::new(pane.clone(), window, cx)),
            )
        })
        .expect("open the pane's window");
    let mut visual = gpui::VisualTestContext::from_window(handle.into(), cx);
    let cx = &mut visual;
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        window.focus(&pane.read(cx).focus_handle(), cx);
    });
    (terminal, pane, visual)
}

/// The witness file's first non-empty read (five seconds at most).
fn poll_witness(sink: &std::path::Path) -> String {
    for _ in 0..500 {
        if let Ok(read) = std::fs::read_to_string(sink)
            && !read.is_empty()
        {
            return read;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    String::new()
}

/// The witness file's content once it has stopped growing (a third
/// of a second quiet, five seconds at most): for a reader that
/// writes as the bytes arrive, not a line at a time.
fn poll_witness_quiet(sink: &std::path::Path) -> String {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut settled = String::new();
    let mut quiet_for = 0;
    while std::time::Instant::now() < deadline {
        let read = std::fs::read_to_string(sink).unwrap_or_default();
        if read == settled && !read.is_empty() {
            quiet_for += 1;
            if quiet_for >= 30 {
                return read;
            }
        } else {
            quiet_for = 0;
            settled = read;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    settled
}

fn profile_command(name: &str, command: &str) -> dropterm::core::spawn::SpawnCommand {
    dropterm::core::spawn::SpawnCommand::Profile {
        name: name.to_string(),
        command: command.to_string(),
        cwd: None,
        env: None,
    }
}

/// A `/bin/sh` spawn whose session leader is the reader: the shell
/// prints `P$ `, then execs `cat` with the witness as its stdout. No
/// child ever holds the foreground, and echo stays on, so the typed
/// text reaches the grid.
fn prompt_then_cat(
    sink: &std::path::Path,
    config: &dropterm::core::config::DropTermConfig,
) -> PaneRequest {
    PaneRequest {
        program: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            format!("printf 'P$ '; exec cat > '{}'", sink.display()),
        ],
        cwd: None,
        env: std::collections::HashMap::default(),
        spawned_as: "sh".to_string(),
        spawn_wsl: None,
        profile_id: None,
        appearance: PaneAppearance {
            colors: boot_colors(config, &[]),
            font_size: config.font_size,
            scrollback: config.scrollback_lines,
            font_name: config.font_name.clone(),
            opacity: config.opacity,
        },
    }
}

fn px_bounds(width: f32, height: f32) -> gpui::Bounds<Pixels> {
    gpui::Bounds {
        origin: gpui::Point::new(px(0.), px(0.)),
        size: gpui::Size::new(px(width), px(height)),
    }
}

fn request_config() -> dropterm::core::config::DropTermConfig {
    dropterm::core::config::DropTermConfig {
        shell: Some("/bin/sh".to_string()),
        // The fixture's spawns stay unintegrated (shell-integration
        // SI-6): these pins own the boot shape's argv exactly, and a
        // seat materializing into the real cache from the test suite
        // is nobody's fixture. `/bin/sh` itself would skip anyway —
        // this makes it the switch's skip, no fs touch at all; the
        // routing pin below holds the seam.
        shell_integration: false,
        ..dropterm::core::config::DropTermConfig::default()
    }
}

/// A rich-mode config with the popup off: the menu is never open
/// behind the pin's dispatches, so each press meets a closed one.
fn rich_config() -> dropterm::core::config::DropTermConfig {
    dropterm::core::config::DropTermConfig {
        input_mode: dropterm::core::config::InputMode::Rich,
        input_auto_popup: false,
        ..request_config()
    }
}

/// The columns a Copy would take: the standing selection's first and
/// last on its one row, `None` with nothing standing.
fn selected_columns(terminal: &Arc<Mutex<Terminal>>) -> Option<(usize, usize)> {
    let terminal = terminal.lock().expect("engine lock");
    let term = terminal.term.lock();
    term.selection
        .as_ref()
        .and_then(|selection| selection.to_range(&term))
        .map(|range| (range.start.column.0, range.end.column.0))
}

/// [`staged_pane`] over a chosen program — the reporting pins' own
/// child, which has to speak (enable mouse tracking, record its
/// stdin) where the selection pins' `sleep` stays silent. `signals`
/// hands the pane its shell channel (`None` keeps the walk shape);
/// the hover pins read the pane's handed-up signals through it.
fn staged_pane_over(
    cx: &mut gpui::TestAppContext,
    program: &str,
    args: &[&str],
    signals: Option<std::sync::mpsc::Sender<PaneSignal>>,
) -> (
    gpui::VisualTestContext,
    Arc<Mutex<Terminal>>,
    Entity<TerminalPane>,
) {
    // The tab pin's own switch: the boot pre-warms the suggestion
    // generators on worker threads, and a landing worker wakes the
    // pane's pump off the test's thread.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    let config = request_config();
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: program.to_string(),
                args: args.iter().map(|arg| (*arg).to_string()).collect(),
                cwd: None,
                env: std::collections::HashMap::default(),
                spawned_as: "sh".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(&config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, &config, request, None, TabId(0), signals)
        })
        .expect("boot the quiet pane");
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(px_bounds(900., 600.))),
                    ..Default::default()
                },
                |window, cx| {
                    let stage = cx.new(|_| GestureStage { pane: pane.clone() });
                    cx.new(|cx| gpui_component::Root::new(stage, window, cx))
                },
            )
        })
        .expect("open the stage's window");
    let mut cx = gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    (cx, terminal, pane)
}

/// A staged pane whose shell channel stands: the hover pins read the
/// pane's handed-up signals through the returned receiver.
fn staged_pane_with_signals(
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::VisualTestContext,
    Arc<Mutex<Terminal>>,
    Entity<TerminalPane>,
    std::sync::mpsc::Receiver<PaneSignal>,
) {
    let (tx, rx) = std::sync::mpsc::channel();
    let (cx, terminal, pane) = staged_pane_over(cx, "/bin/sleep", &["60"], Some(tx));
    (cx, terminal, pane, rx)
}

/// The staged menu's rows: `count` history lines.
fn staged_rows(count: usize) -> Vec<dropterm::core::terminal::suggest::MenuCandidate> {
    use dropterm::core::terminal::suggest::SuggestionSource;
    (0..count)
        .map(|index| dropterm::core::terminal::suggest::MenuCandidate {
            label: format!("sleep-{index}"),
            suffix: String::new(),
            description: None,
            source: SuggestionSource::History,
        })
        .collect()
}

/// The armed boot's one trayed receiver (pty-gate-harness): one boot,
/// one entry, in boot order.
fn take_boot_events() -> mpsc::UnboundedReceiver<(TabId, TermEvent)> {
    let mut tray = take_deferred_pane_events();
    assert_eq!(
        tray.len(),
        1,
        "one armed boot trays exactly one receiver: {} entries",
        tray.len()
    );
    tray.pop().expect("the tray held the boot's receiver")
}

mod context_menu_rows;
mod covering_report;
mod event_hooks;
mod grid_padding;
mod key_delivery;
mod keybind_clear;
mod link_hover;
mod link_open;
mod live_appearance;
mod paint;
mod pane_request;
mod pointer;
mod select_accuracy;
mod suggest_keys;
mod suggest_overlay;
mod terminal_scrollbar;
mod windows_wsl;
mod zero_width_frame;
