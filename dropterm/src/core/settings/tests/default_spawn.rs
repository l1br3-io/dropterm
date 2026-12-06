use super::*;
// --- the shell picker (default-spawn DS-2) ---

#[test]
fn etc_shells_parses_into_unique_existing_paths_in_file_order() {
    // Ruling 1's pipeline: comments and blanks skip, duplicates
    // collapse by basename (first occurrence wins — `/bin/sh`
    // keeps its file-order priority over `/usr/bin/sh`), and
    // entries that do not exist on this system drop quietly.
    // `/bin/sh`, `/bin/bash`, and `/usr/bin/env` are guaranteed on
    // this target; `/usr/bin/bash` collapses into `/bin/bash`.
    let content = "\
# /etc/shells: valid login shells
/bin/sh
/bin/bash
/usr/bin/bash
/nonsense/dropterm-stale-shell

/usr/bin/env
";
    assert_eq!(
        shell_picker_options(Some(content)),
        vec![
            "/bin/sh".to_string(),
            "/bin/bash".to_string(),
            "/usr/bin/env".to_string(),
        ]
    );
}

#[test]
fn unreadable_or_barren_etc_shells_falls_back_to_the_static_quartet() {
    // `None` = unreadable file; readable-but-empty content (and
    // nothing surviving the parse) degrades the same way — never
    // an empty dropdown.
    let fallback: Vec<String> = ["/bin/bash", "/bin/zsh", "/bin/fish", "/bin/sh"]
        .iter()
        .map(|path| (*path).to_string())
        .collect();
    assert_eq!(shell_picker_options(None), fallback);
    assert_eq!(shell_picker_options(Some("")), fallback);
    assert_eq!(shell_picker_options(Some("# only a comment\n\n")), fallback);
}

#[test]
fn shell_dropdown_picks_write_full_paths_and_reject_stale_indices() {
    // A pick commits the option's full path under the existing
    // `shell` key — basename labels display, paths persist; an
    // index past the list (the file changed under the open
    // dropdown) rejects instead of panicking.
    let options = vec!["/bin/sh".to_string(), "/bin/bash".to_string()];
    assert_eq!(
        shell_dropdown_write(&options, 0),
        Some(PlannedWrite::Shell("/bin/sh".to_string()))
    );
    assert_eq!(
        shell_dropdown_write(&options, 1),
        Some(PlannedWrite::Shell("/bin/bash".to_string()))
    );
    assert_eq!(shell_dropdown_write(&options, 2), None);
    assert_eq!(shell_dropdown_write(&options, 99), None);
}

#[test]
fn shell_dropdown_selection_mirrors_the_stored_path_and_off_list_selects_none() {
    // The stored value selects its exact row; an unset key, a
    // custom path, or a stale value selects nothing — the
    // free-text row still shows it, and the control never invents
    // a selection.
    let options = vec!["/bin/sh".to_string(), "/bin/bash".to_string()];
    assert_eq!(
        shell_dropdown_selected(&options, Some("/bin/bash")),
        Some(1)
    );
    assert_eq!(shell_dropdown_selected(&options, Some("/bin/sh")), Some(0));
    assert_eq!(shell_dropdown_selected(&options, None), None);
    assert_eq!(shell_dropdown_selected(&options, Some("/opt/mysh")), None);
}

#[test]
fn the_windows_shell_options_walk_path_in_the_chains_order_and_never_offer_a_unix_path() {
    // P46's dropdown table, over the pure core: for each of pwsh.exe,
    // powershell.exe, cmd.exe in the chain's order, the first
    // directory holding it, as its full path; a missing directory
    // contributes nothing; with nothing found the two literals, so
    // the dropdown is never empty; and no row is a Unix path. The
    // fixture's `runnable` answers exactly the paths a row says exist.
    let dirs = [
        PathBuf::from("C:\\pwsh-dir"),
        PathBuf::from("C:\\holding-nothing"),
        PathBuf::from("C:\\later-dir"),
    ];
    // The held paths and the expected rows are the same joins, spelled
    // with whatever separator this platform's `join` produces — so the
    // pin runs here and in the Windows CI job alike.
    let held: Vec<String> = [
        dirs[0].join("pwsh.exe"),
        dirs[2].join("powershell.exe"),
        dirs[2].join("cmd.exe"),
    ]
    .iter()
    .map(|path| path.to_string_lossy().into_owned())
    .collect();
    let runnable = |program: &str| held.iter().any(|held| held == program);
    // pwsh.exe in the first directory, powershell.exe and cmd.exe in
    // a later one: the list walks the chain's order, each at the
    // first directory that holds it; the directory holding nothing
    // adds no row; and no row is a Unix path.
    assert_eq!(
        windows_shell_options_from(&dirs, &["pwsh.exe", "powershell.exe", "cmd.exe"], runnable),
        held
    );
    // An empty PATH (or one holding nothing): the two literals, in
    // the chain's tail order — never an empty dropdown, never a Unix
    // path.
    assert_eq!(
        windows_shell_options_from(&[], &["pwsh.exe", "powershell.exe", "cmd.exe"], runnable),
        vec!["powershell.exe".to_string(), "cmd.exe".to_string()]
    );
}

