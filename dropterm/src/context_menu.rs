// SPDX-License-Identifier: GPL-3.0-only

//! The terminal context menu on GPUI (gpui-chrome Task 1, py-5
//! landing the profile folders): core's
//! [`dropterm::core::context_menu`] model presented through the Kit's
//! popover path — the same C2b-proven route the per-tab menu rides —
//! with every pick landing in the path its keybind uses: the pane's
//! four actions through the pane's own action entry (the keybind
//! funnel), the tab and settings verbs through the shell calls the
//! tab menu's rows already use. The profile folders (py-5) ride the
//! Kit's submenu item: the New Tab slot becomes a submenu — plain New
//! Tab first, then one row per profile in config order — exactly
//! while ≥1 profile exists, core's own flat-otherwise ruling. The
//! More folder presents the shell-level verbs the same way, its four
//! toggles carrying a checkmark from the live state the shell reads
//! at each open. Plugin
//! rows (context-menu-rows) join the composed list at each open: always
//! enabled, each carrying the site it was composed over into its pick.
//! The two link rows (link-open) stand right after Paste when the
//! site has a link, and both route to the shell: Open link through the
//! one door every open walks, Copy link address to the clipboard.

pub(crate) use dropterm::core::context_menu::{Item, MoreItem};
use dropterm::core::context_menu::{MORE_ROWS, MenuEntry, MenuSite, MoreState, PluginMenuRow, Row};
use dropterm::core::profile::Profile;
use gpui_component::menu::{PopupMenu, PopupMenuItem};

use crate::terminal::input::TermAction;

/// The shell verb a pick routes to — one per shell call the tab
/// menu's rows and the gear already make, plus the two the link rows
/// make (link-open). Not `Copy`: each link verb carries its link, or
/// its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShellPick {
    NewTab,
    RenameTab,
    DuplicateTab,
    Settings,
    /// End the event loop — the tray Quit's verb, queued for the
    /// tick's dispatch (the session persists first).
    Quit,
    /// Open the link through the one door every open walks, the
    /// menu's way in.
    OpenLink(dropterm::core::links::LinkHit),
    /// Put the link's address on the clipboard.
    CopyLink(String),
}

/// Where a menu item's pick lands: the pane's action path (the same
/// `perform_action` the keybind map drives) or a shell call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PickRoute {
    /// The pane's own action — the keybind funnel.
    Pane(TermAction),
    /// A shell-level verb, the tab menu's route.
    Shell(ShellPick),
}

/// The item→path mapping: the GPUI twin of the libcosmic front's
/// `action(Item)` — each frontend maps core's items onto the actions
/// its own paths carry. The two link rows (link-open) both land in
/// the shell, with what they carry.
pub(crate) fn route(item: Item) -> PickRoute {
    match item {
        Item::NewTab => PickRoute::Shell(ShellPick::NewTab),
        Item::RenameTab => PickRoute::Shell(ShellPick::RenameTab),
        Item::DuplicateTab => PickRoute::Shell(ShellPick::DuplicateTab),
        Item::Copy => PickRoute::Pane(TermAction::Copy),
        Item::Paste => PickRoute::Pane(TermAction::Paste),
        Item::OpenLink(hit) => PickRoute::Shell(ShellPick::OpenLink(hit)),
        Item::CopyLink(url) => PickRoute::Shell(ShellPick::CopyLink(url)),
        Item::SelectAll => PickRoute::Pane(TermAction::SelectAll),
        Item::ClearScrollback => PickRoute::Pane(TermAction::ClearScrollback),
        Item::Settings => PickRoute::Shell(ShellPick::Settings),
        Item::Quit => PickRoute::Shell(ShellPick::Quit),
    }
}

/// A plugin row's pick (context-menu-rows): the row's address and the
/// site the open read, frozen into the pick so output that scrolls
/// between the open and the pick changes nothing.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct CommandPick {
    pub(crate) plugin: String,
    pub(crate) command: String,
    pub(crate) site: MenuSite,
}

/// The address alone: the pick's log line prints every pick, and a
/// selection can be anything on screen.
impl std::fmt::Debug for CommandPick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CommandPick({}/{})", self.plugin, self.command)
    }
}

/// What a composed row publishes on a press (py-5): a static item, or
/// one of the two profile-folder picks — the New Tab submenu's
/// profile row (launch the preset) and the Switch Profile submenu's
/// row (respawn the active tab under it) — or a plugin's menu row
/// (context-menu-rows) — or a More folder row (the shell-level
/// verbs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pick {
    Item(Item),
    /// Launch the profile at the config index as a new tab.
    NewProfileTab(usize),
    /// Respawn the active tab in place under the profile at the
    /// config index.
    SwitchProfile(usize),
    /// A plugin's menu row: its command runs as a palette pick does,
    /// with the site beside the tab.
    Command(CommandPick),
    /// A More folder row: hide, a surface toggle, the palette.
    More(MoreItem),
}

