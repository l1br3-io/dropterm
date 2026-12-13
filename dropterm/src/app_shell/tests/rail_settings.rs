use super::*;

use crate::app_shell::bands::chip_vm;
use crate::app_shell::pump::phase_of;
use crate::app_shell::tabs::tab_walk_count;
use crate::band::ChipSeat;
use crate::panels::{plan_rail_section_move, plan_rail_section_toggle};
// --- a rail write lands at once (rail-settings RT2) ---

/// A rail write lands on the running config at once (rail-settings
/// RT2): with no tick pumped and no echo drained, the config the
/// shell reads already carries the write, and the file holds the
/// same value.
#[gpui::test]
fn a_rail_write_lands_on_the_running_config_before_any_echo(cx: &mut gpui::TestAppContext) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("rail-write-at-once");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                &store.0,
            );
        });
    });

    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(
        stands,
        "the running config carries the write with no tick pumped"
    );
    assert!(
        DropTermConfig::load_from(&store.0).panel_rail_enabled,
        "the file holds the same value"
    );
}

/// A landed echo changes nothing (rail-settings RT2): the reload
/// over the same store reads the value the write already landed.
#[gpui::test]
fn a_landed_echo_leaves_a_rail_write_as_it_is(cx: &mut gpui::TestAppContext) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("rail-write-landed-echo");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                &store.0,
            );
        });
    });
    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(stands, "the write landed first");

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(stands, "a landed echo changes nothing");
}

/// The hazard the at-once step exists for (rail-settings RT2). The
/// echo's quiet window drops the signal of a write that lands
/// inside it, so without the at-once step the running config would
/// stay behind the file until a later echo landed. With the window
/// standing and the signal pending, the drain returns before any
/// reload, and the running config still carries the write.
#[gpui::test]
fn a_rail_write_reaches_the_running_config_inside_the_echo_s_quiet_window(
    cx: &mut gpui::TestAppContext,
) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("rail-write-quiet-window");
    // The echo's signal, pending. The scaffold drops its sender,
    // so the pin hands the shell a channel of its own.
    let (config_tx, config_rx) = std::sync::mpsc::channel::<()>();
    config_tx.send(()).expect("the signal queues");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.config_changes = config_rx;
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                &store.0,
            );
            shell.config_quiet_until = Some(Instant::now() + Duration::from_hours(1));
            // A reload bumps the window's epoch; the drain must not.
            let epoch = shell.settings.config_epoch;
            shell.drain_config_changes(&mut Vec::new());
            assert_eq!(
                shell.settings.config_epoch, epoch,
                "the quiet window returns before any reload"
            );
        });
    });

    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(
        stands,
        "the running config carries the write, though its echo was dropped"
    );
}

/// A failed persist applies nothing (rail-settings RT2): the
/// running config takes a rail write only after the file took it,
/// so a store that cannot hold the file leaves the config as it
/// was.
#[gpui::test]
fn a_rail_write_that_fails_to_persist_applies_nothing(cx: &mut gpui::TestAppContext) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("rail-write-failed");
    // A store dir that cannot hold a file: a regular file stands
    // where the directory would be.
    let blocked = store.0.join("blocked");
    std::fs::write(&blocked, b"").expect("the blocker file");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                &blocked,
            );
        });
    });

    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(
        !stands,
        "a write the file did not take never reaches the running config"
    );
}

/// The order the two pins above stand on, against the source: the
/// write path persists through the store first, and lands a rail
/// write on the running config only after that.
#[test]
fn a_rail_write_persists_before_it_lands_on_the_running_config() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/settings_editor.rs"
    ))
    .expect("the settings editor beside the crate root");
    let start = source
        .find("fn write_settings_in(")
        .expect("the write path beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the write path's closing brace");
    let body = &source[start..end];
    let persisted = body
        .find(".persist(")
        .expect("the write path persists through the store");
    let applied = body
        .find(".apply_live(")
        .expect("a rail write lands on the running config");
    assert!(
        persisted < applied,
        "the file takes the write before the running config does:\n{body}"
    );
    assert_eq!(
        body.matches(".apply_live(").count(),
        1,
        "one landing step, in the one write path:\n{body}"
    );
}

/// A watcher event arriving inside `config_quiet_until` is deferred until
/// the cooldown expires instead of being discarded: changing a non-geometry
/// setting and then saving a second edit (such as a new summon hotkey or
/// font size) within 300 ms must reload once the quiet window passes, even
/// when no further watcher event arrives.
#[gpui::test]
fn a_config_signal_inside_the_quiet_window_reloads_when_the_window_expires(
    cx: &mut gpui::TestAppContext,
) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("config-quiet-window-deferred");
    let (config_tx, config_rx) = std::sync::mpsc::channel::<()>();

    // First non-geometry reload arms the 300 ms quiet window.
    let first = DropTermConfig {
        bell_notification_enabled: false,
        ..DropTermConfig::default()
    };
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &first,
    )
    .expect("persist first non-geometry edit");

    let (quiet_until, epoch_after_first) = cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.config_changes = config_rx;
            shell.apply_config_reload(&store.0, &mut Vec::new());
            (
                shell
                    .config_quiet_until
                    .expect("non-geometry reload arms the quiet window"),
                shell.settings.config_epoch,
            )
        })
    });

    // Second edit lands on disk and signals the watcher while the quiet
    // window is still active.
    let second = DropTermConfig {
        font_size: 19,
        hotkey: "Ctrl+Shift+F12".to_string(),
        ..first
    };
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &second,
    )
    .expect("persist second edit during quiet window");
    config_tx.send(()).expect("signal watcher (first event)");
    config_tx.send(()).expect("signal watcher (burst event)");

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            // Tick inside the quiet window: holds off without dropping the signal.
            let inside_window = quiet_until
                .checked_sub(Duration::from_millis(1))
                .expect("quiet_until is 300 ms in the future");
            shell.drain_config_changes_at(&store.0, inside_window, &mut Vec::new());
            assert_eq!(
                shell.settings.config_epoch, epoch_after_first,
                "inside the quiet window, no reload runs yet"
            );

            // Tick once the quiet window expires, with no new signal pushed:
            // the deferred reload runs and lands the second edit.
            shell.drain_config_changes_at(&store.0, quiet_until, &mut Vec::new());
            assert_eq!(
                shell.settings.config_epoch,
                epoch_after_first + 1,
                "once the quiet window expires, the deferred signal triggers one reload"
            );
            assert_eq!(
                shell.config.font_size, 19,
                "the second edit's watcher-driven setting landed"
            );
            assert_eq!(
                shell.config.hotkey, "Ctrl+Shift+F12",
                "the second edit's summon hotkey landed"
            );

            // A later tick with no new signal does not reload again.
            shell.drain_config_changes_at(
                &store.0,
                quiet_until + Duration::from_secs(1),
                &mut Vec::new(),
            );
            assert_eq!(
                shell.settings.config_epoch,
                epoch_after_first + 1,
                "no spurious reload after the deferred reload ran"
            );
        });
    });
}

/// Persisting a new setting clears any stale quiet window left by an
/// earlier non-geometry reload so the save's watcher echo reloads on the
/// very next tick; a failed persist leaves the standing quiet window alone.
#[gpui::test]
fn a_settings_write_clears_a_stale_quiet_window_on_persist(cx: &mut gpui::TestAppContext) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("settings-write-clears-quiet-window");
    let blocked = store.0.join("blocked");
    std::fs::write(&blocked, b"").expect("create blocker file");
    let (config_tx, config_rx) = std::sync::mpsc::channel::<()>();
    let now = Instant::now();
    let far_future = now + Duration::from_hours(1);

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.config_changes = config_rx;
            shell.config_quiet_until = Some(far_future);

            // A failed persist must not clear the standing quiet window.
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::FontSize(21),
                &blocked,
            );
            assert_eq!(
                shell.config_quiet_until,
                Some(far_future),
                "a failed persist leaves config_quiet_until intact"
            );

            // A successful persist clears the stale quiet window so the
            // write's own echo lands on the very next tick.
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::FontSize(21),
                &store.0,
            );
            config_tx.send(()).expect("signal watcher");
            shell.drain_config_changes_at(&store.0, now, &mut Vec::new());
            assert_eq!(
                shell.config.font_size, 21,
                "the save's echo reloads on the next tick without waiting out an old cooldown"
            );
        });
    });
}

/// Source pins for the two halves that sit outside the Linux runtime
/// tests: `write_settings_in` persists before re-registering the summon
/// hotkey (just like the login entry), and the config directory watcher
/// filters events through `is_config_change_event` so `apply_config_reload`'s
/// own reads never feed back into `config_changes`.
#[test]
fn hotkey_write_persists_before_re_registering_and_watcher_filters_reads() {
    let editor = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/settings_editor.rs"
    ))
    .expect("read settings_editor.rs");
    let start = editor
        .find("fn write_settings_in(")
        .expect("write_settings_in exists");
    let end = start
        + editor[start..]
            .find("\n    }\n")
            .expect("write_settings_in closing brace");
    let body = &editor[start..end];
    let persisted = body.find(".persist(").expect("write_settings_in persists");
    let hotkey = body
        .find("self.follow_hotkey(")
        .expect("write_settings_in follows hotkey right after saving");
    assert!(
        persisted < hotkey,
        "hotkey write must persist before re-registering:\n{body}"
    );

    let shell_src =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
            .expect("read app_shell.rs");
    let watch_start = shell_src
        .find("let (config_tx, config_changes)")
        .expect("config watcher setup exists");
    let watch_block = &shell_src[watch_start..watch_start + 400];
    assert!(
        watch_block.contains("is_config_change_event(&event)"),
        "config watcher must filter non-content events:\n{watch_block}"
    );
}

/// The two press methods, against the source the way the accept
/// gesture's pin is (rail-settings RT4): each plans against the
/// live rows before anything else, and writes through
/// `Shell::write_settings` and nothing else. No pin clicks a row,
/// because a click writes through the real store.
#[test]
fn the_rail_presses_plan_against_the_live_rows_and_write_through_write_settings_alone() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/rail.rs"
    ))
    .expect("the rail beside the crate root");
    for method in ["fn rail_section_toggle(", "fn rail_section_move("] {
        let start = source
            .find(method)
            .unwrap_or_else(|| panic!("{method} is gone from the shell"));
        let end = start
            + source[start..]
                .find("\n    }\n")
                .unwrap_or_else(|| panic!("{method} has no closing brace"));
        let body = &source[start..end];
        let planned_at = body
            .find("self.rail_setting_rows(seat)")
            .unwrap_or_else(|| panic!("{method} does not plan against the live rows:\n{body}"));
        let first_write = body.find("self.write_settings(").unwrap_or_else(|| {
            panic!("{method} does not write through the one settings write path:\n{body}")
        });
        assert!(
            planned_at < first_write,
            "{method}: the plan against the live rows comes before any write:\n{body}"
        );
        assert_eq!(
            body.matches("self.write_settings(").count(),
            1,
            "{method}: one write, and no second:\n{body}"
        );
        for other in ["store_dir", ".persist(", "write_profile", "store::save"] {
            assert!(
                !body.contains(other),
                "{method} must write through `Shell::write_settings` alone; found {other}:\n{body}"
            );
        }
    }
}

