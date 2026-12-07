// SPDX-License-Identifier: GPL-3.0-only

//! The command palette's pure model (the command-palette spec): one
//! [`Command`] per entry, composed fresh on every open over the
//! vocabularies `DropTerm` already owns — the keybind registry, the
//! context-menu verbs, the profile list, the open tabs, the settings
//! drawer's pages, the merged scheme registry — and scored by
//! [`score`] with nucleo-matcher. Toolkit-free like the rest of
//! `core`: the bin's `palette.rs` renders the rows and routes each
//! [`Verb`] into a funnel the keybind map or a menu already drives —
//! the palette introduces no new verb path, exactly the context
//! menu's rule ("Item picks land in each frontend's `perform_action`
//! path"). The research record lives at
//! `docs/docs/research/command-palette.md`; the spec at
//! `SPEC-command-palette.md`.

use crate::core::keybinds::{Binding, BindingRow, band_toggle_id, binding_rows, effective_binding};
use crate::core::links::LinkHit;
use crate::core::plugins_manifest::{CHIPS_BAND_ID, SHELL_BAND_ID};
use crate::core::profile::Profile;
use crate::core::settings::{SettingsPage, page_title};
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

/// One palette row's section: the category header the row renders
/// under on the empty query. Registry rows carry their registry
/// group's header (the four titles the keybind editor shows); the
/// dynamic families carry their own; the two active-tab close verbs
/// share the registry's Tabs header — they are tab actions by
/// nature, and a two-row header of their own buys nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// A keybind-registry action group; the header is the registry's
    /// group title ("Clipboard", "Tabs", "Zoom", "Other").
    Actions(&'static str),
    Profiles,
    OpenTabs,
    Settings,
    ColorSchemes,
    /// The script commands (script-commands spec): the merged
    /// declared + runtime rows, one seat per slug, appended through
    /// the caller's `extra` seam (plugin-manifest advertising).
    ScriptCommands,
    /// The bands' toggles (panel-bands ruling 15): one row per band,
    /// composed by the caller through [`band_rows`] and appended
    /// through the same `extra` seam.
    Bands,
    /// The Panels (panel-float decision 15): one row per standing
    /// Panel, composed by the caller through [`panel_rows`] and
    /// appended through the same `extra` seam, after the script
    /// commands.
    PluginPanels,
    /// The link picker's rows (link-picker spec, criterion 6): one row
    /// per link on the visible screen, the label its text and the
    /// subtitle its address. The picker mounts the palette's list over
    /// a catalog of these alone, so the section never meets the
    /// command palette's.
    Links,
}

impl Section {
    /// The header text the empty-query view renders.
    pub fn title(self) -> &'static str {
        match self {
            Section::Actions(title) => title,
            Section::Profiles => "Profiles",
            Section::OpenTabs => "Open tabs",
            Section::Settings => "Settings",
            Section::ColorSchemes => "Color schemes",
            Section::ScriptCommands => "Script commands",
            Section::Bands => "Bands",
            Section::PluginPanels => "Plugin panels",
            Section::Links => "Links",
        }
    }
}

/// Where a pick lands: the core-owned destination vocabulary — a
/// keybind action id, a profile spawn or switch, a tab select, a
/// settings page, a scheme apply — never a bin type. The bin's
/// `route()` maps each variant into the funnel its keybind or menu
/// twin already drives; its match is exhaustive, so a new variant is
/// a compile error away from an unrouted row (the bin
/// `context_menu`'s `route` discipline, applied bin-side where the
/// bin types live).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verb {
    /// The keybind-registry action with this binding id (the
    /// `custom_key_binds` key).
    Action(&'static str),
    /// Close every tab except the active one — the per-tab menu's
    /// Close Other Tabs sweep, acting on the active tab.
    CloseOtherTabs,
    /// Close every tab to the right of the active one.
    CloseTabsRight,
    /// Spawn a new tab under the named profile — the context menu's
    /// New-tab folder row.
    NewProfileTab(String),
    /// Respawn the active tab under the named profile — the Switch
    /// Profile folder row.
    SwitchProfile(String),
    /// Activate the one-based tab index — the `select_tab_target`
    /// funnel's own input, so a dead index (its tab died while the
    /// palette stood open) resolves to the funnel's `None` no-op.
    SelectTab(usize),
    /// Open settings at this page.
    OpenSettings(SettingsPage),
    /// Apply the named merged-registry scheme to the picker slot
    /// matching the resolved theme mode — the pickers' own rule
    /// (theming's per-mode pairing).
    ApplyScheme(String),
    /// Run the named script command (script-commands spec): the
    /// slug under the `script/` namespace, dispatched through the
    /// same `RunCommand` funnel a bound chord rides. The plugins
    /// initiative's append-by-id row — the reserved seam's first
    /// consumer (plugin-manifest advertising).
    ScriptCommand(String),
    /// Show or hide the named band (panel-bands ruling 15): the band's
    /// own id, routed into the shell's `ToggleBand` verb, where the
    /// band's chord lands too.
    ToggleBand(String),
    /// Summon the Panel (panel-float decision 15): the Panel's own id,
    /// routed into the shell's `PanelSummon` verb, where the Panel's
    /// chord lands too.
    PanelSummon(String),
    /// Open the link as the link picker's highlighted row (link-picker
    /// spec): the hit whole, as the screen's gather read it, routed
    /// into `Shell::open_link`, the one door the click and the menu
    /// row already walk. Only the link picker's rows carry it; the
    /// command palette's catalog never holds one.
    OpenLink(LinkHit),
}