/// The pick callback's shape: the row's pick, with the window and app
/// the Kit's click hands its rows.
pub(crate) type PickFn = std::rc::Rc<dyn Fn(Pick, &mut gpui::Window, &mut gpui::App)>;

/// One clickable static row routed through `pick`.
fn item_row(menu: PopupMenu, item: Item, pick: &PickFn) -> PopupMenu {
    let pick = std::rc::Rc::clone(pick);
    menu.item(
        PopupMenuItem::new(item.label()).on_click(move |_event, window, cx| {
            pick(Pick::Item(item.clone()), window, cx);
        }),
    )
}

/// The New Tab folder's submenu (py-5, core's `ProfilesFolder`
/// ruling): plain New Tab first — the default spawn, the `+`'s own
/// funnel — then one row per profile in config order, each launching
/// the preset.
fn new_tab_folder(profiles: &[Profile], pick: &PickFn, menu: PopupMenu) -> PopupMenu {
    let mut menu = menu;
    let plain = std::rc::Rc::clone(pick);
    menu = menu.item(PopupMenuItem::new(Item::NewTab.label()).on_click(
        move |_event, window, cx| {
            plain(Pick::Item(Item::NewTab), window, cx);
        },
    ));
    for (index, profile) in profiles.iter().enumerate() {
        let pick = std::rc::Rc::clone(pick);
        let label = profile.name.clone();
        menu = menu.item(
            PopupMenuItem::new(label).on_click(move |_event, window, cx| {
                pick(Pick::NewProfileTab(index), window, cx);
            }),
        );
    }
    menu
}

/// The Switch Profile folder's submenu (py-5, core's
/// `SwitchProfileFolder` ruling): one row per profile in config
/// order, each respawning the active tab under it — the pane the menu
/// opened on is the mounted, active one.
fn switch_profile_folder(profiles: &[Profile], pick: &PickFn, menu: PopupMenu) -> PopupMenu {
    let mut menu = menu;
    for (index, profile) in profiles.iter().enumerate() {
        let pick = std::rc::Rc::clone(pick);
        let label = profile.name.clone();
        menu = menu.item(
            PopupMenuItem::new(label).on_click(move |_event, window, cx| {
                pick(Pick::SwitchProfile(index), window, cx);
            }),
        );
    }
    menu
}

/// The More folder's submenu: the shell-level verbs in core's
/// display order. The four surface toggles carry a checkmark from
/// the live state — on while the surface stands; Hide and the
/// palette are plain verbs and never check.
fn more_folder(state: MoreState, pick: &PickFn, menu: PopupMenu) -> PopupMenu {
    let mut menu = menu;
    for item in MORE_ROWS {
        let pick = std::rc::Rc::clone(pick);
        let checked = item.is_on(state);
        menu = menu.item(PopupMenuItem::new(item.label()).checked(checked).on_click(
            move |_event, window, cx| {
                pick(Pick::More(*item), window, cx);
            },
        ));
    }
    menu
}

