// SPDX-License-Identifier: GPL-3.0-only

//! The terminal context-menu model (moved here by the gpui-chrome
//! spec, framework-free): plain data and pure functions — the row
//! list, labels, and the profile-folder composition. Item picks land
//! in each frontend's `perform_action` path — the same path the
//! keybind map uses — so the menu routes to existing actions rather
//! than re-implementing them; each frontend builds its menu
//! presentation from [`rows`]. Order follows cosmic-term, with
//! `DropTerm`'s Rename Tab clustering after New Tab, and the
//! app-level tail behind the divider: the More folder (the
//! shell-level verbs — hide, the surface toggles, the palette),
//! Settings…, and Quit `DropTerm` last (GNOME HIG puts quit at the
//! end). Right-click opens the menu
//! only in default mode; in mouse-reporting mode it reaches the
//! child process. Plugin-declared rows (context-menu-rows) join the
//! list at each open through [`compose_menu`], above that tail behind a
//! divider of their own; which of them stand is the user's list.
//! A tab's own right-click menu takes plugin rows the same way, through
//! [`compose_tab_menu`] (plugin-tab-menu): the scan's order and the
//! tab's plugin scope, with no list and no condition.

use crate::core::links::LinkHit;
use crate::core::plugins_manifest::{DeclaredMenuRow, DeclaredTabMenuRow, MenuWhen, ScannedPlugin};
use crate::core::profile::{PluginScope, Profile};

/// One rendered row of the context menu: an actionable item, the
/// profiles submenu (only while ≥1 profile exists), the More
/// submenu, or the divider separating the terminal actions from the
/// app-level tail. Cloned, never copied: the link rows carry the
/// site's own link (link-open).
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// The More slot: a submenu of the shell-level verbs the
    /// terminal actions and tab cluster don't cover — hide, the
    /// surface toggles, the palette ([`MORE_ROWS`]). The toggles'
    /// checkmarks read the live state each frontend hands its
    /// presentation ([`MoreState`]).
    MoreFolder,
    /// A horizontal separator.
    Divider,
}

/// A context-menu item. Every static variant routes to an existing
/// terminal action with existing apply handling — the menu
/// introduces no behavior of its own. The two link rows (link-open)
/// carry the site's link to the shell instead: Open link walks the
/// one door every open walks, Copy link address goes to the
/// clipboard. Neither is static; both are composed in for a site
/// that has a link ([`compose_menu`]).
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// Open the link the click landed on: the one door every open
    /// walks, the menu's way in riding the ask.
    OpenLink(LinkHit),
    /// Put the link's address on the clipboard.
    CopyLink(String),
    SelectAll,
    ClearScrollback,
    Settings,
    /// End the event loop through the quit verb the tray's Quit
    /// rides — the session persists first, then the loop ends.
    Quit,
}

/// Every row in display order. The tab cluster leads — New Tab,
/// Rename Tab, Duplicate Tab all act on tabs; the divider opens the
/// app-level tail — More, Settings, and Quit `DropTerm` last (GNOME
/// HIG puts quit at the end).
pub const ROWS: &[Row] = &[
    Row::Item(Item::NewTab),
    Row::Item(Item::RenameTab),
    Row::Item(Item::DuplicateTab),
    Row::Item(Item::Copy),
    Row::Item(Item::Paste),
    Row::Item(Item::SelectAll),
    Row::Item(Item::ClearScrollback),
    Row::Divider,
    Row::MoreFolder,
    Row::Item(Item::Settings),
    Row::Item(Item::Quit),
];

impl Item {
    /// The item's display label.
    pub fn label(&self) -> &'static str {
        match self {
            Item::NewTab => "New Tab",
            Item::RenameTab => "Rename Tab",
            Item::DuplicateTab => "Duplicate Tab",
            Item::Copy => "Copy",
            Item::Paste => "Paste",
            Item::OpenLink(_) => "Open link",
            Item::CopyLink(_) => "Copy link address",
            Item::SelectAll => "Select All",
            Item::ClearScrollback => "Clear Scrollback",
            // The ellipsis (U+2026) marks an item that opens a window,
            // matching cosmic-term's "Settings…" label.
            Item::Settings => "Settings\u{2026}",
            Item::Quit => "Quit DropTerm",
        }
    }
}

