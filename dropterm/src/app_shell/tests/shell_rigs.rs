use super::*;

use crate::panels::OverlayPanel;

use dropterm::core::slide::SLIDE_DURATION_MS;

/// The shared scaffold of the paste-clearance tests below: a
/// shell over one empty tab, its pane-signal channel wired, and
/// the panel left standing with a row armed and a refusal verdict
/// flashing — the exact state a paste lands into. The windowed
/// context rides home with the shell (the verb calls need a
/// window).
pub(super) fn shell_with_standing_panel(
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<Shell>,
    std::sync::mpsc::Sender<view::PaneSignal>,
    TabId,
    &mut gpui::VisualTestContext,
) {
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
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.images_panel = PanelContainer::Overlay(OverlayPanel {
                open: true,
                armed: Some(std::path::PathBuf::from(
                    "/cache/paste/paste-20261119-101010-1.png",
                )),
                ..OverlayPanel::default()
            });
            shell.paste_refusal = Some((
                dropterm::core::status::PasteRefusal::OverCap,
                Instant::now(),
            ));
        });
    });
    (shell, signals_tx, tab, cx)
}

/// The respawn pin's `sh` profile — a literal that outgrew the
/// test it fed once `Profile` gained `input_mode` (rich-input
/// RI-1); a named constructor keeps the test under the line
/// ceiling.
pub(super) fn sh_profile() -> dropterm::core::profile::Profile {
    dropterm::core::profile::Profile {
        name: "sh".to_owned(),
        command: "/bin/sh".to_owned(),
        cwd: None,
        color_scheme: None,
        env: None,
        font_size: None,
        scrollback_lines: None,
        input_mode: None,
        plugins: None,
        font_name: None,
        opacity: None,
        input_ghost: None,
        input_menu: None,
        input_auto_popup: None,
        input_descriptions: None,
        input_badges: None,
        input_icons: None,
        input_argument_hint: None,
        input_compact_rows: None,
        autosuggestions_paths_enabled: None,
        autosuggestions_commands_enabled: None,
        autosuggestions_history_context: None,
        autosuggestions_delay_ms: None,
        images_enabled: None,
        shell_integration: None,
        bell_notification_enabled: None,
        close_confirmation_enabled: None,
    }
}

/// The respawn test's one-profile config: `/bin/sh` under the
/// name "sh", everything else default.
pub(super) fn sh_profile_config() -> DropTermConfig {
    DropTermConfig {
        shell: Some("/bin/sh".to_string()),
        profiles: vec![sh_profile()],
        ..DropTermConfig::default()
    }
}