/// One palette row: pure data the bin renders and routes — the
/// palette's own twin of the context-menu Item. `id` is the stable
/// palette key — `command_palette`, `go-to-tab:3`, `scheme:Dracula`
/// — owned, not borrowed: dynamic rows build it at composition
/// time, and the plugins initiative's script commands append by it
/// (the record's scope ruling), never by index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub id: String,
    pub label: String,
    /// The row's dimmer second field (link-picker spec, criterion 2):
    /// the link's address on the picker's rows. `None` on every
    /// command row, so no existing row changes. The scorer reads it
    /// with the label ([`score`]); the surface paints it on the row's
    /// right.
    pub subtitle: Option<String>,
    pub section: Section,
    /// The human chord hint, pre-resolved through the keybind
    /// registry's effective display — `None` for unbound rows.
    pub chord: Option<String>,
    pub verb: Verb,
}

/// The catalog: every registry row, the two non-keybound tab verbs,
/// the dynamic families, and the caller's `extra` rows (the script
/// commands, then the bands'), in section order. An `extra` row with
/// a registry row's id takes that row's seat: one row per id. Composition-deterministic: identical inputs render
/// identically, and the dynamic rows track their live sources — the
/// profile list in config order, the tab fleet in tab order, the
/// merged scheme registry in its order. Cheap by design: every
/// source is in-memory state, so the bin composes fresh on every
/// open.
pub fn compose(
    custom_binds: &std::collections::BTreeMap<String, Binding>,
    profiles: &[Profile],
    tab_titles: &[String],
    scheme_names: &[String],
    extra: &[Command],
) -> Vec<Command> {
    let mut commands: Vec<Command> = Vec::with_capacity(
        binding_rows().len()
            + 2
            + profiles.len() * 2
            + tab_titles.len()
            + SettingsPage::ALL.len()
            + scheme_names.len()
            + extra.len(),
    );
    // 1. The keybind registry, in its own display order, each row's
    //    chord the effective one (a custom override wins wholesale).
    //    A row an `extra` row names by id stands where the extra puts
    //    it: the bands' chips and tab strip rows are the registry's
    //    `toggle_status_bar` and `toggle_tab_strip` rows, under `Bands`.
    for registry_row in binding_rows() {
        if extra.iter().any(|command| command.id == registry_row.id) {
            continue;
        }
        commands.push(Command {
            id: registry_row.id.to_string(),
            label: registry_row.label.to_string(),
            subtitle: None,
            section: Section::Actions(registry_row.group),
            chord: effective_binding(registry_row.id, custom_binds),
            verb: Verb::Action(registry_row.id),
        });
    }
    // 2. The two non-keybound tab verbs ride the registry's Tabs
    //    header, appended after the group's rows so the section
    //    stays contiguous. They act on the active tab through the
    //    same close gate the per-tab menu uses.
    let tabs_end = commands
        .iter()
        .rposition(|command| matches!(command.section, Section::Actions("Tabs")))
        .map_or(commands.len(), |last| last + 1);
    commands.splice(
        tabs_end..tabs_end,
        [
            Command {
                id: "close-others".to_string(),
                label: "Close Other Tabs".to_string(),
                subtitle: None,
                section: Section::Actions("Tabs"),
                chord: None,
                verb: Verb::CloseOtherTabs,
            },
            Command {
                id: "close-right".to_string(),
                label: "Close Tabs to the Right".to_string(),
                subtitle: None,
                section: Section::Actions("Tabs"),
                chord: None,
                verb: Verb::CloseTabsRight,
            },
        ],
    );
    // 3. Per profile, in config order: the context-menu folders'
    //    pairing, one spawn row and one switch row each.
    for profile in profiles {
        commands.push(Command {
            id: format!("new-tab:{}", profile.name),
            label: format!("New tab: {}", profile.name),
            subtitle: None,
            section: Section::Profiles,
            chord: None,
            verb: Verb::NewProfileTab(profile.name.clone()),
        });
        commands.push(Command {
            id: format!("switch-profile:{}", profile.name),
            label: format!("Switch to profile: {}", profile.name),
            subtitle: None,
            section: Section::Profiles,
            chord: None,
            verb: Verb::SwitchProfile(profile.name.clone()),
        });
    }
    // 4. One row per open tab, one-based like the keybound slots
    //    and the CLI's select-tab — positions beyond the nine
    //    keybound slots reach a searchable surface here.
    for (offset, title) in tab_titles.iter().enumerate() {
        let one_based = offset + 1;
        commands.push(Command {
            id: format!("go-to-tab:{one_based}"),
            label: format!("Go to tab: {title}"),
            subtitle: None,
            section: Section::OpenTabs,
            chord: None,
            verb: Verb::SelectTab(one_based),
        });
    }
    // 5. One row per settings page, in page order, opening
    //    settings at that page.
    for page in SettingsPage::ALL {
        commands.push(Command {
            id: format!("settings:{}", page_title(page).to_lowercase()),
            label: format!("Settings: {}", page_title(page)),
            subtitle: None,
            section: Section::Settings,
            chord: None,
            verb: Verb::OpenSettings(page),
        });
    }
    // 6. One row per merged-registry scheme, applying live to the
    //    picker slot matching the resolved theme mode.
    for name in scheme_names {
        commands.push(Command {
            id: format!("scheme:{name}"),
            label: format!("Scheme: {name}"),
            subtitle: None,
            section: Section::ColorSchemes,
            chord: None,
            verb: Verb::ApplyScheme(name.clone()),
        });
    }
    // 7. The caller's rows last — the plugins seam, append-by-id.
    commands.extend_from_slice(extra);
    commands
}

