// SPDX-License-Identifier: GPL-3.0-only

//! The Plugins page: group cards, the offered profiles, the setting editors.

use super::{
    App, Button, Context, Entity, Input, InputState, SettingsWindow, SharedString, Sizable, Switch,
    Window, h_flex, v_flex,
};

use super::controls::{primary_button, small_button};
use gpui::prelude::*;
use gpui_component::ActiveTheme as _;
use gpui_component::input::{Textarea, TextareaState};

/// Opens the plugins folder in the system's file manager, creating it
/// first because a fresh install has no `plugins/` directory yet and
/// platform openers reject a missing path.
fn open_plugins_dir(dir: &std::path::Path) {
    if let Err(err) = std::fs::create_dir_all(dir) {
        println!(
            "dropterm: plugins: the folder would not be created ({}): {err}",
            dir.display()
        );
        return;
    }
    if let Err(err) = open::that_detached(dir) {
        println!("dropterm: plugins: failed to open {}: {err}", dir.display());
    }
}

/// The one trust sentence above the first offered profile on the Plugins
/// page. An offer is a command that will run as the user: the sentence says
/// so before the first one they can add.
pub(super) const OFFER_TRUST_SENTENCE: &str =
    "Profiles a plugin offers run nothing until you add them. Read the command.";

/// The Plugins page's empty-state lead: nothing declared - no settings
/// row, no profile, no permission.
pub(super) const PLUGINS_EMPTY_LEAD: &str =
    "No plugin declares settings, profiles, or permissions yet.";

/// One line an offered profile's card shows under its name. Pure, so the
/// card's texts are pinned headlessly and the render pins only ask that the
/// lines laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum OfferLine<'a> {
    /// The full command line, in the terminal's monospace.
    Command(&'a str),
    /// The declared working directory.
    WorkingDirectory(&'a std::path::Path),
    /// One declared environment pair, rendered `KEY=VALUE`.
    Env { key: &'a str, value: &'a str },
}

impl OfferLine<'_> {
    /// Whether the line is code, shown the way the terminal would show
    /// it.
    fn monospaced(&self) -> bool {
        matches!(self, Self::Command(_) | Self::Env { .. })
    }

    /// The line's text.
    pub(super) fn text(&self) -> String {
        match self {
            Self::Command(command) => (*command).to_owned(),
            Self::WorkingDirectory(path) => format!("Working directory: {}", path.display()),
            Self::Env { key, value } => format!("{key}={value}"),
        }
    }
}

/// The lines an offered profile's card shows under its name: the full
/// command line, the working directory when the declaration sets one,
/// then each `ENV=VALUE` pair in the map's order. The command is never
/// shortened — an offer is something the user reads before anything
/// runs.
pub(super) fn offer_lines(
    declared: &dropterm::core::plugins_manifest::DeclaredProfile,
) -> Vec<OfferLine<'_>> {
    let profile = &declared.profile;
    let mut lines = vec![OfferLine::Command(&profile.command)];
    if let Some(cwd) = &profile.cwd {
        lines.push(OfferLine::WorkingDirectory(cwd));
    }
    if let Some(env) = &profile.env {
        lines.extend(env.iter().map(|(key, value)| OfferLine::Env {
            key: key.as_str(),
            value: value.as_str(),
        }));
    }
    lines
}

