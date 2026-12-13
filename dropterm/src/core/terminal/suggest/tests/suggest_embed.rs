use super::*;
// --- the installed extended tier (suggest-embed Task 2) ---

/// One extended-tier fixture (suggest-embed spec): a data dir whose
/// `completions-extended.toml` seat holds `contents`. The loader
/// takes the path directly, so the fixture doubles as the seat the
/// resolver would have found.
fn extended_fixture(name: &str, contents: &str) -> std::path::PathBuf {
    let dir = completions_fixture(name);
    let path = dir.join("completions-extended.toml");
    std::fs::write(&path, contents).expect("fixture file");
    path
}

#[test]
fn the_xdg_walk_finds_the_first_seated_file() {
    // The resolver over explicit roots (suggest-embed spec): the
    // data-local root leads, each root tries the running identity's
    // seat first, and a dev build's walk also finds the release
    // install's un-suffixed seat.
    let release_id = crate::core::APP_ID
        .strip_suffix(".Dev")
        .unwrap_or(crate::core::APP_ID);
    let primary_root = completions_fixture("walk-primary");
    let primary_seat = primary_root
        .join(crate::core::APP_ID)
        .join("completions-extended.toml");
    std::fs::create_dir_all(primary_seat.parent().expect("seat parent")).expect("seat dir");
    std::fs::write(&primary_seat, "").expect("seat file");
    let fallback_root = completions_fixture("walk-fallback");
    let fallback_seat = fallback_root
        .join(release_id)
        .join("completions-extended.toml");
    std::fs::create_dir_all(fallback_seat.parent().expect("seat parent")).expect("seat dir");
    std::fs::write(&fallback_seat, "").expect("seat file");
    let later_root = completions_fixture("walk-later");
    let later_seat = later_root
        .join(crate::core::APP_ID)
        .join("completions-extended.toml");
    std::fs::create_dir_all(later_seat.parent().expect("seat parent")).expect("seat dir");
    std::fs::write(&later_seat, "").expect("seat file");

    // The data-local root's seat wins over every data-dirs entry.
    assert_eq!(
        resolve_extended_in(Some(&primary_root), std::slice::from_ref(&later_root), None),
        Some(primary_seat),
        "the data-local root leads the walk"
    );
    // Its un-suffixed fallback seat is found ahead of a later root's
    // primary seat — the dev build finds a release install.
    assert_eq!(
        resolve_extended_in(
            Some(&fallback_root),
            std::slice::from_ref(&later_root),
            None
        ),
        Some(fallback_seat),
        "the running root's fallback seat precedes later roots"
    );
    // With no data-local file, the first data-dirs entry answers.
    assert_eq!(
        resolve_extended_in(None, std::slice::from_ref(&later_root), None),
        Some(later_seat),
        "the first data-dirs root with a file wins"
    );
    // Nothing seated anywhere: "not installed".
    let empty_root = completions_fixture("walk-empty");
    assert_eq!(
        resolve_extended_in(Some(&empty_root), std::slice::from_ref(&empty_root), None),
        None,
        "no seated file is not installed"
    );
}

#[test]
fn the_bundle_resources_fallback_resolves_after_data_roots() {
    let empty_root = completions_fixture("bundle-empty");
    let bundle_root = completions_fixture("bundle-app").join("DropTerm.app");
    let bundle_exe = bundle_root.join("Contents").join("MacOS").join("dropterm");
    let bundle_seat = bundle_root
        .join("Contents")
        .join("Resources")
        .join("completions-extended.toml");
    std::fs::create_dir_all(bundle_exe.parent().expect("MacOS dir")).expect("MacOS dir");
    std::fs::create_dir_all(bundle_seat.parent().expect("Resources dir")).expect("Resources dir");
    std::fs::write(&bundle_seat, "").expect("bundled completions file");

    // Absent from Application Support / XDG roots: the bundle's Resources seat resolves.
    assert_eq!(
        resolve_extended_in(Some(&empty_root), &[], Some(&bundle_exe)),
        Some(bundle_seat),
        "bundle Resources fallback resolves when no data root carries the file"
    );

    // Application Support / XDG data-local root wins when present.
    let local_root = completions_fixture("bundle-local");
    let local_seat = local_root
        .join(crate::core::APP_ID)
        .join("completions-extended.toml");
    std::fs::create_dir_all(local_seat.parent().expect("local seat dir")).expect("local seat dir");
    std::fs::write(&local_seat, "").expect("local seat file");
    assert_eq!(
        resolve_extended_in(Some(&local_root), &[], Some(&bundle_exe)),
        Some(local_seat),
        "Application Support / XDG data-local seat beats the bundle fallback"
    );

    // XDG data-dirs root also wins ahead of the bundle fallback.
    let dir_root = completions_fixture("bundle-dir");
    let dir_seat = dir_root
        .join(crate::core::APP_ID)
        .join("completions-extended.toml");
    std::fs::create_dir_all(dir_seat.parent().expect("dir seat dir")).expect("dir seat dir");
    std::fs::write(&dir_seat, "").expect("dir seat file");
    assert_eq!(
        resolve_extended_in(
            Some(&empty_root),
            std::slice::from_ref(&dir_root),
            Some(&bundle_exe)
        ),
        Some(dir_seat),
        "data-dirs seat beats the bundle fallback"
    );

    // An executable with no sibling Resources file answers None.
    let bare_exe = empty_root.join("bin").join("dropterm");
    assert_eq!(
        resolve_extended_in(Some(&empty_root), &[], Some(&bare_exe)),
        None,
        "missing bundle Resources file stays None"
    );
}