/// The Panels' palette rows (panel-float decision 15): one per
/// standing Panel, in the order given (by id, the plugins' own
/// ordering, stable when a title is edited), titled with the Panel's
/// title, unbound until the user binds `panel/<id>`.
pub fn panel_rows<'a>(
    panels: impl IntoIterator<Item = (&'a str, &'a str)>,
    custom_binds: &std::collections::BTreeMap<String, Binding>,
) -> Vec<Command> {
    panels
        .into_iter()
        .map(|(panel, title)| {
            let id = crate::core::keybinds::panel_id(panel);
            Command {
                chord: effective_binding(&id, custom_binds),
                verb: Verb::PanelSummon(panel.to_owned()),
                id,
                label: title.to_owned(),
                subtitle: None,
                section: Section::PluginPanels,
            }
        })
        .collect()
}

/// The registry row a band's palette row is, when it is one: the
/// shell's own two bands sit on registry rows (panel-bands ruling 32,
/// and the tab strip's own way back from a hide), the chips band's
/// `toggle_status_bar` and the tab strip's `toggle_tab_strip`.
fn registry_seat(band: &str) -> Option<&'static BindingRow> {
    let id = match band {
        CHIPS_BAND_ID => "toggle_status_bar",
        SHELL_BAND_ID => "toggle_tab_strip",
        _ => return None,
    };
    binding_rows().iter().find(|row| row.id == id)
}

/// The bands' palette rows (panel-bands ruling 15): one per band, in
/// the order given, shown or hidden alike, since a hidden band needs
/// its row to come back. The chips band's and the tab strip's rows are
/// the registry's, with its id, its label, and its effective chord, so
/// a binding the user customized survives. Every other band's row is
/// `toggle_band_<id>`, unbound until the user binds it.
pub fn band_rows<B: AsRef<str>>(
    bands: impl IntoIterator<Item = B>,
    custom_binds: &std::collections::BTreeMap<String, Binding>,
) -> Vec<Command> {
    bands
        .into_iter()
        .map(|band| {
            let band = band.as_ref();
            let (id, label) = registry_seat(band).map_or_else(
                || (band_toggle_id(band), format!("Toggle the {band} band")),
                |row| (row.id.to_owned(), row.label.to_owned()),
            );
            Command {
                chord: effective_binding(&id, custom_binds),
                verb: Verb::ToggleBand(band.to_owned()),
                id,
                label,
                subtitle: None,
                section: Section::Bands,
            }
        })
        .collect()
}