/// The quit-decision scaffold (tray Task T2, grown by T3): a shell
/// over one empty tab with its verb channel's and tray channel's
/// senders in hand — the exact wires a forwarded `quit` and a
/// tray activation ride (`shell_with_standing_panel`'s shape,
/// minus its standing panel, plus the senders).
pub(super) fn shell_with_verb_wire(
    cx: &mut gpui::TestAppContext,
    config: DropTermConfig,
) -> (
    Entity<Shell>,
    std::sync::mpsc::Sender<cli::Action>,
    std::sync::mpsc::Sender<crate::tray::TrayAction>,
    &mut gpui::VisualTestContext,
) {
    let ((shell, verbs, tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, config, Verdict::LayerShell);
    (shell, verbs, tray, cx)
}

/// The mode-aware verb-wire scaffold's handles: the shell, both
/// senders, and the published phase's handle — a plain-mode shell
/// has no measuring pass, so a test seeds the retained output
/// itself, and the phase is what `--is-visible` derives from.
pub(super) type VerbWire = (
    Entity<Shell>,
    std::sync::mpsc::Sender<cli::Action>,
    std::sync::mpsc::Sender<crate::tray::TrayAction>,
    Arc<std::sync::Mutex<SurfacePhase>>,
);

/// [`shell_with_verb_wire`] under a chosen surface strategy.
pub(super) fn shell_with_verb_wire_in_mode(
    cx: &mut gpui::TestAppContext,
    config: DropTermConfig,
    mode: Verdict,
) -> (VerbWire, &mut gpui::VisualTestContext) {
    shell_with_startup_in_mode(cx, config, mode, Some(cli::Action::default()))
}

/// The same scaffold booted the way a `--hidden` launch boots
/// (mac-login): no startup action pending from construction, so the
/// first pumps are the hidden boot's own.
pub(super) fn shell_booted_hidden_with_verb_wire(
    cx: &mut gpui::TestAppContext,
    config: DropTermConfig,
) -> (VerbWire, &mut gpui::VisualTestContext) {
    shell_with_startup_in_mode(cx, config, Verdict::LayerShell, None)
}

fn shell_with_startup_in_mode(
    cx: &mut gpui::TestAppContext,
    config: DropTermConfig,
    mode: Verdict,
    startup: Option<cli::Action>,
) -> (VerbWire, &mut gpui::VisualTestContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let (verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (tray_tx, tray_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let phase = Arc::new(std::sync::Mutex::new(SurfacePhase::Hidden));
    let mut tabs = tab_bar::TabList::default();
    tabs.spawn(false);
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        let shell_phase = Arc::clone(&phase);
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                mode,
                SurfaceInputs::from_config(&config),
                shell_phase,
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                startup,
                tabs,
                HashMap::new(),
                config,
                signals_tx,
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
                tray_rx,
                // Dormant here too: nothing dispatches Lua in
                // this scaffold.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(mode),
            )
        })
    });
    ((shell, verbs_tx, tray_tx, phase), cx)
}

/// The pane-signal tests' scaffold handles: the shell, both wires
/// (the verb channel a dispatch-shaped probe rides, the signal
/// channel the panes hold), and the published phase's handle.
pub(super) type SignalWire = (
    Entity<Shell>,
    std::sync::mpsc::Sender<cli::Action>,
    std::sync::mpsc::Sender<view::PaneSignal>,
    std::sync::Arc<std::sync::Mutex<SurfacePhase>>,
);

/// The scaffold the pane-signal tests share: the shell plus both
/// wires and the published phase's handle, so a test can read
/// what the tick published.
pub(super) fn shell_with_signal_wire(
    cx: &mut gpui::TestAppContext,
) -> (SignalWire, &mut gpui::VisualTestContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let (verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let phase = Arc::new(std::sync::Mutex::new(SurfacePhase::Hidden));
    let mut tabs = tab_bar::TabList::default();
    tabs.spawn(false);
    let signals_wire = signals_tx.clone();
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        let shell_phase = Arc::clone(&phase);
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&DropTermConfig::default()),
                shell_phase,
                Arc::new(std::sync::Mutex::new(0u32)),
                verbs_rx,
                // The scaffold's startup action: Hide, not the
                // default Toggle — the surface stands hidden
                // while the first pump still arms the toggle
                // debounce exactly as any accepted verb does,
                // which is the pane-signal tests' precondition.
                Some(cli::Action::Hide),
                tabs,
                HashMap::new(),
                DropTermConfig::default(),
                signals_wire,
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
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    ((shell, verbs_tx, signals_tx, phase), cx)
}

/// The slide-tick tests' handles: the shell, its verb wire, the
/// observer's notify count, and the observer's own subscription
/// (dropped, the observer is gone).
pub(super) type SlideWire = (
    Entity<Shell>,
    std::sync::mpsc::Sender<cli::Action>,
    std::rc::Rc<std::cell::Cell<u32>>,
    gpui::Subscription,
);

