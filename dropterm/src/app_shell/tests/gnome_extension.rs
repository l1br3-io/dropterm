use super::*;
// --- the served placement (gnome-extension Task 3) ---

/// What the served-state mirror's placement cell holds after each
/// of the shell's two publish points: the hand-over of the cell,
/// and a config echo that moves the placement.
#[gpui::test]
fn a_shell_publishes_its_placement_at_the_hand_over_and_at_every_config_echo(
    cx: &mut gpui::TestAppContext,
) {
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, sliding_test_config(), Verdict::PlainWindow);
    let served = Arc::new(Mutex::new(Placement {
        edge: Edge::Bottom,
        h_align: dropterm::core::config::HAlign::Right,
        slide_animation: false,
    }));
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| shell.serve_placement(&served));
    });

    // The hand-over publishes the placement the shell booted with,
    // over whatever the cell held before — the slide pinned off by
    // the window-mode shell (owner ruling, 2026-11-29), the
    // configuration opting in explicitly (the slide ships off by
    // default, `033d0d2`).
    assert_eq!(
        *served.lock().expect("served placement lock"),
        Placement {
            slide_animation: false,
            ..Placement::default()
        }
    );

    let moved = DropTermConfig {
        edge: Edge::Bottom,
        h_align: dropterm::core::config::HAlign::Left,
        slide_animation_enabled: false,
        ..window_test_config()
    };
    let store = ScratchDir::new("placement-config-echo");
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &moved,
    )
    .expect("the fixture writes the moved section");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    // The echo publishes the config it just applied.
    assert_eq!(
        *served.lock().expect("served placement lock"),
        Placement::from_config(&moved)
    );
}

/// The served pin is the window mode's, not the property's: a
/// layer-shell shell serves the configuration's toggle as it
/// stands, and both window verdicts serve `false` even when the
/// configuration asks for the slide (owner ruling, 2026-11-29).
/// The configuration opts in explicitly — the slide ships off by
/// default (`033d0d2`), and the point is the config's choice
/// served through.
#[gpui::test]
fn a_window_mode_shell_serves_the_slide_off_and_a_layer_shell_shell_serves_the_config(
    cx: &mut gpui::TestAppContext,
) {
    let config = DropTermConfig {
        slide_animation_enabled: true,
        ..window_test_config()
    };
    for (mode, expected) in [
        (Verdict::LayerShell, true),
        (Verdict::PlainWindow, false),
        (Verdict::X11Window, false),
    ] {
        let ((shell, _verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, config.clone(), mode);
        let served = Arc::new(Mutex::new(Placement::default()));
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| shell.serve_placement(&served));
        });
        assert_eq!(
            served
                .lock()
                .expect("served placement lock")
                .slide_animation,
            expected,
            "{mode:?}: the served slide toggle"
        );
    }
}

/// What [`boot_seed`] observed on one shell.
#[derive(Debug, PartialEq, Eq)]
struct BootSeed {
    /// The seed's own result.
    seeded: Result<(), NoDisplay>,
    /// The output the machine retains afterwards.
    retained: Option<(u32, u32)>,
    /// The display the seed could read.
    display: Option<(u32, u32)>,
}

/// The boot's retained-output seed, run on a fresh `mode` shell.
fn boot_seed(cx: &mut gpui::TestAppContext, mode: Verdict) -> BootSeed {
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
    cx.update(|_window, cx| {
        let display = primary_output(cx);
        let seeded = seed_window_mode_output(cx, &shell, mode);
        let retained = shell.read(cx).machine.output_size;
        BootSeed {
            seeded,
            retained,
            display,
        }
    })
}

fn window_mode_boot_seeds_the_retained_output(cx: &mut gpui::TestAppContext, mode: Verdict) {
    // Window mode has no measuring pass. The boot seeds the
    // machine's retained output from display metadata, and every
    // show after that is the direct open. Without the seed a show
    // asks the executor for a `Measure`, which the plain
    // translation answers with nothing, so no window would open.
    let BootSeed {
        seeded,
        retained,
        display,
    } = boot_seed(cx, mode);
    let display = display.expect("the test session advertises a display");
    assert_eq!(seeded, Ok(()), "{mode:?}: the boot goes on");
    assert_eq!(
        retained,
        Some(display),
        "{mode:?}: the machine retains the display's size"
    );
}

#[gpui::test]
fn a_plain_window_boot_seeds_the_retained_output_from_the_display(cx: &mut gpui::TestAppContext) {
    window_mode_boot_seeds_the_retained_output(cx, Verdict::PlainWindow);
}

#[gpui::test]
fn an_x11_window_boot_seeds_the_retained_output_from_the_display(cx: &mut gpui::TestAppContext) {
    window_mode_boot_seeds_the_retained_output(cx, Verdict::X11Window);
}

#[gpui::test]
fn a_layer_shell_boot_retains_no_output(cx: &mut gpui::TestAppContext) {
    // The layer path never reads display metadata: its measuring
    // pass is the fractional-safe read. The seed leaves it alone
    // and the boot goes on.
    let BootSeed {
        seeded,
        retained,
        display: _,
    } = boot_seed(cx, Verdict::LayerShell);
    assert_eq!(seeded, Ok(()));
    assert_eq!(retained, None);
}

/// A dispatched `show` under one window-mode verdict, from the
/// boot's own seed: the verb alone takes the machine to a shown
/// window. One pump is the whole show: a measuring pass would
/// leave the machine in its `Measuring` state with no window.
fn dispatched_show_opens_a_window_without_a_measuring_pass(
    cx: &mut gpui::TestAppContext,
    mode: Verdict,
) {
    let ((shell, verbs, _tray, phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| shell.pending_startup = None);
        seed_window_mode_output(cx, &shell, mode).expect("the test session advertises a display");
    });
    verbs.send(cli::Action::Show).expect("the show verb queues");
    pump_and_apply(&shell, cx);

    let state = cx.update(|_window, cx| shell.read(cx).machine.state);
    let SurfaceState::Shown(handle) = state else {
        panic!("{mode:?}: a dispatched show opens the window outright, got {state:?}");
    };
    assert!(
        cx.update(|_window, cx| shell.read(cx).executor.is_live(handle)),
        "{mode:?}: the show's open landed in the executor's registry"
    );
    assert_eq!(
        *phase.lock().expect("the phase lock"),
        SurfacePhase::Shown,
        "{mode:?}: --is-visible derives shown"
    );
}

#[gpui::test]
fn a_dispatched_show_opens_a_plain_window_without_a_measuring_pass(cx: &mut gpui::TestAppContext) {
    dispatched_show_opens_a_window_without_a_measuring_pass(cx, Verdict::PlainWindow);
}

#[gpui::test]
fn a_dispatched_show_opens_an_x11_window_without_a_measuring_pass(cx: &mut gpui::TestAppContext) {
    dispatched_show_opens_a_window_without_a_measuring_pass(cx, Verdict::X11Window);
}

