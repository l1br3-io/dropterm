use super::*;
// --- Tab on the dispatched key: types at once, or steps aside (the
// --- owner's 2026-11-29 ruling) ---

/// A focused rich pane over [`prompt_then_cat`] at its bare prompt:
/// the prompt adopted, the overlays live, nothing typed.
fn bare_rich_pane(
    cx: &mut gpui::TestAppContext,
    name: &str,
    config: &dropterm::core::config::DropTermConfig,
) -> (
    Arc<Mutex<Terminal>>,
    std::path::PathBuf,
    gpui::VisualTestContext,
) {
    let sink = std::env::temp_dir().join(format!("dropterm-{name}-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&sink);
    let (terminal, _pane, mut visual) =
        pane_under_kit_root(cx, config, prompt_then_cat(&sink, config));
    let cx = &mut visual;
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
    assert!(
        terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: the overlays are live at the prompt"
    );
    (terminal, sink, visual)
}

/// The tests' temp base. The typed-line tests scrape the cursor's
/// one grid row (the engine's own read), so a typed `cd <path>` must
/// fit that row: macOS's per-user temp seat is a ~50-character path
/// that wraps the line a 71-column grid cannot hold, and the scrape
/// then reads a fragment. A short base keeps the line single-row on
/// every OS; Linux's `temp_dir()` is `/tmp` already.
fn test_temp_base() -> std::path::PathBuf {
    if cfg!(target_os = "macos") {
        std::path::PathBuf::from("/tmp")
    } else {
        std::env::temp_dir()
    }
}

/// A private directory for the Tab pins: a path under it was in no
/// history when the test began, and the view harness seeds its panes
/// from the real history store, so nothing but the path provider can
/// extend a token inside it.
fn tab_fixture(name: &str, entries: &[&str]) -> std::path::PathBuf {
    let dir = test_temp_base().join(format!("dropterm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for entry in entries {
        std::fs::create_dir_all(dir.join(entry)).expect("fixture entry");
    }
    dir
}

/// Dispatch `line` at the prompt: `cd` and the space as keystrokes,
/// the path as typed characters.
fn type_a_cd_line(cx: &mut gpui::VisualTestContext, path: &str) {
    cx.simulate_keystrokes("c");
    cx.simulate_keystrokes("d");
    cx.simulate_keystrokes("space");
    cx.simulate_input(path);
}

#[gpui::test]
fn a_tab_with_nothing_to_type_reaches_the_shell_in_rich_mode(cx: &mut gpui::TestAppContext) {
    // The ruling's yield half, on the dispatched key: a token no row
    // extends leaves the menu closed, and the shell gets its own Tab
    // byte. The opener used to swallow the press into a list it could
    // only cycle.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let dir = tab_fixture("rich-tab-yield", &[]);
    let path = format!("{}/Docx", dir.display());
    let (terminal, sink, mut visual) = bare_rich_pane(cx, "rich-tab-yield-pane", &config);
    let cx = &mut visual;

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == typed,
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the popup is off, no list shows"
    );

    cx.simulate_keystrokes("tab");
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "nothing to type: no list opened"
    );
    // Enter flushes the witness's canonical line.
    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{typed}\t\n"),
        "a Tab with nothing to type is the shell's own byte"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn a_tab_types_a_lone_rows_letters_in_rich_mode(cx: &mut gpui::TestAppContext) {
    // The ruling's typing half: the directory holds one entry,
    // `Documents/`, and one Tab completes `Doc` to it. No list is
    // left to show, no space follows a path separator, and the shell
    // never sees the Tab byte.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let dir = tab_fixture("rich-tab-fill", &["Documents"]);
    let path = format!("{}/Doc", dir.display());
    let (terminal, sink, mut visual) = bare_rich_pane(cx, "rich-tab-fill-pane", &config);
    let cx = &mut visual;

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == typed,
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the popup is off, no list shows"
    );

    cx.simulate_keystrokes("tab");
    let filled = format!("cd {path}uments/");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == filled,
        "the Tab never typed the row's letters",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "one row standing: no list left to show"
    );
    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{filled}\n"),
        "the Tab typed the row's letters; the Tab byte never reached the shell"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

// --- Ctrl+Space on the dispatched key: shows the list or hides it (the
// --- owner's 2026-11-29 ruling) ---

#[gpui::test]
fn ctrl_space_opens_and_closes_the_list_and_types_nothing_in_rich_mode(
    cx: &mut gpui::TestAppContext,
) {
    // The chord with the popup off, so no press but its own opens the
    // list: one Ctrl+Space shows it over the typed line, the second
    // hides it, and neither lands a byte on the shell's line. The
    // witness is the proof: Enter runs the line exactly as typed, with
    // no NUL in it.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let dir = tab_fixture("rich-ctrl-space", &["Documents", "Docs"]);
    let path = format!("{}/Doc", dir.display());
    let (terminal, sink, mut visual) = bare_rich_pane(cx, "rich-ctrl-space-pane", &config);
    let cx = &mut visual;

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == typed,
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the popup is off, no list shows"
    );

    cx.simulate_keystrokes("ctrl-space");
    paint_frame(cx);
    assert!(
        terminal.lock().expect("engine lock").menu_is_open(),
        "the first Ctrl+Space opens the list"
    );
    // The pane harness boots its pane with no specs table and nothing
    // loads one, so the menu leads with its wait row; past it the rows
    // are the directory's two entries.
    let mut rows: Vec<String> = terminal
        .lock()
        .expect("engine lock")
        .menu_rows()
        .iter()
        .filter(|row| row.label != "Loading completions…")
        .map(|row| row.label.clone())
        .collect();
    rows.sort();
    assert_eq!(
        rows,
        vec!["Docs/".to_string(), "Documents/".to_string()],
        "the rows are the directory's two entries"
    );

    cx.simulate_keystrokes("ctrl-space");
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the second Ctrl+Space closes the list"
    );

    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{typed}\n"),
        "neither press reached the shell: the witness holds the typed line and its newline alone"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn ctrl_space_with_nothing_to_show_is_the_shells_nul_byte_in_rich_mode(
    cx: &mut gpui::TestAppContext,
) {
    // The decline on the dispatched key (the owner's 2026-11-29
    // ruling): DropTerm takes the key only when it has something to
    // show. A token no row extends leaves the list closed, and the
    // press is the shell's own NUL byte, between the typed line and
    // the newline Enter sends.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let dir = tab_fixture("rich-ctrl-space-nul", &[]);
    let path = format!("{}/Docx", dir.display());
    let (terminal, sink, mut visual) = bare_rich_pane(cx, "rich-ctrl-space-nul-pane", &config);
    let cx = &mut visual;

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == typed,
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the popup is off, no list shows"
    );

    cx.simulate_keystrokes("ctrl-space");
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "nothing to show: no list opened"
    );
    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{typed}\x00\n"),
        "a Ctrl+Space with nothing to show is the shell's own NUL byte"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn ctrl_space_is_the_shells_nul_byte_in_native_mode(cx: &mut gpui::TestAppContext) {
    // `native` never had a list, so the chord is unchanged there. The
    // witness's tty goes raw with echo off once the prompt has
    // printed, so `cat` records exactly what the pane wrote, with no
    // line discipline in between: the press is seen alone, with no
    // Enter.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = dropterm::core::config::DropTermConfig {
        input_mode: dropterm::core::config::InputMode::Native,
        ..request_config()
    };
    let sink = std::env::temp_dir().join(format!(
        "dropterm-native-ctrl-space-{}.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&sink);
    let request = PaneRequest {
        program: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            format!(
                "printf 'P$ '; stty raw -echo 2>/dev/null; exec cat > '{}'",
                sink.display()
            ),
        ],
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
    let (terminal, _pane, mut visual) = pane_under_kit_root(cx, &config, request);
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
        },
        "the prompt never painted",
    );
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: a native pane's overlays are never live"
    );

    cx.simulate_keystrokes("ctrl-space");

    assert_eq!(
        poll_witness_quiet(&sink),
        "\x00",
        "in native mode Ctrl+Space is the shell's own NUL byte, and nothing else was sent"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn ctrl_space_with_something_to_show_is_the_shells_nul_byte_in_native_mode(
    cx: &mut gpui::TestAppContext,
) {
    // The guard for the arm's place in the routing: after the return
    // that stands a not-live pane aside, and `native` is never live.
    // The engine's opener asks no input mode, so that place alone
    // keeps a native pane's typed line from opening the engine's list
    // and swallowing the press. The bare-prompt pin above cannot see
    // an arm moved above the return (nothing typed, nothing to open);
    // this one types a word a row extends.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = dropterm::core::config::DropTermConfig {
        input_mode: dropterm::core::config::InputMode::Native,
        // The popup off, so the stage is plain: `native` keeps the
        // popup's own old chain, which opens an engine list nothing
        // paints.
        input_auto_popup: false,
        ..request_config()
    };
    let dir = tab_fixture("native-ctrl-space-row", &["Documents", "Docs"]);
    let path = format!("{}/Doc", dir.display());
    let sink = std::env::temp_dir().join(format!(
        "dropterm-native-ctrl-space-row-{}.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&sink);
    let (terminal, _pane, mut visual) =
        pane_under_kit_root(cx, &config, prompt_then_cat(&sink, &config));
    let cx = &mut visual;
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
    assert!(
        !terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: a native pane's overlays are never live"
    );

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| {
                buffer
                    .lines
                    .iter()
                    .any(|line| line.text().contains(path.as_str()))
            })
        },
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: no list shows before the press"
    );

    cx.simulate_keystrokes("ctrl-space");
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the engine's list did not open: a native pane is never live, a row to show or not"
    );
    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{typed}\x00\n"),
        "a native pane's Ctrl+Space is the shell's own NUL byte, a row to show or not"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