/// A shown surface at rest under the slide, observed: the scaffold
/// of the tests that count a tick's notifies. The slide-in has
/// parked, and the scaffold's plugin host, which reports its
/// thread's birth to the first tick that drains it (a notify), is
/// replaced by a dormant one, so the count is the slide's alone; the
/// tests assert that the ticks sent it no command. The count rides
/// an observer of the shell, because the test rig repaints every
/// view on every draw: a render count cannot tell a requested frame
/// from a forced one.
pub(super) fn shown_at_rest_under_the_slide(
    cx: &mut gpui::TestAppContext,
) -> (SlideWire, &mut gpui::VisualTestContext) {
    let config = DropTermConfig {
        slide_animation_enabled: true,
        session_persistence_enabled: false,
        ..DropTermConfig::default()
    };
    let ((shell, verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, config, Verdict::LayerShell);
    // The retained output stands the steady-state show up: one
    // shaped window, its root the shell, the slide-in armed.
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.machine.output_size = Some((1280, 720));
        });
    });
    show_and_apply(&shell, cx);
    // The slide-in rests: its clock runs out and a tick's park pass
    // clears it, the way every show leaves the drawer.
    std::thread::sleep(std::time::Duration::from_millis(SLIDE_DURATION_MS + 20));
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_window, cx| {
        let machine = &shell.read(cx).machine;
        assert!(machine.slide.is_none(), "the slide-in parked");
        assert!(
            matches!(machine.state, SurfaceState::Shown(_)),
            "the surface rests shown"
        );
    });
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.lua_host = dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new());
        });
    });
    let notified = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let watch = cx.update(|_window, cx| {
        let notified = std::rc::Rc::clone(&notified);
        cx.observe(&shell, move |_, _| notified.set(notified.get() + 1))
    });
    ((shell, verbs, notified, watch), cx)
}

/// The shell's own show path (the `show` verb's body), applied the
/// way the tick applies a pump's actions: a fixture that stands the
/// surface up without dispatching a verb, so the toggle debounce
/// such a verb arms is not what a later close has to get past.
pub(super) fn show_and_apply(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    let actions = cx.update(|_window, cx| {
        let mut actions = Vec::new();
        shell.update(cx, |shell, cx| shell.show_intent(cx, &mut actions));
        actions
    });
    cx.update(|_, cx| {
        for action in actions {
            apply_action(cx, shell, action);
        }
    });
}

/// The config the window tests run under. Session persistence is
/// off so that no test of this family can write a session file: the
/// write path resolves the process-wide `XDG_STATE_HOME` at write
/// time, and a shell whose debounced write came due mid-test would
/// land in whatever directory that variable names then.
pub(super) fn window_test_config() -> DropTermConfig {
    DropTermConfig {
        session_persistence_enabled: false,
        ..DropTermConfig::default()
    }
}

/// The same view with its field carrying a constant `value` and
/// `set`, and a text row counting the asks: the row's text says
/// when a reply landed, which an unchanged field cannot.
pub(super) const ASKING_VIEW: &str = "asks = (asks or 0) + 1\n\
         local query, set = '', 0\n\
         return { rows = {\n\
           { field = 'q', placeholder = 'Filter…', value = query, set = set },\n\
           { text = 'ask ' .. asks },\n\
         } }";

/// The three chips the pins click: a copy, an action, and a
/// plain press.
pub(super) const THREE_CHIPS: &str = "    { chip = 'cwd', text = '~/src', copy = '/home/u/src', tip = 'Click to copy the path' },\n    \
         { chip = 'jump', text = '↑ 12', action = 'scroll_to_bottom' },\n    \
         { chip = 'state', text = 'idle', tip = 'Click to tell the plugin' },";

