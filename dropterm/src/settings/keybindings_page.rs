// SPDX-License-Identifier: GPL-3.0-only

//! The Keybindings page: rows, live sections, the capture chip, the echo refresh.

use super::{App, Button, Entity, Input, SettingsWindow, Shell, Sizable, h_flex, v_flex};

use super::controls::small_button;
#[cfg(target_os = "linux")]
use super::controls::standalone_button;
use gpui::prelude::*;
use gpui_component::ActiveTheme as _;

/// The conflict line's holder label: the binding row's label, else
/// the script command's name, else the id verbatim — the holder a
/// conflict names, read the way the page's own rows render it.
fn keybind_holder_label(holder: &str) -> String {
    dropterm::core::keybinds::binding_rows()
        .iter()
        .find(|row| row.id == holder)
        .map_or_else(
            || {
                dropterm::core::keybinds::command_name_from_id(holder)
                    .unwrap_or(holder)
                    .to_string()
            },
            |row| row.label.to_string(),
        )
}

/// The keybind rows' binding chip — a Kit button in the accent custom
/// variant, focusable with a visible ring and Enter/Space pressable, where
/// a mouse-only div stood: arming a capture was the one bindable action a
/// keyboard could not reach. The keybind, script-command, and panel rows
/// share it over their own ids and chords.
fn capture_chip(
    id: impl Into<gpui::ElementId>,
    chord: impl Into<gpui::SharedString>,
    target: &Entity<Shell>,
    capture_id: String,
    cx: &App,
) -> Button {
    let target = target.clone();
    crate::theme_gen::solid_custom_button(
        Button::new(id)
            .label(chord)
            .xsmall()
            .on_click(move |_: &gpui::ClickEvent, window, cx| {
                target.update(cx, |shell, cx| {
                    shell.keybind_capture_start(capture_id.clone(), window, cx);
                });
            }),
        cx.theme().accent,
        cx.theme().accent_foreground,
        cx,
    )
}

/// A live section's heading on the Keybindings page: the muted
/// small-caps line above a dynamic family's rows.
fn live_section_heading(title: &'static str, cx: &App) -> gpui::Div {
    gpui::div()
        .px_2()
        .pt_2()
        .text_size(gpui::px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(title)
}

/// Pure view model for the macOS/Windows Global summon-hotkey row on
/// Settings -> Keybindings.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(any(target_os = "macos", target_os = "windows", test)),
    expect(
        dead_code,
        reason = "rendered by the macOS/Windows Keybindings Global row and pinned by Linux unit tests"
    )
)]
pub(crate) struct SummonGlobalModel {
    pub chord: String,
    pub customized: bool,
    pub armed: bool,
    pub error: Option<String>,
    pub status_line: Option<String>,
}

impl SummonGlobalModel {
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows", test)),
        expect(
            dead_code,
            reason = "called by the macOS/Windows Keybindings Global row and Linux unit tests"
        )
    )]
    pub(crate) fn from_state(
        chord: &str,
        default_chord: &str,
        armed: bool,
        error: Option<&str>,
        registration: &dropterm::core::hotkey::RegistrationState,
    ) -> Self {
        Self {
            chord: chord.to_string(),
            customized: dropterm::core::hotkey::is_customized(chord, default_chord),
            armed,
            error: error.map(str::to_string),
            status_line: dropterm::core::hotkey::registration_status_line(registration),
        }
    }
}

/// Whether the macOS/Windows Global summon-hotkey row matches a search query.
#[cfg_attr(
    not(any(target_os = "macos", target_os = "windows", test)),
    expect(
        dead_code,
        reason = "called by the macOS/Windows Keybindings page and Linux unit tests"
    )
)]
pub(crate) fn summon_global_matches_search(query: &str, chord: &str) -> bool {
    let chord_lower = chord.to_lowercase();
    query.split_whitespace().all(|word| {
        let word = word.to_lowercase();
        "toggle the overlay".contains(&word)
            || "summon".contains(&word)
            || "hotkey".contains(&word)
            || chord_lower.contains(&word)
    })
}