/// The live reload's law (`docs/docs/configuration.md`, "How edits
/// apply"): a section file that does not parse right now changes
/// nothing while the app runs. The last good values stay in
/// effect, the file stays where the editor left it, and nothing
/// is moved aside: the startup read's quarantine is the startup
/// read's alone.
#[gpui::test]
fn a_live_reload_keeps_the_last_good_config_over_a_file_that_does_not_parse(
    cx: &mut gpui::TestAppContext,
) {
    let config = DropTermConfig {
        panel_rail_enabled: true,
        ..DropTermConfig::default()
    };
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, config);
    let store = ScratchDir::new("live-reload-broken");
    let section = store.0.join("config.ron");
    std::fs::write(&section, "((").expect("the fixture writes the broken file");

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    let rail_stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(rail_stands, "the last good values stay in effect");
    let on_disk = std::fs::read_to_string(&section).expect("the file is still there");
    assert_eq!(on_disk, "((", "the file stays where the editor left it");
    assert!(
        !store.0.join("config.ron.bak").exists(),
        "nothing is moved aside while the app runs"
    );
}

/// The same law for a deleted file: nothing changes until the
/// next start, and the reload writes nothing back.
#[gpui::test]
fn a_live_reload_keeps_the_last_good_config_over_a_deleted_file(cx: &mut gpui::TestAppContext) {
    let config = DropTermConfig {
        panel_rail_enabled: true,
        ..DropTermConfig::default()
    };
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, config);
    let store = ScratchDir::new("live-reload-deleted");

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    let rail_stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(rail_stands, "the last good values stay in effect");
    assert!(
        !store.0.join("config.ron").exists(),
        "the reload writes nothing back"
    );
}

/// The other half of the law: the hold ends the moment the file
/// parses again, and the corrected values apply.
#[gpui::test]
fn a_live_reload_applies_the_file_once_it_parses_again(cx: &mut gpui::TestAppContext) {
    let config = DropTermConfig {
        panel_rail_enabled: true,
        ..DropTermConfig::default()
    };
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, config);
    let store = ScratchDir::new("live-reload-corrected");
    let section = store.0.join("config.ron");
    std::fs::write(&section, "((").expect("the fixture writes the broken file");

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });
    let held = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(held, "held while the file does not parse");

    dropterm::core::config::store::save_atomic(&section, &DropTermConfig::default())
        .expect("the editor saves a file that parses");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    let rail_stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(!rail_stands, "the corrected file's values apply");
}

// --- the one-time ask about the GNOME Shell extension (gnome-extension Task 8) ---

use dropterm::core::shell_extension::Seen;

/// The held-look gate's ends: the signal the look fires once run,
/// and the facts the test answers it with.
type HeldLookEnds = (
    std::sync::mpsc::Sender<()>,
    std::sync::mpsc::Receiver<(Seen, Option<bool>)>,
);

/// A shell whose two calls for the page are doubles, and whose
/// settings writes land in a directory of the test's own: the look
/// answers `seen`, and the switch-on records its uuids.
struct AskRig {
    shell: Entity<Shell>,
    store: ScratchDir,
    switched_on: Arc<Mutex<Vec<String>>>,
    /// The held-look gate's look-side ends, moved into `held` by
    /// [`AskRig::hold_the_next_look`]: the shell's next look then
    /// signals and waits for the facts the test chooses.
    held_ends: Mutex<Option<HeldLookEnds>>,
    /// Fires, once, when the shell ran a held look.
    look_started: std::sync::mpsc::Receiver<()>,
    /// Releases a held look with the facts it answers.
    answer_the_held: std::sync::mpsc::Sender<(Seen, Option<bool>)>,
    /// The gate the seam consults, `None` while no hold is armed.
    held: Arc<Mutex<Option<HeldLookEnds>>>,
}

impl AskRig {
    /// What the store says about the key: `None` while nothing was
    /// written to it.
    fn asked_in_the_store(&self) -> Option<bool> {
        let path = self
            .store
            .0
            .join(dropterm::core::config::store::SETTINGS_FILE);
        dropterm::core::config::store::load::<DropTermConfig>(&path)
            .map(|config| config.gnome_extension_asked)
    }

    /// Releases a held look with the facts it answers.
    fn release_the_held_look(&self, facts: (Seen, Option<bool>)) {
        self.answer_the_held
            .send(facts)
            .expect("the held look waits");
    }

    /// Arms the gate: the shell's next look is held mid-flight —
    /// it fires [`Self::started_look`] and then waits for
    /// [`Self::release_the_held_look`].
    fn hold_the_next_look(&self) {
        let ends = self
            .held_ends
            .lock()
            .expect("held-ends lock")
            .take()
            .expect("the hold is armed once");
        *self.held.lock().expect("held-look lock") = Some(ends);
    }

    /// Fires, bounded, once the shell ran the held look: an error
    /// here is a look the open never started.
    fn started_look(&self, bounded: Duration) -> Result<(), std::sync::mpsc::RecvTimeoutError> {
        self.look_started.recv_timeout(bounded)
    }

    /// The uuids the switch-on was asked for.
    fn switched_on(&self) -> Vec<String> {
        self.switched_on.lock().expect("switched-on lock").clone()
    }

    /// What one tick of the pump queues about the extension: the
    /// page's offer (the old ask is gone).
    fn queued_extension_action(&self, cx: &mut gpui::VisualTestContext) -> Option<Action> {
        let pumped = cx.update(|_window, cx| self.shell.update(cx, Shell::pump));
        pumped
            .actions
            .into_iter()
            .find(|action| matches!(action, Action::OfferExtensionPage))
    }

    /// Whether one tick of the pump queues the page's offer.
    fn queues_the_offer(&self, cx: &mut gpui::VisualTestContext) -> bool {
        self.queued_extension_action(cx).is_some()
    }

    /// The next consultation, as the boot and the replay open see
    /// it: `Some` while the purpose still needs the Shell.
    fn next_look(
        &self,
        cx: &mut gpui::VisualTestContext,
        purpose: LookPurpose,
    ) -> Option<impl FnOnce() + Send + use<>> {
        cx.update(|_window, cx| {
            self.shell
                .update(cx, |shell, _| shell.shell_extension_look_to_run(purpose))
        })
    }
}

