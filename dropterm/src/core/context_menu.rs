// SPDX-License-Identifier: GPL-3.0-only

//! The terminal context-menu model (moved here by the gpui-chrome
//! spec, framework-free): plain data and pure functions — the row
//! list, labels, and the profile-folder composition. Item picks land
//! in each frontend's `perform_action` path — the same path the
//! keybind map uses — so the menu routes to existing actions rather
//! than re-implementing them; each frontend builds its menu
//! presentation from [`rows`]. Order follows cosmic-term, with
//! `DropTerm`'s Rename Tab clustering after New Tab, and Settings…
//! last behind the divider (GNOME HIG). Right-click opens the menu
//! only in default mode; in mouse-reporting mode it reaches the
//! child process. Plugin-declared rows (context-menu-rows) join the
//! list at each open through [`compose_menu`], above Settings… behind a
//! divider of their own; which of them stand is the user's list.

use crate::core::plugins_manifest::{DeclaredMenuRow, MenuWhen, ScannedPlugin};
use crate::core::profile::Profile;

/// One rendered row of the context menu: an actionable item, the
/// profiles submenu (only while ≥1 profile exists), or the divider
/// separating the terminal actions from Settings….
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// A clickable item, rendered with its keybind as a hint.
    Item(Item),
    /// The New Tab slot while ≥1 profile exists: a submenu whose
    /// first child is the plain New Tab, followed by one row per
    /// profile in config order (ruling 2 — zero profiles keep
    /// today's flat menu).
    ProfilesFolder,
    /// The Switch Profile slot while ≥1 profile exists: a submenu of
    /// one row per profile in config order, each respawning the
    /// active tab under that profile. Rides the same non-empty
    /// ruling as the New Tab slot (zero profiles keep today's flat
    /// menu) and slots in after `DuplicateTab` — it acts on the active
    /// tab like the tab cluster it joins.
    SwitchProfileFolder,
    /// A horizontal separator.
    Divider,
}

/// A context-menu item. Every variant routes to an existing
/// terminal action with existing apply handling — the menu
/// introduces no behavior of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    NewTab,
    /// Start an inline rename of the active tab — the menu's twin of
    /// the `Ctrl+Shift+R` bind, down to the shared `start_rename`
    /// path and the below-two-tabs no-op.
    RenameTab,
    /// Duplicate the active tab — the menu's twin of the
    /// `Ctrl+Shift+D` bind: the same fresh-shell-in-its-cwd spawn,
    /// after-active landing, and rename-pin carry-over, all inherited
    /// from the shared `open_duplicate_tab` path.
    DuplicateTab,
    Copy,
    Paste,
    SelectAll,
    ClearScrollback,
    Settings,
}

/// Every row in display order. The tab cluster leads — New Tab,
/// Rename Tab, Duplicate Tab all act on tabs; Settings is last, behind
/// the divider — cosmic-term's composition, matching the GNOME HIG
/// "standard items at the end" placement.
pub const ROWS: &[Row] = &[
    Row::Item(Item::NewTab),
    Row::Item(Item::RenameTab),
    Row::Item(Item::DuplicateTab),
    Row::Item(Item::Copy),
    Row::Item(Item::Paste),
    Row::Item(Item::SelectAll),
    Row::Item(Item::ClearScrollback),
    Row::Divider,
    Row::Item(Item::Settings),
];

impl Item {
    /// The item's display label.
    pub fn label(self) -> &'static str {
        match self {
            Item::NewTab => "New Tab",
            Item::RenameTab => "Rename Tab",
            Item::DuplicateTab => "Duplicate Tab",
            Item::Copy => "Copy",
            Item::Paste => "Paste",
            Item::SelectAll => "Select All",
            Item::ClearScrollback => "Clear Scrollback",
            // The ellipsis (U+2026) marks an item that opens a window,
            // matching cosmic-term's "Settings…" label.
            Item::Settings => "Settings\u{2026}",
        }
    }
}