/// The plugins dir of `shell_with_a_panel`, for the pins that
/// build their Shell over a chosen state file.
pub(super) fn panel_plugins(tag: &str) -> (ScratchDir, std::path::PathBuf) {
    let dir = ScratchDir::new(tag);
    let root = dir.0.join("plugins");
    let walk = format!(
        "local d = require('dropterm')\n\
             d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks', panel = 'review' }}, function()\n\
             return {{ rows = {{ {{ text = 'ship the review' }} }} }}\n\
             end)\n\
             d.panel_view('notes', {{ container = 'right-rail', title = 'Notes', panel = 'review' }}, function()\n\
             return {{ rows = {{ {{ text = 'a note' }} }} }}\n\
             end)\n\
             d.panel_view('loose', {{ container = 'right-rail', title = 'Loose' }}, function()\n\
             return {{ rows = {{ {{ text = 'loose row' }} }} }}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let neighbor = "local d = require('dropterm')\n\
                         d.on('slot-event', function(p)\n\
                         if p.kind == 'press' then d.output('saw-press-' .. p.element_id) end\n\
                         end)\n\
                         d.on('wake', function(p)\n\
                         if p.n then d.output('woke-' .. tostring(p.n)) end\n\
                         end)";
    for (id, script) in [("neighbor", neighbor), ("walk", &walk)] {
        let plugin = root.join(id);
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(plugin.join("plugin.lua"), script).expect("the fixture writes");
    }
    // `walk` declares its own Panel `float` (the loose view joins
    // it, its auto-Panel's id being the plugin's) and a command,
    // so the palette lists a script row before the Panel rows.
    std::fs::write(
        root.join("walk").join("plugin.json"),
        r#"{
                "activation": ["on_startup"],
                "commands": [{ "id": "greet", "description": "Greet" }],
                "panels": [{ "id": "walk", "title": "Walk", "on_summon": "float" }]
            }"#,
    )
    .expect("the manifest writes");
    (dir, root)
}

pub(super) fn shell_over_a_chipped_band(
    cx: &mut gpui::TestAppContext,
    rows: &str,
) -> Entity<Shell> {
    shell_over_a_chipped_band_at(cx, rows, &absent_panels_state())
}

/// A Shell over one plugin that declares the band `chips` and
/// seats in it the view `chips`, whose answer's rows are `rows`
/// and a text row naming the chip presses its handler has seen;
/// beside the `neighbor`, which names every `slot-event` it
/// hears. Drained until the view's answer lands, the surface
/// shown.
/// `shell_over_a_chipped_band` over a chosen band state file.
pub(super) fn shell_over_a_chipped_band_at(
    cx: &mut gpui::TestAppContext,
    rows: &str,
    state: &std::path::Path,
) -> Entity<Shell> {
    let dir = ScratchDir::new("chipped-band");
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    )
    .expect("the manifest");
    let script = [
        "local d = require('dropterm')",
        "local seen = {}",
        "d.on('slot-event', function(p)",
        "  if p.kind == 'chip:press' then seen[#seen + 1] = p.element_id end",
        "end)",
        "d.on('wake', function(p) d.output('woke-' .. tostring(p.n)) end)",
        "d.panel_view('chips', { container = 'chips', title = 'Chips' }, function()",
        "  return { rows = {",
        rows,
        "    { text = 'saw ' .. table.concat(seen, ',') },",
        "  } }",
        "end)",
    ]
    .join("\n")
        + &format!("\nd.output('{OUTPUT_SENTINEL}')");
    std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
    let neighbor = dir.0.join("plugins").join("neighbor");
    std::fs::create_dir_all(&neighbor).expect("the neighbor dir");
    std::fs::write(
        neighbor.join("plugin.lua"),
        concat!(
            "local d = require('dropterm')\n",
            "d.on('slot-event', function(p)\n",
            "  d.output('neighbor-saw-' .. string.gsub(p.kind, ':', '-'))\n",
            "end)"
        ),
    )
    .expect("the neighbor");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), state, cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| !shell.panel_views.is_empty()),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("chips")),
        "the view's answer lands"
    );
    show_the_surface(&shell, cx);
    shell
}

