// SPDX-License-Identifier: GPL-3.0-only

//! The pages built of section cards: the open page, General, the Side panel and its rail rows.

use super::{
    App, Button, ConfigKey, DropTermConfig, Entity, SearchRow, SettingsPage, SettingsWindow, Shell,
    Switch, Window, h_flex, page_sections, page_word, row_matches, search_filter, settings, v_flex,
};

use super::controls::{row_card, small_button, standalone_button};
use crate::panels::{RailSettingRow, rail_row_can_move};
use dropterm::core::lua_host::PanelSeat;
use gpui::prelude::*;
use gpui_component::ActiveTheme as _;
use gpui_component::Disableable;
use gpui_component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};

/// A rail's words on the Side panel page: the prefix of its hooks, and its
/// three element ids' names. The page's two lists are siblings, and
/// siblings that share an element id share element state, so each rail's
/// ids are its own.
#[derive(Clone, Copy)]
struct PageRail {
    hooks: &'static str,
    toggle: &'static str,
    up: &'static str,
    down: &'static str,
}

impl PageRail {
    fn of(seat: PanelSeat) -> Self {
        match seat {
            PanelSeat::RightRail => Self {
                hooks: "settings-rail",
                toggle: "settings-rail-toggle",
                up: "settings-rail-up",
                down: "settings-rail-down",
            },
            PanelSeat::LeftRail => Self {
                hooks: "settings-left-rail",
                toggle: "settings-left-rail-toggle",
                up: "settings-left-rail-up",
                down: "settings-left-rail-down",
            },
        }
    }

    /// One of this rail's hooks on a row: the prefix, the kind, the
    /// row's address.
    fn hook(&self, kind: &str, address: &str) -> String {
        format!("{}-{kind}-{address}", self.hooks)
    }
}

/// One card of the Side panel page: a bordered, rounded group on the
/// popover surface, the section pages' own card, carrying `hook` so a pin
/// can find it.
fn side_panel_card(cx: &App, hook: impl Into<gpui::SharedString>) -> gpui::Div {
    let hook = hook.into();
    v_flex()
        .min_w_0()
        .border_1()
        .rounded_md()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .overflow_hidden()
        .debug_selector(move || hook.to_string())
}