fn ask_rig(
    cx: &mut gpui::TestAppContext,
    mode: Verdict,
    asked: bool,
    summon_settled: bool,
    seen: Seen,
    version_matches: Option<bool>,
) -> (AskRig, &mut gpui::VisualTestContext) {
    let config = DropTermConfig {
        session_persistence_enabled: false,
        gnome_extension_asked: asked,
        onboarding_dismissed: summon_settled,
        ..DropTermConfig::default()
    };
    let ((shell, _verbs, _tray, _phase), cx) = shell_with_verb_wire_in_mode(cx, config, mode);
    let store = ScratchDir::new("extension-ask");
    let switched_on = Arc::new(Mutex::new(Vec::new()));
    let recording = Arc::clone(&switched_on);
    let store_dir = store.0.clone();
    let (started_tx, look_started) = std::sync::mpsc::channel();
    let (answer_the_held, answer_rx) = std::sync::mpsc::channel::<(Seen, Option<bool>)>();
    let held: Arc<Mutex<Option<HeldLookEnds>>> = Arc::new(Mutex::new(None));
    let held_for_seam = Arc::clone(&held);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.settings_dir = Some(store_dir);
            shell.extension_page = ShellExtensionSeams {
                look: Arc::new(move || {
                    // The held-look gate: when a test armed it, the
                    // look signals and waits for the facts the test
                    // chose, so the look's own thread is pinned,
                    // not raced.
                    if let Some((started, answer)) =
                        held_for_seam.lock().expect("held-look lock").take()
                    {
                        let _ = started.send(());
                        let facts = answer.recv().expect("the test answers the held look");
                        return facts;
                    }
                    (seen, version_matches)
                }),
                switch_on: Arc::new(move |uuid| {
                    recording
                        .lock()
                        .expect("switched-on lock")
                        .push(uuid.to_string());
                }),
            };
        });
    });
    (
        AskRig {
            shell,
            store,
            switched_on,
            held_ends: Mutex::new(Some((started_tx, answer_rx))),
            look_started,
            answer_the_held,
            held,
        },
        cx,
    )
}

/// A shell whose settings writes land in a directory of the test's
/// own: the wizard's write-path pin and the Setup card's own
/// scaffold (the ask rig's shape).
struct WizardRig {
    shell: Entity<Shell>,
    store: ScratchDir,
}

impl WizardRig {
    /// What the store says about the wizard's flag: `None` while
    /// nothing was written to it.
    fn dismissed_in_the_store(&self) -> Option<bool> {
        self.flag_in_the_store(|config| config.onboarding_dismissed)
    }

    /// The same read for the plugins page's flag
    /// (onboarding-plugins R5).
    fn plugins_settled_in_the_store(&self) -> Option<bool> {
        self.flag_in_the_store(|config| config.onboarding_plugins_settled)
    }

    /// The store's settings file loaded whole, reduced to one flag:
    /// `None` while nothing was written to it.
    fn flag_in_the_store(&self, flag: impl Fn(&DropTermConfig) -> bool) -> Option<bool> {
        let path = self
            .store
            .0
            .join(dropterm::core::config::store::SETTINGS_FILE);
        dropterm::core::config::store::load::<DropTermConfig>(&path).map(|config| flag(&config))
    }
}

fn wizard_rig(
    cx: &mut gpui::TestAppContext,
    config: DropTermConfig,
) -> (WizardRig, &mut gpui::VisualTestContext) {
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, config, Verdict::PlainWindow);
    let store = ScratchDir::new("wizard");
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| {
            shell.settings_dir = Some(store.0.clone());
        });
    });
    (WizardRig { shell, store }, cx)
}

/// The terminal's window (onboarding-popup spec, POP7): the shell
/// hosted under the Kit Root, the app's own hosting, with nothing
/// open over it — the settings rig's window before its Settings
/// opens. The wizard tests click their `onboarding-*` selectors in
/// it and read the shell's state, as the settings tests do.
pub(super) fn terminal_window(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(gpui::px(960.), gpui::px(720.)),
                })),
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| KitRoot::new(shell.clone(), window, cx).bg(gpui::transparent_black()))
            },
        )
        .expect("the window opens")
    });
    let terminal = gpui::VisualTestContext::from_window(window.into(), cx);
    terminal.run_until_parked();
    terminal
}

/// The standing wizard's keyboard handle, read off the shell's
/// record: the handle the top-popup rules answer while it shows.
fn wizard_focus(shell: &Entity<Shell>, cx: &App) -> gpui::FocusHandle {
    shell
        .read(cx)
        .wizard_view()
        .expect("the wizard stands")
        .read(cx)
        .focus_handle()
}

/// Whether the scratch store at `dir` holds nothing: no settings
/// file was written to it.
fn nothing_written(dir: &std::path::Path) -> bool {
    dropterm::core::config::store::load::<DropTermConfig>(
        &dir.join(dropterm::core::config::store::SETTINGS_FILE),
    )
    .is_none()
}

/// The wizard covers the terminal whole, over the terminal and
/// over an open Settings (onboarding-popup spec, R1, R5): the top
/// layer, whether or not Settings stands beneath it, and it stays
/// when Settings closes under it.
#[gpui::test]
fn the_wizard_renders_over_the_terminal_and_over_settings(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, mut terminal) =
        settings_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("wizard-cover");
    terminal.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
        crate::onboarding::open_onboarding(cx, &shell, crate::onboarding::Origin::FirstRun);
    });
    terminal.run_until_parked();
    let covers = |terminal: &mut gpui::VisualTestContext, over: &str| {
        let bounds = terminal.update(|window, _| window.bounds());
        assert_eq!(
            terminal.debug_bounds("onboarding-root"),
            Some(bounds),
            "the wizard covers the terminal whole over {over}"
        );
    };
    terminal.update(|_, cx| assert!(shell.read(cx).settings.open, "arranged: Settings shows"));
    covers(&mut terminal, "the open Settings");
    assert!(
        terminal.debug_bounds("onboarding-header-close").is_some(),
        "the wizard's header lays over Settings"
    );
    // Settings closes beneath it: the wizard stays, still covering
    // the terminal.
    terminal.update(|_, cx| shell.update(cx, Shell::close_settings));
    terminal.run_until_parked();
    terminal.update(|_, cx| {
        assert!(!shell.read(cx).settings.open, "arranged: Settings closed");
        assert!(
            shell.read(cx).wizard_view().is_some(),
            "the wizard stays over the terminal"
        );
    });
    covers(&mut terminal, "the terminal");
}

/// A wizard close route under test: its name, the origin that
/// offers it, and the press that closes.
type CloseRoute<'a> = (
    &'a str,
    crate::onboarding::Origin,
    fn(&mut gpui::VisualTestContext),
);