/// A Shell over one strip decoration source on a real host
/// (panel-bands decision 13), with no title provider standing.
/// The fixture answers a `remote` decoration for a tab whose
/// report starts `ssh `, and a malformed `text` entry for one that
/// starts `bad`. Every load writes one line to the `loads` channel
/// and every ask one to the `asks`, naming the size of the list it
/// received. Three tabs stand when it returns, in order: the
/// plain one (no report), `ssh web-prod`, and `ssh once`, the two
/// named ones decorated by the source's first answer.
pub(super) fn shell_over_a_tab_chips_source(
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, ScratchDir, [TabId; 3]) {
    let dir = ScratchDir::new("tabchips");
    std::fs::create_dir_all(dir.0.join("plugins").join("chips")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("chips").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.output('loads'):line('loaded')\n\
             d.tab_chips(function(tabs)\n\
               d.output('asks'):line('chips ' .. #tabs)\n\
               local out = {}\n\
               for _, tab in ipairs(tabs) do\n\
                 if tab.title:match('^ssh ') then\n\
                   out[tab.id] = { badge = 'remote', class = 'ssh', tip = 'A remote shell' }\n\
                 elseif tab.title:match('^bad') then\n\
                   out[tab.id] = { text = 'HACKED' }\n\
                 end\n\
               end\n\
               return out\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let tabs = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let plain = shell.tabs.spawn(false);
            let remote = shell.tabs.spawn(false);
            let flips = shell.tabs.spawn(false);
            assert!(
                shell
                    .tabs
                    .sync_title(remote, Some("ssh web-prod".to_owned()), None)
            );
            assert!(
                shell
                    .tabs
                    .sync_title(flips, Some("ssh once".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
            [plain, remote, flips]
        })
    });
    assert_eq!(
        tab_state(cx, &shell, tabs[1]),
        Some(("Terminal 2".to_owned(), None)),
        "no source is known yet: nothing is decorated"
    );
    let flips = tabs[2];
    settle_tab_asks(
        cx,
        &shell,
        || tab_state(cx, &shell, flips).is_some_and(|(_, decoration)| decoration.is_some()),
        "the source's arrival asks every tab and its answers land",
    );
    (shell, dir, tabs)
}

/// The `walk` and `neighbor` plugins' Shell over a chosen state
/// file, drained until every answer lands, the rail's gate on.
pub(super) fn shell_over_panel_plugins(
    root: &std::path::Path,
    state: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    let shell = shell_over_plugins_with_state(root.to_path_buf(), state, cx);
    // The boot's wake carries nothing, as the output plugins'
    // helper's does: the listener names a wake only by its `n`.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 3),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            ["tasks", "notes", "loose"]
                .iter()
                .all(|view| shell.panel_rail.has_content(view))
        }),
        "the views' answers land"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    shell
}

/// [`shell_over_a_sleeping_declarer`] over a plugins dir the pin
/// added to (panel-verbs): the same drains, the caller's load
/// riding the boot's.
pub(super) fn shell_over_wake_plugins(
    root: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    let shell = shell_over_plugins(root.to_path_buf(), cx);
    wake_the_host(&shell, cx, 0);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the boot's load ran: the sentinel channel stands"
    );
    // The host is serial: once the marker's channel stands, the
    // boot's views report has landed too.
    wake_the_host(&shell, cx, 1);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "neighbor", "woke-1"
        )),
        "the boot's report landed behind the wake marker"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    cx.update(|cx| {
        let shell = shell.read(cx);
        let inbox = shell
            .panels
            .row("inbox")
            .expect("the declared Panel stands");
        assert!(
            inbox.declared && inbox.members.is_empty(),
            "memberless: {inbox:?}"
        );
        assert!(
            shell.panel_views.is_empty(),
            "its plugin is asleep: no view is registered"
        );
    });
    shell
}