/// A rail's list press writes the rail it planned for (left-rail
/// spec), against the source: both presses hand the seat to one
/// write builder, and name neither list's variant themselves, so a
/// left press can never write the right list, nor the reverse.
#[test]
fn the_rail_presses_write_the_rail_they_plan_for() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/rail.rs"
    ))
    .expect("the rail beside the crate root");
    for method in ["fn rail_section_toggle(", "fn rail_section_move("] {
        let start = source
            .find(method)
            .unwrap_or_else(|| panic!("{method} is gone from the shell"));
        let end = start
            + source[start..]
                .find("\n    }\n")
                .unwrap_or_else(|| panic!("{method} has no closing brace"));
        let body = &source[start..end];
        assert!(
            body.contains("rail_sections_write(seat, "),
            "{method} does not write through the seat's own builder:\n{body}"
        );
        for named in [
            "PlannedWrite::PanelRailSections",
            "PlannedWrite::LeftRailSections",
        ] {
            assert!(
                !body.contains(named),
                "{method} names a rail's list variant itself, bypassing the seat: {named}"
            );
        }
    }
}

/// The write builder answers each rail its own key (left-rail
/// spec): the left seat's write is `LeftRailSections`, the right
/// seat's `PanelRailSections`.
#[test]
fn a_rail_list_press_writes_its_own_rail_s_key() {
    let list = vec!["notes".to_owned()];
    assert_eq!(
        Shell::rail_sections_write(PanelSeat::LeftRail, list.clone()),
        dropterm::core::settings::PlannedWrite::LeftRailSections(list.clone())
    );
    assert_eq!(
        Shell::rail_sections_write(PanelSeat::RightRail, list.clone()),
        dropterm::core::settings::PlannedWrite::PanelRailSections(list)
    );
}

/// The side panel's toggle verb (rail-settings RT5), against the
/// source: the verb handoff routes the action to one funnel, and the
/// funnel reads the live gate before it writes through
/// `Shell::write_settings` and nothing else. No pin picks the row or
/// presses the chord, because both write through the real store.
#[test]
fn the_side_panel_toggle_verb_reads_the_live_gate_and_writes_through_write_settings_alone() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/tabs.rs"
    ))
    .expect("the tab fleet beside the crate root");
    let start = source
        .find("pub(crate) fn shell_verb(")
        .expect("the verb handoff beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the handoff's closing brace");
    let handoff = &source[start..end];
    assert!(
        handoff.contains("TermAction::TogglePanelRail =>")
            && handoff.contains("self.toggle_panel_rail(cx)"),
        "the handoff routes the side panel's toggle to its funnel:\n{handoff}"
    );

    let rail = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/rail.rs"
    ))
    .expect("the rail beside the crate root");
    let start = rail
        .find("fn toggle_panel_rail(")
        .expect("the funnel beside its doc");
    let end = start
        + rail[start..]
            .find("\n    }\n")
            .expect("the funnel's closing brace");
    let body = &rail[start..end];
    let gate_at = body
        .find("self.config.panel_rail_enabled")
        .unwrap_or_else(|| panic!("the funnel does not read the live gate:\n{body}"));
    let first_write = body.find("self.write_settings(").unwrap_or_else(|| {
        panic!("the funnel does not write through the one settings write path:\n{body}")
    });
    assert!(
        gate_at < first_write,
        "the live gate is read before the write:\n{body}"
    );
    assert_eq!(
        body.matches("self.write_settings(").count(),
        1,
        "one write, and no second:\n{body}"
    );
    for other in ["store_dir", ".persist(", "write_profile", "store::save"] {
        assert!(
            !body.contains(other),
            "the funnel must write through `Shell::write_settings` alone; found {other}:\n{body}"
        );
    }
}

/// The left side panel's toggle verb (left-rail spec), against the
/// source: the verb handoff routes the action to its funnel, which
/// the funnel's own pin ties to the live gate and the one write
/// path. `shell_verb`'s catch-all swallows an action without an
/// arm, so the arm is pinned. No pin presses the chord or picks
/// the row, because both write through the real store.
#[test]
fn the_left_side_panel_toggle_verb_routes_to_its_funnel() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/tabs.rs"
    ))
    .expect("the tab fleet beside the crate root");
    let start = source
        .find("pub(crate) fn shell_verb(")
        .expect("the verb handoff beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the handoff's closing brace");
    let handoff = &source[start..end];
    assert!(
        handoff.contains("TermAction::ToggleLeftRail =>")
            && handoff.contains("self.toggle_left_rail_setting(cx)"),
        "the handoff routes the left side panel's toggle to its funnel:\n{handoff}"
    );
}

#[test]
fn exit_after_parses_positive_milliseconds_only() {
    use std::time::Duration;
    assert_eq!(
        exit_after_from_env(Some("4000")),
        Some(Duration::from_secs(4))
    );
    assert_eq!(
        exit_after_from_env(Some("  4000\t")),
        Some(Duration::from_secs(4))
    );
    // Unset, empty, non-numeric, and non-positive all mean "run
    // like a real app" — zero especially, so a stray `=0` can't
    // quit at boot.
    assert_eq!(exit_after_from_env(None), None);
    assert_eq!(exit_after_from_env(Some("")), None);
    assert_eq!(exit_after_from_env(Some("soon")), None);
    assert_eq!(exit_after_from_env(Some("0")), None);
    assert_eq!(exit_after_from_env(Some("-5")), None);
}

#[test]
fn the_machine_states_map_onto_the_served_phases() {
    use dropterm::core::intent::SurfaceHandle;
    assert_eq!(phase_of(&SurfaceState::Hidden), SurfacePhase::Hidden);
    assert_eq!(
        phase_of(&SurfaceState::Measuring(SurfaceHandle::next())),
        SurfacePhase::Measuring
    );
    assert_eq!(
        phase_of(&SurfaceState::Shown(SurfaceHandle::next())),
        SurfacePhase::Shown
    );
    assert_eq!(
        phase_of(&SurfaceState::Hiding(SurfaceHandle::next())),
        SurfacePhase::Hiding
    );
}

#[test]
fn drag_walk_positions_parse_strictly() {
    // The walk's affordance: a comma-separated list of absolute
    // window-y pointer positions. Every entry must parse — a
    // malformed list boots no drag walk at all (visibly wrong in
    // a walk log, never silently half-armed).
    assert_eq!(drag_walk_positions(None), None);
    assert_eq!(drag_walk_positions(Some("")), None);
    assert_eq!(drag_walk_positions(Some("   ")), None);
    assert_eq!(drag_walk_positions(Some("216")), Some(vec![216.]));
    assert_eq!(
        drag_walk_positions(Some("216, 240,270 , 305")),
        Some(vec![216., 240., 270., 305.])
    );
    assert_eq!(drag_walk_positions(Some("216,soon,270")), None);
}

#[test]
fn tab_walk_count_defaults_to_one_and_clamps() {
    // The real app's drawer boots one tab; the walk arm adds rows
    // only when it parses, and a runaway count clamps.
    assert_eq!(tab_walk_count(None), 1);
    assert_eq!(tab_walk_count(Some("")), 1);
    assert_eq!(tab_walk_count(Some("soon")), 1);
    assert_eq!(tab_walk_count(Some("0")), 1);
    assert_eq!(tab_walk_count(Some("-3")), 1);
    assert_eq!(tab_walk_count(Some(" 4 ")), 4);
    assert_eq!(tab_walk_count(Some("99")), 16);
}

#[test]
fn theme_identity_tracks_the_scheme_and_mode_not_geometry() {
    use dropterm::core::config::ThemePreference;

    // The reads run under the seam: parallel seam tests force the
    // shared cell for their own bodies, and an unseamed read here
    // would see whichever mode a neighbor holds (the identity
    // comparisons below need every read to agree).
    dropterm::core::system_mode::with_system_mode(true, || {
        let base = DropTermConfig::default();
        let base_id = theme_identity(&resolve_theme(&base, &[]));
        assert_eq!(theme_identity(&resolve_theme(&base, &[])), base_id);

        // A geometry-only edit never re-themes.
        let geometry_only = DropTermConfig {
            height_percent: 70,
            ..DropTermConfig::default()
        };
        assert_eq!(theme_identity(&resolve_theme(&geometry_only, &[])), base_id);

        // A scheme-name edit does.
        let scheme = DropTermConfig {
            color_scheme_dark: "Dracula".to_string(),
            ..DropTermConfig::default()
        };
        assert_ne!(theme_identity(&resolve_theme(&scheme, &[])), base_id);

        // A preference flip changes the mode (System follows the
        // OS mode cell; Light resolves light).
        let pref = DropTermConfig {
            theme_preference: ThemePreference::Light,
            ..DropTermConfig::default()
        };
        assert_ne!(theme_identity(&resolve_theme(&pref, &[])), base_id);
    });
}

#[test]
fn resolve_theme_follows_the_system_mode_cell() {
    // theme-defaults td-2: `System` reads the real OS mode — the
    // cell the portal watch feeds — through the same
    // `effective_is_dark` seam, so a light OS resolves the GitHub
    // Light default and a dark OS the dark one. No literal dark
    // survives at the site.
    use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
    let config = DropTermConfig::default();
    let light =
        dropterm::core::system_mode::with_system_mode(false, || resolve_theme(&config, &[]));
    assert!(!light.dark);
    assert_eq!(light.name, "GitHub Light");
    assert_eq!(
        light.colors[NamedColor::Background],
        Some(Rgb {
            r: 0xFF,
            g: 0xFF,
            b: 0xFF
        })
    );
    let dark = dropterm::core::system_mode::with_system_mode(true, || resolve_theme(&config, &[]));
    assert!(dark.dark);
    assert_eq!(dark.name, "GitHub Dark");
    assert_eq!(
        dark.colors[NamedColor::Background],
        Some(Rgb {
            r: 0x0D,
            g: 0x11,
            b: 0x17
        })
    );
}