/// Closing returns the keyboard (onboarding-popup spec, criterion
/// 3, keyboard rule 3): the header's close, Escape, and the
/// footer's Close each drop the wizard and write nothing, and the
/// keyboard returns to Settings' handle when Settings is showing,
/// to the active pane's otherwise.
#[gpui::test]
fn closing_the_wizard_returns_the_keyboard_to_settings_else_the_pane(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, pane, _terminal_engine, mut terminal) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("wizard-close");
    let settings = terminal.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = terminal.update(|_, cx| pane.read(cx).focus_handle().clone());
    let routes: [CloseRoute<'_>; 3] = [
        (
            "the header's close",
            crate::onboarding::Origin::FirstRun,
            |window| click_selector(window, "onboarding-header-close"),
        ),
        ("Escape", crate::onboarding::Origin::FirstRun, |window| {
            window.simulate_keystrokes("escape");
        }),
        (
            "the footer's Close",
            crate::onboarding::Origin::Replay,
            |window| click_selector(window, "onboarding-close"),
        ),
    ];
    for (route, origin, close) in routes {
        for settings_showing in [true, false] {
            terminal.update(|_, cx| {
                shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
                if settings_showing {
                    Shell::open_settings(
                        &shell,
                        dropterm::core::settings::SettingsPage::Appearance,
                        cx,
                    );
                } else {
                    shell.update(cx, Shell::close_settings);
                }
                crate::onboarding::open_onboarding(cx, &shell, origin);
            });
            paint_settings(&mut terminal);
            let wizard = terminal.update(|_, cx| wizard_focus(&shell, cx));
            assert!(
                holds_the_keyboard(&mut terminal, &wizard),
                "{route}, Settings {settings_showing}: arranged, the wizard holds the keyboard"
            );
            close(&mut terminal);
            terminal.update(|_, cx| {
                assert_eq!(
                    shell.read(cx).settings.open,
                    settings_showing,
                    "{route}: the close leaves Settings as it was"
                );
                assert!(
                    shell.read(cx).wizard_view().is_none(),
                    "{route}, Settings {settings_showing}: the shell holds no wizard"
                );
            });
            assert!(
                nothing_written(&store.0),
                "{route}: the close writes nothing"
            );
            paint_settings(&mut terminal);
            let (back, not_back) = if settings_showing {
                (&settings, &pane_focus)
            } else {
                (&pane_focus, &settings)
            };
            assert!(
                holds_the_keyboard(&mut terminal, back),
                "{route}, Settings {settings_showing}: the keyboard returned to {}",
                if settings_showing {
                    "Settings"
                } else {
                    "the pane"
                }
            );
            assert!(
                !holds_the_keyboard(&mut terminal, not_back),
                "{route}, Settings {settings_showing}: the keyboard is nowhere else"
            );
        }
    }
}

/// Settings beneath the wizard never claims the keyboard
/// (onboarding-popup spec, the keyboard rules): the top popup's
/// claim answers the wizard first (POP3), so Settings' handle,
/// focused by hand, loses the keyboard on the next render.
#[gpui::test]
fn settings_under_the_wizard_never_takes_the_keyboard(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _pane, _terminal_engine, mut terminal) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("wizard-top");
    terminal.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
        crate::onboarding::open_onboarding(cx, &shell, crate::onboarding::Origin::SummonKey);
    });
    paint_settings(&mut terminal);
    let wizard = terminal.update(|_, cx| wizard_focus(&shell, cx));
    let settings = terminal.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    assert!(
        holds_the_keyboard(&mut terminal, &wizard),
        "the wizard, the top popup, holds the keyboard over Settings"
    );
    terminal.update(|window, cx| {
        settings.focus(window, cx);
        assert!(
            settings.is_focused(window),
            "arranged: Settings' handle holds the keyboard by hand"
        );
    });
    paint_settings(&mut terminal);
    assert!(
        holds_the_keyboard(&mut terminal, &wizard),
        "the next render gives the wizard the keyboard back"
    );
    assert!(
        !holds_the_keyboard(&mut terminal, &settings),
        "and Settings beneath it never holds it"
    );
}

/// While the wizard shows no keystroke reaches the pane beneath it
/// (onboarding-popup spec, criterion 6): typed over the wizard, the
/// letters never show in the pane's rows; typed once the wizard is
/// gone, they do, which is the control that makes the first half
/// mean something. The Settings seat's own pin, over the wizard.
#[gpui::test]
fn a_keystroke_over_the_wizard_never_reaches_the_pane(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _pane, terminal_engine, mut terminal) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("wizard-keystrokes");
    terminal.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_dir = Some(store.0.clone());
            shell.close_settings(cx);
        });
        crate::onboarding::open_onboarding(cx, &shell, crate::onboarding::Origin::FirstRun);
    });
    paint_settings(&mut terminal);
    let wizard = terminal.update(|_, cx| wizard_focus(&shell, cx));
    assert!(
        holds_the_keyboard(&mut terminal, &wizard),
        "arranged: the wizard holds the keyboard over the pane"
    );
    for key in ["q", "z"] {
        terminal.simulate_keystrokes(key);
    }
    for _ in 0..20 {
        paint_settings(&mut terminal);
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(
        !terminal_engine
            .lock()
            .expect("engine lock")
            .visible_rows()
            .iter()
            .any(|row| row.contains("qz")),
        "the keystrokes reached the pane under the wizard:\n{:?}",
        terminal_engine.lock().expect("engine lock").visible_rows()
    );
    // The control: the wizard leaves by its header's close, and the
    // same keys land.
    click_selector(&mut terminal, "onboarding-header-close");
    paint_settings(&mut terminal);
    for key in ["l", "t"] {
        terminal.simulate_keystrokes(key);
    }
    assert!(
        pane_shows(&mut terminal, &terminal_engine, "lt"),
        "the control: with the wizard gone the keystrokes land"
    );
}

/// A hide and a show return the wizard as it was (onboarding-popup
/// spec, criterion 6; the keyboard rules): the hotkey hides the
/// whole terminal, wizard and all, and the next show returns it on
/// its page with the keyboard. The scaffold boots hidden, so the
/// walk is show, hide, show, and it reads the record at each step
/// (the Settings seat's own walk). The keyboard is read in the
/// terminal's window after the reset every show runs, since the
/// walk's shown window is the measuring probe's; the shown
/// window's own first frame is the owner's OP-w4.
#[gpui::test]
fn a_hide_and_show_returns_the_wizard_on_its_page_with_the_keyboard(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let ((shell, verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
    let store = ScratchDir::new("wizard-show");
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
        crate::onboarding::open_onboarding(cx, &shell, crate::onboarding::Origin::FirstRun);
    });
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "the scaffold's surface stands hidden before the walk"
        );
    });
    let standing = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            let view = shell.read(cx).wizard_view().expect("the wizard stands");
            assert_eq!(
                view.read(cx).current_page(),
                Some(dropterm::core::onboarding::Page::SummonKey),
                "on its page"
            );
        });
    };
    let debounce =
        dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE + std::time::Duration::from_millis(10);
    // The hotkey: the show, the terminal with the wizard on it.
    std::thread::sleep(debounce);
    verbs.send(cli::Action::Toggle).expect("the show queues");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the hotkey showed the terminal"
        );
    });
    standing(cx);
    // The hotkey again: the hide, the surface gone, the wizard
    // staying as it is.
    std::thread::sleep(debounce);
    verbs.send(cli::Action::Toggle).expect("the hide queues");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "the hotkey hid the terminal"
        );
    });
    standing(cx);
    // And once more: the show.
    std::thread::sleep(debounce);
    verbs
        .send(cli::Action::Toggle)
        .expect("the show queues again");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the hotkey showed the terminal again"
        );
    });
    standing(cx);
    // The keyboard: the reset every show runs spares the wizard,
    // and the frame after it leaves the keyboard on the wizard.
    let mut terminal = terminal_window(&shell, cx);
    terminal.update(|_window, cx| reset_show_watch(cx, &shell));
    paint_settings(&mut terminal);
    terminal.update(|_, cx| {
        assert!(
            shell.read(cx).wizard_view().is_some(),
            "the show's reset spares the wizard"
        );
    });
    let wizard = terminal.update(|_, cx| wizard_focus(&shell, cx));
    assert!(
        holds_the_keyboard(&mut terminal, &wizard),
        "and the frame after the reset leaves the keyboard on the wizard"
    );
}