/// The same shell over the `search` view seated in `container`
/// (left-rail spec: the field pins run over either rail).
pub(super) fn shell_with_a_seated_view(
    cx: &mut gpui::TestAppContext,
    container: &str,
    view: &str,
) -> Entity<Shell> {
    let script = format!(
        "d.panel_view('search', {{ container = '{container}', title = 'Search' }}, function()\n\
             {view}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let (shell, _plugins) = shell_over_output_plugins(&[("toolkit", &script)], cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_views
            .iter()
            .any(|view| view.id == "search")),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "search")
        }),
        "the view's answer lands"
    );
    shell
}

/// A paneless Shell over no plugin, with `tabs` tab records: the
/// strip band's own stand rule with nothing docked in it, and no
/// other band to stand.
pub(super) fn shell_with_tabs(
    cx: &mut gpui::TestAppContext,
    tag: &str,
    tabs: usize,
) -> Entity<Shell> {
    let dir = ScratchDir::new(tag);
    std::fs::create_dir_all(dir.0.join("plugins")).expect("the plugins dir");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            for _ in 0..tabs {
                shell.tabs.spawn(false);
            }
        });
    });
    shell
}

/// The drop-down shown, the way the tick finds a real show: the
/// machine reads Shown and the show detector runs, which arms one
/// ask (panel-bands).
pub(super) fn show_the_surface(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.machine.state =
                SurfaceState::Shown(dropterm::core::intent::SurfaceHandle::next());
            shell.clear_activity_on_show(cx);
        });
    });
}

/// One tab's state as the records hold it: the display title and
/// the decoration.
pub(super) fn tab_state(
    cx: &gpui::TestAppContext,
    shell: &Entity<Shell>,
    id: TabId,
) -> Option<(String, Option<dropterm::core::tabs::TabDecoration>)> {
    cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| (tab.title.clone(), tab.decoration.clone()))
    })
}

/// A plugins dir holding three: the eager `boot`, whose sentinel
/// channel says its load ran; the `neighbor` wake marker; and the
/// lazy `inbox`, declaring the Panel `inbox` and seating one view
/// in it, which loads only once woken.
pub(super) fn wake_plugins(tag: &str) -> (ScratchDir, std::path::PathBuf) {
    let dir = ScratchDir::new(tag);
    let root = dir.0.join("plugins");
    let write = |id: &str, file: &str, text: &str| {
        let plugin = root.join(id);
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(plugin.join(file), text).expect("the fixture writes");
    };
    write(
        "boot",
        "plugin.lua",
        "local d = require('dropterm')\nd.output('zz-sentinel')",
    );
    write(
        "neighbor",
        "plugin.lua",
        "local d = require('dropterm')\nd.on('wake', function(p)\nif p.n then d.output('woke-' .. tostring(p.n)) end\nend)",
    );
    write(
        "inbox",
        "plugin.json",
        r#"{ "panels": [{ "id": "inbox", "title": "Inbox" }] }"#,
    );
    write(
        "inbox",
        "plugin.lua",
        "local d = require('dropterm')\n\
             d.panel_view('mail', { container = 'right-rail', title = 'Mail', panel = 'inbox' }, function()\n\
             return { rows = { { text = 'a letter' } } }\n\
             end)",
    );
    (dir, root)
}

/// The slot-event listener fixture: the handler opens a dialog
/// whose title is the event's sorted key list, kind, element,
/// `request_id` and value. A script's only road back to the shell
/// is a host event, and the pending spec is one the test can
/// read after a drain (the plugin-settings test's own channel).
pub(super) const SLOT_ECHO: &str = "local d = require('dropterm')\n\
d.on('slot-event', function(p)\n\
  local keys = {}\n\
  for key in pairs(p) do keys[#keys + 1] = key end\n\
  table.sort(keys)\n\
  d.dialog({ title = table.concat(keys, ' ') .. ' | ' .. p.kind .. ' | ' .. p.element_id .. ' | ' .. (p.request_id or '-') .. ' | ' .. (p.value or '-'),\n\
             buttons = { { id = 'echo', label = 'echo' } } })\n\
end)";

