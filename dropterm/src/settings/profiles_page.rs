// SPDX-License-Identifier: GPL-3.0-only

//! The Profiles page and its form: rows, inputs, suggestions, env rows, plugin picks.

use super::{
    App, Checkbox, ConfigKey, Context, Entity, FormInputs, Input, InputState, PickInputs, Profile,
    ProfileField, Select, SelectEvent, SelectState, SettingsWindow, SharedString, Shell, Slider,
    SliderEvent, SliderState, SliderValue, Switch, Window, h_flex, profile_scheme_selected,
    settings, slider_band, v_flex,
};

use super::controls::{danger_button, primary_button, small_button};

use gpui::prelude::*;
use gpui_component::ActiveTheme as _;
use gpui_component::Disableable;
use std::iter::once;

/// The profile form's font-family dropdown: its leading row, which
/// unsets the field (follow the global family).
pub(super) const PROFILE_FONT_GLOBAL_ROW: &str = "Use the global font";

/// The whole-number opacity a slider position stands for: the global
/// slider's own release conversion ([`settings::slider_release_write`]),
/// so a profile figure and a global commit round alike. `None` for a
/// range value, which the form's single-thumb slider never carries.
pub(super) fn opacity_figure(value: SliderValue) -> Option<u8> {
    let SliderValue::Single(position) = value else {
        return None;
    };
    match settings::slider_release_write(ConfigKey::Opacity, position) {
        Some(settings::PlannedWrite::Opacity(figure)) => Some(figure),
        _ => None,
    }
}

/// One labeled field row with its control and, when a Save rejected
/// it, the inline error under the control: the label in a fixed
/// left column, the control filling the rest, the error indented to
/// the control's column.
pub(super) fn field_row(
    label: &str,
    control: impl IntoElement,
    error: Option<String>,
    cx: &App,
) -> impl IntoElement {
    let mut row = v_flex().gap_1().min_w_0().child(
        h_flex()
            .gap_3()
            .child(
                gpui::div()
                    .w(gpui::px(112.))
                    .flex_none()
                    .text_size(gpui::px(13.))
                    .child(label.to_string()),
            )
            .child(h_flex().flex_1().min_w_0().child(control)),
    );
    if let Some(error) = error {
        row = row.child(
            h_flex()
                .gap_3()
                .child(gpui::div().w(gpui::px(112.)).flex_none())
                .child(
                    gpui::div()
                        .flex_1()
                        .min_w_0()
                        .text_size(gpui::px(12.))
                        .text_color(cx.theme().danger)
                        .child(error),
                ),
        );
    }
    row
}

pub(super) fn placeholder_row(key: ConfigKey) -> impl IntoElement {
    h_flex().child(key.label())
}

/// The profile form's font-family rows and the row the draft selects:
/// the "Use the global font" row, then the ledger's families, and the
/// draft's own family where the list holds it, the global row where
/// it does not. The form's build seeds its dropdown from it, and so
/// does every later scan that lands.
pub(super) fn form_font_seed(
    families: &[String],
    font_name: Option<&str>,
) -> (Vec<SharedString>, usize) {
    let options: Vec<SharedString> = once(PROFILE_FONT_GLOBAL_ROW.to_string())
        .chain(families.iter().cloned())
        .map(SharedString::from)
        .collect();
    let selected = settings::profile_font_selected(font_name, families);
    (options, selected)
}

/// One profile row's action cluster, right of the name: Clone, the
/// delete pair (Arm → Confirm/Keep, the confirm in the danger
/// style), and the reorder pair — one Vec so [`SettingsWindow::
/// profile_row`] stays a layout function.
pub(super) fn profile_action_buttons(
    target: &Entity<Shell>,
    index: usize,
    armed: bool,
) -> Vec<gpui_component::button::Button> {
    let mut buttons = Vec::new();
    let clone = target.clone();
    buttons.push(small_button(
        ("profile-clone", index),
        "Clone",
        move |_, cx| {
            clone.update(cx, |shell, cx| shell.profile_clone(index, cx));
        },
    ));
    if armed {
        let confirm = target.clone();
        let keep = target.clone();
        buttons.push(danger_button(
            ("profile-delete-confirm", index),
            "Confirm delete",
            move |_, cx| {
                confirm.update(cx, |shell, cx| shell.profile_delete_confirm(index, cx));
            },
        ));
        buttons.push(small_button(
            ("profile-delete-keep", index),
            "Keep",
            move |_, cx| {
                keep.update(cx, Shell::profile_delete_keep);
            },
        ));
    } else {
        let arm = target.clone();
        buttons.push(small_button(
            ("profile-delete-arm", index),
            "Delete",
            move |_, cx| {
                arm.update(cx, |shell, cx| shell.profile_delete_arm(index, cx));
            },
        ));
    }
    let up = target.clone();
    let down = target.clone();
    buttons.push(small_button(
        ("profile-reorder-up", index),
        "Up",
        move |_, cx| {
            up.update(cx, |shell, cx| {
                shell.profile_reorder(index, settings::ReorderDirection::Up, cx);
            });
        },
    ));
    buttons.push(small_button(
        ("profile-reorder-down", index),
        "Down",
        move |_, cx| {
            down.update(cx, |shell, cx| {
                shell.profile_reorder(index, settings::ReorderDirection::Down, cx);
            });
        },
    ));
    buttons
}