#[test]
fn a_system_mode_flip_changes_the_identity_a_geometry_edit_does_not() {
    // The fleet pass's decision under a tab that follows the global
    // pair (the pass re-applies the chrome through the identity
    // gate): the *same* config resolves a different identity under
    // each OS mode, so the chrome moves with the flip, while a
    // geometry-only edit under one mode still resolves the same
    // identity — the echo-absorbing gate the edit rides.
    let config = DropTermConfig::default();
    let dark_id = dropterm::core::system_mode::with_system_mode(true, || {
        theme_identity(&resolve_theme(&config, &[]))
    });
    let light_id = dropterm::core::system_mode::with_system_mode(false, || {
        theme_identity(&resolve_theme(&config, &[]))
    });
    assert_ne!(dark_id, light_id);
    let geometry_only = DropTermConfig {
        height_percent: 70,
        ..DropTermConfig::default()
    };
    let geometry_id = dropterm::core::system_mode::with_system_mode(true, || {
        theme_identity(&resolve_theme(&geometry_only, &[]))
    });
    assert_eq!(geometry_id, dark_id);
}

#[test]
fn resolved_theme_colors_agree_with_the_panes_boot_colors() {
    use alacritty_terminal::vte::ansi::NamedColor;

    // One resolution chain: the theme the Kit applies and the
    // colors the pane paints must come from the same glue
    // decisions, or the chrome and the terminal drift apart on a
    // live edit.
    let config = DropTermConfig::default();
    // Both resolutions under one seam hold: parallel seam tests
    // force the shared cell, and two unseamed reads could land on
    // different modes and disagree for no chain reason.
    let (resolved, boot) = dropterm::core::system_mode::with_system_mode(true, || {
        (
            resolve_theme(&config, &[]).colors,
            view::boot_colors(&config, &[]),
        )
    });
    for nc in [
        NamedColor::Background,
        NamedColor::Foreground,
        NamedColor::BrightBlack,
        NamedColor::Blue,
        NamedColor::BrightBlue,
        NamedColor::Red,
        NamedColor::Green,
        NamedColor::Yellow,
        NamedColor::Cyan,
    ] {
        assert_eq!(resolved[nc], boot[nc], "{nc:?} must agree — one chain");
    }
}

#[test]
fn theme_identity_carries_the_resolved_colors() {
    // The theme-files seam's live path: a user scheme file edited
    // in place — or deleted, falling back to the GitHub pair —
    // keeps its stored name and mode. The identity must carry the
    // resolved colors or the stage/apply machine would swallow
    // the change (name-and-mode equality, no re-theme).
    //
    // The fixture rides the loader's own public path (the twin's
    // palette type stays crate-private to the lib): one `Evening`
    // file written into a scratch dir, `load_dir` read back.
    fn evening_scheme(background: &str) -> dropterm::core::theme_files::UserScheme {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dropterm-f2-identity-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        std::fs::write(
            dir.join("Evening.ron"),
            format!("(foreground: \"#e6edf3\", background: \"{background}\")"),
        )
        .expect("write fixture scheme");
        let schemes = dropterm::core::theme_files::load_dir(&dir);
        std::fs::remove_dir_all(&dir).ok();
        schemes
            .into_iter()
            .next()
            .expect("the fixture scheme loads")
    }
    let config = DropTermConfig {
        color_scheme_dark: "Evening".to_string(),
        ..DropTermConfig::default()
    };
    let worn = theme_identity(&resolve_theme(&config, &[evening_scheme("#1a1b26")]));
    let edited = theme_identity(&resolve_theme(&config, &[evening_scheme("#2a2b3c")]));
    let deleted = theme_identity(&resolve_theme(&config, &[]));
    assert_ne!(worn, edited, "an in-place scheme edit must re-theme");
    assert_ne!(worn, deleted, "a deleted scheme's fallback must re-theme");
}

/// The chord's door opens Settings and the surface never moves
/// (settings-popup spec, R1, R4), in both `hide_on_focus_loss`
/// modes: the verb lands in the open, no hide rides the wire, the
/// measuring surface stands, and the close sends no show. The
/// window-era test this replaces queued a hide at the open and a
/// return at the close; neither exists for a popup.
#[gpui::test]
fn the_chord_opens_settings_and_the_surface_never_moves(cx: &mut gpui::TestAppContext) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    // The startup show: a real measuring window, adopted into the
    // executor's registry.
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the scaffold's surface stands measuring before the verb"
        );
    });
    for hide_on_focus_loss in [true, false] {
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.config.hide_on_focus_loss = hide_on_focus_loss;
                shell.settings.open = false;
                cx.notify();
            });
        });
        // The verb rides the deferral, exactly the production
        // chord's path.
        cx.update(|window, cx| {
            let shell = shell.clone();
            shell.update(cx, |shell, cx| {
                shell.shell_verb(
                    &crate::terminal::input::TermAction::Settings,
                    TabId(0),
                    window,
                    cx,
                );
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(read.settings.open, "the verb opened settings");
            assert_eq!(
                read.settings.page,
                dropterm::core::settings::SettingsPage::Appearance,
                "the verb opens at the default page"
            );
            assert!(
                read.pane_signals.try_recv().is_err(),
                "no hide rode the wire"
            );
            assert!(
                matches!(read.machine.state, SurfaceState::Measuring(_)),
                "the surface still stands"
            );
        });
        cx.update(|_, cx| shell.update(cx, Shell::close_settings));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(!read.settings.open, "the close reset the open flag");
            assert!(
                read.pane_signals.try_recv().is_err(),
                "no show rode the wire"
            );
            assert!(
                matches!(read.machine.state, SurfaceState::Measuring(_)),
                "the surface never moved"
            );
        });
    }
}

/// A departed-handle repair slot under test: its name, and how a
/// test arms it.
type RepairSlot = (&'static str, fn(&mut Shell, gpui::FocusHandle));

/// One frame and no more: a single draw, with the draws a parked
/// loop would add left out. What the render leaves behind is what
/// that frame shows, and a later render cannot repair it first.
fn draw_one_frame(settings: &mut gpui::VisualTestContext) {
    settings.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// Open takes the keyboard (settings-popup spec, keyboard rule 1):
/// with a live pane under the popup, the popup's handle is the
/// one focused once the first frame has painted.
#[gpui::test]
fn the_popup_takes_the_keyboard_on_its_first_paint(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    paint_settings(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &popup),
        "the popup's handle holds the keyboard"
    );
    assert!(
        !holds_the_keyboard(&mut settings, &pane_focus),
        "and the pane's does not"
    );
}

/// A showing popup keeps the keyboard (keyboard rule 2): a pane
/// focused by hand loses it on the next render, and the popup's
/// own inputs are left alone.
#[gpui::test]
fn the_popup_takes_the_keyboard_back_from_a_pane_every_render(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|window, cx| {
        pane_focus.focus(window, cx);
        assert!(
            pane_focus.is_focused(window),
            "arranged: the pane holds the keyboard by hand"
        );
    });
    paint_settings(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &popup),
        "the next render gives the popup the keyboard back"
    );
    // The claim's other half: the popup's own inputs are no pane's
    // handle, so the search box, focused by hand, keeps the
    // keyboard across a render.
    let box_focus = settings.update(|_, cx| {
        shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands")
            .read(cx)
            .search_box_focus(cx)
    });
    settings.update(|window, cx| {
        box_focus.focus(window, cx);
        assert!(
            box_focus.is_focused(window),
            "arranged: the search box holds the keyboard by hand"
        );
    });
    paint_settings(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &box_focus),
        "the popup's own input keeps the keyboard across a render"
    );
}

/// Keyboard rule 2 against the repairs (settings-popup spec): a
/// departed handle's repair — the rename input's slot, a respawned
/// pane's, the palette's list — hands the keyboard to its target
/// in the shell's render, after the popup's own claim. While a
/// popup shows that target is the popup, never the active pane
/// beneath it: with the popup painted, a repair firing in a render
/// leaves the keyboard on the popup in that same frame. A repair
/// that landed on the pane would hold it there until the next
/// render's claim, one frame of typing into the terminal under the
/// popup.
#[gpui::test]
fn a_departed_handle_s_repair_keeps_the_keyboard_on_a_showing_popup(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    let slots: [RepairSlot; 3] = [
        ("the rename input's slot", |shell, handle| {
            shell.rename_focus_repair = Some(handle);
        }),
        ("the respawned pane's slot", |shell, handle| {
            shell.respawn_focus_repair = Some(handle);
        }),
        ("the palette's slot", |shell, handle| {
            shell.palette_focus_repair = Some(handle);
        }),
    ];
    for (slot, arm) in slots {
        // A handle whose element is gone, as every departed one is.
        // Arming the slot marks the window dirty, and the test
        // context paints a dirty window at the end of the update:
        // that paint is the frame under test, and the read below
        // runs inside the next update, before its own paint.
        let departed = settings.update(|window, cx| {
            let departed = cx.focus_handle();
            shell.update(cx, |shell, cx| {
                arm(shell, departed.clone());
                cx.notify();
            });
            departed.focus(window, cx);
            assert!(
                departed.is_focused(window),
                "arranged: the departed handle holds the keyboard"
            );
            departed
        });
        assert!(
            holds_the_keyboard(&mut settings, &popup),
            "{slot}: the repair left the keyboard on the popup in that frame"
        );
        assert!(
            !holds_the_keyboard(&mut settings, &pane_focus),
            "{slot}: the pane beneath never held it"
        );
        assert!(
            !holds_the_keyboard(&mut settings, &departed),
            "{slot}: the slot is spent"
        );
    }
}

/// Close returns the keyboard (keyboard rule 3): Escape with
/// nothing to peel closes Settings, drops every draft and per-open
/// page state, and the active pane's handle is focused again.
#[gpui::test]
fn escape_closes_settings_and_returns_the_keyboard_to_the_pane(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Profiles);
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|_, cx| leave_drafts_behind(&shell, cx));
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    paint_settings(&mut settings);
    settings.update(|_, cx| assert_the_open_state_dropped(&shell, cx));
    assert!(
        holds_the_keyboard(&mut settings, &pane_focus),
        "the keyboard returned to the pane"
    );
}

