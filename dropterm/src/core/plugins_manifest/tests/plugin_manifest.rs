use super::*;
// --- the row source (plugin-manifest PM5) ---

#[test]
fn the_row_source_groups_in_dir_order_with_the_display_name_over_the_id() {
    let manifests = vec![
        plugin_with_row(
            "uptime-helpers",
            Some("Uptime helpers"),
            "prefix",
            SettingKind::String {
                default: String::new(),
            },
        ),
        plugin_with_row(
            "plain",
            None,
            "enabled",
            SettingKind::Boolean { default: false },
        ),
    ];
    let groups = settings_rows(&manifests, &StoreValues::new(), &[], None, &[]);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].id, "uptime-helpers");
    assert_eq!(groups[0].display_name, "Uptime helpers");
    assert_eq!(groups[1].id, "plain");
    assert_eq!(groups[1].display_name, "plain");
    assert_eq!(groups[0].rows[0].key, "prefix");
}

#[test]
fn the_row_source_resolves_stored_values_and_falls_to_defaults() {
    let manifests = vec![plugin_with_row(
        "p",
        None,
        "enabled",
        SettingKind::Boolean { default: false },
    )];
    // Stored and valid: the value wins.
    let mut values = StoreValues::new();
    values.insert(
        "p".to_owned(),
        BTreeMap::from([("enabled".to_owned(), json!(true))]),
    );
    assert_eq!(
        settings_rows(&manifests, &values, &[], None, &[])[0].rows[0].value,
        json!(true)
    );
    // Stored and wrong-typed: the default stands.
    values.insert(
        "p".to_owned(),
        BTreeMap::from([("enabled".to_owned(), json!("yes"))]),
    );
    assert_eq!(
        settings_rows(&manifests, &values, &[], None, &[])[0].rows[0].value,
        json!(false)
    );
    // Unset: the default.
    values.remove("p");
    assert_eq!(
        settings_rows(&manifests, &values, &[], None, &[])[0].rows[0].value,
        json!(false)
    );
}

#[test]
fn plugins_without_declared_rows_take_no_group() {
    let mut silent = plugin_with_row("quiet", None, "k", SettingKind::Boolean { default: false });
    silent.settings.clear();
    let manifests = vec![
        silent,
        plugin_with_row("loud", None, "k", SettingKind::Boolean { default: false }),
    ];
    let groups = settings_rows(&manifests, &StoreValues::new(), &[], None, &[]);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].id, "loud");
}