/// The rows for the current profile list: exactly [`ROWS`] when no
/// profile is configured — today's byte-identical flat menu, the
/// empty-list pin — else the New Tab slot becomes the submenu slot
/// (ruling 2).
pub fn rows(profiles: &[Profile]) -> Vec<Row> {
    if profiles.is_empty() {
        return ROWS.to_vec();
    }
    let mut with_profiles = Vec::with_capacity(ROWS.len() + 1);
    for row in ROWS {
        match row {
            Row::Item(Item::NewTab) => with_profiles.push(Row::ProfilesFolder),
            // The switch folder slots in after DuplicateTab, before
            // the clipboard cluster begins at Copy.
            Row::Item(Item::DuplicateTab) => {
                with_profiles.push(*row);
                with_profiles.push(Row::SwitchProfileFolder);
            }
            row => with_profiles.push(*row),
        }
    }
    with_profiles
}

/// What a menu run's handler learns about the click that opened the
/// menu (context-menu-rows spec): the three ctx keys a menu run adds.
/// Read once, when the Kit asks for the menu, and frozen into the pick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuSite {
    /// The selected text, or `None`.
    pub selection: Option<String>,
    /// The word under the clicked cell, or `None`.
    pub word: Option<String>,
    /// The pane's working directory as the engine reports it, or `None`.
    pub cwd: Option<String>,
}

impl MenuSite {
    /// Whether a row that shows on `condition` stands at this site.
    pub fn shows(&self, condition: MenuWhen) -> bool {
        match condition {
            MenuWhen::Always => true,
            MenuWhen::Selection => self.selection.is_some(),
            MenuWhen::Word => self.word.is_some(),
        }
    }
}

/// The word at a cell: the run of non-blank characters around column
/// `col` of display row `row`, on that row alone. `None` on a blank
/// cell, past the row's text, or past the screen.
pub fn word_at(rows: &[String], col: usize, row: usize) -> Option<String> {
    // The rows are the child's output, so every index takes its
    // checked form.
    let cells: Vec<char> = rows.get(row)?.chars().collect();
    let cell = *cells.get(col)?;
    if cell.is_whitespace() {
        return None;
    }
    let before = cells.get(..col)?;
    let after = cells.get(col + 1..)?;
    let start = before
        .iter()
        .rposition(|ch| ch.is_whitespace())
        .map_or(0, |blank| blank + 1);
    let end = after
        .iter()
        .position(|ch| ch.is_whitespace())
        .map_or(cells.len(), |blank| col + 1 + blank);
    Some(cells.get(start..end)?.iter().collect())
}

/// One row of the composed menu: a plugin's declared row carrying its
/// plugin id, the first half of its address (`plugin-id/command-id`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginMenuRow {
    /// The plugin that declares the row: its directory name.
    pub plugin: String,
    pub row: DeclaredMenuRow,
}

impl PluginMenuRow {
    /// How the user's `context_menu_rows` list names this row.
    pub fn address(&self) -> String {
        format!("{}/{}", self.plugin, self.row.command)
    }
}

/// One row of the composed menu: a host row, or a plugin's declared
/// row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEntry {
    Host(Row),
    Plugin(PluginMenuRow),
}