/// One Panel's row in the Keybindings editor (panel-float decision
/// 13): what the row paints, decided off the registry and the custom
/// map alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PanelKeybindRow {
    /// The capture's id: `panel/<id>`, the palette row's own.
    pub id: String,
    /// The Panel's title.
    pub label: String,
    /// The chip's text: the effective chord, or `None` unbound.
    pub chord: String,
    /// Whether a custom entry stands, so the row shows its Revert.
    pub customized: bool,
    /// Whether the row has a chord to clear, so the row shows its Clear.
    /// A cleared row reads `None` and shows none.
    pub clearable: bool,
}

/// The Panels' rows for the Keybindings editor (panel-float decision
/// 13): one per standing Panel, in the registry's order, narrowed by
/// the search over the title as the builtin rows' search narrows
/// theirs; none while no Panel stands.
pub(crate) fn panel_keybind_rows(
    panels: &[crate::panels::PanelRow],
    custom: &std::collections::BTreeMap<String, dropterm::core::keybinds::Binding>,
    search: &str,
) -> Vec<PanelKeybindRow> {
    let query = search.to_lowercase();
    panels
        .iter()
        .filter(|panel| query.is_empty() || panel.title.to_lowercase().contains(&query))
        .map(|panel| {
            let id = dropterm::core::keybinds::panel_id(&panel.id);
            PanelKeybindRow {
                chord: dropterm::core::keybinds::effective_binding_display(&id, custom),
                clearable: dropterm::core::keybinds::effective_binding(&id, custom).is_some(),
                customized: custom.contains_key(&id),
                id,
                label: panel.title.clone(),
            }
        })
        .collect()
}

impl SettingsWindow {
    /// The Keybindings page: the search box, the grouped rows (a row's
    /// binding text is the arm affordance; the Clear rides beside it while
    /// the row has a chord, the Revert while a custom entry exists), the
    /// armed hint, and the conflict's inline error — core's registry
    /// rendering, core's verdicts writing. Under the sidebar's query the
    /// page answers it with its own rows and its own box hides for the
    /// duration.
    pub(super) fn keybindings_page(&self, cx: &App) -> gpui::AnyElement {
        let shell = self.shell.read(cx);
        let custom = shell.config.custom_key_binds.clone();
        // The query the page answers: the sidebar's query while it stands —
        // the page's own box hides so the two never compete — else the
        // page's own text. The own text survives the detour untouched and
        // governs again on the global query's clear.
        let global_search = shell.settings.search.clone();
        let searching_globally = !global_search.is_empty();
        let search = if searching_globally {
            global_search
        } else {
            shell.settings.keybind_search.clone()
        };
        let armed = shell.settings.keybind_capture.clone();
        let conflict = shell.settings.keybind_conflict.clone();
        let mut page = v_flex().gap_3().min_w_0();
        if !searching_globally {
            page = page.child(
                h_flex()
                    .debug_selector(|| "settings-keybind-search".to_string())
                    .child(Input::new(&self.keybind_search).w_full()),
            );
        }
        if armed.is_some() {
            page = page.child(self.capture_banner(cx));
        }
        if let Some((id, holder)) = conflict {
            let holder_label = keybind_holder_label(&holder);
            page = page.child(
                gpui::div()
                    .text_size(gpui::px(13.))
                    .text_color(cx.theme().danger)
                    .child(format!("That chord is held by {holder_label} ({id})")),
            );
        }
        if let Some(group) = self.global_group(&search, cx) {
            page = page.child(group);
        }
        let mut row_ix = 0;
        for row in dropterm::core::keybinds::binding_rows() {
            if !dropterm::core::keybinds::row_matches_search(row, &search) {
                continue;
            }
            // The row's hook: the test platform reads the page's filtered
            // rows through it.
            let row_hook = format!("settings-keybind-row-{}", row.id);
            page = page.child(gpui::div().debug_selector(move || row_hook.clone()).child(
                self.keybind_row(
                    row,
                    row_ix,
                    armed.as_deref() == Some(row.id),
                    custom.contains_key(row.id),
                    &custom,
                    cx,
                ),
            ));
            row_ix += 1;
        }
        // The runtime section: one row per live command, beside the
        // builtins — the capture flow serves it exactly as the builtin rows
        // (a command ships unbound, so only a custom entry can hold its
        // chord). The search matches a command's name or description, the
        // builtin rows' own rule.
        let commands = shell.script_commands.clone();
        let query = search.to_lowercase();
        let matches = |command: &dropterm::core::keybinds::CommandRow| {
            query.is_empty()
                || command.name.to_lowercase().contains(&query)
                || command.description.to_lowercase().contains(&query)
        };
        if commands.iter().any(&matches) {
            page = page.child(live_section_heading("Script commands", cx));
            for command in &commands {
                if !matches(command) {
                    continue;
                }
                page = page.child(self.command_row(
                    command,
                    row_ix,
                    armed.as_deref() == Some(command.id().as_str()),
                    &custom,
                    cx,
                ));
                row_ix += 1;
            }
        }
        // The Panels (panel-float decision 13) follow the script
        // commands.
        if let Some(section) =
            self.panel_section(shell, &custom, &search, armed.as_deref(), &mut row_ix, cx)
        {
            page = page.child(section);
        }
        page.into_any_element()
    }