/// The open draft's plugin list, `None` when no draft stands.
pub(super) fn draft_plugins(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> Option<Vec<String>> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.plugins.clone())
    })
}

/// One config echo off `store`, the tick's own call.
pub(super) fn echo_the_store(
    shell: &Entity<Shell>,
    store: &ScratchDir,
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });
}

/// A profile running `command` that lets only `plugins` reach its
/// tabs; none listed, every plugin.
pub(super) fn plugin_profile(name: &str, command: &str, plugins: &[&str]) -> Profile {
    Profile {
        name: name.to_owned(),
        command: command.to_owned(),
        plugins: (!plugins.is_empty()).then(|| plugins.iter().map(|id| (*id).to_owned()).collect()),
        ..sh_profile()
    }
}

/// A paneless Shell over two installed plugins, `git` and
/// `core-chips`, each a bare script that declares nothing.
pub(super) fn shell_over_two_plugins(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new(tag);
    for id in ["git", "core-chips"] {
        let plugin = dir.0.join("plugins").join(id);
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(plugin.join("plugin.lua"), "-- a plugin").expect("the plugin script");
    }
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    shell
}

/// A scratch store whose `profiles.ron` carries `profiles`, the
/// store an echo reads.
pub(super) fn store_with_profiles(tag: &str, profiles: Vec<Profile>) -> ScratchDir {
    let store = ScratchDir::new(tag);
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::PROFILES_FILE),
        &dropterm::core::config::ProfilesSection {
            profiles,
            default_profile: None,
        },
    )
    .expect("the fixture writes the profiles section");
    store
}

/// A live `/bin/sh` pane under the signal-wire shell's one tab: real
/// I/O, a PTY and the engine's threads, so the caller owes gpui's
/// `allow_parking` before the boot; its signals ride the shell's own
/// wire. Returns the pane and its engine.
pub(super) fn boot_a_live_pane(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::Entity<view::TerminalPane>,
    std::sync::Arc<Mutex<dropterm::core::terminal::Terminal>>,
) {
    let (tab, config, signals) = cx.update(|cx| {
        let read = shell.read(cx);
        (
            read.tabs.records()[0].id,
            read.config.clone(),
            read.signals_tx.clone(),
        )
    });
    let request = view::PaneRequest::for_command(
        &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
        None,
        &config,
        &[],
    );
    let (terminal, pane) = cx
        .update(|cx| view::boot_pane(cx, &config, request, None, tab, Some(signals)))
        .expect("the pane boots");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panes.insert(tab, pane.clone());
        });
    });
    (pane, terminal)
}

/// A paneless Shell over a chosen host and band state file — the
/// scaffold every shell pin builds on.
pub(super) fn shell_over_host(
    lua_host: dropterm::core::lua_host::LuaHost,
    panels_state: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let config = DropTermConfig::default();
    cx.update(|cx| {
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
                tab_bar::TabList::default(),
                HashMap::new(),
                config.clone(),
                signals_tx,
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
                lua_host,
                std::sync::mpsc::channel::<()>().1,
                panels_state,
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    })
}