/// The chord from inside closes it (R6): `Ctrl+Shift+I`, typed
/// while the popup holds the keyboard, closes Settings, drops
/// every draft and per-open page state, and the keyboard sits on
/// the active pane again.
#[gpui::test]
fn the_chord_inside_settings_closes_it(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Profiles);
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|_, cx| leave_drafts_behind(&shell, cx));
    settings.simulate_keystrokes("ctrl-shift-i");
    paint_settings(&mut settings);
    settings.update(|_, cx| assert_the_open_state_dropped(&shell, cx));
    assert!(
        holds_the_keyboard(&mut settings, &pane_focus),
        "the keyboard returned to the pane"
    );
}

/// Escape peels one layer at a time (R6), with real key events and
/// the app's own binding of Escape on the popup's context in
/// place: with a keybind capture armed it ends the capture and
/// Settings stands; pressed again, with nothing left to peel, it
/// closes Settings.
#[gpui::test]
fn escape_ends_an_armed_capture_before_it_closes_settings(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Keybindings);
    settings.update(|_, cx| {
        cx.bind_keys([gpui::KeyBinding::new(
            "escape",
            crate::app_shell::DismissSettings,
            Some("settings-window"),
        )]);
    });
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_capture_start("zoom_in".to_string(), window, cx);
        });
    });
    settings.update(|_, cx| {
        assert!(
            shell.read(cx).settings.keybind_capture.is_some(),
            "arranged: a capture is armed"
        );
    });
    settings.simulate_keystrokes("escape");
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(
            read.settings.keybind_capture.is_none(),
            "the Escape ended the capture"
        );
        assert!(read.settings.open, "and left Settings open");
    });
    // The control: with nothing left to peel, the same key closes.
    settings.simulate_keystrokes("escape");
    settings.update(|_, cx| {
        assert!(
            !shell.read(cx).settings.open,
            "the second Escape closed Settings"
        );
    });
}

/// While Settings shows no keystroke reaches the pane (the seat's
/// mount rule): typed over the popup, the letters never show in
/// the pane's rows; typed once the popup is gone, they do, which
/// is the control that makes the first half mean something.
#[gpui::test]
fn a_keystroke_over_the_popup_never_reaches_the_pane(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    for key in ["q", "z"] {
        settings.simulate_keystrokes(key);
    }
    for _ in 0..20 {
        paint_settings(&mut settings);
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(
        !terminal
            .lock()
            .expect("engine lock")
            .visible_rows()
            .iter()
            .any(|row| row.contains("qz")),
        "the keystrokes reached the pane under the popup:\n{:?}",
        terminal.lock().expect("engine lock").visible_rows()
    );
    settings.update(|_, cx| shell.update(cx, Shell::close_settings));
    paint_settings(&mut settings);
    for key in ["l", "t"] {
        settings.simulate_keystrokes(key);
    }
    assert!(
        pane_shows(&mut settings, &terminal, "lt"),
        "the control: with the popup gone the keystrokes land"
    );
}

/// A finished keybind capture leaves the keyboard on Settings
/// (the window-era rule, in place): the capture's end itself hands
/// it to the popup's handle, not to the pane beneath. Read before
/// any render: the popup's own claim would move a pane's keyboard
/// to the popup in the next render and hide a hand-back that went
/// wrong.
#[gpui::test]
fn a_finished_capture_returns_the_keyboard_to_settings(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Keybindings);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_capture_start("zoom_in".to_string(), window, cx);
        });
    });
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.keybind_capture_end(window, cx));
        assert!(
            popup.is_focused(window),
            "the capture's end hands the keyboard to Settings, no render between"
        );
        assert!(
            !pane_focus.is_focused(window),
            "and not to the pane beneath"
        );
    });
    paint_settings(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &popup),
        "and the next render leaves it there"
    );
}

/// While Settings shows the palette chord does nothing (settings-
/// popup spec, one thing over the terminal): the verb is
/// swallowed, as it is under a close confirmation.
#[gpui::test]
fn the_palette_chord_does_nothing_while_settings_shows(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.toggle_palette(window, cx));
    });
    settings.update(|_, cx| {
        assert!(
            shell.read(cx).palette.is_none(),
            "the palette opened over Settings"
        );
        assert!(shell.read(cx).settings.open, "and Settings stands");
    });
}

/// Opening Settings closes the palette first: one thing over the
/// terminal at a time. And once the frames of the open have
/// settled the popup's handle holds the keyboard, never the pane:
/// the palette's list handle still held it when the open landed,
/// and the repair it left behind runs in the first render after.
/// Which frame of the open moved it is not readable here (the test
/// context paints a dirty window to the end of every update); the
/// frame-by-frame claim is the departed-handle repair's pin.
#[gpui::test]
fn opening_settings_closes_the_palette(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.close_settings(cx);
            shell.toggle_palette(window, cx);
        });
    });
    settings.update(|_, cx| {
        assert!(
            shell.read(cx).palette.is_some(),
            "arranged: the palette stands over the terminal"
        );
    });
    settings.update(|_, cx| {
        Shell::open_settings(
            &shell,
            dropterm::core::settings::SettingsPage::Appearance,
            cx,
        );
    });
    settings.update(|_, cx| {
        assert!(
            shell.read(cx).palette.is_none(),
            "opening Settings closed the palette"
        );
        assert!(shell.read(cx).settings.open, "and Settings stands");
    });
    draw_one_frame(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &popup),
        "one frame after the open the popup's handle holds the keyboard"
    );
    assert!(
        !holds_the_keyboard(&mut settings, &pane_focus),
        "and the pane beneath does not"
    );
}

/// A trigger does nothing while a tab's close confirmation is up
/// (R6). The modal holds the keyboard and its scrim covers the
/// gear, but a palette already open when a remote close arms the
/// modal still reaches the one door: with a close pending, the
/// door is swallowed, opened and already open alike.
#[gpui::test]
fn a_trigger_does_nothing_under_a_close_confirmation(cx: &mut gpui::TestAppContext) {
    use dropterm::core::settings::SettingsPage;
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, SettingsPage::Appearance);
    let tab = settings.update(|_, cx| shell.read(cx).tabs.records()[0].id);
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.close_settings(cx);
            shell.pending_close = Some(tab);
            cx.notify();
        });
    });
    settings.update(|_, cx| Shell::open_settings(&shell, SettingsPage::Profiles, cx));
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(
            read.pending_close.is_some(),
            "arranged: the confirmation stands"
        );
        assert!(!read.settings.open, "the trigger did not open Settings");
        assert!(read.settings_view.is_none(), "and no view stands");
    });
    // Already open, with a confirmation armed under it: a trigger
    // switches nothing.
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.pending_close = None;
            cx.notify();
        });
    });
    paint_settings(&mut settings);
    settings.update(|_, cx| Shell::open_settings(&shell, SettingsPage::Profiles, cx));
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.pending_close = Some(tab);
            cx.notify();
        });
    });
    settings.update(|_, cx| Shell::open_settings(&shell, SettingsPage::Keybindings, cx));
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(read.settings.open, "Settings stands as it was");
        assert_eq!(
            read.settings.page,
            SettingsPage::Profiles,
            "and the trigger under the confirmation switched nothing"
        );
    });
}

/// While Settings shows the images panel does not open (one thing
/// over the terminal): its one door is swallowed like the palette's.
#[gpui::test]
fn the_images_panel_does_not_open_under_settings(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    settings.update(|_, cx| {
        shell.update(cx, Shell::open_images_panel);
    });
    settings.update(|_, cx| {
        assert!(
            !shell.read(cx).images_panel.is_open(),
            "the images panel opened under Settings"
        );
    });
}

/// The popup's root stops the mouse (one thing over the terminal,
/// the band menu's half): the menu hangs on the band's own right
/// press, with no shell door to guard, so what keeps it shut is
/// the popup covering the band and occluding it. Pinned on the
/// root's own chain, since no selector reads the Kit's menu,
/// beside the overlays that already occlude. The scan is bounded
/// by the root's first child and by its length: an anchor that
/// stops matching would read on through the file and pass on any
/// `occlude()` further down.
#[test]
fn the_popup_root_occludes_the_terminal_beneath_it() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/settings.rs"))
        .expect("the settings source beside the crate root");
    let root = source
        .split(".debug_selector(|| \"settings-popup-root\".to_owned())")
        .nth(1)
        .expect("the popup's root stands")
        .split(".child(self.header(")
        .next()
        .expect("the root's chain down to its first child");
    assert!(
        root.lines().count() <= 60,
        "the scan lost the root's chain and reads past it ({} lines):\n{root}",
        root.lines().count()
    );
    assert!(
        root.contains(".occlude()"),
        "the popup's root must occlude the terminal beneath it:\n{root}"
    );
}

/// The show reset spares the popups (settings-popup spec, R4):
/// `reset_show_watch` runs at every open and swap that brings the
/// show surface back. The palette and the dialog die with the
/// surface by their own specs; the Settings popup's state — its
/// open flag, page, query, drafts, and profile draft — rides in
/// the shell and is not touched. Only its view is dropped, to be
/// built again in the shown window. A tripwire on the source, the
/// `the_nav_click_writes_nothing` shape.
#[test]
fn the_show_reset_spares_the_popups() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/surface.rs"
    ))
    .expect("the window's source beside the crate root");
    let start = source
        .find("fn reset_show_watch(")
        .expect("the show reset beside its doc");
    let body = &source[start
        ..source[start..]
            .find("\n}\n")
            .map(|at| start + at)
            .expect("the function's close")];
    for state in [
        "settings.open",
        "settings.page",
        "settings.search",
        "settings.buffer",
        "profile_draft",
        "keybind_capture",
        "keybind_search",
        "pending_reverts",
    ] {
        assert!(
            !body.contains(state),
            "the show reset must leave the popup's state alone, and names `{state}`:\n{body}"
        );
    }
}

/// A close confirmation stacks above Settings: with a close
/// pending, its card lays over the popup's bounds, and it holds
/// the keyboard, which the popup's claim leaves alone.
#[gpui::test]
fn a_close_confirmation_stacks_above_settings(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let tab = settings.update(|_, cx| shell.read(cx).tabs.records()[0].id);
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.pending_close = Some(tab);
            cx.notify();
        });
    });
    paint_settings(&mut settings);
    let popup = settings
        .debug_bounds("settings-popup-root")
        .expect("the popup's root laid");
    let card = settings
        .debug_bounds("close-confirm-card")
        .expect("the close confirmation's card laid");
    assert!(
        popup.contains(&card.center()),
        "the card lays over the popup: {card:?} in {popup:?}"
    );
    let modal = settings.update(|_, cx| shell.read(cx).modal_focus.clone());
    assert!(
        holds_the_keyboard(&mut settings, &modal),
        "the card holds the keyboard, the popup's claim notwithstanding"
    );
}

