use super::*;
// --- the search model (settings-search SS1) ---

#[test]
fn every_section_hosted_key_is_a_row_findable_by_label_and_key_name() {
    // Assumption 3's searchable set, first leg: every section-hosted
    // key is exactly one row, carrying its label, its live
    // description (the text the row renders), and its file key name
    // as a keyword — so `font_size` and "font size" both find it.
    let config = DropTermConfig::default();
    let rows = search_rows(&config);
    for key in section_keys() {
        let rows_for_key: Vec<&SearchRow> =
            rows.iter().filter(|row| row.key == Some(key)).collect();
        let [row] = rows_for_key.as_slice() else {
            panic!("{key:?} carries {} rows", rows_for_key.len());
        };
        let page_of_key = SettingsPage::ALL
            .iter()
            .copied()
            .find(|page| {
                page_sections(*page)
                    .iter()
                    .any(|section| section.keys().contains(&key))
            })
            .expect("the key's host page");
        assert_eq!(row.page, page_of_key, "{key:?} sits on its host page");
        assert_eq!(row.title, key.label(), "{key:?} carries its label");
        assert_eq!(
            row.description,
            drawer_description(key),
            "{key:?} carries its live description"
        );
        assert!(
            row.keywords.iter().any(|kw| kw == key.key_name()),
            "{key:?} carries its file key name, got {:?}",
            row.keywords
        );
        assert!(
            row_matches(row, key.label()),
            "{key:?} is findable by its label {:?}",
            key.label()
        );
        assert!(
            row_matches(row, key.key_name()),
            "{key:?} is findable by its key name {:?}",
            key.key_name()
        );
    }
}

#[test]
fn dropdown_section_keys_search_under_the_general_page() {
    let rows = search_rows(&DropTermConfig::default());
    for key in Section::Dropdown.keys() {
        let row = rows
            .iter()
            .find(|row| row.key == Some(*key))
            .unwrap_or_else(|| panic!("{key:?} missing from search_rows"));
        assert_eq!(
            row.page,
            SettingsPage::Advanced,
            "{key:?} must search under the General page"
        );
    }
}

#[test]
fn the_keybindings_rows_carry_their_labels_and_ids_and_the_global_row() {
    // Assumption 3's second leg: every built-in binding row is a
    // Keybindings-page row findable by its label and its id, and the
    // Global group's summon row stands among them.
    let config = DropTermConfig::default();
    let rows = search_rows(&config);
    for binding in crate::core::keybinds::binding_rows() {
        let row = rows
            .iter()
            .find(|row| {
                row.page == SettingsPage::Keybindings
                    && row.keywords.iter().any(|kw| kw == binding.id)
            })
            .unwrap_or_else(|| panic!("{} ({}) carries no row", binding.label, binding.id));
        assert_eq!(row.title, binding.label, "{} carries its label", binding.id);
        assert!(
            row_matches(row, binding.label),
            "{} is findable by its label {:?}",
            binding.id,
            binding.label
        );
        assert!(
            row_matches(row, binding.id),
            "{} is findable by its id",
            binding.id
        );
    }
    let global = rows
        .iter()
        .find(|row| row.page == SettingsPage::Keybindings && row.title == "Toggle the overlay")
        .expect("the Global group's row");
    assert!(
        row_matches(global, "toggle the overlay"),
        "the Global row answers its own label"
    );
}

#[test]
fn the_profiles_row_carries_its_keywords() {
    // Assumption 3's third leg: the Profiles page is one row,
    // matched by keyword — profile, shell, command, environment.
    let rows = search_rows(&DropTermConfig::default());
    let profiles: Vec<&SearchRow> = rows
        .iter()
        .filter(|row| row.page == SettingsPage::Profiles)
        .collect();
    let [row] = profiles.as_slice() else {
        panic!("the Profiles page carries {} rows", profiles.len());
    };
    for keyword in ["profile", "shell", "command", "environment"] {
        assert!(
            row.keywords.iter().any(|kw| kw == keyword),
            "the Profiles row lacks the keyword {keyword:?}"
        );
        assert!(
            row_matches(row, keyword),
            "the Profiles row does not answer {keyword:?}"
        );
    }
}

#[test]
fn search_rows_are_in_page_order() {
    // The rows list reads in page order — the filter's pages come
    // out in the same order, and the view appends the command rows
    // behind the built-ins.
    let rows = search_rows(&DropTermConfig::default());
    let order: Vec<usize> = rows
        .iter()
        .map(|row| {
            SettingsPage::ALL
                .iter()
                .position(|page| *page == row.page)
                .expect("a known page")
        })
        .collect();
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(order, sorted, "search_rows are not in page order");
}