/// The show reset spares the wizard (onboarding-popup spec, the
/// keyboard rules): `reset_show_watch` runs at every show, and the
/// wizard's record rides in the shell untouched, so the shown
/// window mounts it again on its page. A tripwire on the source,
/// the Settings popup's own.
#[test]
fn the_show_reset_spares_the_wizard() {
    let source = include_str!("../../app_shell/surface.rs");
    let start = source
        .find("fn reset_show_watch(")
        .expect("the show reset beside its doc");
    let body = &source[start
        ..source[start..]
            .find("\n}\n")
            .map(|at| start + at)
            .expect("the function's close")];
    assert!(
        !body.contains("wizard"),
        "the show reset must leave the wizard's record alone:\n{body}"
    );
}

/// The Global group's verbs hug their labels (global-toggle-guidance
/// spec): "Open keyboard settings", the revert, and "Set up the
/// summon key…" stand as wide as their words, like the keybind
/// rows' chips. The regression: a Kit Button under a `v_flex`
/// stretches, and a bare verb once laid the whole group wide.
#[gpui::test]
#[cfg(target_os = "linux")]
fn the_summon_group_s_verbs_hug_their_labels(cx: &mut gpui::TestAppContext) {
    use dropterm::core::global_shortcut::Environment;
    cx.update(gpui_component::init);
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    cx.update(|cx| {
        rig.shell.update(cx, |shell, _| {
            shell.settings.summon.environment = Environment::Cosmic;
            shell.settings.summon.marker = true;
        });
    });
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Keybindings,
    );
    let page = settings
        .debug_bounds("settings-keybind-search")
        .expect("the keybindings page laid");
    for hook in [
        "summon-open-keyboard",
        "summon-remove-marker",
        "summon-open-onboarding",
    ] {
        let bounds = settings
            .debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} painted no button"));
        assert!(
            bounds.size.width < page.size.width,
            "{hook} fills the page's width ({}) instead of hugging its label",
            bounds.size.width
        );
    }
}

/// "Set up the summon key…" opens the summon page alone over
/// Settings (onboarding-popup spec, criterion 5, R5): pressed in
/// the Global group with Settings open, it shows the wizard over
/// Settings, covering it whole, with **Close** and no forward
/// button and no indicator; closing it returns to Settings on the
/// page it was left on.
#[gpui::test]
fn the_summon_key_button_opens_the_summon_page_alone_over_settings(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Keybindings,
    );
    click_selector(&mut settings, "summon-open-onboarding");
    let bounds = settings.update(|window, _| window.bounds());
    assert_eq!(
        settings.debug_bounds("onboarding-root"),
        Some(bounds),
        "the wizard covers Settings whole"
    );
    settings.update(|_, cx| {
        let read = rig.shell.read(cx);
        assert!(read.settings.open, "Settings stays open beneath the wizard");
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "on the page it was left on"
        );
        let view = read.wizard_view().expect("the opener recorded the wizard");
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::SummonKey),
            "on the summon page alone"
        );
    });
    for (part, renders) in [
        ("onboarding-close", true),
        ("onboarding-forward", false),
        ("onboarding-indicator", false),
    ] {
        assert_eq!(
            settings.debug_bounds(part).is_some(),
            renders,
            "{part}, on the summon page alone"
        );
    }
    click_selector(&mut settings, "onboarding-close");
    settings.update(|_, cx| {
        let read = rig.shell.read(cx);
        assert!(read.wizard_view().is_none(), "the wizard is gone");
        assert!(read.settings.open, "and Settings is back");
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "on the page it was left on"
        );
    });
}

#[gpui::test]
fn a_first_run_onboarding_skip_persists_the_flag_through_the_shell(cx: &mut gpui::TestAppContext) {
    // The end-to-end pin task 3 deferred (PW2): a real shell, a
    // real wizard, Skip, and the flag in a store of the test's
    // own. The production report maps the press's write through
    // `Shell::write_settings` into `settings_dir`.
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun);
    });
    terminal.run_until_parked();
    click_selector(&mut terminal, "onboarding-forward");
    assert_eq!(
        rig.dismissed_in_the_store(),
        Some(true),
        "Skip's write landed in the store"
    );
}

#[gpui::test]
fn the_plugins_page_receives_the_shells_plugins_dir_and_skip_persists_the_flag(
    cx: &mut gpui::TestAppContext,
) {
    // onboarding-plugins R7, criterion 7 (2026-12-01; POPL3): the
    // production opener's wiring, end to end through
    // `open_onboarding` — the shell reads the running host's
    // plugins folder, shortens the home folder, and hands the page
    // the result. Skip then persists the flag through the one write
    // path, as the summon page's Skip does. The guide button is
    // never pressed here: this opener is the real one.
    let config = DropTermConfig {
        onboarding_dismissed: true,
        onboarding_autocomplete_settled: true,
        ..DropTermConfig::default()
    };
    let (rig, _) = wizard_rig(cx, config);
    // The rig's host carries an empty folder, over which the folder
    // assertion below would compare two empty strings: the shell
    // gets a real one, under the real home, so the printed line is
    // read against a path the shortening shows on.
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let folder = home
        .clone()
        .unwrap_or_default()
        .join(".cache/dropterm-wizard-pin/plugins");
    cx.update(|cx| {
        rig.shell.update(cx, |shell, _| {
            shell.lua_host = dropterm::core::lua_host::LuaHost::new(folder.clone());
        });
    });
    let mut terminal = terminal_window(&rig.shell, cx);
    let view = terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun)
    });
    terminal.run_until_parked();
    assert!(
        nothing_written(&rig.store.0),
        "opening the wizard writes nothing"
    );
    let printed = terminal.update(|_, cx| {
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::Plugins),
            "the walk lands on the plugins page"
        );
        view.read(cx).plugins_dir().to_string()
    });
    // Under an absolute home the line shortens to `~`; with no
    // absolute home to shorten against, it prints the folder whole.
    let expected = if home
        .as_deref()
        .is_some_and(|home| std::path::Path::new(home).is_absolute())
    {
        "~/.cache/dropterm-wizard-pin/plugins".to_string()
    } else {
        folder.display().to_string()
    };
    assert_eq!(
        printed, expected,
        "the page prints the host's folder, the home folder shortened"
    );
    assert!(
        terminal.debug_bounds("onboarding-plugins-guide").is_some(),
        "the page renders in the terminal's window"
    );
    click_selector(&mut terminal, "onboarding-forward");
    assert_eq!(
        rig.plugins_settled_in_the_store(),
        Some(true),
        "Skip's write landed in the store"
    );
}

