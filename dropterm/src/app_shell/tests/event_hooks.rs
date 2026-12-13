use super::*;
// --- event-hooks Task EH2: the focus pair off the poll transition ---

/// A scratch plugins dir holding one probe script (the view tests'
/// own `PluginsDir` shape).
struct FocusPluginsDir(std::path::PathBuf);

impl FocusPluginsDir {
    fn new(tag: &str, script: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = format!(
            "dropterm-eh2-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(path.join("probe")).expect("create scratch plugin dir");
        std::fs::write(path.join("probe").join("plugin.lua"), script).expect("write probe script");
        Self(path)
    }
}

impl Drop for FocusPluginsDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The event-hooks EH2 scaffold: a shell whose Lua host stands
/// over the given plugins dir (a real dir opens the gate and
/// loads its script; a missing one is the closed-gate norm), one
/// tab in the list, no panes — the focus pair reads only the tab
/// id. The windowed context rides home with the shell (updates
/// need the visual context).
fn shell_over_lua_plugins(
    cx: &mut gpui::TestAppContext,
    plugins_dir: std::path::PathBuf,
) -> (Entity<Shell>, TabId, &mut gpui::VisualTestContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let config = DropTermConfig::default();
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let mut tabs = tab_bar::TabList::default();
    let tab = tabs.spawn(false);
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                Some(cli::Action::default()),
                tabs,
                HashMap::new(),
                config.clone(),
                signals_tx.clone(),
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                dropterm::core::lua_host::LuaHost::new(plugins_dir),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    (shell, tab, cx)
}

#[gpui::test]
fn focus_transitions_forward_once_per_flip(cx: &mut gpui::TestAppContext) {
    // EH2's pin: the poll's transitions deliver exactly one bus
    // event per real flip — focus-gained with the newly active
    // tab, focus-lost with the one that lost — and steady polling
    // delivers nothing. A first-ever LOST (the seatless rest
    // state's read) is no flip of anything gained and forwards
    // nothing, mirroring the focus-loss wiring's own guard.
    let script = r"
local d = require('dropterm')
d.on('focus-gained', function(p) print('EH focus-gained tab=' .. tostring(p.tab)) end)
d.on('focus-lost', function(p) print('EH focus-lost tab=' .. tostring(p.tab)) end)
";
    let dir = FocusPluginsDir::new("flips", script);
    let (shell, tab, cx) = shell_over_lua_plugins(cx, dir.0.clone());
    let expected_tab = tab.0;
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.note_activation(false); // first-ever LOST: no flip
            shell.note_activation(true); // gained
            shell.note_activation(false); // lost
            shell.note_activation(false); // steady poll: no flip
            shell.note_activation(true); // gained again
            shell.forward_lua_focus_flips(); // the tick's apply point
        });
    });
    let through_lost = shell_lua_lines_until(&shell, cx, |line| {
        line.contains(&format!("EH focus-lost tab={expected_tab}"))
    });
    let after_lost = shell_lua_lines_until(&shell, cx, |line| {
        line.contains(&format!("EH focus-gained tab={expected_tab}"))
    });
    let seq: Vec<String> = through_lost
        .iter()
        .chain(after_lost.iter())
        .filter_map(|line| line.split("EH ").nth(1))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        seq,
        [
            format!("focus-gained tab={expected_tab}"),
            format!("focus-lost tab={expected_tab}"),
            format!("focus-gained tab={expected_tab}"),
        ],
        "one event per real flip, the transitioning tab each way — saw \
             {through_lost:?} {after_lost:?}"
    );
}

#[gpui::test]
fn focus_flips_reach_the_channel_in_every_session(cx: &mut gpui::TestAppContext) {
    // The bus stands in every session (panel-bands decision 11):
    // with no plugins dir at all a focus flip still reaches the
    // channel, and the flip is a work item that wakes the host.
    // The pin was `focus_flips_without_plugins_never_reach_the_
    // channel`, the closed-gate norm, reshaped on purpose.
    let absent =
        std::env::temp_dir().join(format!("dropterm-eh2-absent-{}-never", std::process::id()));
    let (shell, _tab, cx) = shell_over_lua_plugins(cx, absent);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.note_activation(true);
            shell.note_activation(false);
            shell.forward_lua_focus_flips();
        });
        let spawned = shell.read(cx).lua_host.spawned();
        assert!(
            spawned,
            "a focus flip on the standing bus reaches the channel and wakes the host"
        );
    });
}

// --- event-cwd Task 2: a moved directory reaches the bus ---

#[gpui::test]
fn a_moved_directory_reaches_the_bus_once_per_move(cx: &mut gpui::TestAppContext) {
    // event-cwd's pin: the title sync's latch step answers a move only
    // when the working directory moves to a different known directory,
    // and the forward delivers one `cwd-changed` per move, in order,
    // with the tab and the directory. The floor carries no panes, so
    // the latches hand the poll's facts to the step directly.
    let script = r"
local d = require('dropterm')
d.on('cwd-changed', function(p) print('EH cwd-changed tab=' .. tostring(p.tab) .. ' cwd=' .. tostring(p.cwd)) end)
";
    let dir = FocusPluginsDir::new("cwd", script);
    let (shell, tab, cx) = shell_over_lua_plugins(cx, dir.0.clone());
    let one = std::path::PathBuf::from("/tmp/one");
    let two = std::path::PathBuf::from("/tmp/two");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut moved = Vec::new();
            // No directory, then /tmp/one: a move. The same again: none.
            moved.extend(shell.latch_tab_facts(tab, None, Some(one.clone())));
            moved.extend(shell.latch_tab_facts(tab, None, Some(one.clone())));
            // A different directory: a move. No directory: none.
            moved.extend(shell.latch_tab_facts(tab, None, Some(two.clone())));
            moved.extend(shell.latch_tab_facts(tab, None, None));
            // A tab the list does not hold latches nothing.
            moved.extend(shell.latch_tab_facts(TabId(99), None, Some(one)));
            shell.forward_cwd_moves(&moved);
        });
    });
    let lines = shell_lua_lines_until(&shell, cx, |line| line.contains("cwd=/tmp/two"));
    let seq: Vec<String> = lines
        .iter()
        .filter_map(|line| line.split("EH ").nth(1))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        seq,
        [
            format!("cwd-changed tab={} cwd=/tmp/one", tab.0),
            format!("cwd-changed tab={} cwd=/tmp/two", tab.0),
        ],
        "one event per move, the tab and the directory each time — saw {lines:?}"
    );
}

#[gpui::test]
fn a_moved_directory_reaches_the_channel_in_every_session(cx: &mut gpui::TestAppContext) {
    // The bus stands in every session (panel-bands decision 11): with
    // no plugins dir at all a moved directory still reaches the channel
    // and wakes the host.
    let absent = std::env::temp_dir().join(format!(
        "dropterm-eh-cwd-absent-{}-never",
        std::process::id()
    ));
    let (shell, tab, cx) = shell_over_lua_plugins(cx, absent);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.forward_cwd_moves(&[(tab, std::path::PathBuf::from("/tmp/one"))]);
        });
        let spawned = shell.read(cx).lua_host.spawned();
        assert!(
            spawned,
            "a moved directory on the standing bus reaches the channel and wakes the host"
        );
    });
}