    fn capture_banner(&self, cx: &App) -> gpui::Div {
        let target = self.shell.clone();
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .text_size(gpui::px(13.))
            .child("Press the chord to bind — Escape cancels")
            .child(small_button(
                "keybind-capture-cancel",
                "Cancel",
                move |window, cx| {
                    target.update(cx, |shell, cx| shell.keybind_capture_end(window, cx));
                },
            ))
    }

    /// The Panels' live section (panel-float decision 13): the heading
    /// and one row per standing Panel, titled with the Panel's title
    /// and bound under `panel/<id>`. `None` while no Panel stands, so
    /// the page is as it was with none.
    fn panel_section(
        &self,
        shell: &Shell,
        custom: &std::collections::BTreeMap<String, dropterm::core::keybinds::Binding>,
        search: &str,
        armed: Option<&str>,
        row_ix: &mut usize,
        cx: &App,
    ) -> Option<gpui::AnyElement> {
        let rows = panel_keybind_rows(shell.panels.rows(), custom, search);
        if rows.is_empty() {
            return None;
        }
        let mut section = v_flex().child(live_section_heading("Plugin panels", cx));
        for row in &rows {
            section =
                section.child(self.panel_row(row, *row_ix, armed == Some(row.id.as_str()), cx));
            *row_ix += 1;
        }
        Some(section.into_any_element())
    }

    /// A keybind row's Clear: the Kit's small secondary button, Revert's
    /// own style, ahead of Revert on the row. Every row builder adds it
    /// under its own predicate, so the three row kinds offer one button and
    /// the shell's one verb.
    fn keybind_clear_button(&self, id: &str, row_ix: usize) -> Button {
        let target = self.shell.clone();
        let press_id = id.to_owned();
        let selector_id = id.to_owned();
        small_button(("keybind-clear", row_ix), "Clear", move |_, cx| {
            target.update(cx, |shell, cx| shell.keybind_clear(&press_id, cx));
        })
        .debug_selector(move || format!("settings-keybind-clear-{selector_id}"))
    }