#[test]
fn row_matches_is_case_insensitive_and_needs_every_word() {
    // Assumption 2's rule: not fuzzy — every whitespace-separated
    // word of the query must appear in the title, the description,
    // or a keyword, ignoring case. Words may span the fields.
    let row = SearchRow {
        page: SettingsPage::Appearance,
        key: Some(ConfigKey::FontSize),
        title: "Font size".to_string(),
        description: "Point size of the terminal text".to_string(),
        keywords: vec!["font_size".to_string()],
    };
    assert!(row_matches(&row, "font"));
    assert!(row_matches(&row, "FONT"));
    assert!(row_matches(&row, "font size"));
    assert!(row_matches(&row, "point font"), "a word per field matches");
    assert!(row_matches(&row, "font_size"));
    assert!(
        !row_matches(&row, "font theme"),
        "a word nothing carries must reject"
    );
}

#[test]
fn a_blank_query_matches_every_row() {
    // The blank rule: an empty (or whitespace-only) query is true
    // for any row — the view treats blank as no filter, the matcher
    // never filters to nothing on it.
    let row = SearchRow {
        page: SettingsPage::Terminal,
        key: Some(ConfigKey::ScrollbackLines),
        title: "Scrollback lines".to_string(),
        description: "new tabs only".to_string(),
        keywords: vec!["scrollback_lines".to_string()],
    };
    assert!(row_matches(&row, ""));
    assert!(row_matches(&row, "   "));
}

#[test]
fn search_filter_lists_the_matching_pages_in_page_order() {
    // The filter's pages come out in page order whatever order the
    // rows carry.
    let rows = [
        SearchRow {
            page: SettingsPage::Terminal,
            key: None,
            title: "Bell".to_string(),
            description: String::new(),
            keywords: vec!["alpha".to_string()],
        },
        SearchRow {
            page: SettingsPage::Appearance,
            key: None,
            title: "Opacity".to_string(),
            description: String::new(),
            keywords: vec!["alpha".to_string()],
        },
        SearchRow {
            page: SettingsPage::Tabs,
            key: None,
            title: "Quiet".to_string(),
            description: String::new(),
            keywords: Vec::new(),
        },
    ];
    let filter = search_filter(&rows, "alpha", SettingsPage::Tabs);
    assert_eq!(
        filter.pages,
        vec![SettingsPage::Appearance, SettingsPage::Terminal],
        "the pages list is in page order, not row order"
    );
}

#[test]
fn search_filter_shows_the_current_page_while_it_matches_else_the_first_match() {
    // Assumption 4's mid-search selection: the current page stays
    // while it has a match; when it drops out, the first match shows.
    let rows = [
        SearchRow {
            page: SettingsPage::Appearance,
            key: None,
            title: "Opacity".to_string(),
            description: String::new(),
            keywords: vec!["alpha".to_string()],
        },
        SearchRow {
            page: SettingsPage::Terminal,
            key: None,
            title: "Bell".to_string(),
            description: String::new(),
            keywords: vec!["alpha".to_string()],
        },
    ];
    let holding = search_filter(&rows, "alpha", SettingsPage::Terminal);
    assert_eq!(
        holding.show,
        SettingsPage::Terminal,
        "the current page stays while it matches"
    );
    let dropped = search_filter(&rows, "opacity", SettingsPage::Terminal);
    assert_eq!(
        dropped.show,
        SettingsPage::Appearance,
        "the first match shows when the current page drops out"
    );
}

#[test]
fn search_filter_with_no_match_leaves_the_pages_empty_and_the_current_standing() {
    // The empty result: no page lists, and the content pane keeps
    // showing the page that was open.
    let rows = [SearchRow {
        page: SettingsPage::Appearance,
        key: None,
        title: "Opacity".to_string(),
        description: String::new(),
        keywords: Vec::new(),
    }];
    let filter = search_filter(&rows, "nothing carries this", SettingsPage::Keybindings);
    assert!(filter.pages.is_empty(), "no page lists");
    assert_eq!(
        filter.show,
        SettingsPage::Keybindings,
        "the current page stands"
    );
}

#[test]
fn page_after_clear_is_the_picked_page_else_the_origin() {
    // Assumption 4's clearing rule: the page the user picked during
    // the search wins; picking none returns to the origin page.
    assert_eq!(
        page_after_clear(Some(SettingsPage::Terminal), SettingsPage::Appearance),
        SettingsPage::Terminal
    );
    assert_eq!(
        page_after_clear(None, SettingsPage::Appearance),
        SettingsPage::Appearance
    );
}

#[test]
fn command_search_rows_carry_the_name_description_and_id() {
    // The script-command rows the view appends after the built-ins:
    // one row per command on the Keybindings page, matched by its
    // name, its description, and its persisted id.
    let commands = [crate::core::keybinds::CommandRow {
        name: "deploy".to_string(),
        description: "Ship the build".to_string(),
        plugin: Some("ship".to_string()),
        link_args: false,
    }];
    let rows = command_search_rows(&commands);
    assert_eq!(rows.len(), 1, "one row per command");
    let row = &rows[0];
    assert_eq!(row.page, SettingsPage::Keybindings);
    assert_eq!(row.title, "deploy");
    assert_eq!(row.description, "Ship the build");
    assert!(row_matches(row, "ship"), "matched by description word");
    assert!(
        row_matches(row, &commands[0].id()),
        "matched by its persisted id {:?}",
        commands[0].id()
    );
}