#[gpui::test]
fn the_advanced_page_offers_run_setup_again_on_no_other_page(cx: &mut gpui::TestAppContext) {
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Advanced,
    );
    assert!(
        settings.debug_bounds("settings-run-setup-again").is_some(),
        "the Advanced page carries the Run setup again button"
    );
    settings.update(|_, cx| {
        Shell::open_settings(
            &rig.shell,
            dropterm::core::settings::SettingsPage::Appearance,
            cx,
        );
    });
    settings.run_until_parked();
    assert!(
        settings.debug_bounds("settings-run-setup-again").is_none(),
        "no other page carries the card"
    );
}

#[gpui::test]
fn the_general_page_carries_the_general_information_block(cx: &mut gpui::TestAppContext) {
    // settings-general spec: the page the strip names General
    // opens on the General information card — the version, the
    // project link, the Open config file button, and the About
    // button — above the Advanced section; no other page hosts
    // the block.
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Advanced,
    );
    for hook in [
        "settings-general-version",
        "settings-general-link",
        "settings-open-config",
        "settings-open-about",
    ] {
        assert!(
            settings.debug_bounds(hook).is_some(),
            "{hook} rendered no row"
        );
    }
    settings.update(|_, cx| {
        Shell::open_settings(
            &rig.shell,
            dropterm::core::settings::SettingsPage::Appearance,
            cx,
        );
    });
    settings.run_until_parked();
    for hook in [
        "settings-general-version",
        "settings-general-link",
        "settings-open-config",
        "settings-open-about",
    ] {
        assert!(
            settings.debug_bounds(hook).is_none(),
            "{hook} renders on no other page"
        );
    }
}

#[gpui::test]
fn the_general_block_s_about_button_opens_the_about_card(cx: &mut gpui::TestAppContext) {
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Advanced,
    );
    settings.update(|_, cx| {
        assert!(rig.shell.read(cx).about.is_none(), "the card starts closed");
    });
    click_selector(&mut settings, "settings-open-about");
    settings.update(|_, cx| {
        assert!(
            rig.shell.read(cx).about.is_some(),
            "the press opened the About card"
        );
        assert!(
            rig.shell.read(cx).settings.open,
            "Settings stays open beneath the card"
        );
    });
}

#[gpui::test]
fn run_setup_again_opens_the_wizard_with_back_next_and_close_over_a_settled_page(
    cx: &mut gpui::TestAppContext,
) {
    // R11 over a settled summon page: every askable page, settled
    // or not, with Back, Next, and Close — Back absent on the
    // first page, and the summon page's answer button standing.
    // The opener stacks the wizard over the Settings it was
    // pressed in (onboarding-popup spec, R5).
    let config = DropTermConfig {
        onboarding_dismissed: true,
        ..DropTermConfig::default()
    };
    let (rig, _) = wizard_rig(cx, config);
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Advanced,
    );
    click_selector(&mut settings, "settings-run-setup-again");
    settings.update(|_, cx| {
        let read = rig.shell.read(cx);
        assert!(read.settings.open, "Settings stays open beneath the wizard");
        assert!(
            read.wizard_view().is_some(),
            "the opener recorded the wizard over Settings"
        );
    });
    for (part, renders) in [
        ("onboarding-close", true),
        ("onboarding-forward", true),
        ("onboarding-back", false),
        ("onboarding-set-key", true),
    ] {
        assert_eq!(
            settings.debug_bounds(part).is_some(),
            renders,
            "{part}, over the settled page"
        );
    }
}

/// The boot's consultation under cheap facts that settle it: no
/// look for a thread to run, no window action, nothing written.
fn assert_boot_settled_without_a_look(cx: &mut gpui::TestAppContext, mode: Verdict, asked: bool) {
    let (rig, cx) = ask_rig(cx, mode, asked, false, Seen::State(2), Some(true));
    assert!(
        rig.next_look(cx, LookPurpose::Boot).is_none(),
        "the cheap facts settle the boot"
    );

    cx.update(|_window, cx| start_shell_extension_look(cx, &rig.shell, LookPurpose::Boot));

    assert!(!rig.queues_the_offer(cx), "no offer is queued");
    assert_eq!(rig.asked_in_the_store(), None, "nothing is written");
}

#[gpui::test]
fn extension_ask_an_x11_boot_never_looks_at_the_shell(cx: &mut gpui::TestAppContext) {
    assert_boot_settled_without_a_look(cx, Verdict::X11Window, false);
}

#[gpui::test]
fn extension_ask_a_layer_shell_boot_never_looks_at_the_shell(cx: &mut gpui::TestAppContext) {
    assert_boot_settled_without_a_look(cx, Verdict::LayerShell, false);
}

#[gpui::test]
fn extension_ask_an_asked_key_never_looks_at_the_shell(cx: &mut gpui::TestAppContext) {
    assert_boot_settled_without_a_look(cx, Verdict::PlainWindow, true);
}

#[gpui::test]
fn extension_page_an_unanswered_summon_page_still_looks_at_the_shell(
    cx: &mut gpui::TestAppContext,
) {
    // The guide gate is gone (onboarding-extension R3): the summon
    // page's flag no longer decides whether the Shell is asked.
    let (rig, cx) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    assert!(
        rig.next_look(cx, LookPurpose::Boot).is_some(),
        "an unanswered summon page still consults the Shell"
    );
}

#[gpui::test]
fn extension_page_no_boot_opens_a_standalone_ask(cx: &mut gpui::TestAppContext) {
    // R1: the wizard is the only surface that asks. The boot's
    // offer, with no wizard standing, is the page's offer — the
    // action opens the wizard on it, never a second ask of its
    // own.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    rig.next_look(&mut terminal, LookPurpose::Boot)
        .expect("the boot needs the Shell's answer")();

    let action = rig
        .queued_extension_action(&mut terminal)
        .expect("the boot queues the page's offer");
    assert!(
        matches!(action, Action::OfferExtensionPage),
        "the boot offers the page, never the old ask"
    );

    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();
    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the offer opens the wizard, the one surface that asks"
        );
    });
    assert_eq!(rig.asked_in_the_store(), None, "the offer writes nothing");
    assert_eq!(rig.switched_on(), Vec::<String>::new());
}

#[gpui::test]
fn extension_ask_a_shell_that_did_not_answer_skips_the_ask(cx: &mut gpui::TestAppContext) {
    let (rig, cx) = ask_rig(cx, Verdict::PlainWindow, false, false, Seen::Absent, None);
    rig.next_look(cx, LookPurpose::Boot)
        .expect("the boot asks the Shell")();

    assert!(!rig.queues_the_offer(cx), "no Shell, no offer");
    assert_eq!(rig.asked_in_the_store(), None, "and nothing is set");
}