/// Scores every row against the query: nucleo multi-word fuzzy
/// (`Pattern::new` — each whitespace-separated word matches
/// individually, no `fzf`-style atom syntax), `CaseMatching::Ignore`
/// so `drac` and `DRAC` score alike, `Normalization::Smart` for the
/// accented query. A row's haystack is its label, joined with its
/// subtitle by one space when it carries one (link-picker spec,
/// criterion 2: a link's text and its address are one thing to find),
/// and the label alone otherwise, so a command row scores exactly as
/// it did. A row scores only when every word lands; the hits come
/// back score-descending with ties in registry order (the stable sort
/// keeps the composer's order), as `(index, score)` pairs into `rows`.
/// The empty query is the composer's job: every row scores 0 in
/// composition order, so the caller renders the catalog instead of a
/// scored list.
pub fn score(query: &str, rows: &[Command]) -> Vec<(usize, u32)> {
    let pattern = Pattern::new(
        query,
        CaseMatching::Ignore,
        Normalization::Smart,
        AtomKind::Fuzzy,
    );
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut haystack = Vec::new();
    let mut hits: Vec<(usize, u32)> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, command)| {
            // Built for the rows that carry a subtitle, and no others.
            let joined = command
                .subtitle
                .as_deref()
                .map(|subtitle| format!("{} {subtitle}", command.label));
            let text = joined.as_deref().unwrap_or(command.label.as_str());
            pattern
                .score(Utf32Str::new(text, &mut haystack), &mut matcher)
                .map(|points| (index, points))
        })
        .collect();
    // Stable: equal scores keep registry (composition) order.
    hits.sort_by_key(|(_, points)| std::cmp::Reverse(*points));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::keybinds::ModifierName;

    fn no_binds() -> std::collections::BTreeMap<String, Binding> {
        std::collections::BTreeMap::default()
    }

    fn profile(name: &str) -> Profile {
        Profile {
            name: name.to_string(),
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

    /// A fixed catalog over two profiles, three tabs, two schemes —
    /// the inputs the composition pins walk.
    fn catalog() -> Vec<Command> {
        compose(
            &no_binds(),
            &[profile("ssh-web"), profile("htop")],
            &[
                "zsh".to_string(),
                "htop".to_string(),
                "ssh web-prod".to_string(),
            ],
            &["Dracula".to_string(), "Nord".to_string()],
            &[],
        )
    }

    fn index_of(catalog: &[Command], id: &str) -> usize {
        catalog
            .iter()
            .position(|command| command.id == id)
            .unwrap_or_else(|| panic!("no row {id} in the catalog"))
    }

    /// Every row's id and section but the one named.
    fn others<'a>(rows: &'a [Command], but: &str) -> Vec<(&'a str, Section)> {
        rows.iter()
            .filter(|command| command.id != but)
            .map(|command| (command.id.as_str(), command.section))
            .collect()
    }

    fn row(id: &str, label: &str) -> Command {
        Command {
            id: id.to_string(),
            label: label.to_string(),
            subtitle: None,
            section: Section::Actions("Other"),
            chord: None,
            verb: Verb::Action("select_all"),
        }
    }

    /// A link-shaped row (link-picker spec, criterion 2): the label is
    /// the link's text, the subtitle its address, under `Links`. The
    /// verb is any registry row's here: core's scorer never reads it.
    fn link_row(id: &str, label: &str, address: &str) -> Command {
        Command {
            id: id.to_string(),
            label: label.to_string(),
            subtitle: Some(address.to_string()),
            section: Section::Links,
            chord: None,
            verb: Verb::Action("select_all"),
        }
    }

    /// The hits' row indices, in hit order.
    fn indices(hits: &[(usize, u32)]) -> Vec<usize> {
        hits.iter().map(|(index, _)| *index).collect()
    }

    // --- composition pins ---

    #[test]
    fn compose_is_deterministic_for_fixed_inputs() {
        assert_eq!(catalog(), catalog());
    }

    #[test]
    fn every_registry_row_appears_exactly_once_with_its_effective_chord() {
        let catalog = catalog();
        for registry_row in binding_rows() {
            let occurrences: Vec<&Command> = catalog
                .iter()
                .filter(|command| command.id == registry_row.id)
                .collect();
            assert_eq!(
                occurrences.len(),
                1,
                "registry row {} appears {} times",
                registry_row.id,
                occurrences.len()
            );
            assert_eq!(
                occurrences[0].chord,
                effective_binding(registry_row.id, &no_binds()),
                "row {} carries its effective chord",
                registry_row.id
            );
        }
    }

    #[test]
    fn a_custom_binding_is_the_row_chord() {
        let custom = no_binds();
        let mut custom = custom;
        custom.insert(
            "copy".to_string(),
            Binding {
                modifiers: vec![ModifierName::Alt],
                key: "X".to_string(),
            },
        );
        let catalog = compose(&custom, &[], &[], &[], &[]);
        let copy = &catalog[index_of(&catalog, "copy")];
        assert_eq!(copy.chord, Some("Alt + X".to_string()));
    }

    #[test]
    fn the_unbound_row_ships_no_chord() {
        let catalog = catalog();
        let copy_primary = &catalog[index_of(&catalog, "copy_primary")];
        assert_eq!(copy_primary.chord, None);
    }

    /// The side panel's toggle (rail-settings RT5) is a registry row, so
    /// the palette lists it with no chord at the default config.
    #[test]
    fn the_side_panel_toggle_lists_with_no_chord() {
        let catalog = catalog();
        let toggle = &catalog[index_of(&catalog, "toggle_panel_rail")];
        assert_eq!(toggle.label, "Toggle the side panel");
        assert_eq!(toggle.chord, None);
        assert_eq!(toggle.verb, Verb::Action("toggle_panel_rail"));
    }

    /// The left side panel's toggle (left-rail spec) is a registry row,
    /// so the palette lists it with no chord at the default config.
    #[test]
    fn the_left_side_panel_toggle_lists_with_no_chord() {
        let catalog = catalog();
        let toggle = &catalog[index_of(&catalog, "toggle_left_rail")];
        assert_eq!(toggle.label, "Toggle the left side panel");
        assert_eq!(toggle.chord, None);
        assert_eq!(toggle.verb, Verb::Action("toggle_left_rail"));
    }

    #[test]
    fn dynamic_families_track_their_sources() {
        let catalog = catalog();
        // Profiles: the context-menu folders' pairing, in config
        // order — spawn row then switch row per profile.
        let pairs = [
            (
                index_of(&catalog, "new-tab:ssh-web"),
                index_of(&catalog, "switch-profile:ssh-web"),
            ),
            (
                index_of(&catalog, "new-tab:htop"),
                index_of(&catalog, "switch-profile:htop"),
            ),
        ];
        assert!(
            pairs[0].0 < pairs[0].1 && pairs[0].1 < pairs[1].0 && pairs[1].0 < pairs[1].1,
            "profile rows keep config order with spawn before switch"
        );
        assert_eq!(
            catalog[pairs[1].0].label, "New tab: htop",
            "the label names the profile"
        );
        assert_eq!(
            catalog[pairs[1].1].verb,
            Verb::SwitchProfile("htop".to_string()),
            "the switch row names its destination"
        );
        // Open tabs: one row per tab, one-based like the keybound
        // slots, in tab order.
        for (offset, title) in ["zsh", "htop", "ssh web-prod"].iter().enumerate() {
            let one_based = offset + 1;
            let row = &catalog[index_of(&catalog, &format!("go-to-tab:{one_based}"))];
            assert_eq!(row.label, format!("Go to tab: {title}"));
            assert_eq!(row.verb, Verb::SelectTab(one_based));
        }
        // Schemes: one row per merged-registry name, in registry
        // order.
        assert_eq!(
            catalog[index_of(&catalog, "scheme:Dracula")].verb,
            Verb::ApplyScheme("Dracula".to_string())
        );
        assert_eq!(
            catalog[index_of(&catalog, "scheme:Nord")].verb,
            Verb::ApplyScheme("Nord".to_string())
        );
    }

    #[test]
    fn the_settings_rows_cover_every_page_in_page_order() {
        let catalog = catalog();
        let settings: Vec<&Command> = catalog
            .iter()
            .filter(|command| command.id.starts_with("settings:"))
            .collect();
        let expected: Vec<&str> = SettingsPage::ALL
            .iter()
            .map(|page| page_title(*page))
            .collect();
        assert_eq!(settings.len(), expected.len(), "one row per page");
        for (row, title) in settings.iter().zip(&expected) {
            assert_eq!(row.label, format!("Settings: {title}"));
        }
        // The verb carries the core vocabulary the window's seam
        // consumes: the row at a page's own position opens that page.
        let keybindings = SettingsPage::ALL
            .iter()
            .position(|page| *page == SettingsPage::Keybindings)
            .expect("the Keybindings page stands");
        assert_eq!(
            settings[keybindings].verb,
            Verb::OpenSettings(SettingsPage::Keybindings)
        );
    }

    #[test]
    fn the_close_verbs_ride_the_tabs_section_after_the_registry_rows() {
        let catalog = catalog();
        let others = index_of(&catalog, "close-others");
        let right = index_of(&catalog, "close-right");
        // Both sit in the registry's Tabs section, after the group's
        // registry rows and before the next section begins.
        assert_eq!(catalog[others].section, Section::Actions("Tabs"));
        assert_eq!(catalog[others].label, "Close Other Tabs");
        assert_eq!(catalog[right].label, "Close Tabs to the Right");
        let last_registry_tabs = catalog
            .iter()
            .rposition(|command| command.id == "activate_last_tab")
            .expect("the registry carries the tabs group");
        let first_zoom = index_of(&catalog, "zoom_in");
        assert!(
            last_registry_tabs < others && others < right && right < first_zoom,
            "the close verbs slot between the Tabs rows and the next group"
        );
    }

    #[test]
    fn sections_are_contiguous() {
        let catalog = catalog();
        let mut seen: Vec<Section> = Vec::new();
        for command in &catalog {
            if seen.last() != Some(&command.section) {
                assert!(
                    !seen.contains(&command.section),
                    "section {:?} is not contiguous",
                    command.section
                );
                seen.push(command.section);
            }
        }
    }

    #[test]
    fn ids_are_unique_across_the_catalog() {
        let catalog = catalog();
        let mut ids: Vec<&str> = catalog.iter().map(|command| command.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len(), "duplicate palette ids");
    }

    #[test]
    fn extra_rows_append_verbatim() {
        let plugin_row = Command {
            id: "plugin:hello".to_string(),
            label: "Say hello".to_string(),
            subtitle: None,
            section: Section::ColorSchemes,
            chord: None,
            verb: Verb::ApplyScheme("Dracula".to_string()),
        };
        let catalog = compose(
            &no_binds(),
            &[],
            &[],
            &[],
            std::slice::from_ref(&plugin_row),
        );
        assert_eq!(catalog.last(), Some(&plugin_row));
    }

    // --- the bands' rows (panel-bands, PB9) ---

    /// One row per band, in the order given, under the `Bands` header
    /// (panel-bands ruling 15): `toggle_band_<id>`, unbound, the verb
    /// carrying the band's own id.
    #[test]
    fn every_band_but_the_chips_band_s_gets_an_unbound_row_of_its_own() {
        assert_eq!(Section::Bands.title(), "Bands");
        let rows = band_rows(["build", "logs"], &no_binds());
        assert_eq!(
            rows,
            vec![
                Command {
                    id: "toggle_band_build".to_owned(),
                    label: "Toggle the build band".to_owned(),
                    subtitle: None,
                    section: Section::Bands,
                    chord: None,
                    verb: Verb::ToggleBand("build".to_owned()),
                },
                Command {
                    id: "toggle_band_logs".to_owned(),
                    label: "Toggle the logs band".to_owned(),
                    subtitle: None,
                    section: Section::Bands,
                    chord: None,
                    verb: Verb::ToggleBand("logs".to_owned()),
                },
            ]
        );
    }

    /// The chips band's row is the registry's `toggle_status_bar` row
    /// (panel-bands ruling 32): the id and the label are the
    /// registry's, and the chord is the effective one, so the default
    /// chord shows and a binding the user customized survives.
    #[test]
    fn the_chips_band_s_row_is_the_registry_s_toggle_under_its_effective_chord() {
        let rows = band_rows([CHIPS_BAND_ID], &no_binds());
        assert_eq!(
            rows,
            vec![Command {
                id: "toggle_status_bar".to_owned(),
                label: "Toggle the chips band".to_owned(),
                subtitle: None,
                section: Section::Bands,
                chord: effective_binding("toggle_status_bar", &no_binds()),
                verb: Verb::ToggleBand("chips".to_owned()),
            }]
        );
        let custom = std::collections::BTreeMap::from([(
            "toggle_status_bar".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Alt],
                key: "J".to_owned(),
            },
        )]);
        assert_eq!(
            band_rows([CHIPS_BAND_ID], &custom)[0].chord.as_deref(),
            Some("Alt + J"),
            "a customized binding on the kept id shows on the row"
        );
    }

    /// The tab strip's row is the registry's `toggle_tab_strip` row,
    /// the chips band's shape: the registry's id and label, the
    /// effective chord (its default shows, a rebind survives), and the
    /// verb carrying the strip band's own id.
    #[test]
    fn the_tab_strip_s_row_is_the_registry_s_toggle_under_its_effective_chord() {
        let rows = band_rows([SHELL_BAND_ID], &no_binds());
        assert_eq!(
            rows,
            vec![Command {
                id: "toggle_tab_strip".to_owned(),
                label: "Toggle the tab bar".to_owned(),
                subtitle: None,
                section: Section::Bands,
                chord: effective_binding("toggle_tab_strip", &no_binds()),
                verb: Verb::ToggleBand("tab-strip".to_owned()),
            }]
        );
        let custom = std::collections::BTreeMap::from([(
            "toggle_tab_strip".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Alt],
                key: "B".to_owned(),
            },
        )]);
        assert_eq!(
            band_rows([SHELL_BAND_ID], &custom)[0].chord.as_deref(),
            Some("Alt + B"),
            "a customized binding on the registry id shows on the row"
        );
    }

    /// A band's row is keybindable: a custom chord on its own id
    /// shows on the row.
    #[test]
    fn a_custom_chord_on_a_band_s_own_id_shows_on_its_row() {
        let custom = std::collections::BTreeMap::from([(
            "toggle_band_build".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Alt],
                key: "G".to_owned(),
            },
        )]);
        assert_eq!(
            band_rows(["build"], &custom)[0].chord.as_deref(),
            Some("Alt + G")
        );
    }

    /// The catalog keeps one row per id: an `extra` row with a
    /// registry row's id takes that row's seat, so the chips band's
    /// row stands once, under `Bands`, and no other registry row
    /// moves.
    #[test]
    fn an_extra_row_with_a_registry_row_s_id_takes_that_row_s_seat() {
        let chips_row = Command {
            id: "toggle_status_bar".to_owned(),
            label: "Toggle the chips band".to_owned(),
            subtitle: None,
            section: Section::Bands,
            chord: Some("Ctrl + Shift + B".to_owned()),
            verb: Verb::ToggleBand("chips".to_owned()),
        };
        let plain = compose(&no_binds(), &[], &[], &[], &[]);
        let catalog = compose(&no_binds(), &[], &[], &[], std::slice::from_ref(&chips_row));
        assert_eq!(
            catalog.len(),
            plain.len(),
            "the catalog neither gains a row nor loses one"
        );
        let seats: Vec<&Command> = catalog
            .iter()
            .filter(|command| command.id == "toggle_status_bar")
            .collect();
        assert_eq!(seats, vec![&chips_row], "one row per id, the extra's");
        assert_eq!(catalog.last(), Some(&chips_row));
        assert_eq!(
            others(&catalog, "toggle_status_bar"),
            others(&plain, "toggle_status_bar"),
            "every other row stands where it did"
        );
    }
    // --- scoring pins ---

    #[test]
    fn the_multi_word_query_ranks_clear_scrollback_first() {
        let catalog = catalog();
        let hits = score("scroll clear", &catalog);
        assert!(!hits.is_empty(), "the query matches");
        assert_eq!(
            hits[0].0,
            index_of(&catalog, "clear_scrollback"),
            "scroll clear ranks Clear scrollback first"
        );
    }

    #[test]
    fn smart_casing_scores_drac_and_drac_alike() {
        let catalog = catalog();
        let lower = score("drac", &catalog);
        let upper = score("DRAC", &catalog);
        let dracula = index_of(&catalog, "scheme:Dracula");
        assert_eq!(lower[0].0, dracula, "drac finds Dracula");
        assert_eq!(upper[0].0, dracula, "DRAC finds Dracula");
        assert_eq!(lower[0].1, upper[0].1, "the two casings score identically");
    }

    #[test]
    fn non_matches_drop() {
        assert!(score("zzz", &catalog()).is_empty());
    }

    #[test]
    fn equal_scores_keep_registry_order() {
        let rows = [row("first", "Alpha"), row("second", "Alpha")];
        let hits = score("alp", &rows);
        assert_eq!(
            hits,
            vec![(0, hits[0].1), (1, hits[0].1)],
            "identical labels score alike and keep their order"
        );
    }

    #[test]
    fn the_empty_query_is_the_composer_s_no_op() {
        let catalog = catalog();
        let hits = score("", &catalog);
        assert_eq!(
            hits,
            (0..catalog.len())
                .map(|index| (index, 0))
                .collect::<Vec<_>>(),
            "every row scores zero in composition order"
        );
    }

    // --- the link picker's rows (link-picker) ---

    /// A row's subtitle scores with its label (link-picker spec,
    /// criterion 2): a query only the address matches finds the row,
    /// one only the text matches still does, one word on each side is
    /// one match, and a row with no subtitle scores over its label
    /// alone, exactly as before. The join is one space with the label
    /// first: a needle that spans it takes the scorer's own points for
    /// exactly that string.
    #[test]
    fn a_query_scores_a_row_s_subtitle_with_its_label() {
        let rows = [
            link_row("link:0", "Read the docs", "https://example.org/guide"),
            row("plain", "Clear scrollback"),
        ];
        assert_eq!(
            indices(&score("guide", &rows)),
            [0],
            "a query only the address matches finds the row"
        );
        assert_eq!(
            indices(&score("docs", &rows)),
            [0],
            "a query only the text matches still does"
        );
        assert_eq!(
            indices(&score("docs guide", &rows)),
            [0],
            "one word on the text and one on the address is one match"
        );
        assert_eq!(
            indices(&score("scroll", &rows)),
            [1],
            "a row with no subtitle scores as it did"
        );

        // The scorer's own points, over the strings the join builds.
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut haystack = Vec::new();
        let mut own = |query: &str, text: &str| {
            Pattern::new(
                query,
                CaseMatching::Ignore,
                Normalization::Smart,
                AtomKind::Fuzzy,
            )
            .score(Utf32Str::new(text, &mut haystack), &mut matcher)
            .expect("the query matches")
        };
        assert_eq!(
            score("guide", &rows),
            [(0, own("guide", "Read the docs https://example.org/guide"))],
            "a word on the address scores over the joined string"
        );
        // The seam itself. A word query cannot read it: the scorer
        // matches each word on the whole haystack, so no word query
        // tells one space from none, two or a dash, nor which field
        // stands first. An escaped space is the one needle that does.
        assert_eq!(
            score("docs\\ https", &rows),
            [(
                0,
                own("docs\\ https", "Read the docs https://example.org/guide")
            )],
            "the label, one space, the address, in that order, is the haystack"
        );
        let plain = row("plain", "Clear scrollback");
        assert_eq!(
            score("scroll clear", std::slice::from_ref(&plain)),
            [(0, own("scroll clear", "Clear scrollback"))],
            "a row with no subtitle scores over its label alone"
        );
    }

    /// The link rows' header (link-picker spec, criterion 6): the list
    /// the command palette uses gains one section, titled "Links", and
    /// a catalog of only link rows is that one section, whole.
    #[test]
    fn the_links_section_titles_itself() {
        assert_eq!(Section::Links.title(), "Links");
        let catalog = [
            link_row("link:0", "Read the docs", "https://example.org/guide"),
            link_row("link:1", "src/main.rs", "/home/me/src/main.rs"),
            link_row("link:2", "the issue", "dropterm://dropterm.open_url/issue"),
        ];
        assert!(
            catalog
                .iter()
                .all(|command| command.section == Section::Links),
            "every link row stands in the Links section"
        );
        let mut seen: Vec<Section> = Vec::new();
        for command in &catalog {
            if seen.last() != Some(&command.section) {
                assert!(
                    !seen.contains(&command.section),
                    "section {:?} is not contiguous",
                    command.section
                );
                seen.push(command.section);
            }
        }
        assert_eq!(seen, [Section::Links], "one section, contiguous");
    }

    /// No command row carries a subtitle (link-picker spec, criterion
    /// 2): the registry rows, the close verbs, the profiles, the tabs,
    /// the settings pages, the schemes, the bands and the panels all
    /// build `None`, so no existing row scores or paints differently.
    /// The subtitle is the link picker's alone.
    #[test]
    fn no_command_row_carries_a_subtitle() {
        let mut rows = catalog();
        let composed = rows.len();
        rows.extend(band_rows(
            ["build", CHIPS_BAND_ID, SHELL_BAND_ID],
            &no_binds(),
        ));
        rows.extend(panel_rows([("review", "Review")], &no_binds()));
        assert_eq!(
            rows.len(),
            composed + 4,
            "the bands' three rows and the panel's joined the composed ones"
        );
        let carrying: Vec<&str> = rows
            .iter()
            .filter(|row| row.subtitle.is_some())
            .map(|row| row.id.as_str())
            .collect();
        assert!(
            carrying.is_empty(),
            "command rows carrying a subtitle: {carrying:?}"
        );
    }

    // --- the Panels' rows (panel-float, PF6) ---

    /// One row per standing Panel, in the order given, under the
    /// `Plugin panels` header (decision 15): `panel/<id>`, titled with
    /// the Panel's title, unbound, the verb carrying the Panel's own
    /// id.
    #[test]
    fn every_standing_panel_gets_an_unbound_row_of_its_own() {
        assert_eq!(Section::PluginPanels.title(), "Plugin panels");
        let rows = panel_rows([("review", "Review"), ("walk", "Walk")], &no_binds());
        assert_eq!(
            rows,
            vec![
                Command {
                    id: "panel/review".to_owned(),
                    label: "Review".to_owned(),
                    subtitle: None,
                    section: Section::PluginPanels,
                    chord: None,
                    verb: Verb::PanelSummon("review".to_owned()),
                },
                Command {
                    id: "panel/walk".to_owned(),
                    label: "Walk".to_owned(),
                    subtitle: None,
                    section: Section::PluginPanels,
                    chord: None,
                    verb: Verb::PanelSummon("walk".to_owned()),
                },
            ]
        );
    }

    /// A Panel's row is keybindable: a custom chord on `panel/<id>`
    /// shows on the row.
    #[test]
    fn a_custom_chord_on_a_panel_s_id_shows_on_its_row() {
        let custom = std::collections::BTreeMap::from([(
            "panel/review".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Ctrl, ModifierName::Alt],
                key: "R".to_owned(),
            },
        )]);
        assert_eq!(
            panel_rows([("review", "Review")], &custom)[0]
                .chord
                .as_deref(),
            Some("Ctrl + Alt + R")
        );
    }

    /// With the rows present the catalog's sections stay contiguous
    /// and its ids unique, and the rows stand after the script
    /// commands, at the end of the extras.
    #[test]
    fn the_panel_rows_keep_the_catalog_contiguous_and_unique_after_the_script_commands() {
        let script = Command {
            id: "script/greet".to_owned(),
            label: "Greet".to_owned(),
            subtitle: None,
            section: Section::ScriptCommands,
            chord: None,
            verb: Verb::ScriptCommand("greet".to_owned()),
        };
        let mut extra = vec![script];
        extra.extend(panel_rows(
            [("review", "Review"), ("walk", "Walk")],
            &no_binds(),
        ));
        let catalog = compose(&no_binds(), &[], &[], &[], &extra);
        let mut seen: Vec<Section> = Vec::new();
        for command in &catalog {
            if seen.last() != Some(&command.section) {
                assert!(
                    !seen.contains(&command.section),
                    "section {:?} is not contiguous",
                    command.section
                );
                seen.push(command.section);
            }
        }
        let mut ids: Vec<&str> = catalog.iter().map(|command| command.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len(), "duplicate palette ids");
        let last_script = catalog
            .iter()
            .rposition(|command| command.section == Section::ScriptCommands)
            .expect("the script row stands");
        let first_panel = catalog
            .iter()
            .position(|command| command.section == Section::PluginPanels)
            .expect("the Panel rows stand");
        assert_eq!(
            first_panel,
            last_script + 1,
            "right after the script commands"
        );
        assert_eq!(catalog.len(), first_panel + 2, "and last of all");
    }
}