#[test]
fn the_data_dirs_parse_drops_blanks_and_defaults_only_when_unset() {
    // The truth table both platforms share: unset or empty takes
    // the caller's default (Linux passes the XDG spec's FHS pair,
    // mac passes none), a set value keeps its own seats however
    // blank-heavy — `::` is an honest empty walk, never the
    // default — and blanks drop from a populated list.
    assert_eq!(
        data_dirs_from(None, "/usr/local/share:/usr/share"),
        vec![
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share")
        ]
    );
    assert_eq!(
        data_dirs_from(Some(""), "/default"),
        vec![PathBuf::from("/default")],
        "an empty value takes the caller's default"
    );
    assert_eq!(
        data_dirs_from(Some("::"), "/default"),
        Vec::<PathBuf>::new(),
        "a set but blank value is an honest empty walk"
    );
    assert_eq!(
        data_dirs_from(Some("/a::/b"), "/default"),
        vec![PathBuf::from("/a"), PathBuf::from("/b")],
        "blank entries drop"
    );
    assert_eq!(
        data_dirs_from(None, ""),
        Vec::<PathBuf>::new(),
        "the mac arm's no-default call resolves no seats"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn the_mac_data_local_root_layers_the_hatch_over_dirs() {
    // dirs reads no XDG variables on mac, so the hatch is layered
    // here (SPEC macos-parity decision 1): an absolute
    // XDG_DATA_HOME wins over the native Application Support base,
    // a relative one never steers, and no home is "not installed"
    // for the data-local seat.
    let native = PathBuf::from("/Users/u/Library/Application Support");
    let os = |value: &str| Some(std::ffi::OsString::from(value));
    assert_eq!(
        mac_data_local_root(os("/custom/data"), Some(native.clone())),
        Some(PathBuf::from("/custom/data")),
        "an absolute XDG_DATA_HOME still wins on mac"
    );
    assert_eq!(
        mac_data_local_root(os("relative/x"), Some(native.clone())),
        Some(native.clone()),
        "a relative XDG_DATA_HOME is ignored"
    );
    assert_eq!(
        mac_data_local_root(None, Some(native.clone())),
        Some(native),
        "the native Application Support base answers otherwise"
    );
    assert_eq!(
        mac_data_local_root(None, None),
        None,
        "no home: no data-local seat"
    );
}

#[cfg(target_os = "windows")]
#[test]
fn the_windows_data_local_root_layers_the_hatch_over_dirs() {
    // The Windows twin of the mac pin (windows-boot, P49): the same
    // hatch layered over `dirs`' data-local seat (`%LOCALAPPDATA%`)
    // — an absolute `XDG_DATA_HOME` wins, a relative one never
    // steers, and no home is "not installed" for the data-local
    // seat. First run: the Windows CI job.
    let native = PathBuf::from("C:\\Users\\u\\AppData\\Local");
    let os = |value: &str| Some(std::ffi::OsString::from(value));
    assert_eq!(
        mac_data_local_root(os("C:\\custom\\data"), Some(native.clone())),
        Some(PathBuf::from("C:\\custom\\data")),
        "an absolute XDG_DATA_HOME still wins"
    );
    assert_eq!(
        mac_data_local_root(os("relative\\x"), Some(native.clone())),
        Some(native.clone()),
        "a relative XDG_DATA_HOME is ignored"
    );
    assert_eq!(
        mac_data_local_root(None, Some(native.clone())),
        Some(native),
        "the native data-local base answers otherwise"
    );
    assert_eq!(
        mac_data_local_root(None, None),
        None,
        "no home: no data-local seat"
    );
}

#[test]
fn an_installed_extended_file_adds_beside_the_floor() {
    // The three-layer merge's middle (suggest-embed spec): the
    // installed tier's commands add beside the embedded floor,
    // descriptions riding, the floor intact command for command.
    let path = extended_fixture(
        "adds",
        r#"
[[commands]]
name = "zzz-ext"
description = "An extended-tier command"

[[commands.subcommands]]
name = "frobnicate"

[[commands]]
name = "aaa-ext"
"#,
    );
    let table = load_completions_from(None, Some(&path));
    let floor_len = builtin_specs().len();
    assert_eq!(table.len(), floor_len + 2, "the tier adds beside the floor");
    let ext = table
        .iter()
        .find(|command| command.name == "zzz-ext")
        .expect("the extended command is seated");
    assert_eq!(
        ext.description.as_deref(),
        Some("An extended-tier command"),
        "the tier's descriptions ride"
    );
    assert_eq!(ext.subcommands[0].name, "frobnicate");
}

#[test]
fn an_absent_extended_file_answers_the_floor() {
    // No overlay at all keeps the shared-floor rule (suggest-embed
    // spec, async-completions): the floor answers through the
    // process-wide `Arc`, byte for byte.
    let table = load_completions_from(None, None);
    assert_eq!(table.as_ref(), builtin_specs());
    assert!(
        Arc::ptr_eq(&table, &builtin_specs_arc()),
        "nothing overlays: the shared floor Arc is reused, not copied"
    );
}

#[test]
fn an_invalid_extended_file_answers_the_floor() {
    // The schema is the gate at this tier too (suggest-embed spec):
    // a `script` key at depth two — the Fig format's executable
    // half — fails the whole file, and the core floor answers alone.
    let path = extended_fixture(
        "invalid",
        r#"
[[commands]]
name = "zzz-ext"

[[commands.subcommands]]
name = "frobnicate"
script = "zzz frobnicate"
"#,
    );
    assert_eq!(
        load_completions_from(None, Some(&path)).as_ref(),
        builtin_specs(),
        "an invalid tier file is silence, never a partial table"
    );
}

#[test]
fn a_colliding_name_keeps_the_floor() {
    // The tiers are disjoint by construction; if a name collides
    // anyway the floor wins — it is authoritative (suggest-embed
    // spec).
    let path = extended_fixture(
        "collide",
        r#"
[[commands]]
name = "git"

[[commands.subcommands]]
name = "definitely-not-upstream"
"#,
    );
    let table = load_completions_from(None, Some(&path));
    let git = table
        .iter()
        .find(|command| command.name == "git")
        .expect("git keeps its seat");
    let floor_git = builtin_specs()
        .iter()
        .find(|command| command.name == "git")
        .expect("git is seated in the floor");
    assert_eq!(*git, *floor_git, "the floor's git wins the collision");
}

#[test]
fn the_user_file_overrides_both_tiers_whole() {
    // The third layer (suggest-embed spec): a user re-declaration
    // replaces its entry in EITHER tier whole — no per-entry
    // merging, the one way to describe a floor or tier command —
    // and a fresh user command adds beside both.
    let path = extended_fixture(
        "override",
        r#"
[[commands]]
name = "zzz-ext"

[[commands.subcommands]]
name = "from-tier"
"#,
    );
    let user_dir = completions_fixture("override-user");
    std::fs::write(
        user_dir.join("completions.toml"),
        r#"
[[commands]]
name = "zzz-ext"

[[commands.subcommands]]
name = "from-user"

[[commands]]
name = "zzz-user"
"#,
    )
    .expect("user file");
    let table = load_completions_from(Some(&user_dir), Some(&path));
    let overridden = table
        .iter()
        .find(|command| command.name == "zzz-ext")
        .expect("the re-declared command is seated");
    let names: Vec<&str> = overridden
        .subcommands
        .iter()
        .map(|command| command.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["from-user"],
        "the user file replaces the tier's entry whole"
    );
    assert!(
        table.iter().any(|command| command.name == "zzz-user"),
        "a fresh user command adds beside both tiers"
    );
}

#[test]
fn the_extended_parse_happens_once_per_process() {
    // Once per process per resolved path (suggest-embed spec): the
    // first load caches the parse, and a later load reuses it even
    // after the file is gone — a system data file does not change
    // under a running app.
    let path = extended_fixture(
        "cached",
        r#"
[[commands]]
name = "zzz-cached"
"#,
    );
    let first = load_completions_from(None, Some(&path));
    assert!(first.iter().any(|command| command.name == "zzz-cached"));
    std::fs::remove_file(&path).expect("the fixture file removes");
    let second = load_completions_from(None, Some(&path));
    assert_eq!(
        first, second,
        "the second load answers the cached parse, not a re-read"
    );
}