#[gpui::test]
fn extension_ask_an_unscanned_extension_skips_the_offer(cx: &mut gpui::TestAppContext) {
    let (rig, cx) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::Unscanned,
        None,
    );
    rig.next_look(cx, LookPurpose::Boot)
        .expect("the boot asks the Shell")();

    assert!(
        !rig.queues_the_offer(cx),
        "an unscanned extension offers no page"
    );
    assert_eq!(rig.asked_in_the_store(), None, "and nothing is set");
}

#[gpui::test]
fn extension_ask_an_active_extension_retires_the_key_without_asking(cx: &mut gpui::TestAppContext) {
    let (rig, cx) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(1),
        Some(true),
    );
    rig.next_look(cx, LookPurpose::Boot)
        .expect("the boot asks the Shell")();

    assert!(
        !rig.queues_the_offer(cx),
        "an extension that is on is not offered the page"
    );
    assert_eq!(rig.asked_in_the_store(), Some(true), "but the key is set");
}

#[gpui::test]
fn extension_page_the_action_opens_the_wizard_at_app_level(cx: &mut gpui::TestAppContext) {
    // The boot's open arm (R6): the summon page settled on an
    // earlier run, so the extension page is the landing. The flow
    // is the production one — the look runs, the drain records the
    // Shell's word and queues the action, the tick applies it.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        true,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    rig.next_look(&mut terminal, LookPurpose::Boot)
        .expect("the boot needs the Shell's answer")();
    let action = rig
        .queued_extension_action(&mut terminal)
        .expect("the boot queues the page's offer");

    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();

    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the action opens the wizard at App level"
        );
    });
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the wizard opened on the extension page"
    );
}

#[gpui::test]
fn extension_page_run_setup_again_starts_a_look_and_its_offer_joins_the_wizard(
    cx: &mut gpui::TestAppContext,
) {
    // R7: the replay open starts a look of its own. The pin holds
    // that look mid-flight and reads its purpose off the answer it
    // lands, so the auto-start itself is pinned — not a look the
    // test armed by hand. The flag is set here and the Shell says
    // off (PE1), and the offer joins the standing wizard under the
    // cursor rule (behind the summon page, where the cursor
    // stands).
    const LOOK_TEST_TIMEOUT: Duration = Duration::from_secs(30);
    let (rig, cx) = ask_rig(
        cx,
        Verdict::PlainWindow,
        true,
        false,
        Seen::State(2),
        Some(true),
    );
    rig.hold_the_next_look();
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay);
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the wizard opens over the shell"
        );
    });

    rig.started_look(LOOK_TEST_TIMEOUT)
        .expect("the replay open started a look");
    rig.release_the_held_look((Seen::State(2), Some(true)));
    // The decision lands on the shell's own channel; reading it
    // here, bounded, is deterministic where pumping would race the
    // look's thread. The drain's (replay, wizard standing) →
    // offer mapping pumps for real in the sibling pin
    // (`…_run_setup_again_shows_the_page_after_a_skip`).
    let (purpose, _decision) = terminal.update(|_window, cx| {
        rig.shell.update(cx, |shell, _| {
            shell
                .extension_page_decisions
                .recv_timeout(LOOK_TEST_TIMEOUT)
                .expect("the held look's answer landed")
        })
    });
    assert_eq!(purpose, LookPurpose::Replay);

    terminal.update(|_window, cx| apply_action(cx, &rig.shell, Action::OfferExtensionPage));
    terminal.run_until_parked();

    // The page joined behind the cursor; Skip brings the wizard to
    // it.
    click_selector(&mut terminal, "onboarding-forward");
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the joined page stands after the summon page"
    );
    assert_eq!(rig.switched_on(), Vec::<String>::new());
}

#[gpui::test]
fn extension_page_the_summon_only_opener_starts_no_look(cx: &mut gpui::TestAppContext) {
    // R7's other half: "Set up the summon key…" never consults the
    // Shell. No look is started at the open, so nothing ever
    // signals.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        true,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::SummonKey);
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the summon page alone opens over the shell"
        );
    });
    terminal.run_until_parked();

    assert!(
        rig.started_look(Duration::from_secs(1)).is_err(),
        "the summon-only open starts no look"
    );
}

#[gpui::test]
fn a_replay_look_whose_wizard_is_gone_opens_nothing(cx: &mut gpui::TestAppContext) {
    // R6, assumption 2: a closed wizard does not reopen by itself.
    // Only the boot's look may open one. Gone is the shell's own
    // read: it holds no wizard.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        true,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay);
    });
    terminal.run_until_parked();
    click_selector(&mut terminal, "onboarding-close");
    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_none(),
            "arranged: the wizard is gone, the shell holds no wizard"
        );
    });

    rig.next_look(&mut terminal, LookPurpose::Replay)
        .expect("the replay look is armed")();
    assert!(
        rig.queued_extension_action(&mut terminal).is_none(),
        "the replay look's answer queues nothing for a wizard that is gone"
    );
    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_none(),
            "nothing opens: the shell still holds no wizard"
        );
    });
}

#[gpui::test]
fn extension_page_run_setup_again_shows_the_page_after_a_skip(cx: &mut gpui::TestAppContext) {
    // OE-w2, headless: the flag is true and the Shell says off, so
    // the replay look runs (PE1) and its offer joins the page as
    // settled — Skip on the summon page meets it, and Turn on
    // renders there.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        true,
        true,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay);
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the wizard opens over the shell"
        );
    });

    rig.next_look(&mut terminal, LookPurpose::Replay)
        .expect("the replay look consults the Shell despite the flag")();
    let action = rig
        .queued_extension_action(&mut terminal)
        .expect("the offer is queued for the standing wizard");
    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();

    click_selector(&mut terminal, "onboarding-forward");
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the page shows as settled after a Skip"
    );
    // Settled earlier: skipping it writes nothing — an open page's
    // Skip would write the flag, so an untouched store is the
    // settled join's evidence.
    click_selector(&mut terminal, "onboarding-forward");
    assert_eq!(
        rig.asked_in_the_store(),
        None,
        "the page joined settled, so its Skip wrote nothing"
    );
}

#[gpui::test]
fn extension_page_a_replay_look_retires_as_the_boots_does(cx: &mut gpui::TestAppContext) {
    // The Shell says the extension is already on: the replay look's
    // Retire writes the flag as the boot's does (R5).
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(1),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay);
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the wizard opens over the shell"
        );
    });
    terminal.run_until_parked();

    rig.next_look(&mut terminal, LookPurpose::Replay)
        .expect("the replay look consults the Shell")();
    terminal.update(|_window, cx| rig.shell.update(cx, Shell::pump));
    terminal.run_until_parked();

    assert_eq!(
        rig.asked_in_the_store(),
        Some(true),
        "the replay look's retire wrote the key"
    );
}