// --- the ghost's dismiss key: the owner's 2026-11-30 report ("the
// --- ghosty always shows up, I need to press space twice to clear it") ---

#[gpui::test]
fn a_live_rich_pane_darkens_the_ghost_on_escape(cx: &mut gpui::TestAppContext) {
    // Escape is the ghost's dismiss key while it shows. Before: the
    // engine re-derived the suggestion on every update over the same
    // typed line, so no key that left the line alone could clear it -
    // the press went to the shell and the ghost stood; only a space
    // or an erase shook it. Now the press is DropTerm's - no byte
    // reaches the shell - and the ghost stays dark over the untouched
    // line, frame after frame, until a keystroke changes the line.
    // With nothing showing, the next Escape is the shell's own.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "rich-dismiss", &config);
    let cx = &mut visual;
    let suffix = showing.expect("the pin's own stage: a suggestion shows");
    let line_reads = |engine: &Terminal, text: &str| {
        engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains(text)))
    };

    cx.simulate_keystrokes("escape");
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "the press darkens the ghost at once"
    );
    paint_frame(cx);
    paint_frame(cx);
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "the untouched line re-derives nothing: the ghost stays dark"
    );

    // The next keystroke's echo is a new line, and the ghost derives
    // over it again - here the very line it was dismissed on, typed
    // back after an erase.
    cx.simulate_keystrokes("backspace");
    paint_until(
        cx,
        &terminal,
        |engine| line_reads(engine, "P$ g") && !line_reads(engine, "P$ gi"),
        "the backspace never echoed",
    );
    cx.simulate_keystrokes("i");
    paint_until(
        cx,
        &terminal,
        |engine| line_reads(engine, "P$ gi") && engine.suggestion_suffix() == Some(suffix.as_str()),
        "the retyped line never showed its suggestion again",
    );

    // The new line takes its own dismiss, and with nothing showing
    // the next Escape is the shell's own byte: the witness carries
    // that one Escape and nothing of the suffix.
    cx.simulate_keystrokes("escape");
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "the retyped line's ghost dismisses too"
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        "gi\x1b\n",
        "a dismiss press writes nothing; with nothing showing, Escape reaches the shell \
         while the engine showed {suffix:?}"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn an_escape_press_closes_the_showing_menu_and_darkens_the_ghost(cx: &mut gpui::TestAppContext) {
    // One press, both overlays: with the menu showing, Escape is the
    // menu's own close - and the ghost behind it falls with the list,
    // instead of standing over the line the user just cleared.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "rich-dismiss-menu", &config);
    let cx = &mut visual;
    let suffix = showing.expect("the pin's own stage: a suggestion shows");

    // A showing menu over the line, staged through the engine's seam;
    // the ghost stands behind it.
    terminal
        .lock()
        .expect("engine lock")
        .stage_menu(staged_rows(2));
    assert!(
        terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the menu shows"
    );
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion_suffix(),
        Some(suffix.as_str()),
        "the pin's own stage: the ghost shows behind the menu"
    );

    cx.simulate_keystrokes("escape");
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the menu closed"
    );
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "and the ghost fell with it"
    );
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the menu stays closed"
    );
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "and the ghost stays dark"
    );

    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        "gi\n",
        "the one press spent nothing: neither the suffix nor Escape's own byte reached the shell"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn a_stood_aside_rich_pane_forwards_escape(cx: &mut gpui::TestAppContext) {
    // The focus gate, the accept's twin: a stood-aside rich pane
    // routes nothing, so an Escape press with a suggestion showing is
    // the shell's own key, byte for byte - the ghost's dismiss is the
    // live pane's alone.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "rich-aside-escape", &config);
    let cx = &mut visual;
    terminal.lock().expect("engine lock").set_focused(false);
    assert!(
        !terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: the overlays stand aside"
    );

    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        "gi\x1b\n",
        "a stood-aside rich pane forwards Escape while the engine shows {showing:?}: \
         the line gains the key's bytes and nothing of the suffix"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn a_native_escape_press_reaches_the_shell(cx: &mut gpui::TestAppContext) {
    // `native`, the default, claims no key: with the engine showing a
    // suggestion (which native never paints), an Escape press is the
    // shell's own key - the dismiss belongs to the rich overlay lane.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let mut config = request_config();
    config.input_menu = false;
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "native-escape", &config);
    let cx = &mut visual;

    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        "gi\x1b\n",
        "in native an Escape press is the shell's own key while the engine shows {showing:?}"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- the focus gate across the drop-down's windows: the owner's
// 2026-11-29 report ("autocomplete does not work on tab 1 ... when I
// closed the terminal and comeback, but it works with tab 2") ---

/// The drawer's tab mount in miniature: one pane mounted at a time -
/// the active tab's - and the mounted one takes the keyboard by
/// construction, so a switch blurs the tab the user leaves. The
/// swap's repair is the shell's own (`Shell::render`): the outgoing
/// pane's handle outlives its element, so the active pane takes the
/// keyboard back before it renders.
struct TwoTabs {
    panes: [Entity<TerminalPane>; 2],
    active: usize,
}

impl gpui::Render for TwoTabs {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let active = self.panes[self.active].clone();
        if let Some(focused) = window.focused(cx)
            && active.read(cx).focus_handle() != focused
            && self
                .panes
                .iter()
                .any(|pane| pane.read(cx).focus_handle() == focused)
        {
            active.read(cx).focus_handle().focus(window, cx);
        }
        div().size_full().child(active)
    }
}