/// One rail's sections as the Side panel page lists them: a row per section
/// in page order. A listed id nothing stands behind is marked "not loaded";
/// a section the list leaves out is unticked and marked "hidden". With
/// nothing to list, one muted line and no card.
fn rail_sections(
    shell: &Entity<Shell>,
    seat: PanelSeat,
    rows: &[RailSettingRow],
    cx: &App,
) -> gpui::AnyElement {
    let rail = PageRail::of(seat);
    if rows.is_empty() {
        let hook = format!("{}-empty", rail.hooks);
        return gpui::div()
            .min_w_0()
            .text_size(gpui::px(13.))
            .text_color(cx.theme().muted_foreground)
            .debug_selector(move || hook.clone())
            .child(RAIL_EMPTY_LEAD)
            .into_any_element();
    }
    let mut card = side_panel_card(cx, format!("{}-list", rail.hooks));
    let count = rows.len();
    for (index, row) in rows.iter().enumerate() {
        let hook = format!("{}-row-{}", rail.hooks, row.address);
        card = card.child(
            gpui::div()
                .min_w_0()
                .px_4()
                .py_2()
                // The hairline between rows: every row but the last
                // carries a bottom border, the group's own border
                // closing the tail.
                .when(index + 1 < count, |cell| {
                    cell.border_b_1().border_color(cx.theme().border)
                })
                .debug_selector(move || hook.clone())
                .child(rail_row(shell, seat, rows, row, index, cx)),
        );
    }
    v_flex()
        .gap_3()
        .min_w_0()
        .child(
            gpui::div()
                .min_w_0()
                .text_size(gpui::px(15.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(cx.theme().popover_foreground)
                .child("Sections"),
        )
        .child(card)
        .into_any_element()
}

/// One row of the rail's section list: the rail's title over its
/// address and mark in muted text, then the toggle and the move pair.
/// The element ids carry the row's position, because two sections can
/// share one address (a view whose id is a channel's address). The
/// presses carry the address, never the position: the list changes
/// under the window, so a position can go stale between the render
/// and the click.
fn rail_row(
    shell: &Entity<Shell>,
    seat: PanelSeat,
    rows: &[RailSettingRow],
    row: &RailSettingRow,
    index: usize,
    cx: &App,
) -> impl IntoElement {
    let rail = PageRail::of(seat);
    let address = row.address.as_str();
    let shows_address = row.label != row.address;
    let mark = (!row.loaded)
        .then_some((RAIL_NOT_LOADED_MARK, "not-loaded"))
        .or_else(|| (!row.ticked).then_some((RAIL_HIDDEN_MARK, "unticked")));
    let mut text = v_flex().flex_1().min_w_0().gap_0p5().child(
        gpui::div()
            .min_w_0()
            .truncate()
            .text_size(gpui::px(13.))
            .child(row.label.clone()),
    );
    if shows_address || mark.is_some() {
        let mut marks = h_flex()
            .min_w_0()
            .gap_2()
            .text_size(gpui::px(12.))
            .text_color(cx.theme().muted_foreground);
        if shows_address {
            marks = marks.child(gpui::div().min_w_0().truncate().child(row.address.clone()));
        }
        if let Some((word, kind)) = mark {
            let hook = rail.hook(kind, address);
            marks = marks.child(gpui::div().debug_selector(move || hook.clone()).child(word));
        }
        text = text.child(marks);
    }
    let toggle = Switch::new((rail.toggle, index))
        .checked(row.ticked)
        .on_click({
            let shell = shell.clone();
            let address = row.address.clone();
            move |next: &bool, _window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.rail_section_toggle(seat, &address, *next, cx);
                });
            }
        });
    h_flex()
        .gap_3()
        .min_w_0()
        .child(text)
        .child(toggle)
        .child(rail_row_button(
            shell,
            seat,
            rows,
            row,
            index,
            settings::ReorderDirection::Up,
        ))
        .child(rail_row_button(
            shell,
            seat,
            rows,
            row,
            index,
            settings::ReorderDirection::Down,
        ))
}

/// One of a row's two move buttons, Up or Down: its press plans against the
/// live rows by address, and it renders disabled when that press would
/// write nothing.
fn rail_row_button(
    shell: &Entity<Shell>,
    seat: PanelSeat,
    rows: &[RailSettingRow],
    row: &RailSettingRow,
    index: usize,
    direction: settings::ReorderDirection,
) -> Button {
    let rail = PageRail::of(seat);
    let (word, id) = match direction {
        settings::ReorderDirection::Up => ("Up", rail.up),
        settings::ReorderDirection::Down => ("Down", rail.down),
    };
    let hook = format!("{id}-{}", row.address);
    let address = row.address.clone();
    let target = shell.clone();
    small_button((id, index), word, move |_, cx| {
        target.update(cx, |shell, cx| {
            shell.rail_section_move(seat, &address, direction, cx);
        });
    })
    .disabled(!rail_row_can_move(rows, &row.address, direction))
    .debug_selector(move || hook.clone())
}

/// The General block's project link: the repo homepage, the one URL the
/// block opens.
pub(super) const GENERAL_PROJECT_URL: &str = "https://github.com/l1br3-io/dropterm";
/// One row of a section card, the settings-item discipline the
/// libcosmic drawer drew and the Kit's own `setting` module still
/// draws: the label and its description in a wrapping left column,
/// the control in the fixed right column — vertically centered,
/// mutually truncating, never overflowing the card.
/// The two toggles window mode pins (owner ruling, 2026-11-29): the
/// GNOME walk saw no animation, so the slide is not supported there
/// and `slide_animation_enabled` reads off, while `respect_panel`
/// reads on — the window is always placed inside the work area, the
/// panel never covered. The forced checked value; `None` for a
/// toggle the mode does not pin.
pub(super) fn pinned_toggle(key: ConfigKey) -> Option<bool> {
    match key {
        ConfigKey::SlideAnimationEnabled => Some(false),
        ConfigKey::RespectPanel => Some(true),
        _ => None,
    }
}