#[gpui::test]
fn an_offer_reaches_a_standing_wizard_and_the_page_joins_in_place(cx: &mut gpui::TestAppContext) {
    // R6: the answer that lands while the wizard stands joins the
    // page into that session and opens no second wizard: the
    // record still names the same view. The wizard stands on the
    // final page, so the joined page shows — from the summon page
    // the same offer joins ahead of the cursor without moving it
    // (the model's pin).
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun);
    });
    terminal.run_until_parked();
    // Skip through the walk's three question pages, so the wizard
    // stands on the final page when the answer lands: once a later
    // question page is current the offer inserts nothing (the
    // model's pin), and the page would wait for a later cold start.
    for _ in 0..3 {
        click_selector(&mut terminal, "onboarding-forward");
    }
    let before = terminal.update(|_, cx| standing_wizard_id(&rig.shell, cx));

    rig.next_look(&mut terminal, LookPurpose::Boot)
        .expect("the boot needs the Shell's answer")();
    let action = rig
        .queued_extension_action(&mut terminal)
        .expect("the offer is queued for the standing wizard");
    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();

    assert_eq!(
        terminal.update(|_, cx| standing_wizard_id(&rig.shell, cx)),
        before,
        "no second wizard opens: the same one stands"
    );
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the extension page shows in the standing wizard"
    );
}

/// The standing wizard's entity id, `None` while none stands: the
/// one-wizard pins compare ids.
fn standing_wizard_id(shell: &Entity<Shell>, cx: &App) -> Option<gpui::EntityId> {
    shell.read(cx).wizard_view().map(|view| view.entity_id())
}

/// Every Rust source under `dir`, recursively, in a stable order.
fn rust_sources_under(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("the source tree reads") {
        let path = entry.expect("a source entry").path();
        if path.is_dir() {
            rust_sources_under(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    found.sort();
}

/// No window-close watcher remains (onboarding-popup spec, POP8):
/// the wizard was the last view the shell tracked that owned a
/// window, and it is a popup now, so nothing registers the App's
/// single-subscriber close slot. A tripwire on the whole source
/// tree, the `the_nav_click_writes_nothing` shape. The two names
/// are spelled in two parts here, so the gate never finds itself.
#[test]
fn the_app_has_no_window_close_watcher() {
    let names = [
        ["on_window_", "closed"].concat(),
        ["register_settings_close_", "watcher"].concat(),
    ];
    let mut sources = Vec::new();
    rust_sources_under(
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
        &mut sources,
    );
    let naming: Vec<String> = sources
        .iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(path).ok()?;
            let hits: Vec<&str> = names
                .iter()
                .filter(|name| text.contains(*name))
                .map(String::as_str)
                .collect();
            (!hits.is_empty()).then(|| format!("{} names {}", path.display(), hits.join(" and ")))
        })
        .collect();
    assert!(
        naming.is_empty(),
        "dropterm/src must register no window-close watcher:\n{}",
        naming.join("\n")
    );
}

#[gpui::test]
fn one_wizard_stands_a_settings_opener_replaces_the_standing_one(cx: &mut gpui::TestAppContext) {
    // PE2: a second opener closes the standing wizard before
    // opening its own; one wizard stands, and the record names it.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    let first = terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun)
    });
    terminal.run_until_parked();
    let second = terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay)
    });
    terminal.run_until_parked();

    assert_ne!(
        first.entity_id(),
        second.entity_id(),
        "the second opener opens its own"
    );
    terminal.update(|_, cx| {
        assert_eq!(
            standing_wizard_id(&rig.shell, cx),
            Some(second.entity_id()),
            "one wizard stands, and the record names the standing one"
        );
    });
}

#[gpui::test]
fn closing_the_wizard_clears_the_record(cx: &mut gpui::TestAppContext) {
    // PE2: the record clears through the one close, so the drain
    // never offers to a wizard that is gone.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun)
    });
    terminal.run_until_parked();
    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the wizard stands"
        );
    });

    click_selector(&mut terminal, "onboarding-header-close");
    terminal.run_until_parked();

    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_none(),
            "the record cleared"
        );
    });
}

/// Opens the wizard on the summon page, skips the summon,
/// suggestions, and plugins pages, and joins the extension page
/// into the standing wizard the way a Shell answer lands: the
/// answer lands on the final page, which joins the page before it
/// and shows it (extension criterion 7's first sentence; once a
/// later question page is current the offer inserts nothing — the
/// model's pin — so the walk must stand at the tail when it
/// lands). The wizard stands on the extension page in `terminal`'s
/// window when this answers.
fn wizard_with_the_extension_page(rig: &AskRig, terminal: &mut gpui::VisualTestContext) {
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun)
    });
    terminal.run_until_parked();
    for _ in 0..3 {
        click_selector(terminal, "onboarding-forward");
    }
    rig.next_look(terminal, LookPurpose::Boot)
        .expect("the boot needs the Shell's answer")();
    let action = rig
        .queued_extension_action(terminal)
        .expect("the offer is queued for the standing wizard");
    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();
    // The wizard stands on the final page, so the joined page
    // shows.
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the extension page stands"
    );
}

#[gpui::test]
fn extension_page_turn_on_writes_the_key_and_switches_the_extension_on(
    cx: &mut gpui::TestAppContext,
) {
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    wizard_with_the_extension_page(&rig, &mut terminal);

    click_selector(&mut terminal, "onboarding-extension-turn-on");

    assert_eq!(rig.asked_in_the_store(), Some(true), "the key is true");
    assert_eq!(
        rig.switched_on(),
        vec![dropterm::core::shell_extension::uuid().to_string()],
        "the switch-on ran once, with the uuid"
    );
}

#[gpui::test]
fn extension_page_skip_writes_the_key_and_switches_nothing_on(cx: &mut gpui::TestAppContext) {
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    wizard_with_the_extension_page(&rig, &mut terminal);

    // Skip on the extension page: the footer's forward press
    // settles it and calls nothing.
    click_selector(&mut terminal, "onboarding-forward");

    assert_eq!(rig.asked_in_the_store(), Some(true), "the key is true");
    assert_eq!(
        rig.switched_on(),
        Vec::<String>::new(),
        "nothing is switched on"
    );
}

#[gpui::test]
fn extension_page_the_headers_close_sets_nothing(cx: &mut gpui::TestAppContext) {
    // The header's close is the leave door the compositor's close
    // gesture was for the wizard's window (onboarding-popup spec,
    // R2, R3): the page stays owed, so the close writes no key and
    // switches nothing on — the store's false, if any, is the
    // summon Skip's whole-config write.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    wizard_with_the_extension_page(&rig, &mut terminal);

    click_selector(&mut terminal, "onboarding-header-close");

    assert_ne!(
        rig.asked_in_the_store(),
        Some(true),
        "the close writes no key — the store's false, if any, is the summon Skip's whole-config write"
    );
    assert_eq!(
        rig.switched_on(),
        Vec::<String>::new(),
        "nothing is switched on"
    );
}