/// One row of the More submenu: the shell-level verbs the terminal
/// actions and the tab cluster don't cover. Every variant routes to
/// an existing funnel — the hide button's, the toggles' keybinds',
/// the palette chord's — the menu introduces no behavior of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoreItem {
    /// Put the drop-down away — the hide button's own funnel, the
    /// `Ctrl+Shift+Q` chord's path; the shell keeps running.
    HideDropTerm,
    /// Show or hide the tab strip band — the `Ctrl+Shift+J` row.
    ShowTabBar,
    /// Show or hide the chips (status bar) band — the
    /// `Ctrl+Shift+B` row.
    ShowStatusBar,
    /// Open the command palette — a plain open, no checkmark: the
    /// overlay the row summons dismisses the menu that summoned it.
    ShowCommandPalette,
    /// Stand or remove the right side panel — the rail toggle.
    ShowRightSidePanel,
    /// Stand or remove the left side panel — the left rail toggle.
    ShowLeftSidePanel,
}

/// The More folder's rows in display order: the closing verb leads,
/// the four checkable surface toggles and the palette follow.
pub const MORE_ROWS: &[MoreItem] = &[
    MoreItem::HideDropTerm,
    MoreItem::ShowTabBar,
    MoreItem::ShowStatusBar,
    MoreItem::ShowCommandPalette,
    MoreItem::ShowRightSidePanel,
    MoreItem::ShowLeftSidePanel,
];

impl MoreItem {
    /// The row's display label.
    pub fn label(self) -> &'static str {
        match self {
            MoreItem::HideDropTerm => "Hide DropTerm",
            MoreItem::ShowTabBar => "Show Tab Bar",
            MoreItem::ShowStatusBar => "Show Status Bar",
            MoreItem::ShowCommandPalette => "Show Command Palette",
            MoreItem::ShowRightSidePanel => "Show Right Side Panel",
            MoreItem::ShowLeftSidePanel => "Show Left Side Panel",
        }
    }

    /// The checkmark: on while the row's surface stands. The four
    /// toggles read the live state; Hide and the palette are plain
    /// verbs and never check.
    pub fn is_on(self, state: MoreState) -> bool {
        match self {
            MoreItem::ShowTabBar => state.tab_bar_visible,
            MoreItem::ShowStatusBar => state.status_bar_visible,
            MoreItem::ShowRightSidePanel => state.right_panel_visible,
            MoreItem::ShowLeftSidePanel => state.left_panel_visible,
            MoreItem::HideDropTerm | MoreItem::ShowCommandPalette => false,
        }
    }
}

/// The live toggle states the More folder's checkmarks read, one
/// frontend gathers it at each open ([`MoreItem::is_on`]).
#[expect(
    clippy::struct_excessive_bools,
    reason = "four independent surfaces, not a state machine: each checkmark reads its own flag, exactly the panels.ron/config keys they mirror"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MoreState {
    /// The tab strip band stands (not hidden in `panels.ron`'s
    /// memory).
    pub tab_bar_visible: bool,
    /// The chips band stands.
    pub status_bar_visible: bool,
    /// The right side panel stands (`panel_rail_enabled`).
    pub right_panel_visible: bool,
    /// The left side panel stands (`left_rail_enabled`).
    pub left_panel_visible: bool,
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
                with_profiles.push(row.clone());
                with_profiles.push(Row::SwitchProfileFolder);
            }
            row => with_profiles.push(row.clone()),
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
    /// The link under the clicked cell, or `None` (link-open). The
    /// menu's own field: it stands the two link rows and is the one
    /// value here no handler's ctx carries.
    pub link: Option<LinkHit>,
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

/// One row of a tab's right-click menu as the shell composes it
/// (plugin-tab-menu spec): a plugin's declared `tab-menu` row carrying
/// the id of the plugin that declared it, which the scope filter reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginTabMenuRow {
    /// The plugin that declares the row: its directory name.
    pub plugin: String,
    pub row: DeclaredTabMenuRow,
}