/// The drop-down's one pin: the taskbar is always kept clear —
/// `respect_panel` reads on, and the slide's switch stays free (the app
/// draws the slide itself). The setting is not read on Windows — the usable
/// area is the work area and the `PopUp` executor translates a `Rezone` to
/// nothing — so the pin is the switch's honesty.
pub(super) fn windows_pinned_toggle(key: ConfigKey) -> Option<bool> {
    match key {
        ConfigKey::RespectPanel => Some(true),
        _ => None,
    }
}

/// The pinned toggles' one-line why, shown beside the forced state in
/// window mode. `None` for a key the mode does not pin.
pub(super) fn pinned_note(key: ConfigKey) -> Option<&'static str> {
    match key {
        ConfigKey::SlideAnimationEnabled => {
            Some("Not supported in window mode: the slide stays off, show and hide are instant.")
        }
        ConfigKey::RespectPanel => Some(
            "Not supported in window mode: on GNOME the panel is always respected, and on X11 the desktop places the window.",
        ),
        _ => None,
    }
}

/// The drop-down pin's own note: the taskbar is always kept clear, whatever
/// the file says. `None` for a key the verdict does not pin.
pub(super) fn windows_pinned_note(key: ConfigKey) -> Option<&'static str> {
    match key {
        ConfigKey::RespectPanel => Some(
            "The taskbar is always kept clear: on Windows the drawer places inside the work area, the panel never covered.",
        ),
        _ => None,
    }
}

/// The Side panel page's empty line: nothing stands in the rail, so
/// there is no row to tick or move.
pub(super) const RAIL_EMPTY_LEAD: &str = "No plugin has a side panel section yet.";

/// The mark on a listed id nothing stands behind.
pub(super) const RAIL_NOT_LOADED_MARK: &str = "not loaded";

/// The mark on a section the user's list leaves out, which the rail
/// therefore hides.
pub(super) const RAIL_HIDDEN_MARK: &str = "hidden";

/// Whether the Settings -> General -> Advanced section is shown on this
/// platform. Hidden on Windows and macOS; defaults remain `respect_panel: true`,
/// `layer: Top`, `keyboard_mode: Exclusive`.
pub(super) fn show_advanced_section() -> bool {
    show_advanced_section_for_os(std::env::consts::OS)
}

pub(super) fn show_advanced_section_for_os(os: &str) -> bool {
    !matches!(os, "windows" | "macos")
}

/// Whether the Advanced section carries the Experimental badge: everywhere it
/// is shown except on COSMIC.
pub(super) fn is_advanced_experimental() -> bool {
    is_advanced_experimental_for_desktop(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref())
}

pub(super) fn is_advanced_experimental_for_desktop(desktop: Option<&str>) -> bool {
    dropterm::core::global_shortcut::detect_environment(desktop)
        != dropterm::core::global_shortcut::Environment::Cosmic
}