impl SettingsWindow {
    /// The Profiles page: the default-profile picker and Add button
    /// (disabled while the draft lock holds), one row per profile
    /// (name, prompt line, the edit-select/clone/delete/reorder
    /// affordances), and the open draft's form below — every gesture
    /// landing in the shell's methods over core's model.
    pub(super) fn profiles_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let (locked, profiles, selection, armed, draft) = {
            let shell = self.shell.read(cx);
            (
                shell.settings.profile_draft.is_some(),
                shell.config.profiles.clone(),
                shell.settings.profile_selection,
                shell.settings.profile_delete_armed,
                shell.settings.profile_draft.clone(),
            )
        };

        let mut page = v_flex().gap_3().min_w_0();
        let add_target = self.shell.clone();
        page = page.child(
            h_flex()
                .gap_3()
                .child(Select::new(&self.default_picker).flex_1().min_w_0())
                .child(
                    primary_button("profile-add", "Add profile", move |_, cx| {
                        add_target.update(cx, Shell::profile_add);
                    })
                    .disabled(locked),
                ),
        );
        for (index, profile) in profiles.iter().enumerate() {
            page = page.child(self.profile_row(
                index,
                profile,
                selection == Some(index),
                armed == Some(index),
                locked,
                cx,
            ));
        }
        if let Some(draft) = draft {
            self.ensure_form(&draft, window, cx);
            let form = self.form_inputs_element(&draft, cx);
            page = page.child(form);
        }
        page.into_any_element()
    }

    /// One profile row: the name and prompt line in a filling,
    /// truncating column, the select (a press opens the edit draft),
    /// and the action cluster pinned to the right edge.
    pub(super) fn profile_row(
        &self,
        index: usize,
        profile: &Profile,
        selected: bool,
        armed: bool,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let target = self.shell.clone();
        let mut row = h_flex()
            .gap_2()
            .px_2()
            .py_2()
            .rounded_sm()
            .min_w_0()
            .bg(cx.theme().popover)
            .when(selected, |el| el.border_1().border_color(cx.theme().accent))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        gpui::div()
                            .min_w_0()
                            .truncate()
                            .text_size(gpui::px(13.))
                            .child(profile.name.clone()),
                    )
                    .child(
                        gpui::div()
                            .min_w_0()
                            .truncate()
                            .text_size(gpui::px(12.))
                            .text_color(cx.theme().muted_foreground)
                            .child(settings::shell_label(&profile.command)),
                    ),
            )
            .when(!locked, |el| {
                let t = target.clone();
                el.on_mouse_down(gpui::MouseButton::Left, move |_, _window, cx| {
                    t.update(cx, |shell, cx| shell.profile_select(index, cx));
                })
            });
        if !locked {
            for button in profile_action_buttons(&target, index, armed) {
                row = row.child(button);
            }
        }
        row
    }

    /// Build the form's Kit inputs when the draft identity changed.
    pub(super) fn ensure_form(
        &mut self,
        draft: &settings::ProfileDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use settings::ProfileDraftMode;
        let identity = match &draft.mode {
            ProfileDraftMode::Add => "add".to_string(),
            ProfileDraftMode::Clone { .. } => "clone".to_string(),
            ProfileDraftMode::Edit { index } => format!("edit-{index}"),
        };
        let wanted = Some((identity, draft.env_rows.len()));
        if self.form.0 == wanted && self.form.1.is_some() {
            return;
        }
        let shell = self.shell.clone();
        let input = |seed: &str, field: ProfileField, window: &mut Window, cx: &mut App| {
            let state = cx.new(|cx| InputState::new(window, cx).default_value(seed.to_string()));
            let target = shell.clone();
            cx.subscribe(
                &state,
                move |emitter: Entity<InputState>,
                      event: &gpui_component::input::InputEvent,
                      cx| {
                    if matches!(
                        event,
                        gpui_component::input::InputEvent::Change
                            | gpui_component::input::InputEvent::PressEnter { .. }
                    ) {
                        let value = emitter.read(cx).value().to_string();
                        target.update(cx, |shell, cx| {
                            shell.profile_draft_field(field, value, cx);
                        });
                    }
                },
            )
            .detach();
            state
        };
        let mut env = Vec::new();
        for row in &draft.env_rows {
            let key = input(&row.key, ProfileField::EnvKey(env.len()), window, cx);
            let value = input(&row.value, ProfileField::EnvValue(env.len()), window, cx);
            env.push((key, value));
        }
        // The scheme select's vocabulary is the merged registry: Inherit,
        // then the builtins, then the loaded user schemes — the shell's
        // holder at form-build time.
        let scheme_user_schemes = shell.read(cx).user_schemes.clone();
        let scheme_options: Vec<SharedString> = once("Inherit".to_string())
            .chain(dropterm::core::theme_source::merged_scheme_names(
                &scheme_user_schemes,
            ))
            .map(SharedString::from)
            .collect();
        let scheme_selected = gpui_component::IndexPath::default().row(profile_scheme_selected(
            draft.scheme.as_deref(),
            &scheme_user_schemes,
        ));
        let scheme =
            cx.new(|cx| SelectState::new(scheme_options, Some(scheme_selected), window, cx));
        let scheme_target = shell.clone();
        let scheme_subscription = cx.subscribe(
            &scheme,
            move |_this: &mut SettingsWindow,
                  _emitter: Entity<SelectState<Vec<SharedString>>>,
                  event: &SelectEvent<Vec<SharedString>>,
                  cx: &mut Context<Self>| {
                if let SelectEvent::Confirm(Some(label)) = event {
                    // Row 0 is Inherit; the scheme rows offset by
                    // one — the model's own row space, resolved
                    // against the merged registry (never the
                    // popover's snapshot).
                    let names =
                        dropterm::core::theme_source::merged_scheme_names(&scheme_user_schemes);
                    let row = if label.as_ref() == "Inherit" {
                        Some(0)
                    } else {
                        names
                            .iter()
                            .position(|name| *name == label.as_ref())
                            .map(|row| row + 1)
                    };
                    if let Some(row) = row {
                        scheme_target.update(cx, |shell, cx| {
                            shell.profile_draft_scheme(row, cx);
                        });
                    }
                }
            },
        );
        let (font, font_subscription) = Self::build_font_select(&shell, draft, window, cx);
        let (opacity, opacity_subscription) = Self::build_opacity_slider(&shell, draft, window, cx);
        let picks = Self::build_picks(&shell, draft, &input, window, cx);
        self.form = (
            wanted,
            Some(FormInputs {
                name: input(&draft.name, ProfileField::Name, window, cx),
                command: input(&draft.command, ProfileField::Command, window, cx),
                cwd: input(&draft.cwd, ProfileField::Cwd, window, cx),
                font_size: input(&draft.font_size, ProfileField::FontSize, window, cx),
                scrollback: input(&draft.scrollback, ProfileField::Scrollback, window, cx),
                env,
                scheme,
                _scheme_subscription: scheme_subscription,
                font,
                _font_subscription: font_subscription,
                opacity,
                _opacity_subscription: opacity_subscription,
                picks,
            }),
        );
    }

    /// The profile form's "Input and suggestions" states (per-profile
    /// settings): the delay's text input through the form's own input
    /// builder, and one dropdown per dropdown row of `PROFILE_PICK_ROWS`,
    /// in table order, each built from its row list and opened on the
    /// draft's pick. A confirmed row resolves against the list the options
    /// were built from (never the popover's snapshot) and hands its row to
    /// the shell's one pick handler, keyed by the row's field.
    pub(super) fn build_picks(
        shell: &Entity<Shell>,
        draft: &settings::ProfileDraft,
        input: &impl Fn(&str, ProfileField, &mut Window, &mut App) -> Entity<InputState>,
        window: &mut Window,
        cx: &mut App,
    ) -> PickInputs {
        let delay = input(
            &draft.autosuggestions_delay_ms,
            ProfileField::AutosuggestionsDelay,
            window,
            cx,
        );
        let mut dropdowns = Vec::new();
        for row in &settings::PROFILE_PICK_ROWS {
            let (rows, selected): (&[&str], usize) = match row.control {
                settings::ProfilePickControl::Boolean => (
                    settings::BOOLEAN_PICK_ROWS,
                    settings::profile_boolean_selected(draft.boolean_pick(row.field)),
                ),
                settings::ProfilePickControl::Mode => (
                    settings::MODE_PICK_ROWS,
                    settings::profile_mode_selected(draft.input_mode),
                ),
                settings::ProfilePickControl::Delay => continue,
            };
            let options: Vec<SharedString> = rows
                .iter()
                .map(|label| SharedString::from(label.to_string()))
                .collect();
            let select = cx.new(|cx| {
                SelectState::new(
                    options,
                    Some(gpui_component::IndexPath::default().row(selected)),
                    window,
                    cx,
                )
            });
            let target = shell.clone();
            let field = row.field;
            let subscription = cx.subscribe(
                &select,
                move |_emitter: Entity<SelectState<Vec<SharedString>>>,
                      event: &SelectEvent<Vec<SharedString>>,
                      cx: &mut App| {
                    // The confirmed label is a row of the list the
                    // options were built from; a label off it writes
                    // nothing.
                    let SelectEvent::Confirm(Some(label)) = event else {
                        return;
                    };
                    if let Some(index) = rows
                        .iter()
                        .position(|candidate| *candidate == label.as_ref())
                    {
                        target.update(cx, |shell, cx| {
                            shell.profile_draft_pick(field, index, cx);
                        });
                    }
                },
            );
            dropdowns.push((select, subscription));
        }
        PickInputs { dropdowns, delay }
    }

    /// The profile form's font-family dropdown: "Use the global font"
    /// leading, then the last font scan that landed (held by the
    /// shell), opened on the draft's pick. A confirmed row resolves
    /// against the shell's ledger and hands its row to the shell: the
    /// rows and the ledger move together (a landed scan re-seeds the
    /// one and is the other), so a label the ledger no longer holds
    /// writes nothing.
    pub(super) fn build_font_select(
        shell: &Entity<Shell>,
        draft: &settings::ProfileDraft,
        window: &mut Window,
        cx: &mut App,
    ) -> (Entity<SelectState<Vec<SharedString>>>, gpui::Subscription) {
        let families = shell.read(cx).settings.font_families.clone();
        let (options, selected) = form_font_seed(&families, draft.font_name.as_deref());
        let select = cx.new(|cx| {
            SelectState::new(
                options,
                Some(gpui_component::IndexPath::default().row(selected)),
                window,
                cx,
            )
        });
        let target = shell.clone();
        let subscription = cx.subscribe(
            &select,
            move |_emitter: Entity<SelectState<Vec<SharedString>>>,
                  event: &SelectEvent<Vec<SharedString>>,
                  cx: &mut App| {
                // Row 0 is the global row; the family rows offset by
                // one.
                let SelectEvent::Confirm(Some(label)) = event else {
                    return;
                };
                let row = if label.as_ref() == PROFILE_FONT_GLOBAL_ROW {
                    Some(0)
                } else {
                    target
                        .read(cx)
                        .settings
                        .font_families
                        .iter()
                        .position(|family| family == label.as_ref())
                        .map(|row| row + 1)
                };
                if let Some(row) = row {
                    target.update(cx, |shell, cx| shell.profile_draft_font_name(row, cx));
                }
            },
        );
        (select, subscription)
    }

    /// The profile form's opacity slider: the global control's band,
    /// seeded at the draft's figure, else the global's, so switching
    /// the override on lands on what the tab already renders. A drag
    /// writes as it goes and the release writes its final figure: the
    /// draft is a buffer, so both land.
    pub(super) fn build_opacity_slider(
        shell: &Entity<Shell>,
        draft: &settings::ProfileDraft,
        window: &mut Window,
        cx: &mut App,
    ) -> (Entity<SliderState>, gpui::Subscription) {
        let (min, max) = slider_band(ConfigKey::Opacity);
        let global_opacity = shell.read(cx).config.opacity;
        let seeded = f32::from(draft.opacity.unwrap_or(global_opacity));
        let slider = cx.new(|cx| {
            let mut slider = SliderState::new().min(min).max(max);
            slider.set_value(seeded, window, cx);
            slider
        });
        let target = shell.clone();
        let subscription = cx.subscribe(
            &slider,
            move |_emitter: Entity<SliderState>, event: &SliderEvent, cx: &mut App| {
                let value = match event {
                    SliderEvent::Change(value) | SliderEvent::Release(value) => *value,
                };
                if let Some(figure) = opacity_figure(value) {
                    target.update(cx, |shell, cx| {
                        shell.profile_draft_opacity(true, figure, cx);
                    });
                }
            },
        );
        (slider, subscription)
    }

    /// Render the form from the draft (the inputs are the built Kit
    /// states; the errors render under their fields).
    pub(super) fn form_inputs_element(
        &self,
        draft: &settings::ProfileDraft,
        cx: &App,
    ) -> gpui::AnyElement {
        let Some(form) = &self.form.1 else {
            return v_flex().into_any_element();
        };
        let error_for = |field: ProfileField| {
            draft
                .errors
                .iter()
                .find(|(at, _)| *at == field)
                .map(|(_, error)| error.message().to_string())
        };
        let mut card = v_flex()
            .gap_3()
            .p_4()
            .rounded_lg()
            .min_w_0()
            .bg(cx.theme().popover);
        for (label, state, field) in [
            ("Name", &form.name, ProfileField::Name),
            ("Command", &form.command, ProfileField::Command),
            ("Working directory", &form.cwd, ProfileField::Cwd),
            ("Font size", &form.font_size, ProfileField::FontSize),
            ("Scrollback", &form.scrollback, ProfileField::Scrollback),
        ] {
            card = card.child(field_row(
                label,
                Input::new(state).w_full(),
                error_for(field),
                cx,
            ));
        }
        card = card.child(field_row(
            "Color scheme",
            Select::new(&form.scheme).w_full(),
            error_for(ProfileField::Scheme),
            cx,
        ));
        card = card.child(field_row(
            "Font family",
            Select::new(&form.font).w_full(),
            None,
            cx,
        ));
        // The opacity override: the toggle paints off the draft (the
        // plugin checkboxes' rule, it holds no state of its own) and
        // hands the slider's figure to the shell; the slider and its
        // readout show only while the override is on.
        let opacity = form.opacity.clone();
        let shell = self.shell.clone();
        let toggle = Switch::new("profile-opacity-override")
            .label("Set for this profile")
            .checked(draft.opacity.is_some())
            .on_click(move |on: &bool, _window, cx| {
                if let Some(figure) = opacity_figure(opacity.read(cx).value()) {
                    shell.update(cx, |shell, cx| shell.profile_draft_opacity(*on, figure, cx));
                }
            });
        let mut control = h_flex()
            .flex_1()
            .min_w_0()
            .gap_3()
            .items_center()
            .child(toggle);
        if draft.opacity.is_some() {
            let readout = opacity_figure(form.opacity.read(cx).value())
                .map_or_else(String::new, |figure| figure.to_string());
            control = control
                .child(Slider::new(&form.opacity).accessibility_label("Opacity"))
                .child(gpui::div().text_size(gpui::px(12.)).child(readout));
        }
        card = card.child(field_row(
            "Opacity",
            control,
            error_for(ProfileField::Opacity),
            cx,
        ));
        card = card.children(self.env_rows_element(form, &error_for, cx));
        let target = self.shell.clone();
        card = card.child(small_button(
            "profile-env-add",
            "+ env row",
            move |_, cx| {
                target.update(cx, Shell::profile_draft_env_add);
            },
        ));
        card = card.child(self.plugin_picks_element(draft, cx));
        card = card.children(Self::suggestions_element(form, &error_for, cx));
        let cancel = self.shell.clone();
        let save = self.shell.clone();
        card = card.child(
            h_flex()
                .gap_2()
                .justify_end()
                .child(small_button("profile-cancel", "Cancel", move |_, cx| {
                    cancel.update(cx, Shell::profile_draft_cancel);
                }))
                .child(primary_button("profile-save", "Save", move |_, cx| {
                    save.update(cx, Shell::profile_draft_save);
                })),
        );
        card.into_any_element()
    }

    /// The "Input and suggestions" section (per-profile settings), rendered
    /// from the row table alone: a caption, then each dropdown and the
    /// delay input in form order, the delay's error under its field.
    pub(super) fn suggestions_element(
        form: &FormInputs,
        error_for: &impl Fn(ProfileField) -> Option<String>,
        cx: &App,
    ) -> Vec<gpui::AnyElement> {
        let caption = gpui::div()
            .text_size(gpui::px(12.))
            .text_color(cx.theme().muted_foreground)
            .child("Input and suggestions")
            .into_any_element();
        let mut elements = vec![caption];
        let mut dropdowns = form.picks.dropdowns.iter();
        for row in &settings::PROFILE_PICK_ROWS {
            let (control, error): (gpui::AnyElement, Option<String>) =
                if row.control == settings::ProfilePickControl::Delay {
                    (
                        Input::new(&form.picks.delay).w_full().into_any_element(),
                        error_for(row.field),
                    )
                } else {
                    let (select, _) = dropdowns
                        .next()
                        .expect("one dropdown per dropdown row of the table");
                    (Select::new(select).w_full().into_any_element(), None)
                };
            elements.push(field_row(row.label, control, error, cx).into_any_element());
        }
        elements
    }

    /// The env rows editor: one key/value pair per row with the
    /// remove affordance, the row errors under their keys.
    pub(super) fn env_rows_element(
        &self,
        form: &FormInputs,
        error_for: &impl Fn(ProfileField) -> Option<String>,
        cx: &App,
    ) -> Vec<gpui::AnyElement> {
        form.env
            .iter()
            .enumerate()
            .map(|(index, (key, value))| {
                let target = self.shell.clone();
                let mut env = v_flex().gap_1().min_w_0().child(
                    h_flex()
                        .gap_2()
                        .min_w_0()
                        .child(Input::new(key).flex_1().min_w_0())
                        .child(Input::new(value).flex_1().min_w_0())
                        .child(small_button(
                            ("profile-env-remove", index),
                            "−",
                            move |_, cx| {
                                target.update(cx, |shell, cx| {
                                    shell.profile_draft_env_remove(index, cx);
                                });
                            },
                        )),
                );
                if let Some(error) = error_for(ProfileField::EnvKey(index)) {
                    env = env.child(
                        gpui::div()
                            .text_size(gpui::px(12.))
                            .text_color(cx.theme().danger)
                            .child(error),
                    );
                }
                env.into_any_element()
            })
            .collect()
    }

    /// The profile form's Plugins section: one checkbox per plugin the scan
    /// knows, a listed id nothing scans checked and marked not installed,
    /// and the one-line rule. The boxes hold no state: each paints its
    /// row's checked state off the draft, and a press hands the next value
    /// to the shell.
    pub(super) fn plugin_picks_element(
        &self,
        draft: &settings::ProfileDraft,
        cx: &App,
    ) -> impl IntoElement {
        let scanned: Vec<String> = self
            .shell
            .read(cx)
            .plugin_manifests
            .iter()
            .map(|plugin| plugin.id.clone())
            .collect();
        let scanned: Vec<&str> = scanned.iter().map(String::as_str).collect();
        let mut list = v_flex().gap_1();
        for (index, (id, checked, installed)) in
            settings::plugin_pick_rows(&scanned, draft.plugins.as_deref())
                .into_iter()
                .enumerate()
        {
            let shell = self.shell.clone();
            let pressed = id.clone();
            let mut row = h_flex().gap_2().items_center().child(
                Checkbox::new(("profile-plugin", index))
                    .label(id.clone())
                    .checked(checked)
                    .debug_selector(move || format!("profile-plugin-{pressed}"))
                    .on_click(move |next: &bool, _window, cx| {
                        shell.update(cx, |shell, cx| {
                            shell.profile_draft_plugin_toggle(&id, *next, cx);
                        });
                    }),
            );
            if !installed {
                row = row.child(
                    gpui::div()
                        .text_size(gpui::px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .child("not installed"),
                );
            }
            list = list.child(row);
        }
        let rule = gpui::div()
            .text_size(gpui::px(12.))
            .text_color(cx.theme().muted_foreground)
            .child("All checked = every plugin.");
        field_row(
            "Plugins",
            v_flex().gap_1().child(list).child(rule),
            None,
            cx,
        )
    }
}
