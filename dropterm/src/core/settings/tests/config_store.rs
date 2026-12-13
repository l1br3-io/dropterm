use super::*;
// --- the write path's on-disk contract (config-store T3) ---

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
fn a_planned_write_merges_into_the_settings_section() {
    // One key's write lands with every other key kept exactly as
    // the file had it — the read-modify-write that makes one
    // section file per writer hold sixty keys without a merge
    // rule beyond last-writer-wins.
    let dir = TempDir::new("planned-write-merge");
    std::fs::write(dir.join("config.ron"), "(height_percent: 70)").expect("seed section");
    // The file is the truth when it parses: it may carry a hand edit
    // whose echo has not landed yet, so it wins over the live config.
    let live = DropTermConfig {
        height_percent: 55,
        ..DropTermConfig::default()
    };

    PlannedWrite::FontSize(19)
        .persist(&dir.0, &live)
        .expect("persist font size");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert_eq!(loaded.font_size, 19);
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn a_planned_write_into_a_missing_store_starts_from_the_live_config() {
    // No section file on disk - the first run, or a file deleted
    // while the app runs: the write creates the section from the
    // settings the app is running with, its key set. Never from the
    // defaults: a deleted file must not turn one toggle into a
    // reset of every other setting.
    let dir = TempDir::new("planned-write-fresh");
    let live = DropTermConfig {
        height_percent: 70,
        ..DropTermConfig::default()
    };

    PlannedWrite::Opacity(80)
        .persist(&dir.0, &live)
        .expect("persist opacity");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert_eq!(loaded.opacity, 80);
    assert_eq!(loaded.height_percent, 70);
}

/// The rail gate's write lands under its own field and keeps the rest
/// of the section file as the file had it (rail-settings spec): one
/// switch press must never read as a reset of anything else.
#[test]
fn a_rail_gate_write_persists_its_key_and_keeps_the_rest() {
    let dir = TempDir::new("rail-gate-write");
    std::fs::write(dir.join("config.ron"), "(height_percent: 70)").expect("seed section");

    PlannedWrite::PanelRailEnabled(true)
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist the rail gate");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert!(loaded.panel_rail_enabled, "the gate lands");
    assert_eq!(loaded.height_percent, 70, "the file's own value is kept");
}

/// The at-once step (rail-settings RT2): a rail key's planned value
/// lands on the running config, and the write answers `true`.
#[test]
fn apply_live_lands_the_rail_gate_on_a_running_config() {
    let mut config = DropTermConfig::default();
    assert!(!config.panel_rail_enabled, "the gate starts off");
    assert!(
        PlannedWrite::PanelRailEnabled(true).apply_live(&mut config),
        "the rail gate is a rail key"
    );
    assert!(config.panel_rail_enabled, "the planned value landed");
}

/// The at-once step for the login entry's switch (mac-login), the
/// rails' rule: the press's echo can land inside the quiet window and
/// be dropped, so the flip lands on the running config here too — and
/// on the entry itself, from the write path. The write answers `true`
/// both ways.
#[test]
fn apply_live_lands_the_login_switch_on_a_running_config() {
    let mut config = DropTermConfig::default();
    assert!(!config.start_at_login, "the switch starts off");
    assert!(
        PlannedWrite::StartAtLogin(true).apply_live(&mut config),
        "the login entry's switch lands at once"
    );
    assert!(config.start_at_login, "the planned value landed");
    assert!(
        PlannedWrite::StartAtLogin(false).apply_live(&mut config),
        "and so does the way back"
    );
    assert!(!config.start_at_login, "a press turned off lands off");
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn apply_live_lands_the_summon_hotkey_on_a_running_config() {
    let mut config = DropTermConfig::default();
    assert!(
        PlannedWrite::Hotkey("Ctrl+Shift+F12".to_string()).apply_live(&mut config),
        "the summon hotkey lands at once"
    );
    assert_eq!(config.hotkey, "Ctrl+Shift+F12");
}

/// Every key outside the immediate-apply set (rail keys, login entry
/// switch, and summon hotkey) keeps the echo's rule (rail-settings RT2):
/// `apply_live` answers `false` and leaves the running config exactly as
/// it was, so a drawer write and a hand edit stay one event stream.
#[test]
fn apply_live_leaves_every_other_key_to_the_echo() {
    let before = DropTermConfig::default();
    let mut config = before.clone();
    assert!(
        !PlannedWrite::NewTabAfterCurrent(false).apply_live(&mut config),
        "a tabs row is no rail key"
    );
    assert_eq!(config, before, "the running config is untouched");
}

/// A list write lands under its own field as the whole list, and lands
/// on the running config through the at-once step, like the gate's
/// (rail-settings RT4).
#[test]
fn a_rail_list_write_persists_its_list_and_lands_on_a_running_config() {
    let list = vec!["ops/build".to_owned(), "tasks".to_owned()];
    let dir = TempDir::new("rail-list-write");
    PlannedWrite::PanelRailSections(list.clone())
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist the rail list");
    assert_eq!(
        DropTermConfig::load_from(&dir.0).panel_rail_sections,
        Some(list.clone()),
        "the file holds the whole list"
    );

    let mut config = DropTermConfig::default();
    assert!(
        PlannedWrite::PanelRailSections(list.clone()).apply_live(&mut config),
        "the rail list is a rail key"
    );
    assert_eq!(config.panel_rail_sections, Some(list));
}

#[test]
fn keybinds_write_persists_the_whole_map_through_the_store() {
    // The settings module's whole-map write lands as one section
    // save of `keybinds.ron` — the ProfileWrite precedent — and the
    // next load reads exactly the written map back. (Moved from the
    // config store's tests with the shared-core split: it pins this
    // module's write type, so it runs where the type lives.)
    let dir = TempDir::new("keybinds-write");
    let write = KeybindsWrite(BTreeMap::from([(
        "copy".to_string(),
        crate::core::keybinds::Binding {
            modifiers: vec![crate::core::keybinds::ModifierName::Alt],
            key: "C".to_string(),
        },
    )]));
    write.persist(&dir.0).expect("persist the whole map");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert_eq!(loaded.custom_key_binds, write.0);
}

#[test]
fn a_planned_write_over_an_unreadable_section_keeps_the_live_settings() {
    // The section on disk does not parse - a typo the live reload is
    // ignoring while the app keeps its last good values. A drawer
    // write must not answer that with the defaults: the unreadable
    // text is moved aside (kept, in `.bak`) and the section is saved
    // from the settings the app is running with.
    let dir = TempDir::new("planned-write-unreadable");
    std::fs::write(dir.join("config.ron"), "(height_perc").expect("a broken section");
    let live = DropTermConfig {
        height_percent: 70,
        ..DropTermConfig::default()
    };

    PlannedWrite::FontSize(19)
        .persist(&dir.0, &live)
        .expect("persist font size");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert_eq!(loaded.font_size, 19);
    assert_eq!(loaded.height_percent, 70, "the live settings were reset");
    assert_eq!(
        std::fs::read_to_string(dir.join("config.ron.bak")).expect("the broken text is kept"),
        "(height_perc"
    );
}

#[test]
fn a_profile_write_touches_only_the_profiles_section() {
    // The profile writer owns `profiles.ron` alone: its write
    // leaves the settings section byte-identical beside it.
    let dir = TempDir::new("profile-write-section");
    std::fs::write(dir.join("config.ron"), "(height_percent: 70)").expect("seed settings");
    std::fs::write(
        dir.join("profiles.ron"),
        r#"(profiles: [(name: "ssh", command: "ssh web", cwd: None)])"#,
    )
    .expect("seed profiles");

    ProfileWrite::DefaultProfile(Some("ssh".to_string()))
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist default profile");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert_eq!(loaded.default_profile, Some("ssh".to_string()));
    assert_eq!(loaded.profiles.len(), 1);
    // The settings section is untouched, byte for byte.
    assert_eq!(
        std::fs::read_to_string(dir.join("config.ron")).expect("settings still on disk"),
        "(height_percent: 70)"
    );
}

#[test]
fn a_global_input_mode_write_leaves_profiles_untouched() {
    // The mirror of the profile guard: the wizard's Turn on
    // suggestions write is the global `input_mode`'s alone
    // (onboarding-autocomplete criterion 10) — a profile carrying its
    // own pick keeps it, exactly as when the Auto complete page's
    // dropdown is used.
    let dir = TempDir::new("global-input-mode-write");
    std::fs::write(dir.join("config.ron"), "(input_mode: Native)").expect("seed settings");
    std::fs::write(
        dir.join("profiles.ron"),
        r#"(profiles: [(name: "local", command: "bash", cwd: None, input_mode: Some(Native))])"#,
    )
    .expect("seed profiles");

    PlannedWrite::InputMode(InputMode::Rich)
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist the global mode");

    // The profiles file is untouched, byte for byte: the section
    // writer owns `config.ron` alone.
    assert_eq!(
        std::fs::read_to_string(dir.join("profiles.ron")).expect("profiles still on disk"),
        r#"(profiles: [(name: "local", command: "bash", cwd: None, input_mode: Some(Native))])"#
    );
    // The global itself did move: the write is live, the echo reads
    // `Rich` back.
    assert_eq!(
        DropTermConfig::load_from(&dir.0).input_mode,
        InputMode::Rich
    );
}

#[test]
fn a_profile_write_into_a_missing_section_keeps_the_live_profiles() {
    // The default picker writes one key of the two-key section: with
    // no file on disk the other key comes from the live config, so
    // picking a default never empties the profile list.
    let dir = TempDir::new("profile-write-fresh");
    let live = DropTermConfig {
        profiles: vec![Profile {
            name: "ssh".to_string(),
            command: "ssh web".to_string(),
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
        }],
        ..DropTermConfig::default()
    };

    ProfileWrite::DefaultProfile(Some("ssh".to_string()))
        .persist(&dir.0, &live)
        .expect("persist default profile");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert_eq!(loaded.default_profile, Some("ssh".to_string()));
    assert_eq!(loaded.profiles, live.profiles);
}

#[test]
fn a_keybinds_write_replaces_the_whole_map() {
    // The whole-map write: the section file ends holding exactly
    // the written map — a rebind and a revert (entry removal) are
    // the same write.
    let dir = TempDir::new("keybinds-write-section");
    std::fs::write(
        dir.join("keybinds.ron"),
        r#"(custom_key_binds: {"copy": (key: "C", modifiers: ["ctrl"])})"#,
    )
    .expect("seed keybinds");

    let map = BTreeMap::from([(
        "paste".to_string(),
        crate::core::keybinds::Binding {
            modifiers: vec![crate::core::keybinds::ModifierName::Ctrl],
            key: "V".to_string(),
        },
    )]);
    KeybindsWrite(map.clone())
        .persist(&dir.0)
        .expect("persist the whole map");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert_eq!(loaded.custom_key_binds, map);
}

#[test]
fn a_shell_write_round_trips_through_the_section() {
    // The shell key's write carries `Some`: the field is
    // Option-typed, and the section's parse is what the field's
    // shape says. (The pre-store backend serialized this write as a
    // bare String, which an Option-typed read rejected — the
    // drawer's shell commit never survived a restart.)
    let dir = TempDir::new("shell-write");

    PlannedWrite::Shell("/bin/zsh".to_string())
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist shell");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert_eq!(loaded.shell, Some("/bin/zsh".to_string()));
}

#[test]
fn onboarding_autocomplete_settled_writes_round_trip_through_the_section() {
    // The suggestions page's settled flag persists through the one
    // write path (onboarding-autocomplete R6): the wizard's answer
    // writes the key, a reload reads it back, and a settled page is
    // never offered at a cold boot again.
    let dir = TempDir::new("onboarding-autocomplete-settled-write");

    PlannedWrite::OnboardingAutocompleteSettled(true)
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist the settled flag");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert!(loaded.onboarding_autocomplete_settled);
}

#[test]
fn onboarding_autocomplete_settled_rides_the_live_pass() {
    // The third settled flag rides the same live pass as its two
    // siblings (onboarding-autocomplete assumption 8): an answer
    // persists at once, and the landing re-reads it at the next cold
    // boot.
    assert_eq!(
        apply_timing(ConfigKey::OnboardingAutocompleteSettled),
        ApplyTiming::Live
    );
}

#[test]
fn start_at_login_writes_round_trip_through_the_section() {
    // The login entry's flag persists through the one write path
    // (windows-hotkey P58): the wizard's answer or the Drop-down
    // card's switch writes the key, a reload reads it back, and the
    // entry follows (task 7's echo applies it).
    let dir = TempDir::new("start-at-login-write");

    PlannedWrite::StartAtLogin(true)
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist the flag");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert!(loaded.start_at_login);
}

#[test]
fn start_at_login_rides_the_live_pass() {
    // The pair rides the same live pass as the other settled flags
    // (windows-hotkey P58): the switch's answer persists at once —
    // the entry follows on the echo — and the landing re-reads the
    // settled flag at the next cold boot.
    assert_eq!(apply_timing(ConfigKey::StartAtLogin), ApplyTiming::Live);
    assert_eq!(
        apply_timing(ConfigKey::OnboardingStartAtLoginSettled),
        ApplyTiming::Live
    );
}

#[test]
fn onboarding_plugins_settled_writes_round_trip_through_the_section() {
    // The plugins page's settled flag persists through the one write
    // path (onboarding-plugins R5): the footer's forward button
    // writes the key, a reload reads it back, and a settled page is
    // never offered at a cold boot again.
    let dir = TempDir::new("onboarding-plugins-settled-write");

    PlannedWrite::OnboardingPluginsSettled(true)
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist the settled flag");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert!(loaded.onboarding_plugins_settled);
}

#[test]
fn onboarding_plugins_settled_rides_the_live_pass() {
    // The fourth settled flag rides the same live pass as its three
    // siblings (the onboarding-plugins spec, "The config key"): the
    // answer persists at once, and the landing re-reads it at the
    // next cold boot.
    assert_eq!(
        apply_timing(ConfigKey::OnboardingPluginsSettled),
        ApplyTiming::Live
    );
}

#[test]
fn draft_seeding_round_trips_the_override_fields() {
    // The six-field draft: font and scrollback seed as text — a set
    // override as its number, an unset one as empty (inherit) — in
    // every mode, so an untouched Edit still plans `Unchanged` and
    // no Save can reset an override its form never showed.
    let overridden = Profile {
        font_size: Some(11),
        scrollback_lines: Some(50_000),
        ..sourced_profile()
    };
    let edit = ProfileDraft::edit(0, &overridden);
    assert_eq!(edit.font_size, "11");
    assert_eq!(edit.scrollback, "50000");
    let clone = ProfileDraft::clone_of(&overridden, std::slice::from_ref(&overridden));
    assert_eq!(clone.font_size, "11");
    assert_eq!(clone.scrollback, "50000");
    let add = ProfileDraft::add();
    assert_eq!(add.font_size, "");
    assert_eq!(add.scrollback, "");
    // The inherit shape seeds both inputs empty.
    let inheritor = ProfileDraft::edit(0, &sourced_profile());
    assert_eq!(inheritor.font_size, "");
    assert_eq!(inheritor.scrollback, "");
}

#[test]
fn the_blur_decision_commits_valid_and_reverts_invalid() {
    // Text equal to the stored value is the no-op — no write, no
    // revert.
    assert_eq!(
        blur_decision(TextField::Shell, "/usr/bin/fish", "/usr/bin/fish"),
        BlurDecision::Noop
    );
    // A valid edit commits through submit_write's own path,
    // clamped like the Enter path applies it.
    assert_eq!(
        blur_decision(TextField::Shell, " /usr/bin/zsh ", "/usr/bin/fish"),
        BlurDecision::Commit(PlannedWrite::Shell("/usr/bin/zsh".to_string()))
    );
    assert_eq!(
        blur_decision(TextField::ScrollbackLines, "-3", "5000"),
        BlurDecision::Commit(PlannedWrite::ScrollbackLines(0))
    );
    // An invalid edit reverts: no write is coming, the display
    // returns to the stored text.
    assert_eq!(
        blur_decision(TextField::ScrollbackLines, "lots", "5000"),
        BlurDecision::Revert
    );
}

#[test]
fn the_rich_label_names_the_shells_line() {
    // The mode dropdown's labels (suggest-overlay, the owner's ruling
    // of 2026-11-27): rich mode is the shell's own line with the
    // suggestions over it, and the native label is unchanged.
    let rich = INPUT_MODE_OPTIONS
        .iter()
        .find(|(mode, _)| *mode == InputMode::Rich)
        .expect("the rich option");
    assert_eq!(rich.1, "Rich (suggestions on the shell's line)");
    assert_eq!(
        INPUT_MODE_OPTIONS[0],
        (InputMode::Native, "Native (the shell's line)")
    );
}