/// The engine's focus gate - the fact the ghost and the menu stand
/// aside on, whatever the grid holds.
fn reads_focused(terminal: &Arc<Mutex<Terminal>>) -> bool {
    terminal
        .lock()
        .expect("engine lock")
        .overlay_gates()
        .focused
}

/// The tab switch: `tab` mounts and takes the keyboard, the pane
/// left behind unmounts.
fn switch_to(cx: &mut gpui::VisualTestContext, host: &Entity<TwoTabs>, tab: usize) {
    cx.update(|_, cx| {
        host.update(cx, |host, cx| {
            host.active = tab;
            cx.notify();
        });
    });
    paint_frame(cx);
}

/// The window holds the keyboard, as a summoned drop-down's does -
/// and until it does, the test platform's window reports itself
/// inactive and no focus event of ours carries a path.
fn take_keyboard(cx: &mut gpui::VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    paint_frame(cx);
}

/// Two booted prompt-then-cat tabs: their engines, the host, and the
/// witness files.
type TwoPromptTabs = (
    Arc<Mutex<Terminal>>,
    Arc<Mutex<Terminal>>,
    Entity<TwoTabs>,
    [std::path::PathBuf; 2],
);

/// Two prompt-then-cat tabs on the two-tab host, booted and not yet
/// shown.
fn two_prompt_tabs(
    cx: &mut gpui::TestAppContext,
    config: &dropterm::core::config::DropTermConfig,
) -> TwoPromptTabs {
    let sinks = [
        std::env::temp_dir().join(format!("dropterm-rewire-first-{}.txt", std::process::id())),
        std::env::temp_dir().join(format!("dropterm-rewire-second-{}.txt", std::process::id())),
    ];
    let _ = std::fs::remove_file(&sinks[0]);
    let _ = std::fs::remove_file(&sinks[1]);
    cx.update(|cx| {
        let boot = |cx: &mut gpui::App, request: PaneRequest, id: TabId| {
            boot_pane(cx, config, request, None, id, None).expect("boot a tab")
        };
        let (first, first_pane) = boot(cx, prompt_then_cat(&sinks[0], config), TabId(0));
        let (second, second_pane) = boot(cx, prompt_then_cat(&sinks[1], config), TabId(1));
        let host = cx.new(|_| TwoTabs {
            panes: [first_pane, second_pane],
            active: 0,
        });
        (first, second, host, sinks)
    })
}