impl SettingsWindow {
    /// The open page: the section cards (the Profiles and
    /// Keybindings pages carry their own bodies — their increments).
    pub(super) fn page_element(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        page: SettingsPage,
        query: &str,
        rows: &[SearchRow],
    ) -> gpui::AnyElement {
        // The style engine's node carries the shown page's word even
        // under a query — the no-match state renders before any
        // page body exists.
        let config = self.shell.read(cx).config.clone();
        // The page root's rules: `settings-page` + the page's class — its
        // background and color, unset leaving the theme's look.
        let palette = self.style_palette(cx);
        let engine = self.shell.read(cx).style_engine.borrow();
        let word = page_word(page);
        let classes = [word];
        let resolved = engine.resolve(&dropterm::core::style_engine::StyleNode {
            element: "settings-page",
            classes: &classes,
            id: None,
            inline: &[],
        });
        drop(engine);
        let paint = |value: Option<&dropterm::core::slots::SlotColor>| match value {
            Some(dropterm::core::slots::SlotColor::Token(token)) => palette.color(token),
            Some(dropterm::core::slots::SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
            None => None,
        };
        // The page's air (inner-popup-padding): 24 px sides and top and 16
        // px bottom, groups 24 px apart. The surveyed surfaces (VS Code's
        // row gutter, libadwaita's preference margin, COSMIC's space_m) all
        // sit at or above 24 px.
        let mut content = v_flex()
            .id("settings-page")
            .gap_6()
            .px_6()
            .pt_6()
            .pb_4()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll();
        if let Some(background) = paint(resolved.background.as_ref()) {
            content = content.bg(background);
        }
        if let Some(color) = paint(resolved.color.as_ref()) {
            content = content.text_color(color);
        }
        // The no-match state: under a query with no matching page, the pane
        // names the query and shows nothing else.
        let searching = !query.is_empty();
        if searching && search_filter(rows, query, page).pages.is_empty() {
            content = content.child(
                gpui::div()
                    .flex_1()
                    .min_h_0()
                    .debug_selector(|| "settings-no-match".to_string())
                    .child(
                        Empty::new().header(
                            EmptyHeader::new()
                                .title(EmptyTitle::new().child("No matching settings".to_string()))
                                .description(
                                    EmptyDescription::new()
                                        .child(format!("Nothing matches “{query}”.")),
                                ),
                        ),
                    ),
            );
            return content.into_any_element();
        }
        match page {
            SettingsPage::Profiles => {
                content = content.child(self.profiles_page(window, cx));
            }
            SettingsPage::Keybindings => {
                content = content.child(self.keybindings_page(cx));
            }
            SettingsPage::Plugins => {
                content = content.child(self.plugins_page(window, cx));
            }
            SettingsPage::SidePanel => {
                content = content.child(self.side_panel_page(&config, window, cx));
            }
            _ => {
                // The General block opens on General above its sections;
                // under a query the block stands down — its rows are
                // display verbs, never a config key's answer.
                if page == SettingsPage::Advanced && !searching {
                    content = content.child(self.general_card(cx));
                }
                for section in page_sections(page) {
                    if *section == dropterm::core::settings::Section::Advanced
                        && !show_advanced_section()
                    {
                        continue;
                    }
                    if let Some(group) =
                        self.section_group(*section, &config, window, cx, query, rows)
                    {
                        content = content.child(group);
                    }
                }
            }
        }
        content.into_any_element()
    }

    /// The Advanced page's General information card: the page opens on the
    /// block — the version, the Open config file button, the Run setup
    /// again row, the About button, and the project link — above the
    /// Advanced section. The opens are the About card's precedent (the
    /// images panel's Open): the system viewer detached, one line on
    /// refusal, the render loop never waiting.
    #[expect(
        clippy::too_many_lines,
        reason = "one card, its five rows — version, config, the wizard's row, About, the link — one bordered group, one hairline fold"
    )]
    fn general_card(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let config_path = dropterm::core::config::store::store_dir()
            .join(dropterm::core::config::store::SETTINGS_FILE);
        let config_label = config_path.display().to_string();
        let about_shell = self.shell.clone();
        // The rows in display order; the hairlines below are laid over
        // the list itself, so they recompute over what actually
        // renders.
        let mut rows: Vec<gpui::AnyElement> = vec![
            // The version row, the image's first row: the one line,
            // no description.
            gpui::div()
                .min_w_0()
                .debug_selector(|| "settings-general-version".to_string())
                .child(format!("Version {}", env!("CARGO_PKG_VERSION")))
                .into_any_element(),
            // The config file's row: the description names the exact
            // path the press opens — the About card's config line,
            // this build's own store.
            row_card(
                "Open config file",
                config_label,
                standalone_button(
                    "settings-open-config",
                    small_button("settings-open-config", "Open", move |_, _| {
                        if let Err(err) = open::that_detached(&config_path) {
                            println!("dropterm: failed to open {}: {err}", config_path.display());
                        }
                    }),
                )
                .into_any_element(),
                cx,
            )
            .into_any_element(),
        ];
        // The wizard row, moved up from the retired Setup card (the
        // review's ruling keeps the row's shape): one press opens the
        // wizard from its first askable page, an answer settling the
        // page like a first-run answer. Every desktop has the row
        // (desktop-onboarding); the pages it walks are the facts' own.
        let setup_shell = self.shell.clone();
        rows.push(
            row_card(
                "First-run setup",
                "Opens each setup question again, one page at a time. An answer applies at once."
                    .to_string(),
                standalone_button(
                    "settings-run-setup-again",
                    small_button(
                        "settings-run-setup-again",
                        "Run setup again",
                        move |_, cx| {
                            crate::onboarding::open_onboarding(
                                cx,
                                &setup_shell,
                                crate::onboarding::Origin::Replay,
                            );
                        },
                    ),
                )
                .into_any_element(),
                cx,
            )
            .into_any_element(),
        );
        rows.push(
            row_card(
                "About DropTerm",
                "The version, the config path, and the license.".to_string(),
                standalone_button(
                    "settings-open-about",
                    small_button("settings-open-about", "Open", move |_, cx| {
                        about_shell.update(cx, Shell::open_about);
                    }),
                )
                .into_any_element(),
                cx,
            )
            .into_any_element(),
        );
        // The project link's row, the image's link line: the label
        // over the one clickable URL.
        rows.push(
            v_flex()
                .min_w_0()
                .gap_0p5()
                .child(
                    gpui::div()
                        .min_w_0()
                        .truncate()
                        .text_size(gpui::px(13.))
                        .child("Project"),
                )
                .child(
                    gpui::div()
                        .id("settings-general-link")
                        .debug_selector(|| "settings-general-link".to_string())
                        .min_w_0()
                        .text_size(gpui::px(12.))
                        .text_color(cx.theme().primary)
                        .underline()
                        .cursor_pointer()
                        .child(GENERAL_PROJECT_URL)
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, _| {
                            if let Err(err) = open::that_detached(GENERAL_PROJECT_URL) {
                                println!("dropterm: failed to open {GENERAL_PROJECT_URL}: {err}");
                            }
                        }),
                )
                .into_any_element(),
        );
        let mut group = v_flex()
            .min_w_0()
            .border_1()
            .rounded_md()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .overflow_hidden();
        let last = rows.len().saturating_sub(1);
        for (index, row) in rows.into_iter().enumerate() {
            // The hairline between rows: every row but the last one
            // carries a bottom border — the group's own border closes
            // the tail.
            let hairline = index < last;
            group = group.child(
                gpui::div()
                    .min_w_0()
                    .px_4()
                    .py_3()
                    .when(hairline, |row| {
                        row.border_b_1().border_color(cx.theme().border)
                    })
                    .child(row),
            );
        }
        v_flex()
            .gap_3()
            .min_w_0()
            .child(
                gpui::div()
                    .text_size(gpui::px(15.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(cx.theme().popover_foreground)
                    .child("General information"),
            )
            .child(group)
            .into_any_element()
    }

    /// One section's content: the section's title over one bordered,
    /// rounded group of its rows with hairlines between them (the Obsidian
    /// shape). The fold-away cards retired: a window has the room for every
    /// row at once. Under a query only the keys whose row answers render —
    /// a control in a filtered row edits exactly as it does unfiltered —
    /// and a section with no answering row renders nothing, so a page
    /// hosting two sections never shows an empty card. Every row carries
    /// the test hook `settings-row-<key name>` and each section its
    /// `settings-section-<slug>`.
    fn section_group(
        &self,
        section: dropterm::core::settings::Section,
        config: &DropTermConfig,
        window: &mut Window,
        cx: &App,
        query: &str,
        rows: &[SearchRow],
    ) -> Option<gpui::AnyElement> {
        let searching = !query.is_empty();
        let keys: Vec<&ConfigKey> = section
            .keys()
            .iter()
            .filter(|key| {
                !searching
                    || rows
                        .iter()
                        .any(|row| row.key == Some(**key) && row_matches(row, query))
            })
            .collect();
        if keys.is_empty() {
            return None;
        }
        let mut body = v_flex().min_w_0();
        for (index, key) in keys.iter().enumerate() {
            // The hairline between rows: every row but the last
            // visible one carries a bottom border — the group's own
            // border closes the tail.
            let hairline = index + 1 < keys.len();
            body = body.child(
                gpui::div()
                    .min_w_0()
                    .px_4()
                    .py_3()
                    .debug_selector(move || format!("settings-row-{}", key.key_name()))
                    .when(hairline, |row| {
                        row.border_b_1().border_color(cx.theme().border)
                    })
                    .child(self.control_row(**key, config, window, cx)),
            );
        }
        let mut heading = h_flex().min_w_0().items_center().gap_2().child(
            gpui::div()
                .min_w_0()
                .text_size(gpui::px(15.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(cx.theme().popover_foreground)
                .child(section.title()),
        );
        if section == dropterm::core::settings::Section::Advanced && is_advanced_experimental() {
            heading = heading.child(
                gpui::div()
                    .debug_selector(|| "settings-advanced-experimental".to_string())
                    .text_size(gpui::px(11.))
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_color(cx.theme().muted_foreground)
                    .child("Experimental"),
            );
        }
        let section_hook = format!(
            "settings-section-{}",
            section.title().to_lowercase().replace(' ', "-")
        );
        Some(
            v_flex()
                .gap_3()
                .min_w_0()
                .debug_selector(move || section_hook.clone())
                .child(heading)
                .child(
                    // The one bordered, rounded group: the grouping
                    // indicator itself, the popover surface — the
                    // scheme-derived themes set no card token, so the
                    // popover's background is the card's.
                    v_flex()
                        .min_w_0()
                        .border_1()
                        .rounded_md()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().popover)
                        .overflow_hidden()
                        .child(body),
                )
                .into_any_element(),
        )
    }

    /// The Side panel page: the right rail's switch in one bordered card
    /// and under it the right rail's sections, one row each; then the left
    /// rail's own pair below, its switch first. The page holds no state; it
    /// reads the shell on every frame, like every other page.
    fn side_panel_page(
        &self,
        config: &DropTermConfig,
        window: &mut Window,
        cx: &App,
    ) -> gpui::AnyElement {
        let rows = self.shell.read(cx).rail_setting_rows(PanelSeat::RightRail);
        let left_rows = self.shell.read(cx).rail_setting_rows(PanelSeat::LeftRail);
        v_flex()
            .gap_4()
            .min_w_0()
            .child(
                // The row's inset: `control_row`'s card carries no
                // padding of its own, and the group pages' rows take
                // px_4 py_3 inside their card, so the words and the
                // switch clear the border. `rail_sections`' rows take
                // theirs at each row, which is why the card stays bare
                // here too.
                side_panel_card(cx, "settings-rail-switch").child(
                    gpui::div().px_4().py_3().child(self.control_row(
                        ConfigKey::PanelRailEnabled,
                        config,
                        window,
                        cx,
                    )),
                ),
            )
            .child(rail_sections(&self.shell, PanelSeat::RightRail, &rows, cx))
            .child(side_panel_card(cx, "settings-left-rail-switch").child(
                gpui::div().px_4().py_3().child(self.control_row(
                    ConfigKey::LeftRailEnabled,
                    config,
                    window,
                    cx,
                )),
            ))
            .child(rail_sections(
                &self.shell,
                PanelSeat::LeftRail,
                &left_rows,
                cx,
            ))
            .into_any_element()
    }
}