/// A Shell over a plugins dir holding the given plugins — each an
/// (id, script) pair, the script the port line plus its body —
/// with the host's first work item sent: the loads run on the
/// host's own thread from here, in id order. The plugins dir comes
/// back for the pins that edit it.
pub(super) fn shell_over_output_plugins(
    plugins: &[(&str, &str)],
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, std::path::PathBuf) {
    let dir = ScratchDir::new("output-channels");
    let root = dir.0.join("plugins");
    for (id, script) in plugins {
        std::fs::create_dir_all(root.join(id)).expect("the plugin dir");
        std::fs::write(
            root.join(id).join("plugin.lua"),
            format!("local d = require('dropterm')\n{script}"),
        )
        .expect("the fixture writes");
    }
    keep_scratch(dir);
    let shell = shell_over_plugins(root.clone(), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    (shell, root)
}

/// A paneless Shell over a chosen plugins dir — the segment
/// wiring's own scaffold (the paste walk's construction minus the
/// window: no pane means no inputs, and the drain/state path
/// needs none).
pub(super) fn shell_over_plugins(
    plugins: std::path::PathBuf,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    shell_over_plugins_with_state(plugins, &absent_panels_state(), cx)
}

/// `shell_over_plugins` over a chosen band state file.
pub(super) fn shell_over_plugins_with_state(
    plugins: std::path::PathBuf,
    panels_state: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    shell_over_host(
        dropterm::core::lua_host::LuaHost::new(plugins),
        panels_state,
        cx,
    )
}

/// A Shell over the host `boot` builds (panel-bands): the dir's
/// host carrying the binary's embedded plugins, which every load
/// puts first.
pub(super) fn shell_over_the_boot_host(
    plugins: std::path::PathBuf,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    shell_over_host(
        dropterm::core::lua_host::LuaHost::with_embedded(
            plugins,
            dropterm::core::plugins_manifest::core_plugins(),
        ),
        &absent_panels_state(),
        cx,
    )
}

/// A Shell over one plugin that docks a view on each rail and
/// opens two channels, nothing drained: the registry's report has
/// not reached the shell yet (left-rail spec).
pub(super) fn shell_over_views_on_each_rail(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
                 return { rows = { { text = 'ship the review' } } }\n\
                 end)\n\
                 d.panel_view('notes', { container = 'left-rail', title = 'Notes' }, function()\n\
                 return { rows = { { text = 'water the plant' } } }\n\
                 end)\n\
                 local build = d.output('build')\n\
                 build:line('compile started')\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    shell
}

/// The signal-wire shell over a live pane under its one tab, with no
/// popup (keybind-clear KC5): the fleet a key-map hand reaches.
pub(super) fn shell_with_a_live_pane(
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, gpui::Entity<view::TerminalPane>) {
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    cx.update(|cx| cx.background_executor().allow_parking());
    let (pane, _terminal) = boot_a_live_pane(&shell, cx);
    (shell, pane)
}

/// A Shell over one plugin that docks a view and opens a channel
/// of two lines, drained until both stand — the rail's two tenants
/// for the render pins.
pub(super) fn shell_with_a_view_and_a_channel(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
                 return { rows = { { text = 'ship the review' } } }\n\
                 end)\n\
                 local build = d.output('build')\n\
                 build:line('compile started')\n\
                 build:line('compile done in 12.4s')\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channel's events land once the load ran"
    );
    // The view's content comes from the host's ask, which the
    // paneless shell has no pump to send: the registry's report
    // arms the boot ask, and this is the tick that sends it.
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "tasks")
        }),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "tasks")
        }),
        "the view's answer lands"
    );
    shell
}

/// The same shell, drained until all stand - the registry carrying
/// both rails for the render pins (left-rail spec).
pub(super) fn shell_with_a_view_on_each_rail(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let shell = shell_over_views_on_each_rail(cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channel's events land once the load ran"
    );
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "notes")
        }),
        "the registry's report lands, the left view on it"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "notes")
        }),
        "the left view's answer lands"
    );
    shell
}

/// The section's test config with the slide armed explicitly: the
/// slide ships off by default (main's `033d0d2`), and these tests
/// ask what the constructor's patch and an echo do to an armed
/// toggle, so the arming is spelled out rather than inherited.
pub(super) fn sliding_test_config() -> DropTermConfig {
    DropTermConfig {
        slide_animation_enabled: true,
        ..window_test_config()
    }
}

pub(super) fn write_manifest(plugins: &std::path::Path, id: &str, json: &str) {
    std::fs::create_dir_all(plugins.join(id)).expect("plugin dir");
    std::fs::write(plugins.join(id).join("plugin.json"), json).expect("write manifest");
}
