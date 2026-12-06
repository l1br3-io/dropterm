// SPDX-License-Identifier: GPL-3.0-only

//! The settings search: the searchable rows and the filter.

use super::{
    ConfigKey, DropTermConfig, SettingsPage, drawer_description, keybinds, page_section, page_title,
};

/// The Profiles row's keywords (spec assumption 3): the page matches
/// as a whole, by these words alone.
const PROFILES_KEYWORDS: [&str; 4] = ["profile", "shell", "command", "environment"];

/// The Global group's row title — the summon row's label the
/// Keybindings page renders (the view's `summon_group`).
const GLOBAL_ROW_TITLE: &str = "Toggle the overlay";

/// One searchable row: where it lives and the text a query matches.
pub struct SearchRow {
    pub page: SettingsPage,
    /// The config key for a section row; `None` for a Keybindings or
    /// Profiles row.
    pub key: Option<ConfigKey>,
    pub title: String,
    pub description: String,
    pub keywords: Vec<String>,
}

impl SearchRow {
    /// The section row a key hosts: its label, its live description
    /// (the text the row renders), and its file key name as a
    /// keyword, so `font_size` and "font size" both find it.
    fn for_key(page: SettingsPage, key: ConfigKey) -> Self {
        Self {
            page,
            key: Some(key),
            title: key.label().to_string(),
            description: drawer_description(key),
            keywords: vec![key.key_name().to_string()],
        }
    }

    /// The built-in binding row's search row: the binding's label and
    /// its persisted id as a keyword, with the effective chord — the
    /// live text the row's chip renders — as the description.
    fn for_binding(row: &keybinds::BindingRow, config: &DropTermConfig) -> Self {
        Self {
            page: SettingsPage::Keybindings,
            key: None,
            title: row.label.to_string(),
            description: keybinds::effective_binding(row.id, &config.custom_key_binds)
                .unwrap_or_default(),
            keywords: vec![row.id.to_string()],
        }
    }
}

/// Every searchable row, in page order — built from the live config,
/// because a description can carry live state: every section-hosted
/// key, the Profiles page as one row, the Global group's summon row,
/// and every built-in binding row. The script-command rows are
/// runtime state, not config — the view appends them through
/// [`command_search_rows`].
pub fn search_rows(config: &DropTermConfig) -> Vec<SearchRow> {
    let mut rows: Vec<SearchRow> = Vec::new();
    for page in SettingsPage::ALL {
        if let Some(section) = page_section(page) {
            for key in section.keys() {
                rows.push(SearchRow::for_key(page, *key));
            }
        }
    }
    rows.push(SearchRow {
        page: SettingsPage::Profiles,
        key: None,
        title: page_title(SettingsPage::Profiles).to_string(),
        description: String::new(),
        keywords: PROFILES_KEYWORDS
            .iter()
            .map(|kw| (*kw).to_string())
            .collect(),
    });
    rows.push(SearchRow {
        page: SettingsPage::Keybindings,
        key: None,
        title: GLOBAL_ROW_TITLE.to_string(),
        description: String::new(),
        keywords: Vec::new(),
    });
    for row in keybinds::binding_rows() {
        rows.push(SearchRow::for_binding(row, config));
    }
    rows
}

/// The script-command rows the view appends after the built-ins: one
/// row per live command on the Keybindings page, matched by its
/// name, its description, and its persisted id.
pub fn command_search_rows(commands: &[keybinds::CommandRow]) -> Vec<SearchRow> {
    commands
        .iter()
        .map(|command| SearchRow {
            page: SettingsPage::Keybindings,
            key: None,
            title: command.name.clone(),
            description: command.description.clone(),
            keywords: vec![command.id()],
        })
        .collect()
}

/// Whether the row answers the query (spec assumption 2): every
/// whitespace-separated word of the query appears in the title, the
/// description, or a keyword, ignoring case — words may span the
/// fields. A blank query is true for any row.
pub fn row_matches(row: &SearchRow, query: &str) -> bool {
    let title = row.title.to_lowercase();
    let description = row.description.to_lowercase();
    let keywords: Vec<String> = row.keywords.iter().map(|kw| kw.to_lowercase()).collect();
    query.split_whitespace().all(|word| {
        let word = word.to_lowercase();
        title.contains(&word)
            || description.contains(&word)
            || keywords.iter().any(|keyword| keyword.contains(&word))
    })
}

/// The pages with at least one match, and the selection to show.
pub struct SearchFilter {
    /// The pages with at least one matching row, in page order.
    pub pages: Vec<SettingsPage>,
    /// The page the content pane shows: the current page while it
    /// has a match, else the first matching page; with no match, the
    /// current page stands (spec assumption 4).
    pub show: SettingsPage,
}

/// Filter the rows by the query: the matching pages in page order,
/// and the page to show — the current page while it carries a
/// match, the first match otherwise, the standing page on none.
pub fn search_filter(rows: &[SearchRow], query: &str, current: SettingsPage) -> SearchFilter {
    let pages: Vec<SettingsPage> = SettingsPage::ALL
        .into_iter()
        .filter(|page| {
            rows.iter()
                .any(|row| row.page == *page && row_matches(row, query))
        })
        .collect();
    let show = if pages.contains(&current) {
        current
    } else {
        pages.first().copied().unwrap_or(current)
    };
    SearchFilter { pages, show }
}

/// The page a cleared query lands on (spec assumption 4): the page
/// the user picked while searching, else the page that was open
/// before the query was typed.
pub const fn page_after_clear(picked: Option<SettingsPage>, origin: SettingsPage) -> SettingsPage {
    match picked {
        Some(picked) => picked,
        None => origin,
    }
}