/// A hide and a show leave Settings as it was (settings-popup spec,
/// R4): the hotkey hides the whole terminal, popup and all, and
/// the next show returns it on its page with its query, a buffered
/// draft, and a profile draft standing. The scaffold boots hidden,
/// so the walk is show, hide, show, and it ends at the state: the
/// shown window's popup is the first two tasks' pins and the
/// owner's SPP-w3.
#[gpui::test]
fn a_hide_and_show_leaves_settings_open_on_its_page(cx: &mut gpui::TestAppContext) {
    let ((shell, verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
    let debounce =
        dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE + std::time::Duration::from_millis(10);
    cx.update(|_, cx| {
        Shell::open_settings(&shell, dropterm::core::settings::SettingsPage::Profiles, cx);
    });
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
            shell.settings.search = "font".to_string();
            shell.settings.buffer.set_text(
                dropterm::core::settings::TextField::Shell,
                "/bin/tcsh".to_string(),
            );
            cx.notify();
        });
    });
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "the scaffold's surface stands hidden before the walk"
        );
    });
    let unchanged = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(read.settings.open, "Settings stays open");
            assert_eq!(
                read.settings.page,
                dropterm::core::settings::SettingsPage::Profiles,
                "on its page"
            );
            assert_eq!(read.settings.search, "font", "with its query standing");
            assert_eq!(
                read.settings
                    .buffer
                    .text(dropterm::core::settings::TextField::Shell, &read.config),
                "/bin/tcsh",
                "with its buffered draft standing"
            );
            assert!(
                read.settings.profile_draft.is_some(),
                "with its profile draft standing"
            );
        });
    };
    // The hotkey: the show, the terminal with Settings on it.
    std::thread::sleep(debounce);
    verbs.send(cli::Action::Toggle).expect("the show queues");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the hotkey showed the terminal"
        );
    });
    unchanged(cx);
    // The hotkey again: the hide, the surface gone, Settings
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
    unchanged(cx);
    // And once more: the show. Headless it stops at the measuring
    // window, whose root is the probe and not the shell, so the
    // popup's view and keyboard in the shown window are the first
    // two tasks' pins and the owner's SPP-w3.
    std::thread::sleep(debounce);
    verbs
        .send(cli::Action::Toggle)
        .expect("the second show queues");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the hotkey showed the terminal again"
        );
    });
    unchanged(cx);
}

/// What a user leaves behind in a popup, typed rather than set:
/// the query "shell" in the search box (it keeps the Terminal page
/// and its shell row on screen), a draft typed into the shell field
/// over its value (the field keeps the keyboard from here on, since
/// a blur commits), and a standing profile draft on the Profiles
/// page. Returns the field's focus handle, what the field shows,
/// and the shell the config stores.
fn type_a_query_a_field_draft_and_a_profile_draft(
    hidden: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
) -> (gpui::FocusHandle, String, String) {
    use dropterm::core::settings::{ProfileDraft, SettingsBuffer, SettingsPage, TextField};
    let box_focus = hidden.update(|_, cx| {
        shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands")
            .read(cx)
            .search_box_focus(cx)
    });
    hidden.update(|window, cx| box_focus.focus(window, cx));
    paint_settings(hidden);
    hidden.simulate_input("shell");
    paint_settings(hidden);
    let (field, stored) = hidden.update(|_, cx| {
        let read = shell.read(cx);
        (
            read.settings_view
                .as_ref()
                .expect("the view stands")
                .read(cx)
                .field_focus(TextField::Shell, cx),
            SettingsBuffer::default().text(TextField::Shell, &read.config),
        )
    });
    hidden.update(|window, cx| field.focus(window, cx));
    paint_settings(hidden);
    hidden.simulate_keystrokes("ctrl-a");
    hidden.simulate_input("/bin/sh");
    paint_settings(hidden);
    hidden.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.set_settings_page(SettingsPage::Profiles, cx);
            shell.settings.profile_draft = Some(ProfileDraft::add());
            cx.notify();
        });
    });
    paint_settings(hidden);
    let shows = hidden.update(|_, cx| {
        shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands")
            .read(cx)
            .field_text(TextField::Shell, cx)
            .expect("the shell field stands")
    });
    (field, shows, stored)
}

/// A hide and a show give the popup a new view (settings-popup
/// spec, R4; criterion 5). The Kit binds a control's focus and
/// blur listeners to the window that built it, so a view carried
/// into the shown window keeps them on a dead one: its inputs never
/// report focus or blur again, so a field's blur commit never
/// lands, and an open dropdown no longer closes on blur. The show
/// reset drops the view, the rail's inputs' rule, and the shown
/// window's first frame builds its own from the shell's ledger.
/// What a user left is typed here; the popup comes back with all
/// of it in place.
#[gpui::test]
fn a_hide_and_show_builds_the_shown_window_its_own_view_and_it_comes_back_as_left(
    cx: &mut gpui::TestAppContext,
) {
    use dropterm::core::settings::{SettingsBuffer, SettingsPage, TextField};
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let mut hidden = settings_rig_over(&shell, cx, SettingsPage::Terminal);
    let (field, typed, stored) =
        type_a_query_a_field_draft_and_a_profile_draft(&mut hidden, &shell);
    // As left: the hidden window's view, and what it showed.
    let (first_view, field_shows) = hidden.update(|window, cx| {
        assert!(
            field.is_focused(window),
            "arranged: the field keeps the keyboard, so its draft is uncommitted"
        );
        let read = shell.read(cx);
        assert_eq!(read.settings.search, "shell", "arranged: the query stands");
        let view = read.settings_view.as_ref().expect("the view stands");
        assert_eq!(
            view.read(cx).search_box_text(cx),
            "shell",
            "arranged: the box reads the query"
        );
        let field_shows = view.read(cx).field_text(TextField::Shell, cx);
        assert_eq!(
            typed, "/bin/sh",
            "arranged: the field holds the typed draft"
        );
        (view.entity_id(), field_shows)
    });
    // The hide's destroy is the machine's own and is not modelled
    // here. The show runs the reset every open runs, and the shown
    // window's first frame is where the view must be built anew.
    cx.update(|cx| reset_show_watch(cx, &shell));
    let mut shown = settings_rig_over(&shell, cx, SettingsPage::Profiles);
    paint_settings(&mut shown);
    shown.update(|_, cx| {
        let read = shell.read(cx);
        let view = read
            .settings_view
            .as_ref()
            .expect("the shown window built a view");
        assert_ne!(
            view.entity_id(),
            first_view,
            "a new view stands, built in the shown window"
        );
        assert_eq!(read.settings.page, SettingsPage::Profiles, "on its page");
        assert_eq!(read.settings.search, "shell", "the query stands");
        assert_eq!(
            view.read(cx).search_box_text(cx),
            "shell",
            "and its box reads it"
        );
        assert_eq!(
            view.read(cx).field_text(TextField::Shell, cx),
            field_shows,
            "the field holds its draft as it was left"
        );
        assert_eq!(
            read.settings.buffer.text(TextField::Shell, &read.config),
            typed,
            "the draft is still buffered, not committed"
        );
        assert_eq!(
            SettingsBuffer::default().text(TextField::Shell, &read.config),
            stored,
            "and the config was not written"
        );
        assert!(
            read.settings.profile_draft.is_some(),
            "with the profile draft standing"
        );
    });
}

/// A shell hosted in a window of the given size with Settings
/// open on `page`, painted once: the layout pins' rig.
fn sized_settings_rig(
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
    width: f32,
    height: f32,
) -> (Entity<Shell>, gpui::VisualTestContext) {
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let mut settings = settings_rig_sized(&shell, cx, page, width, height);
    paint_settings(&mut settings);
    (shell, settings)
}

/// Below the dropdown threshold the page list is a dropdown and
/// the search box sits in the header (settings-popup spec, R2):
/// the column lays nothing.
#[gpui::test]
fn below_the_threshold_the_pages_are_a_dropdown_and_the_search_sits_in_the_header(
    cx: &mut gpui::TestAppContext,
) {
    let (shell, mut settings) = sized_settings_rig(
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
        600.,
        720.,
    );
    assert!(
        settings.debug_bounds("settings-popup-nav").is_some(),
        "the dropdown lays in the header"
    );
    assert!(
        settings.debug_bounds("settings-nav").is_none(),
        "the page column lays nothing"
    );
    let header = settings
        .debug_bounds("settings-popup-header")
        .expect("the header laid");
    let search = settings
        .debug_bounds("settings-search")
        .expect("the search box laid");
    assert!(
        header.contains(&search.center()),
        "the search box sits in the header: {search:?} in {header:?}"
    );
    settings.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.nav,
            dropterm::core::popup::NavMode::Dropdown,
            "the shell read the width into the layout"
        );
    });
}

/// At the dropdown threshold and above the page column shows
/// (R2): the column lays at the threshold and far above it, and
/// no dropdown does.
#[gpui::test]
fn at_the_threshold_and_above_the_column_shows(cx: &mut gpui::TestAppContext) {
    for width in [752., 1280.] {
        let (shell, mut settings) = sized_settings_rig(
            cx,
            dropterm::core::settings::SettingsPage::Appearance,
            width,
            720.,
        );
        assert!(
            settings.debug_bounds("settings-nav").is_some(),
            "at {width} px the page column lays"
        );
        assert!(
            settings.debug_bounds("settings-popup-nav").is_none(),
            "at {width} px no dropdown lays"
        );
        settings.update(|_, cx| {
            assert_eq!(
                shell.read(cx).settings.nav,
                dropterm::core::popup::NavMode::Column
            );
        });
        close_probe(settings);
    }
}