#[test]
fn shell_labels_are_bare_basenames() {
    // OQ-1's default ruling: basename labels, no suffixes — the
    // picker says `zsh`, never `zsh (current)`.
    assert_eq!(shell_label("/usr/bin/zsh"), "zsh");
    assert_eq!(shell_label("/bin/sh"), "sh");
    // A path with no final component falls back to itself rather
    // than emptying the row.
    assert_eq!(shell_label("/"), "/");
}

// --- the new-tab-directory dropdown (default-spawn DS-1) ---

#[test]
fn new_tab_cwd_lands_after_new_tab_after_current_in_the_tabs_card() {
    // The "New tab directory" row lands directly after "New tabs
    // after current tab" in the Tabs card (the full key list
    // pinned by the Tabs-card test), under the field's exact file
    // spelling.
    assert_eq!(ConfigKey::NewTabCwd.label(), "New tab directory");
    assert_eq!(ConfigKey::NewTabCwd.key_name(), "new_tab_cwd");
    assert_eq!(apply_timing(ConfigKey::NewTabCwd), ApplyTiming::NewTab);
}

#[test]
fn new_tab_cwd_options_are_exactly_inherit_default() {
    // Inherit first, so the default config's selection is index 0
    // (the Follow system pattern).
    assert_eq!(
        NEW_TAB_CWD_OPTIONS,
        &[
            (NewTabCwd::Inherit, "Inherit active tab"),
            (NewTabCwd::Default, "Default directory"),
        ]
    );
}

#[test]
fn new_tab_cwd_picks_round_trip_and_out_of_range_rejects() {
    // A pick commits exactly its variant — the control can never
    // invent a value; indices past the table (including exactly
    // len) reject instead of panicking.
    assert_eq!(
        dropdown_write(ConfigKey::NewTabCwd, 0, &[]),
        Some(PlannedWrite::NewTabCwd(NewTabCwd::Inherit))
    );
    assert_eq!(
        dropdown_write(ConfigKey::NewTabCwd, 1, &[]),
        Some(PlannedWrite::NewTabCwd(NewTabCwd::Default))
    );
    assert_eq!(dropdown_write(ConfigKey::NewTabCwd, 2, &[]), None);
    assert_eq!(dropdown_write(ConfigKey::NewTabCwd, 99, &[]), None);
    assert_eq!(
        PlannedWrite::NewTabCwd(NewTabCwd::Default).key(),
        ConfigKey::NewTabCwd
    );
}

#[test]
fn new_tab_cwd_selection_mirrors_the_config_value() {
    // Default config → Inherit → Some(0); the committed variant
    // re-selects its own position, so the dropdown opens on the
    // file's current value.
    let mut config = DropTermConfig::default();
    assert_eq!(
        dropdown_selected(ConfigKey::NewTabCwd, &config, &[]),
        Some(0)
    );
    config.new_tab_cwd = NewTabCwd::Default;
    assert_eq!(
        dropdown_selected(ConfigKey::NewTabCwd, &config, &[]),
        Some(1)
    );
}

// --- the Terminal default-directory row (default-spawn DS-1) ---

#[test]
fn default_directory_lands_after_arguments_in_the_terminal_card() {
    // The "Default directory" row lands after Arguments in the
    // Terminal card (the full key list pinned by the Terminal-card
    // test above), under the field's exact file spelling, with the
    // same new-tabs-only timing as the shell trio it joins.
    assert_eq!(ConfigKey::DefaultCwd.label(), "Default directory");
    assert_eq!(ConfigKey::DefaultCwd.key_name(), "default_cwd");
    assert_eq!(apply_timing(ConfigKey::DefaultCwd), ApplyTiming::NewTab);
}

#[test]
fn submitted_default_directory_text_parses_through_parse_cwd() {
    // The profile form's `parse_cwd` precedent: empty text clears
    // the key (`None` = the pty's default directory), any other
    // path lands verbatim — existence is never checked at write
    // time; spawn-time fallback is the live check.
    assert_eq!(
        submit_write(TextField::DefaultCwd, "/srv/work"),
        Some(PlannedWrite::DefaultCwd(Some(PathBuf::from("/srv/work"))))
    );
    assert_eq!(
        submit_write(TextField::DefaultCwd, "   "),
        Some(PlannedWrite::DefaultCwd(None))
    );
}

#[test]
fn buffer_default_directory_text_falls_back_to_the_config_path() {
    // The input shows the stored path (empty for unset — the
    // placeholder carries the hint), and a draft wins until
    // cleared.
    let mut config = DropTermConfig::default();
    assert_eq!(
        SettingsBuffer::default().text(TextField::DefaultCwd, &config),
        ""
    );
    config.default_cwd = Some(PathBuf::from("/srv/work"));
    assert_eq!(
        SettingsBuffer::default().text(TextField::DefaultCwd, &config),
        "/srv/work"
    );
    let mut buffer = SettingsBuffer::default();
    buffer.set_text(TextField::DefaultCwd, "/tmp".to_string());
    assert_eq!(buffer.text(TextField::DefaultCwd, &config), "/tmp");
}