    /// One Panel's row (panel-float decision 13): a single label, the
    /// Panel's title, with the binding chip beside it. The capture and
    /// revert affordances are [`Self::keybind_row`]'s and
    /// [`Self::command_row`]'s, over the owned `panel/<id>`, and the
    /// Clear stands while the row has a chord; a Panel has one label,
    /// so nothing stacks under it.
    fn panel_row(
        &self,
        row: &PanelKeybindRow,
        row_ix: usize,
        is_armed: bool,
        cx: &App,
    ) -> impl IntoElement {
        let mut element = h_flex()
            .gap_2()
            .px_2()
            .py_2()
            .rounded_sm()
            .min_w_0()
            .bg(cx.theme().popover)
            .child(
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(gpui::px(13.))
                    .child(row.label.clone()),
            )
            .child(capture_chip(
                ("keybind-bind", row_ix),
                row.chord.clone(),
                &self.shell,
                row.id.clone(),
                cx,
            ));
        if row.clearable {
            element = element.child(self.keybind_clear_button(&row.id, row_ix));
        }
        if row.customized {
            let target = self.shell.clone();
            let revert_id = row.id.clone();
            let selector_id = row.id.clone();
            element = element.child(
                small_button(("keybind-revert", row_ix), "Revert", move |_, cx| {
                    target.update(cx, |shell, cx| shell.keybind_revert(&revert_id, cx));
                })
                .debug_selector(move || format!("settings-keybind-revert-{selector_id}")),
            );
        }
        if is_armed {
            element = element.child(
                gpui::div()
                    .text_size(gpui::px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child("capturing…"),
            );
        }
        element
    }

    /// One script-command row: the command's slug and its description
    /// stacked in the label column, the binding chip beside it, with the
    /// capture, clear, and revert affordances identical to
    /// [`Self::keybind_row`]'s, over the owned `script/<name>` id.
    fn command_row(
        &self,
        command: &dropterm::core::keybinds::CommandRow,
        row_ix: usize,
        is_armed: bool,
        custom: &std::collections::BTreeMap<String, dropterm::core::keybinds::Binding>,
        cx: &App,
    ) -> impl IntoElement {
        let id = command.id();
        let capture_id = id.clone();
        let mut element = h_flex()
            .gap_2()
            .px_2()
            .py_2()
            .rounded_sm()
            .min_w_0()
            .bg(cx.theme().popover)
            .child(
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        gpui::div()
                            .truncate()
                            .text_size(gpui::px(13.))
                            .child(command.name.clone()),
                    )
                    .child(
                        gpui::div()
                            .truncate()
                            .text_size(gpui::px(12.))
                            .text_color(cx.theme().muted_foreground)
                            .child(command.description.clone()),
                    ),
            )
            .child(capture_chip(
                ("keybind-bind", row_ix),
                dropterm::core::keybinds::effective_binding_display(&id, custom),
                &self.shell,
                capture_id,
                cx,
            ));
        if dropterm::core::keybinds::effective_binding(&id, custom).is_some() {
            element = element.child(self.keybind_clear_button(&id, row_ix));
        }
        if custom.contains_key(id.as_str()) {
            let target = self.shell.clone();
            let revert_id = id.clone();
            let selector_id = id.clone();
            element = element.child(
                small_button(("keybind-revert", row_ix), "Revert", move |_, cx| {
                    target.update(cx, |shell, cx| shell.keybind_revert(&revert_id, cx));
                })
                .debug_selector(move || format!("settings-keybind-revert-{selector_id}")),
            );
        }
        if is_armed {
            element = element.child(
                gpui::div()
                    .text_size(gpui::px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child("capturing…"),
            );
        }
        element
    }

    /// The Global group: the summon key's row — the custom map's own-stem
    /// toggle chords read-only (`None` while unbound), the environment's
    /// walk beneath, and on COSMIC the keyboard page's deep link. The
    /// writer module's capture replaces the read-only chip with the arm
    /// affordance.
    // The summon key's road is a Linux-session shape.
    #[cfg(target_os = "linux")]
    fn summon_group(&self, cx: &App) -> gpui::AnyElement {
        let summon = &self.shell.read(cx).settings.summon;
        let binding_text = if summon.display.is_empty() {
            "None".to_string()
        } else {
            summon.display.join(" / ")
        };
        let mut group = v_flex().gap_1().min_w_0();
        group = group.child(
            gpui::div()
                .text_size(gpui::px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("Global"),
        );
        group = group.child(
            h_flex()
                .gap_2()
                .px_2()
                .py_2()
                .rounded_sm()
                .min_w_0()
                .bg(cx.theme().popover)
                .child(
                    gpui::div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(gpui::px(13.))
                        .child("Toggle the overlay"),
                )
                .child(
                    gpui::div()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(cx.theme().accent)
                        .text_color(cx.theme().accent_foreground)
                        .text_size(gpui::px(12.))
                        .child(binding_text),
                ),
        );
        for step in dropterm::core::global_shortcut::summon_walk(summon.environment) {
            group = group.child(
                gpui::div()
                    .text_size(gpui::px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child(*step),
            );
        }
        if summon.environment == dropterm::core::global_shortcut::Environment::Cosmic {
            group = group.child(standalone_button(
                "summon-open-keyboard",
                small_button("summon-open-keyboard", "Open keyboard settings", |_, _| {
                    // The COSMIC deep link: the keyboard page the walk
                    // describes. A detached spawn — the settings app
                    // outlives DropTerm as a matter of course, and a
                    // failure is a logged line, never a surface.
                    if let Err(err) = std::process::Command::new("cosmic-settings")
                        .arg("keyboard")
                        .spawn()
                    {
                        eprintln!("dropterm: cosmic-settings spawn failed: {err}");
                    }
                }),
            ));
        }
        if summon.marker {
            group = group.child(self.summon_revert_button());
        }
        // The summon page alone: "Set up the summon key…" opens the
        // wizard's summon page from the settings panel, with a Close button
        // and no forward button. Closing from this origin persists nothing.
        // The dropdown leaves first: the wizard opens as a popup over the
        // standing Settings — nothing is left to dismiss, and a commit or a
        // "Check again" there refreshes the Global group's chord through
        // the snapshot this popup already reads.
        let shell = self.shell.clone();
        group = group.child(standalone_button(
            "summon-open-onboarding",
            small_button(
                "summon-open-onboarding",
                "Set up the summon key…",
                move |_, cx| {
                    crate::onboarding::open_onboarding(
                        cx,
                        &shell,
                        crate::onboarding::Origin::SummonKey,
                    );
                },
            ),
        ));
        group.into_any_element()
    }

    /// The revert verb: offered only while the writer's own marker entry
    /// exists; it removes exactly that entry through the seam and refreshes
    /// this row's read in the same pass.
    // The summon key's road is a Linux-session shape.
    #[cfg(target_os = "linux")]
    fn summon_revert_button(&self) -> gpui::AnyElement {
        let shell = self.shell.clone();
        standalone_button(
            "summon-remove-marker",
            small_button(
                "summon-remove-marker",
                "Remove the key DropTerm set",
                move |_, cx| {
                    let Some(stem) = dropterm::core::global_shortcut::own_exe_stem() else {
                        return;
                    };
                    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
                        return;
                    };
                    let path = dropterm::core::global_shortcut::custom_shortcuts_path(&home);
                    match dropterm::core::global_shortcut::write_custom(&path, |custom| {
                        dropterm::core::global_shortcut::revert_plan(custom, &stem)
                    }) {
                        dropterm::core::global_shortcut::WriteOutcome::Written(_) => {
                            let snapshot = crate::app_shell::load_summon_snapshot();
                            shell.update(cx, |shell, _| shell.settings.summon = snapshot);
                        }
                        outcome => {
                            eprintln!("dropterm: summon revert refused or failed: {outcome:?}");
                        }
                    }
                },
            ),
        )
        .into_any_element()
    }

    /// One keybindings row: the action's label in a filling, truncating
    /// column, the binding chip (the arm affordance) at the right edge, the
    /// Clear ahead of the Revert while the row has a chord, the Revert
    /// while a custom entry exists, the armed hint while it captures.
    fn keybind_row(
        &self,
        row: &dropterm::core::keybinds::BindingRow,
        row_ix: usize,
        is_armed: bool,
        customized: bool,
        custom: &std::collections::BTreeMap<String, dropterm::core::keybinds::Binding>,
        cx: &App,
    ) -> impl IntoElement {
        let id = row.id;
        let mut element = h_flex()
            .gap_2()
            .px_2()
            .py_2()
            .rounded_sm()
            .min_w_0()
            .bg(cx.theme().popover)
            .child(
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(gpui::px(13.))
                    .child(row.label),
            )
            .child(capture_chip(
                ("keybind-bind", row_ix),
                dropterm::core::keybinds::effective_binding_display(row.id, custom),
                &self.shell,
                id.to_string(),
                cx,
            ));
        if dropterm::core::keybinds::effective_binding(row.id, custom).is_some() {
            element = element.child(self.keybind_clear_button(row.id, row_ix));
        }
        if customized {
            let target = self.shell.clone();
            let id = row.id;
            element = element.child(
                small_button(("keybind-revert", row_ix), "Revert", move |_, cx| {
                    target.update(cx, |shell, cx| shell.keybind_revert(id, cx));
                })
                .debug_selector(move || format!("settings-keybind-revert-{id}")),
            );
        }
        if is_armed {
            element = element.child(
                gpui::div()
                    .text_size(gpui::px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child("capturing…"),
            );
        }
        element
    }

    /// The Global summon group above the in-app groups, filtered by `search`.
    fn global_group(&self, search: &str, cx: &App) -> Option<gpui::AnyElement> {
        #[cfg(target_os = "linux")]
        {
            if search.is_empty() || "toggle the overlay".contains(&search.to_lowercase()) {
                return Some(self.summon_group(cx));
            }
            None
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            let chord = &self.shell.read(cx).config.hotkey;
            if summon_global_matches_search(search, chord) {
                return Some(self.summon_hotkey_group(cx));
            }
            None
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = (search, cx);
            None
        }
    }

    /// The Global summon-hotkey group on macOS and Windows: a clickable
    /// key-capture chip, conditional Revert to the platform default,
    /// inline refusal feedback, and the live OS registration status line.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn summon_hotkey_group(&self, cx: &App) -> gpui::AnyElement {
        let shell = self.shell.read(cx);
        let model = SummonGlobalModel::from_state(
            &shell.config.hotkey,
            dropterm::core::config::DEFAULT_HOTKEY,
            shell.settings.keybind_capture.as_deref() == Some(super::SUMMON_HOTKEY_CAPTURE_ID),
            shell.settings.summon_hotkey_error.as_deref(),
            &shell.hotkey_state,
        );
        let target = self.shell.clone();
        let chip = capture_chip(
            "settings-summon-hotkey-chip",
            model.chord,
            &self.shell,
            super::SUMMON_HOTKEY_CAPTURE_ID.to_string(),
            cx,
        );
        let mut right = h_flex().items_center().gap_2().child(chip);
        if model.armed {
            right = right.child(
                gpui::div()
                    .text_size(gpui::px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child("capturing…"),
            );
        }
        if model.customized {
            right = right.child(small_button(
                "settings-summon-hotkey-revert",
                "Revert",
                move |_, cx| {
                    target.update(cx, Shell::summon_hotkey_revert);
                },
            ));
        }
        let row = h_flex()
            .debug_selector(|| "settings-keybind-row-global-summon".to_string())
            .items_center()
            .justify_between()
            .gap_3()
            .px_2()
            .py_1p5()
            .rounded_md()
            .child(
                gpui::div()
                    .text_size(gpui::px(13.))
                    .child("Toggle the overlay"),
            )
            .child(right);
        let mut group = v_flex()
            .gap_2()
            .child(live_section_heading("Global", cx))
            .child(row);
        if let Some(error) = model.error {
            group = group.child(
                gpui::div()
                    .px_2()
                    .text_size(gpui::px(12.))
                    .text_color(cx.theme().danger)
                    .child(error),
            );
        }
        if let Some(status) = model.status_line {
            let color = if matches!(
                shell.hotkey_state,
                dropterm::core::hotkey::RegistrationState::Refused(_, _)
            ) {
                cx.theme().danger
            } else {
                cx.theme().muted_foreground
            };
            group = group.child(
                gpui::div()
                    .px_2()
                    .text_size(gpui::px(12.))
                    .text_color(color)
                    .child(status),
            );
        }
        group.into_any_element()
    }
}