/// The dropdown lists every page in order and switches the page
/// without writing (R2): its items are the page titles in page
/// order, a confirm lands in the page swap, and that swap's door
/// is the nav's own, which never writes.
#[gpui::test]
fn the_dropdown_lists_every_page_in_order_and_switches_the_page_without_writing(
    cx: &mut gpui::TestAppContext,
) {
    let (shell, mut settings) = sized_settings_rig(
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
        600.,
        720.,
    );
    let expected: Vec<gpui::SharedString> = dropterm::core::settings::SettingsPage::ALL
        .iter()
        .map(|page| dropterm::core::settings::page_title(*page).into())
        .collect();
    settings.update(|_, cx| {
        assert_eq!(
            crate::settings::page_options(None),
            expected,
            "every page, in page order"
        );
        let view = shell
            .read(cx)
            .settings_view
            .clone()
            .expect("the view stands");
        let select = view.read(cx).page_select();
        select.update(cx, |_, cx| {
            cx.emit(gpui_component::select::SelectEvent::Confirm(Some(
                dropterm::core::settings::page_title(
                    dropterm::core::settings::SettingsPage::Keybindings,
                )
                .into(),
            )));
        });
    });
    // The confirm reaches the subscriber once the update returns.
    settings.run_until_parked();
    settings.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "the confirm switched the page"
        );
    });
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/settings.rs"))
        .expect("the settings source beside the crate root");
    let handler = source
        .split("fn page_pick(")
        .nth(1)
        .expect("the page pick stands")
        .split("\n    }\n")
        .next()
        .expect("the pick's body");
    assert!(
        handler.contains("set_settings_page") && !handler.contains("write_settings"),
        "the pick is the nav's own door and writes nothing:\n{handler}"
    );
}

/// Under a query the dropdown lists the matching pages only (R2),
/// as the column does: the pure list, and the view's own dropdown
/// under a painted frame, with the page the query shows selected.
#[gpui::test]
fn under_a_query_the_dropdown_lists_the_matching_pages(cx: &mut gpui::TestAppContext) {
    use dropterm::core::settings::SettingsPage;
    let rows = dropterm::core::settings::search_rows(&DropTermConfig::default());
    let filter = dropterm::core::settings::search_filter(
        &rows,
        "scrollback lines",
        SettingsPage::Appearance,
    );
    let options = crate::settings::page_options(Some(&filter));
    let title = |page| dropterm::core::settings::page_title(page).to_string();
    assert!(
        options
            .iter()
            .any(|option| *option == title(SettingsPage::Terminal)),
        "the page with a match is listed: {options:?}"
    );
    assert!(
        !options
            .iter()
            .any(|option| *option == title(SettingsPage::Keybindings)),
        "a page without one is not: {options:?}"
    );
    assert!(
        options.len() < SettingsPage::ALL.len(),
        "the list narrowed: {options:?}"
    );
    // The view's dropdown, in the narrow layout, once painted: it
    // holds that list, and the page the query shows is selected.
    assert!(
        filter.pages.contains(&filter.show),
        "arranged: the shown page is one of the listed: {:?}",
        filter.pages
    );
    let (shell, mut settings) = sized_settings_rig(cx, SettingsPage::Appearance, 600., 720.);
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("scrollback lines".to_string(), cx);
        });
    });
    draw_one_frame(&mut settings);
    settings.update(|_, cx| {
        let view = shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands");
        let state = view.read(cx).page_select();
        assert_eq!(
            state.read(cx).selected_value().cloned(),
            Some(title(filter.show).into()),
            "the dropdown selects the page the query shows"
        );
        assert!(
            state.read(cx).selected_index(cx).is_some(),
            "and its list holds a selection"
        );
    });
}

/// The narrow dropdown under a query no page matches (R2): its
/// list is empty and nothing is selected, and that is a settled
/// state. The dropdown is rewritten when its items or the open
/// page move and not otherwise, so the popup does not redraw
/// itself every frame while the user types a prefix nothing
/// matches.
#[gpui::test]
fn a_narrow_dropdown_under_a_query_no_page_matches_is_not_rewritten_every_frame(
    cx: &mut gpui::TestAppContext,
) {
    use dropterm::core::settings::SettingsPage;
    let rows = dropterm::core::settings::search_rows(&DropTermConfig::default());
    let filter = dropterm::core::settings::search_filter(&rows, "zzqq", SettingsPage::Appearance);
    assert!(
        crate::settings::page_options(Some(&filter)).is_empty(),
        "arranged: the query matches no page"
    );
    let (shell, mut settings) = sized_settings_rig(cx, SettingsPage::Appearance, 600., 720.);
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("zzqq".to_string(), cx);
        });
    });
    // The frame that applies the query; the rewrites are counted
    // from the next one.
    draw_one_frame(&mut settings);
    let rewrites = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let _watch = settings.update(|_, cx| {
        let view = shell
            .read(cx)
            .settings_view
            .clone()
            .expect("the view stands");
        let rewrites = rewrites.clone();
        cx.observe(&view.read(cx).page_select(), move |_, _| {
            rewrites.set(rewrites.get() + 1);
        })
    });
    draw_one_frame(&mut settings);
    draw_one_frame(&mut settings);
    settings.update(|_, cx| {
        let view = shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands");
        let state = view.read(cx).page_select();
        assert!(
            state.read(cx).selected_value().is_none(),
            "arranged: nothing is selected under a query no page matches"
        );
    });
    assert_eq!(
        rewrites.get(),
        0,
        "two frames under a query no page matches rewrote the dropdown"
    );
}

/// At a short height the header stays and the content scrolls
/// (R2): the close button sits inside the window, and a row from
/// the middle of a long page, inside the window at the full height,
/// lays below the window's edge at the short one. The scroll mask
/// clips it there; where it lays is what a scrolling pane means.
#[gpui::test]
fn at_a_short_height_the_header_stays_and_the_content_scrolls(cx: &mut gpui::TestAppContext) {
    let page = dropterm::core::settings::SettingsPage::Keybindings;
    // Early rows of the Keybindings page, nearest the top first.
    let early_rows = [
        "settings-keybind-row-select_all",
        "settings-keybind-row-copy",
        "settings-keybind-row-copy_primary",
        "settings-keybind-row-paste",
        "settings-keybind-row-paste_primary",
        "settings-keybind-row-new_tab",
        "settings-keybind-row-new_tab_home",
        "settings-keybind-row-duplicate_tab",
        "settings-keybind-row-close_tab",
        "settings-keybind-row-rename_tab",
    ];
    let short_height = gpui::px(384.);
    let (_shell, mut tall) = sized_settings_rig(cx, page, 960., 720.);
    let tall_bottom = tall.update(|window, _| window.bounds()).bottom();
    // The lowest early row inside the full window.
    let (mid_row, in_tall) = early_rows
        .iter()
        .filter_map(|hook| tall.debug_bounds(hook).map(|laid| (*hook, laid)))
        .filter(|(_, laid)| laid.top() < tall_bottom)
        .max_by(|a, b| a.1.top().as_f32().total_cmp(&b.1.top().as_f32()))
        .expect("arranged: an early row lays inside the full window");
    assert!(
        in_tall.top() >= short_height,
        "arranged: the row sits below the short window's edge: {in_tall:?}",
    );
    close_probe(tall);
    let (_shell, mut short) = sized_settings_rig(cx, page, 960., 384.);
    let bounds = short.update(|window, _| window.bounds());
    let close = short
        .debug_bounds("settings-popup-close")
        .expect("the close button laid");
    assert!(
        bounds.contains(&close.center()),
        "the header's close button sits inside the short window"
    );
    let in_short = short
        .debug_bounds(mid_row)
        .expect("at the short height the row still lays out");
    assert!(
        in_short.top() >= bounds.bottom(),
        "the row lays below the short window's edge, so the content scrolls: {in_short:?} under {:?}",
        bounds.bottom()
    );
    // The scroll itself: a wheel over the content moves the row up
    // by exactly the scroll, into view under the header, and the
    // header's close button does not move by a pixel. A layout
    // that scrolled its header away, or clipped its content without
    // scrolling, fails here.
    let over_content = gpui::point(
        bounds.right() - gpui::px(80.),
        (close.bottom() + bounds.bottom()) / 2.,
    );
    let scroll = in_short.top() - bounds.top() - gpui::px(200.);
    short.simulate_event(gpui::ScrollEvent {
        position: over_content,
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), -scroll)),
        ..Default::default()
    });
    paint_settings(&mut short);
    let scrolled = short
        .debug_bounds(mid_row)
        .expect("the row still lays out once scrolled");
    assert_eq!(
        in_short.top() - scrolled.top(),
        scroll,
        "the row moved up by the scroll: {in_short:?} then {scrolled:?}"
    );
    assert!(
        scrolled.top() >= close.bottom() && scrolled.bottom() <= bounds.bottom(),
        "and it is in view now, under the header: {scrolled:?} under {:?}, above {:?}",
        close.bottom(),
        bounds.bottom()
    );
    assert_eq!(
        short.debug_bounds("settings-popup-close"),
        Some(close),
        "the header's close button did not move"
    );
}

/// The narrow header keeps its close button (R6) at the narrowest
/// the terminal gets: 30% of the output's width, the config's
/// floor, which is 384 px on a 1280 px screen. The search box and
/// the dropdown give way before the button does: all three lay
/// inside the window, the button whole at the header's right end.
#[gpui::test]
fn at_the_terminal_s_narrowest_the_header_keeps_its_close_button(cx: &mut gpui::TestAppContext) {
    let (_shell, mut settings) = sized_settings_rig(
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
        384.,
        384.,
    );
    let bounds = settings.update(|window, _| window.bounds());
    let header = settings
        .debug_bounds("settings-popup-header")
        .expect("the header laid");
    for part in [
        "settings-search",
        "settings-popup-nav",
        "settings-popup-close",
    ] {
        let laid = settings.debug_bounds(part).expect("the header's part laid");
        assert!(
            header.contains(&gpui::point(laid.left(), laid.top()))
                && header.contains(&gpui::point(laid.right(), laid.bottom())),
            "{part} lays whole inside the header: {laid:?} in {header:?} (window {bounds:?})"
        );
    }
    let close = settings
        .debug_bounds("settings-popup-close")
        .expect("the close button laid");
    assert!(
        close.right() <= header.right() && close.size.width >= gpui::px(16.),
        "the close button lays whole at the header's right end: {close:?} in {header:?}"
    );
}