/// One show: the drop-down's window opens over the same tabs and
/// takes the keyboard; its context comes back to drive it.
fn summon(cx: &mut gpui::TestAppContext, host: &Entity<TwoTabs>) -> gpui::VisualTestContext {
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
                |_, _| host.clone(),
            )
        })
        .expect("open the drop-down's window");
    let mut shown = gpui::VisualTestContext::from_window(handle.into(), cx);
    take_keyboard(&mut shown);
    shown
}

#[gpui::test]
fn a_left_tab_suggests_again_once_a_new_window_hosts_it(cx: &mut gpui::TestAppContext) {
    // Every hide destroys the drop-down's window and every show opens
    // a new one, and a focus listener belongs to the window it was
    // registered on. Before the fix a pane wired once, into its first
    // window, so its engine's focus flag froze at whatever it read
    // when that window died: a tab the user left before the hide
    // stayed unfocused for the rest of the run - its ghost and menu
    // silent, its caret and keys untouched - while a tab never left,
    // or never shown, still read focused. The tab that ran the
    // program is simply the one the user tends to leave; the program
    // itself is no party to it.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (first, second, host, sinks) = two_prompt_tabs(cx, &config);
    let mut shown = summon(cx, &host);
    let prompt_painted = |engine: &Terminal| {
        engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
    };
    paint_until(
        &mut shown,
        &first,
        prompt_painted,
        "the first tab's prompt never painted",
    );
    paint_frame(&mut shown);
    shown.simulate_keystrokes("g");
    shown.simulate_keystrokes("i");
    paint_until(
        &mut shown,
        &first,
        |engine| engine.suggestion().is_some() && prompt_painted(engine),
        "the typed prefix never showed a suggestion",
    );
    assert!(
        reads_focused(&first),
        "the pin's own stage: the first tab suggests, focused"
    );

    // Leaving the tab for the second: the blur lands through the
    // first window's listener.
    switch_to(&mut shown, &host, 1);
    assert!(
        !reads_focused(&first),
        "the pin's own stage: the left tab read unfocused in the first window"
    );

    // The hide, then the return: a new window hosts the same tabs.
    shown.update(|window, _| window.remove_window());
    cx.run_until_parked();
    let mut returned = summon(cx, &host);

    // Back on the first tab - the user's return to the tab they left.
    switch_to(&mut returned, &host, 0);
    assert!(
        reads_focused(&first),
        "a left tab reads focused again in the window that now hosts it"
    );
    paint_until(
        &mut returned,
        &first,
        |engine| engine.suggestion().is_some(),
        "the ghost never returned to the left tab",
    );

    // The new window's listeners are live ones: leaving again blurs
    // there too, and returning focuses.
    switch_to(&mut returned, &host, 1);
    assert!(
        !reads_focused(&first),
        "leaving the tab in the new window blurs it there"
    );
    assert!(
        reads_focused(&second),
        "and the tab mounted in its place reads focused"
    );
    switch_to(&mut returned, &host, 0);
    assert!(
        reads_focused(&first),
        "returning to the tab in the new window focuses it there"
    );

    // The engines outlive the pin (the tab pin's own note).
    std::mem::forget(first);
    std::mem::forget(second);
    for sink in sinks {
        let _ = std::fs::remove_file(sink);
    }
}