/// The menu one open shows over `site`, and the listed addresses
/// nothing declares: `rows(profiles)` with the plugin group spliced in
/// before the last divider, or untouched when no plugin row stands.
pub fn compose_menu(
    profiles: &[Profile],
    manifests: &[ScannedPlugin],
    order: Option<&[String]>,
    site: &MenuSite,
) -> (Vec<MenuEntry>, Vec<String>) {
    // Every declared row, in the scan's order. A listed row is looked
    // up among all of them, so one whose `when` does not hold is
    // absent and is never taken for an address nothing declares.
    let declared: Vec<PluginMenuRow> = manifests
        .iter()
        .flat_map(|plugin| {
            plugin.menu.iter().map(move |row| PluginMenuRow {
                plugin: plugin.id.clone(),
                row: row.clone(),
            })
        })
        .collect();
    let mut plugin_rows: Vec<PluginMenuRow> = Vec::new();
    let mut undeclared: Vec<String> = Vec::new();
    match order {
        None => plugin_rows.extend(
            declared
                .into_iter()
                .filter(|row| site.shows(row.row.condition)),
        ),
        Some(list) => {
            let mut seen: Vec<&String> = Vec::new();
            for address in list {
                if seen.contains(&address) {
                    continue;
                }
                seen.push(address);
                match declared.iter().find(|row| row.address() == *address) {
                    Some(row) if site.shows(row.row.condition) => plugin_rows.push(row.clone()),
                    Some(_) => {}
                    None => undeclared.push(address.clone()),
                }
            }
        }
    }
    let host: Vec<MenuEntry> = rows(profiles).into_iter().map(MenuEntry::Host).collect();
    if plugin_rows.is_empty() {
        return (host, undeclared);
    }
    // The group goes before the host's last divider, the one before
    // Settings, behind a divider of its own.
    let at = host
        .iter()
        .rposition(|entry| *entry == MenuEntry::Host(Row::Divider))
        .unwrap_or(host.len());
    let mut menu = host;
    let tail = menu.split_off(at);
    menu.push(MenuEntry::Host(Row::Divider));
    menu.extend(plugin_rows.into_iter().map(MenuEntry::Plugin));
    menu.extend(tail);
    (menu, undeclared)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_items() -> [Item; 8] {
        [
            Item::NewTab,
            Item::RenameTab,
            Item::DuplicateTab,
            Item::Copy,
            Item::Paste,
            Item::SelectAll,
            Item::ClearScrollback,
            Item::Settings,
        ]
    }

    #[test]
    fn rows_are_new_tab_rename_tab_duplicate_tab_copy_paste_select_all_clear_scrollback_divider_settings()
     {
        // The tab cluster — New Tab, Rename Tab, Duplicate Tab — leads:
        // all three act on tabs, and the clipboard cluster follows.
        assert_eq!(
            ROWS,
            &[
                Row::Item(Item::NewTab),
                Row::Item(Item::RenameTab),
                Row::Item(Item::DuplicateTab),
                Row::Item(Item::Copy),
                Row::Item(Item::Paste),
                Row::Item(Item::SelectAll),
                Row::Item(Item::ClearScrollback),
                Row::Divider,
                Row::Item(Item::Settings),
            ]
        );
    }

    #[test]
    fn every_label_is_non_empty() {
        for item in all_items() {
            assert!(!item.label().is_empty(), "{item:?} has an empty label");
        }
    }

    #[test]
    fn labels_are_unique() {
        let items = all_items();
        for (i, left) in items.iter().enumerate() {
            for right in &items[i + 1..] {
                assert_ne!(
                    left.label(),
                    right.label(),
                    "{left:?} and {right:?} share the label {:?}",
                    left.label()
                );
            }
        }
    }

    #[test]
    fn settings_label_ends_with_an_ellipsis() {
        assert!(
            Item::Settings.label().ends_with('\u{2026}'),
            "the Settings label must end with U+2026, got {:?}",
            Item::Settings.label()
        );
    }

    #[test]
    fn every_item_appears_in_rows_exactly_once() {
        for item in all_items() {
            let occurrences = ROWS.iter().filter(|row| **row == Row::Item(item)).count();
            assert_eq!(
                occurrences, 1,
                "{item:?} missing from or duplicated in ROWS"
            );
        }
    }

    // --- the profiles submenu (ruling 2) ---

    fn profile(name: &str) -> Profile {
        Profile {
            name: name.to_owned(),
            command: format!("run {name}"),
            cwd: None,
            color_scheme: None,
            env: None,
            font_size: None,
            scrollback_lines: None,
            input_mode: None,
        }
    }

    #[test]
    fn rows_with_no_profiles_is_exactly_the_static_rows() {
        // The empty-list pin: zero profiles render today's menu,
        // byte-identical — ruling 2's flat half.
        assert_eq!(rows(&[]), ROWS.to_vec());
    }

    #[test]
    fn rows_with_profiles_swap_the_new_tab_slot_for_the_submenu() {
        // One row beyond the static list: the New Tab slot swaps for
        // the submenu and the Switch Profile folder adds its own —
        // the placement test below pins the full sequence.
        let profiles = [profile("ssh-web")];
        let with_profiles = rows(&profiles);
        assert_eq!(with_profiles.len(), ROWS.len() + 1);
        assert_eq!(with_profiles[0], Row::ProfilesFolder);
        assert_eq!(with_profiles[1], Row::Item(Item::RenameTab));
        assert_eq!(with_profiles[2], Row::Item(Item::DuplicateTab));
    }

    #[test]
    fn rows_with_profiles_keep_the_tab_cluster_right_after_the_folder() {
        // The folder replaces only the New Tab slot: Rename Tab stays
        // the second row and Duplicate Tab the third, immediately
        // after the submenu.
        let profiles = [profile("ssh-web"), profile("htop")];
        let with_profiles = rows(&profiles);
        assert_eq!(with_profiles[1], Row::Item(Item::RenameTab));
        assert_eq!(with_profiles[2], Row::Item(Item::DuplicateTab));
    }

    #[test]
    fn rows_with_profiles_gain_the_switch_folder_after_duplicate_tab() {
        // Ruling 1: the Switch Profile folder slots in after
        // DuplicateTab — it acts on the active tab like the cluster
        // it joins — and before Copy; the pin is the full sequence,
        // not just the neighbors.
        let profiles = [profile("ssh-web")];
        let with = rows(&profiles);
        assert_eq!(with.len(), ROWS.len() + 1, "the switch folder adds one row");
        let duplicate = with
            .iter()
            .position(|row| *row == Row::Item(Item::DuplicateTab))
            .expect("Duplicate Tab stays in the list");
        assert_eq!(with[duplicate + 1], Row::SwitchProfileFolder);
        assert_eq!(with[duplicate + 2], Row::Item(Item::Copy));
        let mut expected = ROWS.to_vec();
        expected[0] = Row::ProfilesFolder;
        expected.insert(3, Row::SwitchProfileFolder);
        assert_eq!(with, expected);
    }

    // --- plugin rows: the site, the word rule, the composition
    // (context-menu-rows, CM2) ---

    use crate::core::plugins_manifest::Activation;

    /// A scanned plugin `id` whose menu declares `(label, command,
    /// when)` rows and nothing else.
    fn menu_plugin(id: &str, rows: &[(&str, &str, MenuWhen)]) -> ScannedPlugin {
        ScannedPlugin {
            id: id.to_owned(),
            display_name: None,
            has_script: true,
            has_manifest: true,
            activation: Activation::Lazy,
            commands: Vec::new(),
            settings: Vec::new(),
            styles: Vec::new(),
            profiles: Vec::new(),
            bands: Vec::new(),
            panels: Vec::new(),
            menu: rows
                .iter()
                .map(|(label, command, condition)| DeclaredMenuRow {
                    label: (*label).to_owned(),
                    command: (*command).to_owned(),
                    condition: *condition,
                })
                .collect(),
            permissions: Vec::new(),
            embedded: false,
        }
    }

    /// The host rows, as menu entries.
    fn host(rows: Vec<Row>) -> Vec<MenuEntry> {
        rows.into_iter().map(MenuEntry::Host).collect()
    }

    /// One plugin row of a composed menu, as `(plugin, label)`.
    fn plugin_row(entry: &MenuEntry) -> (String, String) {
        let MenuEntry::Plugin(row) = entry else {
            panic!("a plugin row, got {entry:?}")
        };
        (row.plugin.clone(), row.row.label.clone())
    }

    /// Every plugin row of a composed menu, as `(plugin, label)`.
    fn plugin_rows(menu: &[MenuEntry]) -> Vec<(String, String)> {
        menu.iter()
            .filter(|entry| matches!(entry, MenuEntry::Plugin(_)))
            .map(plugin_row)
            .collect()
    }

    /// A list of addresses.
    fn list(addresses: &[&str]) -> Vec<String> {
        addresses
            .iter()
            .map(|address| (*address).to_owned())
            .collect()
    }

    /// `ops` declares one row per `when` word: `build` always, `test`
    /// with a selection, `lint` with a word.
    fn ops() -> ScannedPlugin {
        menu_plugin(
            "ops",
            &[
                ("Build", "build", MenuWhen::Always),
                ("Test", "test", MenuWhen::Selection),
                ("Lint", "lint", MenuWhen::Word),
            ],
        )
    }

    /// A site carrying a selection and nothing else.
    fn selected() -> MenuSite {
        MenuSite {
            selection: Some("git".to_owned()),
            ..MenuSite::default()
        }
    }

    /// A site carrying a word and nothing else.
    fn worded() -> MenuSite {
        MenuSite {
            word: Some("git".to_owned()),
            ..MenuSite::default()
        }
    }

    #[test]
    fn a_word_is_the_run_of_non_blank_characters_around_the_cell() {
        let screen = [
            "git status".to_owned(),
            "a.b foo/bar".to_owned(),
            "cd\t/tmp/a b".to_owned(),
            "héllo".to_owned(),
        ];
        // The row's first word, from its first cell and from its last.
        assert_eq!(word_at(&screen, 0, 0).as_deref(), Some("git"));
        assert_eq!(word_at(&screen, 2, 0).as_deref(), Some("git"));
        // The row's last word, from its first cell and from its last.
        assert_eq!(word_at(&screen, 4, 0).as_deref(), Some("status"));
        assert_eq!(word_at(&screen, 9, 0).as_deref(), Some("status"));
        // Punctuation stays inside a word.
        assert_eq!(word_at(&screen, 1, 1).as_deref(), Some("a.b"));
        assert_eq!(word_at(&screen, 6, 1).as_deref(), Some("foo/bar"));
        assert_eq!(word_at(&screen, 7, 1).as_deref(), Some("foo/bar"));
        // A tab and a space are both separators.
        assert_eq!(word_at(&screen, 1, 2).as_deref(), Some("cd"));
        assert_eq!(word_at(&screen, 3, 2).as_deref(), Some("/tmp/a"));
        assert_eq!(word_at(&screen, 10, 2).as_deref(), Some("b"));
        // A word never spans rows.
        let two = ["ab".to_owned(), "cd".to_owned()];
        assert_eq!(word_at(&two, 1, 0).as_deref(), Some("ab"));
        assert_eq!(word_at(&two, 0, 1).as_deref(), Some("cd"));
        // The column counts characters, one per cell, not bytes.
        assert_eq!(word_at(&screen, 1, 3).as_deref(), Some("héllo"));
        assert_eq!(word_at(&screen, 3, 3).as_deref(), Some("héllo"));
    }

    #[test]
    fn a_blank_cell_or_a_column_past_the_row_has_no_word() {
        let screen = ["git status".to_owned(), String::new(), "a\tb".to_owned()];
        assert_eq!(word_at(&screen, 3, 0), None, "the space between the words");
        assert_eq!(word_at(&screen, 10, 0), None, "a column at the row's end");
        assert_eq!(
            word_at(&screen, 500, 0),
            None,
            "a column past the row's text"
        );
        assert_eq!(word_at(&screen, 0, 1), None, "an empty row");
        assert_eq!(word_at(&screen, 0, 7), None, "a row past the screen");
        assert_eq!(word_at(&screen, 1, 2), None, "a tab cell");
    }

    #[test]
    fn each_when_word_holds_only_with_its_key() {
        let none = MenuSite::default();
        assert!(none.shows(MenuWhen::Always));
        assert!(!none.shows(MenuWhen::Selection));
        assert!(!none.shows(MenuWhen::Word));
        assert!(selected().shows(MenuWhen::Selection));
        assert!(!selected().shows(MenuWhen::Word));
        assert!(worded().shows(MenuWhen::Word));
        assert!(!worded().shows(MenuWhen::Selection));
        // The `cwd` is a ctx key alone: it holds no `when` word.
        let cwd = MenuSite {
            cwd: Some("/tmp".to_owned()),
            ..MenuSite::default()
        };
        assert!(!cwd.shows(MenuWhen::Selection) && !cwd.shows(MenuWhen::Word));
    }

    #[test]
    fn no_plugin_row_leaves_the_menu_untouched() {
        // With and without profiles, the menu is `rows(profiles)`
        // itself: no divider, no row, nothing reported.
        for profiles in [vec![], vec![profile("ssh-web")]] {
            let bare = menu_plugin("bare", &[]);
            let withheld = menu_plugin("withheld", &[("Test", "test", MenuWhen::Selection)]);
            let loud = menu_plugin("loud", &[("Build", "build", MenuWhen::Always)]);
            let untitled = host(rows(&profiles));
            for (manifests, order) in [
                (vec![], None),
                (vec![bare], None),
                (vec![withheld], None),
                (vec![loud], Some(list(&[]))),
            ] {
                let (menu, undeclared) = compose_menu(
                    &profiles,
                    &manifests,
                    order.as_deref(),
                    &MenuSite::default(),
                );
                assert_eq!(menu, untitled, "for {profiles:?} with {order:?}");
                assert!(undeclared.is_empty(), "for {profiles:?} with {order:?}");
            }
        }
    }

    #[test]
    fn a_plugin_group_stands_above_settings_behind_its_own_divider() {
        // One row: the host rows up to Clear Scrollback, the group's
        // divider, the row, the host's own divider, Settings.
        let ops = menu_plugin("ops", &[("Build", "build", MenuWhen::Always)]);
        let (menu, undeclared) = compose_menu(&[], &[ops], None, &MenuSite::default());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            menu,
            vec![
                MenuEntry::Host(Row::Item(Item::NewTab)),
                MenuEntry::Host(Row::Item(Item::RenameTab)),
                MenuEntry::Host(Row::Item(Item::DuplicateTab)),
                MenuEntry::Host(Row::Item(Item::Copy)),
                MenuEntry::Host(Row::Item(Item::Paste)),
                MenuEntry::Host(Row::Item(Item::SelectAll)),
                MenuEntry::Host(Row::Item(Item::ClearScrollback)),
                MenuEntry::Host(Row::Divider),
                MenuEntry::Plugin(PluginMenuRow {
                    plugin: "ops".to_owned(),
                    row: DeclaredMenuRow {
                        label: "Build".to_owned(),
                        command: "build".to_owned(),
                        condition: MenuWhen::Always,
                    },
                }),
                MenuEntry::Host(Row::Divider),
                MenuEntry::Host(Row::Item(Item::Settings)),
            ]
        );
    }

    #[test]
    fn an_unset_list_shows_plugin_order_then_declaration_order() {
        // The scan's own order is followed as given, never sorted.
        let zzz = menu_plugin(
            "zzz",
            &[
                ("One", "one", MenuWhen::Always),
                ("Two", "two", MenuWhen::Always),
            ],
        );
        let aaa = menu_plugin("aaa", &[("Three", "three", MenuWhen::Always)]);
        let (menu, undeclared) = compose_menu(&[], &[zzz, aaa], None, &MenuSite::default());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            plugin_rows(&menu),
            [
                ("zzz".to_owned(), "One".to_owned()),
                ("zzz".to_owned(), "Two".to_owned()),
                ("aaa".to_owned(), "Three".to_owned()),
            ]
        );
    }

    #[test]
    fn a_set_list_is_followed_exactly_across_plugins() {
        // Listed rows in the list's order, across two plugins; a row
        // the list leaves out is absent, whatever its `when`.
        let aaa = menu_plugin(
            "aaa",
            &[
                ("One", "one", MenuWhen::Always),
                ("Two", "two", MenuWhen::Always),
            ],
        );
        let zzz = menu_plugin("zzz", &[("Three", "three", MenuWhen::Always)]);
        let order = Some(list(&["zzz/three", "aaa/one"]));
        let (menu, undeclared) =
            compose_menu(&[], &[aaa, zzz], order.as_deref(), &MenuSite::default());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            plugin_rows(&menu),
            [
                ("zzz".to_owned(), "Three".to_owned()),
                ("aaa".to_owned(), "One".to_owned()),
            ]
        );
    }

    #[test]
    fn a_listed_undeclared_address_is_reported_and_lays_nothing() {
        // Each undeclared address once, in list order, and no row for
        // any of them.
        let aaa = menu_plugin("aaa", &[("One", "one", MenuWhen::Always)]);
        let order = Some(list(&["aaa/one", "ghost/x", "ghost/x", "aaa/missing"]));
        let (menu, undeclared) = compose_menu(&[], &[aaa], order.as_deref(), &MenuSite::default());
        assert_eq!(plugin_rows(&menu), [("aaa".to_owned(), "One".to_owned())]);
        assert_eq!(undeclared, ["ghost/x".to_owned(), "aaa/missing".to_owned()]);
    }

    #[test]
    fn a_repeated_address_keeps_its_first_place() {
        let zzz = menu_plugin(
            "zzz",
            &[
                ("One", "one", MenuWhen::Always),
                ("Two", "two", MenuWhen::Always),
            ],
        );
        let order = Some(list(&["zzz/two", "zzz/one", "zzz/two"]));
        let (menu, undeclared) = compose_menu(&[], &[zzz], order.as_deref(), &MenuSite::default());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            plugin_rows(&menu),
            [
                ("zzz".to_owned(), "Two".to_owned()),
                ("zzz".to_owned(), "One".to_owned()),
            ]
        );
    }

    #[test]
    fn a_when_row_that_does_not_hold_is_absent_and_not_reported() {
        // Unset: the rows whose `when` holds at the site, and only
        // those.
        let (menu, undeclared) = compose_menu(&[], &[ops()], None, &selected());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            plugin_rows(&menu),
            [
                ("ops".to_owned(), "Build".to_owned()),
                ("ops".to_owned(), "Test".to_owned()),
            ]
        );
        let (menu, undeclared) = compose_menu(&[], &[ops()], None, &worded());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            plugin_rows(&menu),
            [
                ("ops".to_owned(), "Build".to_owned()),
                ("ops".to_owned(), "Lint".to_owned()),
            ]
        );
        // Set: a listed row whose `when` does not hold is absent, and
        // its address is not one "nothing declares".
        let order = Some(list(&["ops/build", "ops/test", "ops/lint"]));
        let (menu, undeclared) = compose_menu(&[], &[ops()], order.as_deref(), &selected());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            plugin_rows(&menu),
            [
                ("ops".to_owned(), "Build".to_owned()),
                ("ops".to_owned(), "Test".to_owned()),
            ]
        );
        let order = Some(list(&["ops/lint"]));
        let (menu, undeclared) = compose_menu(&[], &[ops()], order.as_deref(), &selected());
        assert!(plugin_rows(&menu).is_empty(), "{menu:?}");
        assert!(undeclared.is_empty(), "{undeclared:?}");
    }

    #[test]
    fn the_profile_folders_stay_around_the_plugin_group() {
        // The group is spliced before the host's last divider and
        // nowhere else: the New Tab folder leads, the Switch Profile
        // folder keeps its seat after Duplicate Tab.
        let profiles = [profile("ssh-web")];
        let ops = menu_plugin("ops", &[("Build", "build", MenuWhen::Always)]);
        let (menu, undeclared) = compose_menu(&profiles, &[ops], None, &MenuSite::default());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            menu,
            vec![
                MenuEntry::Host(Row::ProfilesFolder),
                MenuEntry::Host(Row::Item(Item::RenameTab)),
                MenuEntry::Host(Row::Item(Item::DuplicateTab)),
                MenuEntry::Host(Row::SwitchProfileFolder),
                MenuEntry::Host(Row::Item(Item::Copy)),
                MenuEntry::Host(Row::Item(Item::Paste)),
                MenuEntry::Host(Row::Item(Item::SelectAll)),
                MenuEntry::Host(Row::Item(Item::ClearScrollback)),
                MenuEntry::Host(Row::Divider),
                MenuEntry::Plugin(PluginMenuRow {
                    plugin: "ops".to_owned(),
                    row: DeclaredMenuRow {
                        label: "Build".to_owned(),
                        command: "build".to_owned(),
                        condition: MenuWhen::Always,
                    },
                }),
                MenuEntry::Host(Row::Divider),
                MenuEntry::Host(Row::Item(Item::Settings)),
            ]
        );
    }
}