/// The popup paints an opaque background (R6): a quad covers the
/// window at alpha 1, whatever the terminal's `opacity` says.
#[gpui::test]
fn the_popup_paints_an_opaque_background(cx: &mut gpui::TestAppContext) {
    let (_shell, mut settings) = sized_settings_rig(
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
        960.,
        720.,
    );
    settings.update(|window, _| {
        let bounds = window.bounds();
        let quads = window.painted_quads();
        let scale = window.scale_factor();
        let logical = |px: gpui::ScaledPixels| px.as_f32() / scale;
        let to_f32 = |px: gpui::Pixels| px.as_f32();
        let (left, top, width, height) = (
            to_f32(bounds.origin.x),
            to_f32(bounds.origin.y),
            to_f32(bounds.size.width),
            to_f32(bounds.size.height),
        );
        let covers = quads.iter().any(|quad| {
            let laid = quad.bounds;
            let right = logical(laid.origin.x + laid.size.width);
            let bottom = logical(laid.origin.y + laid.size.height);
            logical(laid.origin.x) <= left
                && logical(laid.origin.y) <= top
                && right >= left + width
                && bottom >= top + height
                && quad
                    .background
                    .as_solid()
                    .is_some_and(|color| color.a == 1.0)
        });
        assert!(
            covers,
            "no opaque quad covers the window ({} quads)",
            quads.len()
        );
    });
}
/// A trigger opens Settings over the terminal and sends no hide
/// (settings-popup spec, R1, R4): the flag and the page set, one
/// view standing, nothing on the pane-signal wire, the popup's
/// root spanning the window, and the header's close button laid.
#[gpui::test]
fn a_trigger_opens_settings_over_the_terminal_and_sends_no_hide(cx: &mut gpui::TestAppContext) {
    let (shell, mut settings) =
        settings_rig(cx, dropterm::core::settings::SettingsPage::Keybindings);
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(read.settings.open, "the open flag set");
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "on the requested page"
        );
        assert!(read.settings_view.is_some(), "the view stands");
        assert!(
            read.pane_signals.try_recv().is_err(),
            "the wire holds no hide or show"
        );
    });
    let bounds = settings.update(|window, _| window.bounds());
    assert_eq!(
        settings.debug_bounds("settings-popup-root"),
        Some(bounds),
        "the popup's root spans the window"
    );
    let header = settings
        .debug_bounds("settings-popup-header")
        .expect("the header laid");
    for part in ["settings-popup-title", "settings-popup-close"] {
        let laid = settings.debug_bounds(part).expect("the header's part laid");
        assert!(header.contains(&laid.center()), "{part} sits in the header");
    }
}

/// The per-open state a user leaves behind that no close route
/// peels: a buffered text draft, the keybind page's search and its
/// conflict, the query's origin and pick, a pending revert, a
/// profile selection.
fn leave_drafts_behind(shell: &Entity<Shell>, cx: &mut App) {
    use dropterm::core::settings::{SettingsPage, TextField};
    shell.update(cx, |shell, cx| {
        shell
            .settings
            .buffer
            .set_text(TextField::Shell, "/bin/tcsh".to_string());
        shell.settings.keybind_search = "zoom".to_string();
        shell.settings.keybind_conflict = Some(("a".to_string(), "b".to_string()));
        shell.settings.search_origin = SettingsPage::Keybindings;
        shell.settings.search_picked = Some(SettingsPage::Profiles);
        shell
            .settings
            .pending_reverts
            .push((TextField::Shell, "/bin/zsh".to_string()));
        shell.settings.profile_selection = Some(0);
        cx.notify();
    });
}

/// A standing profile draft and its armed delete: the layers Escape
/// and the chord peel before a close, so only the close button
/// closes over them.
fn leave_a_profile_draft_standing(shell: &Entity<Shell>, cx: &mut App) {
    shell.update(cx, |shell, cx| {
        shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        shell.settings.profile_delete_armed = Some(0);
        cx.notify();
    });
}

/// Every draft and per-open page state dropped, and no entity
/// standing: the reset every close route lands in, the one the old
/// window's close ran.
fn assert_the_open_state_dropped(shell: &Entity<Shell>, cx: &mut App) {
    use dropterm::core::settings::{SettingsPage, TextField};
    let read = shell.read(cx);
    assert!(!read.settings.open, "the open flag dropped");
    assert!(read.settings_view.is_none(), "no entity stands");
    let config = read.config.clone();
    assert!(
        read.settings
            .buffer
            .text(TextField::Shell, &config)
            .is_empty(),
        "the drafts buffer cleared"
    );
    assert!(
        read.settings.keybind_search.is_empty(),
        "the keybind search cleared"
    );
    assert!(
        read.settings.keybind_capture.is_none(),
        "the capture dropped"
    );
    assert!(
        read.settings.keybind_conflict.is_none(),
        "the conflict dropped"
    );
    assert!(read.settings.search.is_empty(), "the query cleared");
    assert_eq!(
        read.settings.search_origin,
        SettingsPage::Appearance,
        "the query's origin reset"
    );
    assert!(
        read.settings.search_picked.is_none(),
        "the query's pick dropped"
    );
    assert!(
        read.settings.pending_reverts.is_empty(),
        "the pending reverts dropped"
    );
    assert!(
        read.settings.profile_selection.is_none(),
        "the profile selection dropped"
    );
    assert!(
        read.settings.profile_draft.is_none(),
        "the profile draft dropped"
    );
    assert!(
        read.settings.profile_delete_armed.is_none(),
        "the armed delete dropped"
    );
}

/// The close button closes and resets the open state (settings-
/// popup spec, R1, criterion 3): every draft and per-open page
/// state the old window's close dropped drops again, the standing
/// profile draft among them, no entity stands, no hide goes down
/// the pane wire, and the keyboard sits on the active pane.
#[gpui::test]
fn the_close_button_closes_and_resets_the_open_state(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Profiles);
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|_, cx| {
        leave_drafts_behind(&shell, cx);
        leave_a_profile_draft_standing(&shell, cx);
    });
    paint_settings(&mut settings);
    click_selector(&mut settings, "settings-popup-close");
    settings.update(|_, cx| {
        assert_the_open_state_dropped(&shell, cx);
        while let Ok(signal) = shell.read(cx).pane_signals.try_recv() {
            assert!(
                !matches!(signal, view::PaneSignal::Hide),
                "no hide went down the pane wire"
            );
        }
    });
    assert!(
        holds_the_keyboard(&mut settings, &pane_focus),
        "the keyboard returned to the pane"
    );
}

/// A trigger while Settings is open switches the page and writes
/// nothing (settings-popup spec, R1): the same view stands, and
/// the door's body names no write and no send.
#[gpui::test]
fn a_trigger_while_open_switches_the_page(cx: &mut gpui::TestAppContext) {
    let (shell, mut settings) =
        settings_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    let first = settings.update(|_, cx| shell.read(cx).settings_view.clone());
    settings.update(|_, cx| {
        Shell::open_settings(
            &shell,
            dropterm::core::settings::SettingsPage::Keybindings,
            cx,
        );
    });
    settings.run_until_parked();
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(read.settings.open, "still open");
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "the page switched"
        );
        assert_eq!(read.settings_view, first, "the same view, no second one");
        assert!(
            read.pane_signals.try_recv().is_err(),
            "and nothing went down the wire"
        );
    });
    let production = module_text();
    let door = production
        .split("pub(crate) fn open_settings(")
        .nth(1)
        .expect("the door stands")
        .split("\n    }\n")
        .next()
        .expect("the door's body");
    for named in [
        "write_settings(",
        ".persist(",
        "store::save",
        "queue_verb(",
        "signals_tx.send",
        "open_window(",
    ] {
        assert!(
            !door.contains(named),
            "the door names no write, no send, and no window; found {named}"
        );
    }
}

/// A chip wears the rule its class names (panel-bands decision
/// 13): the builtin `chip.attention` rule reaches the failed
/// command's chip through the palette's `attention` token, a
/// plugin's `chip.remote` rule reaches its own chip alone, and a
/// chip with no class keeps the plain foreground.
#[test]
fn a_chip_wears_the_rule_its_class_names() {
    use alacritty_terminal::term::color::Colors;
    use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
    use dropterm::core::slots::PanelChip;
    use dropterm::core::style_engine::{
        Rule, RuleOrigin, StyleSet, parse_declarations, parse_selector,
    };
    let mut engine = StyleSet::default();
    engine.set_builtin(crate::dialog_slot::builtin_rules());
    let parsed = parse_declarations(&serde_json::json!({ "color": "green" }));
    assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
    engine.replace_manifest(vec![Rule {
        origin: RuleOrigin::Manifest {
            plugin: "tabber".to_owned(),
        },
        selector: parse_selector("chip.remote").expect("parses"),
        declarations: parsed.declarations,
    }]);
    let mut colors = Colors::default();
    colors[NamedColor::Red] = Some(Rgb {
        r: 200,
        g: 40,
        b: 40,
    });
    colors[NamedColor::Green] = Some(Rgb {
        r: 40,
        g: 200,
        b: 40,
    });
    let fg = tab_bar::hsla(245, 245, 245);
    let palette = crate::band::ScriptPalette::resolve(&colors, fg, tab_bar::hsla(10, 10, 10));
    let chip = |class: Option<&str>| PanelChip {
        chip: "c".to_owned(),
        text: Some("x".to_owned()),
        spans: None,
        badge: None,
        tip: None,
        class: class.map(str::to_owned),
        copy: None,
        action: None,
    };
    let failed = chip_vm(
        ChipSeat::View("v".to_owned()),
        &chip(Some("attention")),
        &engine,
        &palette,
        fg,
    );
    assert_eq!(
        failed.runs[0].color,
        tab_bar::hsla(200, 40, 40),
        "the builtin rule's token resolves to the scheme's bright-or-plain red"
    );
    let remote = chip_vm(
        ChipSeat::View("v".to_owned()),
        &chip(Some("remote")),
        &engine,
        &palette,
        fg,
    );
    assert_eq!(
        remote.runs[0].color,
        tab_bar::hsla(40, 200, 40),
        "the plugin's rule reaches its own chip"
    );
    let plain = chip_vm(
        ChipSeat::View("v".to_owned()),
        &chip(None),
        &engine,
        &palette,
        fg,
    );
    assert_eq!(
        plain.runs[0].color, fg,
        "a chip with no class keeps the look"
    );
}

#[gpui::test]
fn settings_lists_eleven_pages_under_three_headers(cx: &mut gpui::TestAppContext) {
    // The Obsidian shape's nav (settings-window SW5): eleven page
    // rows under three headers, the open page marked, and no
    // Status bar row (panel-bands PB17: the chips band answers to
    // no key). Every hook resolves to real bounds in the settings
    // window's own frame — the render proof the headless tests
    // can actually take.
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    let mut settings = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
    );
    for hook in NAV_PAGE_HOOKS {
        assert!(
            settings.debug_bounds(hook).is_some(),
            "{hook} rendered no row"
        );
    }
    assert!(
        settings.debug_bounds("settings-nav-status-bar").is_none(),
        "the old band's page renders no row"
    );
    for header in [
        "settings-nav-header-terminal",
        "settings-nav-header-profiles-keys",
        "settings-nav-header-plugins",
    ] {
        assert!(
            settings.debug_bounds(header).is_some(),
            "{header} rendered no group header"
        );
    }
    // The open page carries the active hook; the bounds sit inside
    // its own row's.
    let active = settings
        .debug_bounds("settings-nav-active")
        .expect("the open page is marked");
    let row = settings
        .debug_bounds("settings-nav-appearance")
        .expect("the appearance row");
    assert!(
        row.contains(&active.center()),
        "the active mark sits on the open page's row"
    );
}