/// Every declared row of one list over the scan, in the scan's order
/// and then each plugin's declaration order, each beside the plugin
/// that declares it: the one flatten [`compose_menu`] and
/// [`compose_tab_menu`] both pass through.
fn declared_rows<'a, D: 'a>(
    manifests: &'a [ScannedPlugin],
    rows: impl Fn(&'a ScannedPlugin) -> &'a [D] + 'a,
) -> impl Iterator<Item = (&'a ScannedPlugin, &'a D)> + 'a {
    manifests
        .iter()
        .flat_map(move |plugin| rows(plugin).iter().map(move |row| (plugin, row)))
}

/// Whether `scope` admits a row of the plugin `plugin`: the one scope
/// filter [`compose_menu`] and [`compose_tab_menu`] both pass through.
fn in_scope(scope: Option<&PluginScope>, plugin: &str) -> bool {
    scope.is_none_or(|scope| scope.allows(Some(plugin)))
}

/// One row of the composed menu: a host row, or a plugin's declared
/// row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEntry {
    Host(Row),
    Plugin(PluginMenuRow),
}

/// The menu one open shows over `site`, and the listed addresses
/// nothing declares: `rows(profiles)` with the two link rows right
/// after Paste when the site has a link (link-open), and the plugin
/// group spliced in before the last divider, or untouched when no
/// plugin row stands. A site without a link is `rows(profiles)`, entry
/// for entry.
/// Under `scope` a plugin the scope refuses contributes no row, while
/// the host rows and the profile folders stand. `undeclared` is read
/// off the whole list either way: a refused row is declared, not
/// missing.
pub fn compose_menu(
    profiles: &[Profile],
    manifests: &[ScannedPlugin],
    order: Option<&[String]>,
    site: &MenuSite,
    scope: Option<&PluginScope>,
) -> (Vec<MenuEntry>, Vec<String>) {
    // Every declared row, in the scan's order. A listed row is looked
    // up among all of them, so one whose `when` does not hold is
    // absent and is never taken for an address nothing declares.
    let declared: Vec<PluginMenuRow> = declared_rows(manifests, |plugin| &plugin.menu)
        .map(|(plugin, row)| PluginMenuRow {
            plugin: plugin.id.clone(),
            row: row.clone(),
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
    let plugin_rows: Vec<PluginMenuRow> = plugin_rows
        .into_iter()
        .filter(|row| in_scope(scope, &row.plugin))
        .collect();
    let mut host: Vec<MenuEntry> = rows(profiles).into_iter().map(MenuEntry::Host).collect();
    // The link rows (link-open): right after Paste, and only for a
    // site that has a link. Each carries the link it acts on, so a
    // pick never looks the cell up again.
    if let Some(hit) = &site.link {
        let after_paste = host
            .iter()
            .position(|entry| matches!(entry, MenuEntry::Host(Row::Item(Item::Paste))))
            .map_or(host.len(), |at| at + 1);
        host.insert(
            after_paste,
            MenuEntry::Host(Row::Item(Item::OpenLink(hit.clone()))),
        );
        host.insert(
            after_paste + 1,
            MenuEntry::Host(Row::Item(Item::CopyLink(hit.url.clone()))),
        );
    }
    if plugin_rows.is_empty() {
        return (host, undeclared);
    }
    // The group goes before the host's last divider, the one before
    // the app-level tail (More, Settings, Quit), behind a divider of
    // its own.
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

/// The plugin rows a tab's right-click menu shows (plugin-tab-menu
/// spec): every declared `tab-menu` row in the scan's order, less the
/// rows of a plugin `scope` refuses. Every row always shows, so no
/// condition is judged here, and no ordering list stands between the
/// scan and this answer.
pub fn compose_tab_menu(
    manifests: &[ScannedPlugin],
    scope: Option<&PluginScope>,
) -> Vec<PluginTabMenuRow> {
    declared_rows(manifests, |plugin| &plugin.tab_menu)
        .map(|(plugin, row)| PluginTabMenuRow {
            plugin: plugin.id.clone(),
            row: row.clone(),
        })
        .filter(|row| in_scope(scope, &row.plugin))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::links::{LinkHit, LinkKind};

    /// A hit as a menu site carries it when the click landed on a
    /// link (link-open).
    fn a_link(url: &str) -> LinkHit {
        LinkHit {
            kind: LinkKind::Tagged,
            url: url.to_owned(),
            text: url.to_owned(),
            path: None,
            line: None,
            col: None,
        }
    }

    fn all_items() -> [Item; 11] {
        [
            Item::NewTab,
            Item::RenameTab,
            Item::DuplicateTab,
            Item::Copy,
            Item::Paste,
            Item::OpenLink(a_link("https://example.org")),
            Item::CopyLink("https://example.org".to_owned()),
            Item::SelectAll,
            Item::ClearScrollback,
            Item::Settings,
            Item::Quit,
        ]
    }

    #[test]
    fn rows_are_tab_cluster_divider_more_settings_quit() {
        // The tab cluster — New Tab, Rename Tab, Duplicate Tab — leads:
        // all three act on tabs, and the clipboard cluster follows.
        // The divider opens the app-level tail: the More folder and
        // Settings share it, Quit DropTerm is the very last row.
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
                Row::MoreFolder,
                Row::Item(Item::Settings),
                Row::Item(Item::Quit),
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

    // --- the More folder ---

    #[test]
    fn the_more_rows_run_hide_tab_bar_status_bar_palette_right_left() {
        // The closing verb leads, the four surface toggles and the
        // palette follow — the folder's display order.
        assert_eq!(
            MORE_ROWS,
            &[
                MoreItem::HideDropTerm,
                MoreItem::ShowTabBar,
                MoreItem::ShowStatusBar,
                MoreItem::ShowCommandPalette,
                MoreItem::ShowRightSidePanel,
                MoreItem::ShowLeftSidePanel,
            ]
        );
    }

    #[test]
    fn every_more_label_is_non_empty_and_unique() {
        for (i, left) in MORE_ROWS.iter().enumerate() {
            assert!(!left.label().is_empty(), "{left:?} has an empty label");
            for right in &MORE_ROWS[i + 1..] {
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
    fn the_four_toggles_check_against_their_surface_and_the_two_verbs_never_do() {
        // All visible: the four toggles read their own surface; Hide
        // and the palette are plain verbs, never checked.
        let all_up = MoreState {
            tab_bar_visible: true,
            status_bar_visible: true,
            right_panel_visible: true,
            left_panel_visible: true,
        };
        for item in MORE_ROWS {
            let expected = !matches!(item, MoreItem::HideDropTerm | MoreItem::ShowCommandPalette);
            assert_eq!(
                item.is_on(all_up),
                expected,
                "{item:?} checks wrong with every surface up"
            );
        }
        // All hidden: no row checks.
        let all_down = MoreState::default();
        for item in MORE_ROWS {
            assert!(!item.is_on(all_down), "{item:?} checks while all down");
        }
        // Each toggle tracks its own surface alone.
        let only_tab_bar = MoreState {
            tab_bar_visible: true,
            ..MoreState::default()
        };
        assert!(MoreItem::ShowTabBar.is_on(only_tab_bar));
        assert!(!MoreItem::ShowStatusBar.is_on(only_tab_bar));
        assert!(!MoreItem::ShowRightSidePanel.is_on(only_tab_bar));
        assert!(!MoreItem::ShowLeftSidePanel.is_on(only_tab_bar));
    }

    #[test]
    fn every_item_appears_in_rows_exactly_once() {
        // The static rows: each of their items once. The two link rows
        // are never static (each carries the site's own link), so the
        // pair is counted over a composed menu, in `link_rows` below.
        for item in all_items() {
            let in_static_rows = !matches!(item, Item::OpenLink(_) | Item::CopyLink(_));
            let occurrences = ROWS
                .iter()
                .filter(|row| matches!(row, Row::Item(standing) if *standing == item))
                .count();
            assert_eq!(
                occurrences,
                usize::from(in_static_rows),
                "{item:?} stands wrong in ROWS"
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

    // --- the link rows (link-open Task 5) ---

    /// The pins the chunk's `just test link_rows` reaches on the
    /// model's side, alone in a module so the filter selects exactly
    /// these.
    mod link_rows {
        use super::*;

        /// The two rows right after Paste, Open link then Copy link
        /// address, each carrying the site's link: with no profile and
        /// with one (the folders change nothing above the pair).
        #[test]
        fn a_site_with_a_link_shows_open_link_and_copy_link_after_paste() {
            let hit = a_link("https://example.org/a");
            let site = MenuSite {
                link: Some(hit.clone()),
                ..MenuSite::default()
            };
            assert_eq!(Item::OpenLink(hit.clone()).label(), "Open link");
            assert_eq!(Item::CopyLink(hit.url.clone()).label(), "Copy link address");
            let (flat, undeclared) = compose_menu(&[], &[], None, &site, None);
            assert!(undeclared.is_empty());
            let mut expected: Vec<MenuEntry> = ROWS
                .iter()
                .map(|row| MenuEntry::Host(row.clone()))
                .collect();
            let paste = expected
                .iter()
                .position(|entry| *entry == MenuEntry::Host(Row::Item(Item::Paste)))
                .expect("Paste stands in the static rows");
            expected.insert(
                paste + 1,
                MenuEntry::Host(Row::Item(Item::OpenLink(hit.clone()))),
            );
            expected.insert(
                paste + 2,
                MenuEntry::Host(Row::Item(Item::CopyLink(hit.url.clone()))),
            );
            assert_eq!(flat, expected, "the pair follows Paste, in order");
            let profiles = [profile("ssh-web")];
            let (foldered, _) = compose_menu(&profiles, &[], None, &site, None);
            let paste = foldered
                .iter()
                .position(|entry| matches!(entry, MenuEntry::Host(Row::Item(Item::Paste))))
                .expect("Paste stands with a profile");
            assert_eq!(foldered.len(), rows(&profiles).len() + 2);
            assert_eq!(
                foldered[paste + 1],
                MenuEntry::Host(Row::Item(Item::OpenLink(hit)))
            );
            assert_eq!(
                foldered[paste + 2],
                MenuEntry::Host(Row::Item(Item::CopyLink(
                    "https://example.org/a".to_owned()
                )))
            );
            assert_eq!(
                foldered[paste + 3],
                MenuEntry::Host(Row::Item(Item::SelectAll))
            );
        }

        /// A site without a link is today's menu, entry for entry: the
        /// site's other values and a configured profile change nothing
        /// for the pair.
        #[test]
        fn a_site_without_a_link_shows_todays_rows() {
            let with_values = MenuSite {
                selection: Some("git status".to_owned()),
                word: Some("status".to_owned()),
                cwd: Some("/tmp/menu".to_owned()),
                ..MenuSite::default()
            };
            for site in [MenuSite::default(), with_values] {
                let (menu, undeclared) = compose_menu(&[], &[], None, &site, None);
                assert!(undeclared.is_empty());
                assert_eq!(
                    menu,
                    rows(&[])
                        .into_iter()
                        .map(MenuEntry::Host)
                        .collect::<Vec<_>>()
                );
            }
            let profiles = [profile("ssh-web")];
            let (menu, _) = compose_menu(&profiles, &[], None, &MenuSite::default(), None);
            assert_eq!(
                menu,
                rows(&profiles)
                    .into_iter()
                    .map(MenuEntry::Host)
                    .collect::<Vec<_>>(),
                "and with a profile"
            );
        }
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
            tab_menu: Vec::new(),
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
                    None,
                );
                assert_eq!(menu, untitled, "for {profiles:?} with {order:?}");
                assert!(undeclared.is_empty(), "for {profiles:?} with {order:?}");
            }
        }
    }

    #[test]
    fn compose_menu_under_a_scope_drops_the_refused_plugins_rows() {
        let ops = || menu_plugin("ops", &[("Build", "build", MenuWhen::Always)]);
        let aaa = || menu_plugin("aaa", &[("Three", "three", MenuWhen::Always)]);
        let profiles = vec![profile("ssh-web")];
        let only = PluginScope::Only(["aaa".to_owned()].into_iter().collect());

        // The scan's order and the user's list alike: only `aaa`'s row
        // stands. A refused row is declared, so it is never reported
        // as an address nothing declares.
        for order in [None, Some(list(&["ops/build", "aaa/three"]))] {
            let (menu, undeclared) = compose_menu(
                &profiles,
                &[ops(), aaa()],
                order.as_deref(),
                &MenuSite::default(),
                Some(&only),
            );
            assert_eq!(
                plugin_rows(&menu),
                [("aaa".to_owned(), "Three".to_owned())],
                "under {order:?}"
            );
            assert!(undeclared.is_empty(), "under {order:?}: {undeclared:?}");
        }
        // The host rows and the profile folders stand as they would
        // with `aaa` alone; `None` composes as today, every row.
        let (alone, _) = compose_menu(&profiles, &[aaa()], None, &MenuSite::default(), None);
        let (scoped, _) = compose_menu(
            &profiles,
            &[ops(), aaa()],
            None,
            &MenuSite::default(),
            Some(&only),
        );
        assert_eq!(scoped, alone);
        let (every, _) = compose_menu(&profiles, &[ops(), aaa()], None, &MenuSite::default(), None);
        assert_eq!(
            plugin_rows(&every),
            [
                ("ops".to_owned(), "Build".to_owned()),
                ("aaa".to_owned(), "Three".to_owned())
            ]
        );
    }

    #[test]
    fn a_plugin_group_stands_above_the_app_tail_behind_its_own_divider() {
        // One row: the host rows up to Clear Scrollback, the group's
        // divider, the row, the host's own divider, then the app-level
        // tail — More, Settings, Quit.
        let ops = menu_plugin("ops", &[("Build", "build", MenuWhen::Always)]);
        let (menu, undeclared) = compose_menu(&[], &[ops], None, &MenuSite::default(), None);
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
                MenuEntry::Host(Row::MoreFolder),
                MenuEntry::Host(Row::Item(Item::Settings)),
                MenuEntry::Host(Row::Item(Item::Quit)),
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
        let (menu, undeclared) = compose_menu(&[], &[zzz, aaa], None, &MenuSite::default(), None);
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
        let (menu, undeclared) = compose_menu(
            &[],
            &[aaa, zzz],
            order.as_deref(),
            &MenuSite::default(),
            None,
        );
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
        let (menu, undeclared) =
            compose_menu(&[], &[aaa], order.as_deref(), &MenuSite::default(), None);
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
        let (menu, undeclared) =
            compose_menu(&[], &[zzz], order.as_deref(), &MenuSite::default(), None);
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
        let (menu, undeclared) = compose_menu(&[], &[ops()], None, &selected(), None);
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            plugin_rows(&menu),
            [
                ("ops".to_owned(), "Build".to_owned()),
                ("ops".to_owned(), "Test".to_owned()),
            ]
        );
        let (menu, undeclared) = compose_menu(&[], &[ops()], None, &worded(), None);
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
        let (menu, undeclared) = compose_menu(&[], &[ops()], order.as_deref(), &selected(), None);
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            plugin_rows(&menu),
            [
                ("ops".to_owned(), "Build".to_owned()),
                ("ops".to_owned(), "Test".to_owned()),
            ]
        );
        let order = Some(list(&["ops/lint"]));
        let (menu, undeclared) = compose_menu(&[], &[ops()], order.as_deref(), &selected(), None);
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
        let (menu, undeclared) = compose_menu(&profiles, &[ops], None, &MenuSite::default(), None);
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
                MenuEntry::Host(Row::MoreFolder),
                MenuEntry::Host(Row::Item(Item::Settings)),
                MenuEntry::Host(Row::Item(Item::Quit)),
            ]
        );
    }

    // --- the tab menu's plugin rows (plugin-tab-menu, PTM-2) ---

    /// A scanned plugin `id` whose tab menu declares `(label, command)`
    /// rows and nothing else; `embedded` marks the binary's own.
    fn tab_menu_plugin(id: &str, embedded: bool, rows: &[(&str, &str)]) -> ScannedPlugin {
        ScannedPlugin {
            tab_menu: rows
                .iter()
                .map(|(label, command)| DeclaredTabMenuRow {
                    label: (*label).to_owned(),
                    command: (*command).to_owned(),
                })
                .collect(),
            embedded,
            ..menu_plugin(id, &[])
        }
    }

    /// The `(plugin, command)` of every row a composed tab menu holds.
    fn tab_menu_addresses(rows: &[PluginTabMenuRow]) -> Vec<(String, String)> {
        rows.iter()
            .map(|row| (row.plugin.clone(), row.row.command.clone()))
            .collect()
    }

    #[test]
    fn compose_tab_menu_with_no_row_anywhere_is_empty() {
        // No plugin at all, and a plugin that declares no tab-menu row:
        // nothing composes, whatever the scope.
        let bare = menu_plugin("bare", &[]);
        for manifests in [vec![], vec![bare]] {
            for scope in [None, Some(PluginScope::Every)] {
                assert!(
                    compose_tab_menu(&manifests, scope.as_ref()).is_empty(),
                    "for {} manifests under {scope:?}",
                    manifests.len()
                );
            }
        }
    }

    #[test]
    fn compose_tab_menu_carries_each_row_whole_with_its_plugin() {
        // A row stands as it was declared, under the id of the plugin
        // that declared it.
        let manifests = [tab_menu_plugin("ops", false, &[("Build", "build")])];
        assert_eq!(
            compose_tab_menu(&manifests, None),
            vec![PluginTabMenuRow {
                plugin: "ops".to_owned(),
                row: DeclaredTabMenuRow {
                    label: "Build".to_owned(),
                    command: "build".to_owned(),
                },
            }]
        );
    }

    #[test]
    fn compose_tab_menu_follows_the_scan_order_with_the_embedded_plugin_first() {
        // The scan puts an embedded plugin before every dir plugin, and
        // the composition keeps the scan's order and each plugin's
        // declaration order, whatever the ids and the labels sort by.
        let manifests = [
            tab_menu_plugin("core-pins", true, &[("Pin or unpin", "pin-this")]),
            tab_menu_plugin("zzz", false, &[("Search", "search")]),
            tab_menu_plugin("aaa", false, &[("Zed", "zed"), ("Abc", "abc")]),
        ];
        assert_eq!(
            tab_menu_addresses(&compose_tab_menu(&manifests, None)),
            [
                ("core-pins".to_owned(), "pin-this".to_owned()),
                ("zzz".to_owned(), "search".to_owned()),
                ("aaa".to_owned(), "zed".to_owned()),
                ("aaa".to_owned(), "abc".to_owned()),
            ]
        );
    }

    #[test]
    fn compose_tab_menu_under_a_scope_drops_the_refused_plugins_rows() {
        // `Only` refuses an unlisted plugin's rows; `Every` and an
        // absent scope admit all.
        let manifests = [
            tab_menu_plugin("ops", false, &[("Build", "build")]),
            tab_menu_plugin("aaa", false, &[("Three", "three")]),
        ];
        let only = PluginScope::Only(["aaa".to_owned()].into_iter().collect());
        assert_eq!(
            tab_menu_addresses(&compose_tab_menu(&manifests, Some(&only))),
            [("aaa".to_owned(), "three".to_owned())]
        );
        let every = [
            ("ops".to_owned(), "build".to_owned()),
            ("aaa".to_owned(), "three".to_owned()),
        ];
        assert_eq!(
            tab_menu_addresses(&compose_tab_menu(&manifests, Some(&PluginScope::Every))),
            every
        );
        assert_eq!(
            tab_menu_addresses(&compose_tab_menu(&manifests, None)),
            every
        );
    }
}
