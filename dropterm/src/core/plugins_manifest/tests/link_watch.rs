use super::*;
// --- link-watch (clickable-text, link-hooks Task 1) ---

#[test]
fn link_watch_has_its_slug_and_its_plugins_page_line() {
    // The closed vocabulary's second arm: the slug a manifest
    // declares and the line the plugin's card shows. A constant's
    // pin has no other red.
    assert_eq!(Permission::LinkWatch.slug(), "link-watch");
    assert_eq!(
        Permission::LinkWatch.line(),
        "Can watch the links you point at"
    );
}

#[test]
fn permission_of_answers_link_watch_for_its_slug() {
    // The vocabulary's one door answers the new slug, and a
    // manifest declaring it scans into it at no line.
    assert_eq!(permission_of("link-watch"), Some(Permission::LinkWatch));
    let scan = scan_of(
        "link-watch-declared",
        r#"{ "permissions": ["link-watch"] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(permission_slugs(&scan), ["link-watch"]);
}

#[test]
fn an_unknown_permission_slug_still_answers_none() {
    // A slug outside the closed vocabulary costs what it cost
    // before the second arm: `None` from the door, one line from
    // the scan, and nothing granted.
    assert_eq!(permission_of("read-terminal"), None);
    assert_eq!(permission_of("watch-links"), None);
    let scan = scan_of("still-unknown", r#"{ "permissions": ["watch-links"] }"#);
    assert_eq!(
        scan.logs,
        ["p: ignoring unknown permission 'watch-links'"],
        "{:?}",
        scan.logs
    );
    assert!(scan.plugins[0].permissions.is_empty());
}

#[test]
fn link_watchers_are_the_plugins_that_declare_the_permission_in_dir_order() {
    // Three plugins in one dir, the outer two asking — one for
    // both permissions — and the plain one out. The set is dir
    // order, and the clipboard set is untouched by the new arm.
    let dir = TempDir::new("link-watchers");
    for (id, manifest) in [
        ("aaa-watcher", r#"{ "permissions": ["link-watch"] }"#),
        ("bbb-plain", r#"{ "activation": ["on_startup"] }"#),
        (
            "ccc-watcher",
            r#"{ "permissions": ["clipboard-watch", "link-watch"] }"#,
        ),
    ] {
        let plugin = dir.plugin(id);
        fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
    }
    let scan = scan(&dir.0);
    assert_eq!(scan.plugins.len(), 3, "{:?}", scan.logs);
    assert_eq!(
        link_watchers(&scan.plugins),
        BTreeSet::from(["aaa-watcher".to_owned(), "ccc-watcher".to_owned()])
    );
    assert_eq!(
        clipboard_watchers(&scan.plugins),
        BTreeSet::from(["ccc-watcher".to_owned()])
    );
}

#[test]
fn the_row_source_includes_a_permission_only_plugin() {
    // A plugin that declares only a permission still gets a card: a
    // group with no rows, no offers, and the permission. A plugin
    // with rows and no permission carries none.
    let mut watcher = plugin_with_row("clip", None, "k", SettingKind::Boolean { default: false });
    watcher.settings.clear();
    watcher.permissions = vec![Permission::ClipboardWatch];
    let loud = plugin_with_row("loud", None, "k", SettingKind::Boolean { default: false });
    let groups = settings_rows(&[watcher, loud], &StoreValues::new(), &[], None, &[]);
    let ids: Vec<&str> = groups.iter().map(|group| group.id.as_str()).collect();
    assert_eq!(ids, ["clip", "loud"], "both plugins get a group");
    assert!(groups[0].rows.is_empty());
    assert!(groups[0].profiles.is_empty());
    assert_eq!(groups[0].permissions, [Permission::ClipboardWatch]);
    assert!(
        groups[1].permissions.is_empty(),
        "rows and no permission carry none: {:?}",
        groups[1].permissions
    );
}