/// The Side panel page's first card (rail-settings spec): the
/// rail's switch, painted in the window at its own page. The page
/// is a plain body like the Plugins page, so the proof the
/// headless tests can take is the card's bounds in the frame.
#[gpui::test]
fn the_side_panel_page_paints_the_rail_switch(cx: &mut gpui::TestAppContext) {
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    let mut page = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::SidePanel,
    );
    draw_a_frame(&mut page);
    page.debug_bounds("settings-rail-switch")
        .expect("the rail's switch card painted");
}

/// The Side panel page's switch cards inset their row (rail-settings
/// spec): the label, its description, and the control clear the
/// card's border by the group pages' own row padding, as the
/// sections' card's rows do. The regression: the switch row sat
/// flush against the card's border, its words touching the line.
#[gpui::test]
fn the_side_panel_page_s_switch_cards_inset_their_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let mut page = side_panel_page_over(&shell, cx);
    for (card_hook, toggle_hook) in [
        ("settings-rail-switch", "settings-toggle-panel_rail_enabled"),
        (
            "settings-left-rail-switch",
            "settings-toggle-left_rail_enabled",
        ),
    ] {
        let card = page
            .debug_bounds(card_hook)
            .unwrap_or_else(|| panic!("{card_hook} painted no card"));
        let toggle = page
            .debug_bounds(toggle_hook)
            .unwrap_or_else(|| panic!("{toggle_hook} painted no switch"));
        let right_inset = card.origin.x + card.size.width - (toggle.origin.x + toggle.size.width);
        let bottom_inset =
            card.origin.y + card.size.height - (toggle.origin.y + toggle.size.height);
        assert!(
            right_inset >= gpui::px(16.0),
            "{card_hook}'s switch clears the card's right border by the row's px_4, got {right_inset}"
        );
        assert!(
            bottom_inset >= gpui::px(12.0),
            "{card_hook}'s switch clears the card's bottom border by the row's py_3, got {bottom_inset}"
        );
    }
}

/// The Side panel page carries the left rail's switch below the
/// right's cards (left-rail spec): its own switch card stands after
/// the right rail's switch and its section list, with the left gate
/// on and with it off. The page reads the shell every frame, so
/// the card stands whatever the config says; the switch's own
/// state is `toggle_state`'s pin.
#[gpui::test]
fn the_side_panel_page_paints_the_left_rail_switch_below_the_right_s(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    let mut page = side_panel_page_over(&shell, cx);
    let order = [
        "settings-rail-switch",
        "settings-rail-list",
        "settings-left-rail-switch",
    ];
    assert_stacked_in_order(
        &mut page,
        &order,
        "the left rail's switch below the right rail's two cards",
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = false));
    draw_a_frame(&mut page);
    assert_stacked_in_order(
        &mut page,
        &order,
        "and with the left gate off, on the next frame",
    );
}

/// The left side panel's toggle funnel (left-rail spec), against
/// the source: it reads the live gate before it writes through
/// `Shell::write_settings` and nothing else. No pin presses the
/// chord or picks the row, because both write through the real
/// store; the verb's handoff arm is the palette entry's task.
#[test]
fn the_left_rail_toggle_funnel_reads_the_live_gate_and_writes_through_write_settings_alone() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/rail.rs"
    ))
    .expect("the rail beside the crate root");
    let start = source
        .find("fn toggle_left_rail_setting(")
        .expect("the funnel beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the funnel's closing brace");
    let body = &source[start..end];
    let gate_at = body
        .find("self.config.left_rail_enabled")
        .unwrap_or_else(|| panic!("the funnel does not read the live gate:\n{body}"));
    let first_write = body.find("self.write_settings(").unwrap_or_else(|| {
        panic!("the funnel does not write through the one settings write path:\n{body}")
    });
    assert!(
        gate_at < first_write,
        "the live gate is read before the write:\n{body}"
    );
    assert_eq!(
        body.matches("self.write_settings(").count(),
        1,
        "one write, and no second:\n{body}"
    );
    for other in ["store_dir", ".persist(", "write_profile", "store::save"] {
        assert!(
            !body.contains(other),
            "the funnel must write through `Shell::write_settings` alone; found {other}:\n{body}"
        );
    }
}

// --- the walk fixture, verified headlessly (rail-settings RT7) ---

/// The owner's walk fixture: one plugin, `rail-settings-walk`, that
/// activates at startup (a manifest whose `activation` is empty
/// resolves to lazy). It registers the view `tasks` with two rows
/// and opens the channels `build` and `deploy`. Both consts are the
/// walk handoff's files, byte for byte.
const RAIL_SETTINGS_WALK_MANIFEST: &str =
    r#"{ "name": "Rail settings walk", "activation": ["on_startup"] }"#;

const RAIL_SETTINGS_WALK_SCRIPT: &str = "local d = require('dropterm')\n\
\n\
d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
  return { rows = {\n\
    { text = 'ship the review' },\n\
    { text = 'water the plant' },\n\
  } }\n\
end)\n\
\n\
local build = d.output('build')\n\
build:line('compile started')\n\
build:line('compile done')\n\
\n\
local deploy = d.output('deploy')\n\
deploy:line('deploy started')";

/// A Shell over the walk fixture with its load landed whole: both
/// channels open, the registry reported, and the view's answer in.
fn shell_over_rail_settings_walk(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let dir = ScratchDir::new("rail-settings-walk");
    let plugins = dir.0.join("plugins");
    let plugin = plugins.join("rail-settings-walk");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(plugin.join("plugin.json"), RAIL_SETTINGS_WALK_MANIFEST)
        .expect("the manifest writes");
    std::fs::write(plugin.join("plugin.lua"), RAIL_SETTINGS_WALK_SCRIPT)
        .expect("the script writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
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
        drain_until(cx, &shell, |shell| {
            output_lines(shell, "rail-settings-walk", "deploy").is_some()
                && shell.panel_views.iter().any(|view| view.id == "tasks")
        }),
        "the load lands: both channels open and the registry reports"
    );
    // The view's content comes from the host's ask, which the
    // paneless shell has no pump to send.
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

/// The walk's rows over the exact files the handoff shows
/// (rail-settings RT7). Row 1: with the list unset the page's rows
/// are today's order, every one ticked. Row 2: its two presses,
/// planned against the fixture's own rows, give the list the row
/// says `config.ron` carries. Row 3's page: a set list puts the
/// not-loaded row first, leaves `deploy` ticked, and `tasks` and
/// `build` unticked. Only the walk shows the painted page, the
/// click through to the file and the rail, the palette's row and
/// the bound chord, and the restart.
#[gpui::test]
fn the_walk_fixture_lists_its_sections_in_today_s_order(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_rail_settings_walk(cx);

    // Row 1: the list is unset, so the page lists today's order.
    let rows = cx.update(|cx| shell.read(cx).rail_setting_rows(PanelSeat::RightRail));
    assert_eq!(
        rows.iter()
            .map(|row| row.address.as_str())
            .collect::<Vec<_>>(),
        [
            "tasks",
            "rail-settings-walk/build",
            "rail-settings-walk/deploy"
        ],
        "today's order: the view, then the channels in creation order"
    );
    assert!(
        rows.iter().all(|row| row.ticked && row.loaded),
        "with the list unset nothing is hidden and nothing is not loaded"
    );

    // Row 2: untick `tasks`, then press Up on `deploy` against the
    // rows the first press leaves.
    let untick = plan_rail_section_toggle(&rows, "tasks", false)
        .expect("the first press writes the standing list without the row");
    assert_eq!(
        untick,
        section_list(&["rail-settings-walk/build", "rail-settings-walk/deploy"]),
        "the whole standing list, without the unticked row"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(untick);
        });
    });
    let rows = cx.update(|cx| shell.read(cx).rail_setting_rows(PanelSeat::RightRail));
    let after_up = plan_rail_section_move(
        &rows,
        "rail-settings-walk/deploy",
        dropterm::core::settings::ReorderDirection::Up,
    )
    .expect("a ticked row with a ticked row above it moves");
    assert_eq!(
        after_up,
        section_list(&["rail-settings-walk/deploy", "rail-settings-walk/build"]),
        "the list the walk row says config.ron carries"
    );

    // Row 3's page: the list names an id nothing stands behind.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections =
                Some(section_list(&["ghost/panel", "rail-settings-walk/deploy"]));
        });
    });
    let mut page = side_panel_page_over(&shell, cx);
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-row-ghost/panel",
            "settings-rail-row-rail-settings-walk/deploy",
            "settings-rail-row-tasks",
            "settings-rail-row-rail-settings-walk/build",
        ],
        "the list's order, then the unlisted sections in the rail's own order",
    );
    for hook in [
        "settings-rail-not-loaded-ghost/panel",
        "settings-rail-unticked-tasks",
        "settings-rail-unticked-rail-settings-walk/build",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered nothing"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-rail-unticked-rail-settings-walk/deploy",
            "settings-rail-not-loaded-rail-settings-walk/deploy",
        ],
        "`deploy` is ticked and loaded",
    );
}

#[gpui::test]
fn a_nav_click_swaps_the_page_and_writes_nothing(cx: &mut gpui::TestAppContext) {
    // The nav's contract (settings-window SW5): a click swaps the
    // content pane, writes nothing to the config, and keeps an
    // in-flight draft — the buffered state the reopen-fresh rule
    // clears only on close.
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    empty.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            // An in-flight draft the page turn must keep.
            shell.settings.buffer.set_text(
                dropterm::core::settings::TextField::Shell,
                "/bin/tcsh".to_string(),
            );
            cx.notify();
        });
    });
    let mut settings = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
    );
    let row = settings
        .debug_bounds("settings-nav-profiles")
        .expect("the profiles row rendered");
    settings.simulate_click(row.center(), gpui::Modifiers::default());
    settings.run_until_parked();
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Profiles,
            "the click swapped the page"
        );
        let config = read.config.clone();
        assert_eq!(
            read.settings
                .buffer
                .text(dropterm::core::settings::TextField::Shell, &config),
            "/bin/tcsh",
            "the in-flight draft survived the page turn"
        );
    });
}