/// One host row (py-5): an item, the divider, or one of the three
/// folders — the match the composition walked before plugin
/// rows joined the list, its arms unchanged.
fn host_row(
    menu: PopupMenu,
    row: Row,
    profiles: &[Profile],
    more: MoreState,
    pick: &PickFn,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> PopupMenu {
    match row {
        Row::Item(item) => item_row(menu, item, pick),
        Row::Divider => menu.separator(),
        Row::ProfilesFolder => {
            let folder = PopupMenu::build(window, cx, |menu, _window, _cx| {
                new_tab_folder(profiles, pick, menu)
            });
            menu.item(PopupMenuItem::submenu("New Tab", folder))
        }
        Row::SwitchProfileFolder => {
            let folder = PopupMenu::build(window, cx, |menu, _window, _cx| {
                switch_profile_folder(profiles, pick, menu)
            });
            menu.item(PopupMenuItem::submenu("Switch Profile", folder))
        }
        Row::MoreFolder => {
            let folder = PopupMenu::build(window, cx, |menu, _window, _cx| {
                more_folder(more, pick, menu)
            });
            menu.item(PopupMenuItem::submenu("More", folder))
        }
    }
}

/// One plugin row (context-menu-rows): always enabled, and its pick
/// carries the site the open read, so output that scrolls before the
/// pick changes nothing.
fn command_row(menu: PopupMenu, row: PluginMenuRow, site: &MenuSite, pick: &PickFn) -> PopupMenu {
    let pick = std::rc::Rc::clone(pick);
    let command_pick = Pick::Command(CommandPick {
        plugin: row.plugin,
        command: row.row.command,
        site: site.clone(),
    });
    menu.item(
        PopupMenuItem::new(row.row.label).on_click(move |_event, window, cx| {
            pick(command_pick.clone(), window, cx);
        }),
    )
}

/// Compose one open's menu (py-5: the profile folders whole;
/// context-menu-rows: the plugin rows): every entry in order — the host
/// rows through their own match, each plugin row with the site frozen
/// into its pick — and every click routed through `pick`. Core composed
/// the list; this only renders and routes it. `more` is the live
/// toggle state the More folder's checkmarks read, gathered at the
/// same open.
#[expect(
    clippy::too_many_arguments,
    reason = "the open's whole context: each argument is one row family's own data, the match renders them one-for-one"
)]
pub(crate) fn build_menu(
    menu: PopupMenu,
    entries: &[MenuEntry],
    site: &MenuSite,
    profiles: &[Profile],
    more: MoreState,
    pick: &PickFn,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> PopupMenu {
    let mut menu = menu;
    for entry in entries {
        menu = match entry {
            MenuEntry::Host(row) => host_row(menu, row.clone(), profiles, more, pick, window, cx),
            MenuEntry::Plugin(row) => command_row(menu, row.clone(), site, pick),
        };
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_routes_to_the_path_its_keybind_uses() {
        // The clipboard/scrollback cluster lands in the pane's action
        // path — the exact TermAction its chord produces; the tab and
        // settings verbs land in the shell calls the tab menu uses.
        let link = dropterm::core::links::LinkHit {
            kind: dropterm::core::links::LinkKind::Tagged,
            url: "https://example.org/c".to_owned(),
            text: "https://example.org/c".to_owned(),
            path: None,
            line: None,
            col: None,
        };
        let expected = [
            (Item::NewTab, PickRoute::Shell(ShellPick::NewTab)),
            (Item::RenameTab, PickRoute::Shell(ShellPick::RenameTab)),
            (
                Item::DuplicateTab,
                PickRoute::Shell(ShellPick::DuplicateTab),
            ),
            (Item::Copy, PickRoute::Pane(TermAction::Copy)),
            (Item::Paste, PickRoute::Pane(TermAction::Paste)),
            (Item::SelectAll, PickRoute::Pane(TermAction::SelectAll)),
            (
                Item::ClearScrollback,
                PickRoute::Pane(TermAction::ClearScrollback),
            ),
            (Item::Settings, PickRoute::Shell(ShellPick::Settings)),
            // Quit rides the shell verb the tray's Quit queues.
            (Item::Quit, PickRoute::Shell(ShellPick::Quit)),
            // The link rows have no chord: both reach the shell with
            // what they carry (link-open).
            (
                Item::CopyLink("https://example.org/c".to_owned()),
                PickRoute::Shell(ShellPick::CopyLink("https://example.org/c".to_owned())),
            ),
            (
                Item::OpenLink(link.clone()),
                PickRoute::Shell(ShellPick::OpenLink(link)),
            ),
        ];
        for (item, route) in expected {
            let debug = format!("{item:?}");
            assert_eq!(super::route(item), route, "{debug} routes wrong");
        }
    }

    // --- the profile folders' composition (py-5) ---

    fn profile(name: &str) -> Profile {
        Profile {
            name: name.to_string(),
            command: format!("echo {name}"),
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
    fn the_flat_menu_composes_with_zero_profiles() {
        // Zero profiles keep today's menu byte-identical: core's rows
        // for an empty list are exactly the static items, so the
        // composition renders no submenu (core's own pin).
        let rows = dropterm::core::context_menu::rows(&[]);
        assert!(
            rows.iter()
                .all(|row| !matches!(row, Row::ProfilesFolder | Row::SwitchProfileFolder)),
            "the empty list keeps the flat menu"
        );
    }

    #[test]
    fn the_folders_compose_over_the_configured_list() {
        // ≥1 profile swaps the New Tab slot for the submenu and adds
        // the Switch Profile folder — core's composition, which the
        // Kit presentation follows one-for-one.
        let profiles = [profile("ssh-web"), profile("top")];
        let rows = dropterm::core::context_menu::rows(&profiles);
        assert!(rows.contains(&Row::ProfilesFolder));
        assert!(rows.contains(&Row::SwitchProfileFolder));
    }

    // --- the plugin row's pick (context-menu-rows, CM4) ---

    #[test]
    fn a_plugin_pick_s_debug_names_the_address_and_never_the_site() {
        // The pick's log line prints every pick, and a selection can
        // be anything on screen: `Debug` gives the address alone.
        let pick = Pick::Command(CommandPick {
            plugin: "ops".to_owned(),
            command: "upper".to_owned(),
            site: MenuSite {
                selection: Some("hunter2".to_owned()),
                word: Some("hunter2".to_owned()),
                cwd: Some("/secret/hunter2".to_owned()),
                link: None,
            },
        });
        assert_eq!(format!("{pick:?}"), "Command(CommandPick(ops/upper))");
    }
}