impl SettingsWindow {
    /// The Plugins page: the scan's declared rows over the store's current
    /// values, grouped by plugin (display name over dir id) in dir order —
    /// no interpreter, no host activity. Each row's editor matches its
    /// declared kind: a toggle, a text field, a number field, a choice
    /// strip, or a JSON text area; a rejected write sets the row's inline
    /// error and keeps the prior store value standing.
    pub(super) fn plugins_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let (manifests, values, profiles, default, user_schemes) = {
            let shell = self.shell.read(cx);
            (
                shell.plugin_manifests.clone(),
                shell.plugin_settings_values.clone(),
                // The offers' statuses read the live list on every
                // render: the config echo's reload is what refreshes
                // them, no cached status of the page's.
                shell.config.profiles.clone(),
                shell.config.default_profile.clone(),
                shell.user_schemes.clone(),
            )
        };
        let groups = dropterm::core::plugins_manifest::settings_rows(
            &manifests,
            &values,
            &profiles,
            default.as_deref(),
            &user_schemes,
        );
        let mut page = v_flex()
            .gap_4()
            .min_w_0()
            .child(self.plugins_folder_card(cx));
        if groups.is_empty() {
            return page
                .child(
                    v_flex()
                        .gap_2()
                        .min_w_0()
                        .child(
                            gpui::div()
                                .min_w_0()
                                .text_size(gpui::px(13.))
                                .text_color(cx.theme().muted_foreground)
                                .debug_selector(|| "plugins-empty".to_string())
                                .child(PLUGINS_EMPTY_LEAD),
                        )
                        .child(
                            gpui::div()
                                .min_w_0()
                                .text_size(gpui::px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(
                                    "A plugin's plugin.json settings rows, offered profiles, and permissions land here — see docs/docs/plugins.md.",
                                ),
                        ),
                )
                .into_any_element();
        }
        // One sentence per page, above the first offer it can stand
        // over: the trust review begins where the first command does.
        let mut trust_shown = false;
        for group in &groups {
            if !trust_shown && !group.profiles.is_empty() {
                page = page.child(
                    gpui::div()
                        .min_w_0()
                        .text_size(gpui::px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .child(OFFER_TRUST_SENTENCE)
                        .debug_selector(|| "plugin-offers-trust".to_string()),
                );
                trust_shown = true;
            }
            page = page.child(self.plugin_group_card(group, window, cx));
        }
        page.into_any_element()
    }

    fn plugins_folder_card(&self, cx: &App) -> gpui::AnyElement {
        let (plugins_dir, terminal_font) = {
            let shell = self.shell.read(cx);
            (
                shell.plugins_dir().to_path_buf(),
                shell.config.font_name.clone(),
            )
        };
        let home = dirs::home_dir();
        let display_path = dropterm::core::onboarding::shorten_home(&plugins_dir, home.as_deref());
        h_flex()
            .min_w_0()
            .justify_between()
            .items_center()
            .gap_4()
            .px_4()
            .py_3()
            .border_1()
            .rounded_md()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .debug_selector(|| "plugins-folder-card".to_string())
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        gpui::div()
                            .min_w_0()
                            .truncate()
                            .text_size(gpui::px(13.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(cx.theme().popover_foreground)
                            .child("Plugins folder"),
                    )
                    .child(
                        gpui::div()
                            .min_w_0()
                            .truncate()
                            .text_size(gpui::px(12.))
                            .text_color(cx.theme().muted_foreground)
                            .when(!terminal_font.is_empty(), |text| {
                                text.font_family(terminal_font)
                            })
                            .debug_selector(|| "plugins-folder-path".to_string())
                            .child(display_path),
                    ),
            )
            .child(
                gpui::div()
                    .flex_none()
                    .debug_selector(|| "plugins-open-folder".to_string())
                    .child(primary_button(
                        "plugins-open-folder",
                        "Open plugins folder",
                        move |_, _| open_plugins_dir(&plugins_dir),
                    )),
            )
            .into_any_element()
    }

    /// One plugin's group card: the display name over the dir id, the
    /// declared rows in a bordered group with hairlines between them (the
    /// section pages' own shape), and — when the plugin offers profiles —
    /// the **Offered profiles** block after them. The JSON rows' text areas
    /// are full-width editors, so their cards gap the tail below the label
    /// rather than holding it beside. A plugin that only offers renders no
    /// empty rows box. Each permission the plugin declares is a muted line
    /// under the name, the id line's own style.
    fn plugin_group_card(
        &mut self,
        group: &dropterm::core::plugins_manifest::PluginGroup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let mut rows = v_flex().min_w_0();
        let count = group.rows.len();
        for (index, row) in group.rows.iter().enumerate() {
            rows =
                rows.child(self.plugin_setting_card(&group.id, row, index + 1 < count, window, cx));
        }
        let offers = (!group.profiles.is_empty()).then(|| self.offered_profiles_block(group, cx));
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_3()
            .min_w_0()
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        gpui::div()
                            .min_w_0()
                            .truncate()
                            .text_size(gpui::px(15.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(cx.theme().popover_foreground)
                            .debug_selector({
                                let hook = format!("plugin-group-{}", group.id);
                                move || hook
                            })
                            .child(group.display_name.clone()),
                    )
                    .when(group.display_name != group.id, |head| {
                        head.child(
                            gpui::div()
                                .min_w_0()
                                .truncate()
                                .text_size(gpui::px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(group.id.clone()),
                        )
                    })
                    .children(group.permissions.iter().map(|permission| {
                        let hook = format!("plugin-permission-{}-{}", group.id, permission.slug());
                        gpui::div()
                            .min_w_0()
                            .truncate()
                            .text_size(gpui::px(12.))
                            .text_color(muted)
                            .debug_selector(move || hook.clone())
                            .child(permission.line().to_owned())
                    })),
            )
            .when(!group.rows.is_empty(), |card| {
                card.child(
                    v_flex()
                        .min_w_0()
                        .border_1()
                        .rounded_md()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().popover)
                        .overflow_hidden()
                        .child(rows),
                )
            })
            .when_some(offers, gpui::ParentElement::child)
            .into_any_element()
    }

    /// The **Offered profiles** block: one card per offer under a heading,
    /// hairlines between them — the trust review, where every other plugin
    /// declaration is reviewed. Each card carries the command in full.
    fn offered_profiles_block(
        &mut self,
        group: &dropterm::core::plugins_manifest::PluginGroup,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let block_hook = format!("plugin-offers-{}", group.id);
        let count = group.profiles.len();
        let mut cards = v_flex().min_w_0();
        for (index, offer) in group.profiles.iter().enumerate() {
            cards = cards.child(self.profile_offer_card(offer, index + 1 < count, cx));
        }
        v_flex()
            .min_w_0()
            .gap_2()
            .child(
                gpui::div()
                    .min_w_0()
                    .text_size(gpui::px(12.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child("Offered profiles")
                    .debug_selector(move || block_hook.clone()),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .border_1()
                    .rounded_md()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .overflow_hidden()
                    .child(cards),
            )
            .into_any_element()
    }

    /// One offered profile's card: the name, the declaration's lines — the
    /// command in the terminal's monospace, wrapping rather than truncating
    /// — and the state: a button **Add to profiles**, the label **Added**,
    /// a button **Update** with the hint naming the profile it replaces, or
    /// the refusal's reason with no button. Update is the quiet button: it
    /// replaces the user's own copy, so it never shouts louder than Add.
    fn profile_offer_card(
        &mut self,
        offer: &dropterm::core::plugins_manifest::ProfileOffer,
        hairline: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use dropterm::core::plugins_manifest::OfferStatus;
        let (plugin_id, declared, status) = (&offer.plugin_id, &offer.declared, &offer.status);
        let offer_id = declared.id.as_str();
        let card_hook = format!("plugin-offer-{plugin_id}-{offer_id}");
        let hook = |part: &str| format!("plugin-offer-{part}-{plugin_id}-{offer_id}");
        let terminal_font = self.shell.read(cx).config.font_name.clone();
        let name = declared.profile.name.trim();

        let mut head = v_flex().flex_1().min_w_0().gap_1().child(
            gpui::div()
                .min_w_0()
                .text_size(gpui::px(13.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(name.to_owned())
                .debug_selector(move || hook("name")),
        );
        for line in offer_lines(declared) {
            let line_hook = match &line {
                OfferLine::Command(_) => hook("command"),
                OfferLine::WorkingDirectory(_) => hook("cwd"),
                OfferLine::Env { key, .. } => {
                    format!("plugin-offer-env-{plugin_id}-{offer_id}-{key}")
                }
            };
            head = head.child(
                gpui::div()
                    .min_w_0()
                    .when(matches!(line, OfferLine::WorkingDirectory(_)), |text| {
                        text.text_size(gpui::px(12.))
                            .text_color(cx.theme().muted_foreground)
                    })
                    .when(line.monospaced() && !terminal_font.is_empty(), |text| {
                        text.font_family(terminal_font.clone())
                    })
                    .child(line.text())
                    .debug_selector(move || line_hook),
            );
        }

        let tail = match status {
            OfferStatus::Addable => gpui::div().child(
                primary_button(
                    hook("add"),
                    "Add to profiles",
                    self.offer_accept_press(plugin_id, offer_id),
                )
                .debug_selector(move || hook("add")),
            ),
            OfferStatus::Added => gpui::div()
                .text_size(gpui::px(13.))
                .text_color(cx.theme().muted_foreground)
                .child("Added")
                .debug_selector(move || hook("added")),
            OfferStatus::UpdateAvailable => v_flex()
                .items_end()
                .gap_1()
                .child(
                    small_button(
                        hook("update"),
                        "Update",
                        self.offer_accept_press(plugin_id, offer_id),
                    )
                    .debug_selector(move || hook("update")),
                )
                .child(
                    gpui::div()
                        .text_size(gpui::px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("replaces your '{name}'"))
                        .debug_selector(move || hook("update-hint")),
                ),
            OfferStatus::Refused(reason) => gpui::div()
                .max_w(gpui::px(320.))
                .text_size(gpui::px(12.))
                .text_color(cx.theme().danger)
                .child(reason.clone())
                .debug_selector(move || hook("refused")),
        };
        v_flex()
            .min_w_0()
            .px_4()
            .py_3()
            .when(hairline, |card| {
                card.border_b_1().border_color(cx.theme().border)
            })
            .child(
                h_flex()
                    .justify_between()
                    .gap_4()
                    .min_w_0()
                    .child(head)
                    .child(tail),
            )
            .debug_selector(move || card_hook)
            .into_any_element()
    }

    /// The press that accepts one offer: the shell re-reads it from the
    /// live scan and re-plans it against the live list, so nothing the
    /// card showed when it rendered is trusted at the click.
    fn offer_accept_press(
        &self,
        plugin_id: &str,
        offer_id: &str,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let target = self.shell.clone();
        let plugin_id = plugin_id.to_owned();
        let offer_id = offer_id.to_owned();
        move |_, cx| {
            target.update(cx, |shell, cx| {
                shell.profile_offer_accept(&plugin_id, &offer_id, cx);
            });
        }
    }

    /// One declared row's card: the label and description over the
    /// kind's editor, the inline error beside it, the hairline between
    /// cards. The JSON rows' text areas need the width the inline
    /// control column cannot give, so their cards gap the tail below
    /// the label.
    fn plugin_setting_card(
        &mut self,
        plugin_id: &str,
        row: &dropterm::core::plugins_manifest::PluginSettingRow,
        hairline: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let control = self.plugin_row_editor(plugin_id, row, window, cx);
        let error = self
            .shell
            .read(cx)
            .plugin_setting_error(plugin_id, &row.key)
            .cloned();
        let json_row = matches!(
            row.kind,
            dropterm::core::plugins_manifest::SettingKind::Array { .. }
                | dropterm::core::plugins_manifest::SettingKind::Object { .. }
        );
        let head = v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(
                gpui::div()
                    .min_w_0()
                    .truncate()
                    .text_size(gpui::px(13.))
                    .child(row.label.clone()),
            )
            .when_some(row.description.clone(), |col, description| {
                col.child(
                    gpui::div()
                        .min_w_0()
                        .truncate()
                        .text_size(gpui::px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .child(description),
                )
            });
        let tail = v_flex()
            .items_end()
            .gap_1()
            .child(control)
            .when_some(error, |col, error| {
                col.child(
                    gpui::div()
                        .max_w(gpui::px(320.))
                        .text_size(gpui::px(12.))
                        .text_color(cx.theme().danger)
                        .child(error),
                )
            });
        v_flex()
            .min_w_0()
            .px_4()
            .py_3()
            .when(hairline, |card| {
                card.border_b_1().border_color(cx.theme().border)
            })
            .when(json_row, gpui::Styled::gap_2)
            .child(
                h_flex()
                    .justify_between()
                    .gap_4()
                    .min_w_0()
                    .child(head)
                    .child(tail),
            )
            .into_any_element()
    }

    /// One Plugins row's editor, matched to its declared kind. The
    /// editors write through [`Shell::plugin_setting_write`] — the
    /// shell's validation is the single gate, the inline error its
    /// display.
    fn plugin_row_editor(
        &mut self,
        plugin_id: &str,
        row: &dropterm::core::plugins_manifest::PluginSettingRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use dropterm::core::plugins_manifest::SettingKind;
        let key = row.key.clone();
        match &row.kind {
            SettingKind::Boolean { .. } => {
                let checked = row.value.as_bool().unwrap_or_default();
                let target = self.shell.clone();
                let owner_id = plugin_id.to_owned();
                Switch::new(SharedString::from(format!(
                    "plugin-setting-{plugin_id}-{key}"
                )))
                .checked(checked)
                .on_click(move |next: &bool, _window, cx| {
                    target.update(cx, |shell, cx| {
                        shell.plugin_setting_write(&owner_id, &key, serde_json::json!(next), cx);
                    });
                })
                .into_any_element()
            }
            SettingKind::Enum { values, .. } => {
                let target = self.shell.clone();
                let current = row.value.as_str().map(std::borrow::ToOwned::to_owned);
                let mut strip = h_flex().gap_1().min_w_0().flex_wrap();
                for word in values {
                    let selected = current.as_deref() == Some(word.as_str());
                    strip = strip.child(
                        Button::new(SharedString::from(format!(
                            "plugin-enum-{plugin_id}-{key}-{word}"
                        )))
                        .label(word.clone())
                        .when(selected, gpui_component::button::ButtonVariants::primary)
                        .small()
                        .on_click({
                            let target = target.clone();
                            let plugin_id = plugin_id.to_owned();
                            let key = key.clone();
                            let word = word.clone();
                            move |_, _window, cx| {
                                target.update(cx, |shell, cx| {
                                    shell.plugin_setting_write(
                                        &plugin_id,
                                        &key,
                                        serde_json::json!(word),
                                        cx,
                                    );
                                });
                            }
                        }),
                    );
                }
                strip.into_any_element()
            }
            SettingKind::Number { .. } => {
                let seed = match row.value.as_f64() {
                    Some(number) if number.fract() == 0.0 => format!("{number:.0}"),
                    Some(number) => format!("{number}"),
                    None => String::new(),
                };
                let state = self.ensure_plugin_text_input(plugin_id, &key, &seed, window, cx);
                Input::new(&state).w(gpui::px(160.)).into_any_element()
            }
            SettingKind::String { .. } => {
                let seed = row.value.as_str().unwrap_or_default().to_owned();
                let state = self.ensure_plugin_text_input(plugin_id, &key, &seed, window, cx);
                Input::new(&state).w(gpui::px(240.)).into_any_element()
            }
            kind @ (SettingKind::Array { .. } | SettingKind::Object { .. }) => {
                let seed = serde_json::to_string_pretty(&row.value).unwrap_or_default();
                let state = self.ensure_plugin_json_input(plugin_id, &key, &seed, window, cx);
                let kind_word = match kind {
                    SettingKind::Array { .. } => "array",
                    SettingKind::Object { .. } => "object",
                    _ => unreachable!("the outer pattern matched only these two"),
                };
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        gpui::div()
                            .min_w_0()
                            .text_size(gpui::px(12.))
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("JSON {kind_word} — one value, enter to commit")),
                    )
                    .child(Textarea::new(&state).h(gpui::px(96.)).w_full())
                    .into_any_element()
            }
        }
    }

    /// The text editors' lazy build: one `InputState` per `(plugin id,
    /// key)`, seeded from the row source, subscribed to the shell's write
    /// path — string rows write their text verbatim, number rows write the
    /// parsed number and let a non-parseable string fall to the shell's
    /// wrong-type error.
    fn ensure_plugin_text_input(
        &mut self,
        plugin_id: &str,
        key: &str,
        seed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some((_, state)) = self
            .plugin_text_inputs
            .iter()
            .find(|((id, row), _)| *id == plugin_id && *row == key)
        {
            return state.clone();
        }
        let state = cx.new(|cx| InputState::new(window, cx).default_value(seed.to_string()));
        let row_key = (plugin_id.to_owned(), key.to_owned());
        let closure_key = row_key.clone();
        cx.subscribe_in(
            &state,
            window,
            move |this: &mut Self,
                  emitter: &Entity<InputState>,
                  event: &gpui_component::input::InputEvent,
                  _window: &mut gpui::Window,
                  cx: &mut gpui::Context<Self>| {
                if matches!(
                    event,
                    gpui_component::input::InputEvent::Change
                        | gpui_component::input::InputEvent::PressEnter { .. }
                ) {
                    let text = emitter.read(cx).value().to_string();
                    let (plugin_id, key) = closure_key.clone();
                    this.shell.update(cx, |shell, cx| {
                        // The number gate: a parseable text writes the
                        // number; anything else writes the string — the
                        // shell's row-type check rejects it with the
                        // inline error.
                        let value = text
                            .parse::<f64>()
                            .map(serde_json::Value::from)
                            .unwrap_or(serde_json::Value::String(text.clone()));
                        shell.plugin_setting_write(&plugin_id, &key, value, cx);
                    });
                }
            },
        )
        .detach();
        self.plugin_text_inputs.push((row_key, state.clone()));
        state
    }

    /// The JSON editors' lazy build: one `TextareaState` per
    /// `(plugin id, key)`, seeded with the resolved value's pretty
    /// JSON; the edit parses as JSON and writes — a parse failure
    /// writes the raw text, the shell's row-type check rejects it,
    /// the prior store value stands with the inline error.
    fn ensure_plugin_json_input(
        &mut self,
        plugin_id: &str,
        key: &str,
        seed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if let Some((_, state)) = self
            .plugin_json_inputs
            .iter()
            .find(|((id, row), _)| *id == plugin_id && *row == key)
        {
            return state.clone();
        }
        let state = cx.new(|cx| TextareaState::new(window, cx).default_value(seed.to_string()));
        let row_key = (plugin_id.to_owned(), key.to_owned());
        let closure_key = row_key.clone();
        cx.subscribe_in(
            &state,
            window,
            move |this: &mut Self,
                  emitter: &Entity<TextareaState>,
                  event: &gpui_component::input::InputEvent,
                  _window: &mut gpui::Window,
                  cx: &mut gpui::Context<Self>| {
                if matches!(
                    event,
                    gpui_component::input::InputEvent::Change
                        | gpui_component::input::InputEvent::PressEnter { .. }
                ) {
                    let text = emitter.read(cx).value().to_string();
                    let (plugin_id, key) = closure_key.clone();
                    this.shell.update(cx, |shell, cx| {
                        let value = serde_json::from_str::<serde_json::Value>(&text)
                            .unwrap_or(serde_json::Value::String(text.clone()));
                        shell.plugin_setting_write(&plugin_id, &key, value, cx);
                    });
                }
            },
        )
        .detach();
        self.plugin_json_inputs.push((row_key, state.clone()));
        state
    }
}
