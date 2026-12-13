// SPDX-License-Identifier: GPL-3.0-only

//! What every page builds from: the Kit states, a control row, cards and buttons.

use super::{
    App, BlurDecision, Button, ButtonVariants, ConfigKey, ControlKind, DROPDOWN_KEYS, Disableable,
    DropTermConfig, DropdownMap, Entity, FontPickerHandle, Input, InputMap, InputState,
    IntoElement, Rc, SchemePickerHandle, Select, SelectEvent, SelectState, SettingsBuffer,
    SettingsWindow, SharedString, Shell, ShellControl, Sizable, Slider, SliderEvent, SliderState,
    Switch, TextField, Window, blur_decision, control_kind, drawer_description, dropdown_options,
    dropdown_selected, h_flex, pickers, settings, shell_dropdown_options, shell_dropdown_selected,
    shell_label, slider_band, slider_value, toggle_write, v_flex,
};

use super::profiles_page::placeholder_row;
use super::section_pages::{
    pinned_note, pinned_toggle, windows_pinned_note, windows_pinned_toggle,
};
use gpui::prelude::*;
use gpui_component::ActiveTheme as _;

/// The toggle keys' file state — the libcosmic `toggle_state`'s table
/// over the moved model.
pub(super) fn toggle_state(key: ConfigKey, config: &DropTermConfig) -> bool {
    match key {
        ConfigKey::HideOnFocusLoss => config.hide_on_focus_loss,
        ConfigKey::PanelRailEnabled => config.panel_rail_enabled,
        ConfigKey::LeftRailEnabled => config.left_rail_enabled,
        ConfigKey::SessionPersistenceEnabled => config.session_persistence_enabled,
        ConfigKey::SlideAnimationEnabled => config.slide_animation_enabled,
        ConfigKey::BellNotificationEnabled => config.bell_notification_enabled,
        ConfigKey::CommandFinishNotificationEnabled => config.command_finish_notification_enabled,
        ConfigKey::InputGhost => config.input_ghost,
        ConfigKey::InputMenu => config.input_menu,
        ConfigKey::InputAutoPopup => config.input_auto_popup,
        ConfigKey::InputDescriptions => config.input_descriptions,
        ConfigKey::InputBadges => config.input_badges,
        ConfigKey::InputIcons => config.input_icons,
        ConfigKey::InputArgumentHint => config.input_argument_hint,
        ConfigKey::InputCompactRows => config.input_compact_rows,
        ConfigKey::AutosuggestionsPathsEnabled => config.autosuggestions_paths_enabled,
        ConfigKey::AutosuggestionsCommandsEnabled => config.autosuggestions_commands_enabled,
        ConfigKey::AutosuggestionsCompletionsExtended => {
            config.autosuggestions_completions_extended
        }
        ConfigKey::ImagesEnabled => config.images_enabled,
        ConfigKey::ScrollbarVisible => config.scrollbar_visible,
        ConfigKey::ShellIntegration => config.shell_integration,
        ConfigKey::NewTabAfterCurrent => config.new_tab_after_current,
        ConfigKey::HideButtonEnabled => config.hide_button_enabled,
        ConfigKey::CloseConfirmationEnabled => config.close_confirmation_enabled,
        ConfigKey::RespectPanel => config.respect_panel,
        // The login entry's switch (windows-hotkey P58 seated the row
        // without this arm; mac-login found and pinned it): the switch
        // shows the setting, so a press can turn the entry off.
        ConfigKey::StartAtLogin => config.start_at_login,
        _ => false,
    }
}

/// A text key's field — the model's own pairings; `None` for a key
/// no text field backs (the dispatch never routes one here).
fn text_field_of(key: ConfigKey) -> Option<TextField> {
    let field = match key {
        ConfigKey::Shell => TextField::Shell,
        ConfigKey::Args => TextField::Args,
        ConfigKey::ScrollbackLines => TextField::ScrollbackLines,
        ConfigKey::CommandFinishNotificationAfterSecs => {
            TextField::CommandFinishNotificationAfterSecs
        }
        ConfigKey::AutosuggestionsDelayMs => TextField::AutosuggestionsDelayMs,
        ConfigKey::DefaultCwd => TextField::DefaultCwd,
        // The background path's field.
        ConfigKey::BackgroundImage => TextField::BackgroundImage,
        // The summon hotkey's field.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        ConfigKey::Hotkey => TextField::Hotkey,
        _ => return None,
    };
    Some(field)
}

/// A dropdown's selected row from its picked label — the option
/// tables' order is the row space.
fn dropdown_row_of(key: ConfigKey, label: &SharedString) -> usize {
    dropdown_options(key)
        .iter()
        .position(|option| option == label)
        .unwrap_or(0)
}

/// The control column's width: every row's control — switch, slider,
/// dropdown, picker, text — sits in one right-hand column this wide,
/// so the rows share one geometry (aligned left labels, aligned
/// right controls) whatever the control's own intrinsic width.
/// 320 px: VS Code's select width and the scheme menu's own
/// (`SCHEME_MENU_WIDTH_PX`), the widest value the surveyed control
/// columns allow (inner-popup-padding); the dropdown threshold in
/// `core/popup.rs` is keyed to it.
const CONTROL_COLUMN_PX: f32 = 320.;

pub(super) fn row_card(
    label: &str,
    description: String,
    control: gpui::AnyElement,
    cx: &App,
) -> impl IntoElement {
    h_flex()
        .justify_between()
        .gap_4()
        .min_w_0()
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
                        .child(label.to_string()),
                )
                .child(
                    gpui::div()
                        .min_w_0()
                        .text_size(gpui::px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .child(description),
                ),
        )
        .child(
            h_flex()
                .flex_none()
                .w(gpui::px(CONTROL_COLUMN_PX))
                .justify_end()
                .child(control),
        )
}

/// One small affordance button carrying a shell-routed verb — the
/// Kit's Button in its quiet secondary style, so hover, focus, and
/// sizing come from the component instead of a hand-rolled div.
pub(super) fn small_button(
    id: impl Into<gpui::ElementId>,
    label: &str,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .label(label)
        .small()
        .secondary()
        .on_click(move |_: &gpui::ClickEvent, window, cx| on_press(window, cx))
}

/// A verb standing on its own row under a column group: the wrapper
/// opts out of the column's cross-axis stretch (`self_start`), so the
/// button hugs its label the way the rows' chips do. The hook names
/// the verb for the test platform, because the Kit's Button puts no
/// selector of its own on the frame.
pub(super) fn standalone_button(selector: &'static str, button: Button) -> gpui::Div {
    h_flex()
        .self_start()
        .debug_selector(move || selector.to_string())
        .child(button)
}

/// `small_button` in the primary style — a page's one standard verb.
pub(super) fn primary_button(
    id: impl Into<gpui::ElementId>,
    label: &str,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .label(label)
        .small()
        .primary()
        .on_click(move |_: &gpui::ClickEvent, window, cx| on_press(window, cx))
}

/// `small_button` in the danger style — an armed destructive
/// confirm.
pub(super) fn danger_button(
    id: impl Into<gpui::ElementId>,
    label: &str,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .label(label)
        .small()
        .danger()
        .on_click(move |_: &gpui::ClickEvent, window, cx| on_press(window, cx))
}

impl SettingsWindow {
    /// The sidebar search box's input state: its changes ride the shell's
    /// display-only `settings_search` funnel — never a write. It opens on
    /// the shell's own query: the shell is the ledger, and a view built for
    /// a shown window (the show reset drops the last) opens with the query
    /// in its box.
    pub(super) fn build_search_box(
        shell: &Entity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<InputState> {
        let target = shell.clone();
        let query = shell.read(cx).settings.search.clone();
        let state = cx.new(|cx| InputState::new(window, cx).default_value(query));
        cx.subscribe(
            &state,
            move |emitter: Entity<InputState>, event: &gpui_component::input::InputEvent, cx| {
                if matches!(event, gpui_component::input::InputEvent::Change) {
                    let value = emitter.read(cx).value().to_string();
                    target.update(cx, |shell, cx| shell.settings_search(value, cx));
                }
            },
        )
        .detach();
        state
    }

    /// The text inputs: drafts buffer on change (guarded — an echo's
    /// programmatic refresh must not count as typing), submits commit
    /// through the planner.
    pub(super) fn build_inputs(
        shell: &Entity<Shell>,
        config: &DropTermConfig,
        window: &mut Window,
        cx: &mut App,
    ) -> InputMap {
        let mut inputs = Vec::new();
        for field in [
            TextField::Shell,
            TextField::Args,
            TextField::ScrollbackLines,
            TextField::CommandFinishNotificationAfterSecs,
            TextField::AutosuggestionsDelayMs,
            TextField::DefaultCwd,
            // The background path's draft: the default_cwd shape — empty
            // clears the image.
            TextField::BackgroundImage,
            // The summon hotkey's draft: the generic submit/blur machinery
            // handles it — submit_write runs the parser's gate, the blur
            // revert is the refusal.
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            TextField::Hotkey,
        ] {
            // From the shell's ledger, which holds the config's value
            // until a draft is buffered: a view built for a shown
            // window opens with its drafts as they were left.
            let seeded = shell.read(cx).settings.buffer.text(field, config);
            let state = cx.new(|cx| InputState::new(window, cx).default_value(seeded));
            let target = shell.clone();
            cx.subscribe(
                &state,
                move |emitter: Entity<InputState>,
                      event: &gpui_component::input::InputEvent,
                      cx| {
                    match event {
                        gpui_component::input::InputEvent::Change => {
                            let value = emitter.read(cx).value().to_string();
                            target.update(cx, |shell, _| {
                                if !shell.settings.refreshing {
                                    shell.settings.buffer.set_text(field, value);
                                }
                            });
                        }
                        gpui_component::input::InputEvent::PressEnter { .. } => {
                            let raw = emitter.read(cx).value().to_string();
                            target.update(cx, |shell, cx| {
                                if let Some(write) =
                                    settings::submit_write(field, &raw).map(|w| w.clamped())
                                {
                                    shell.write_settings(&write);
                                }
                                shell.settings.buffer.clear_text(field);
                                cx.notify();
                            });
                        }
                        // The blur commit: focus leaving the field commits
                        // a valid edit through Enter's own path; an invalid
                        // edit parks its revert — the field must never show
                        // a value the app doesn't hold.
                        gpui_component::input::InputEvent::Blur => {
                            let raw = emitter.read(cx).value().to_string();
                            let revert = target.update(cx, |shell, cx| {
                                if shell.settings.refreshing {
                                    return None;
                                }
                                let stored = SettingsBuffer::default().text(field, &shell.config);
                                match blur_decision(field, &raw, &stored) {
                                    BlurDecision::Noop => {
                                        shell.settings.buffer.clear_text(field);
                                        None
                                    }
                                    BlurDecision::Commit(write) => {
                                        shell.write_settings(&write);
                                        shell.settings.buffer.clear_text(field);
                                        cx.notify();
                                        None
                                    }
                                    BlurDecision::Revert => {
                                        shell.settings.buffer.clear_text(field);
                                        Some(stored)
                                    }
                                }
                            });
                            if let Some(live) = revert {
                                target.update(cx, |shell, _| {
                                    shell.settings.pending_reverts.push((field, live));
                                });
                            }
                        }
                        gpui_component::input::InputEvent::Focus => {}
                    }
                },
            )
            .detach();
            inputs.push((field, state));
        }
        inputs
    }

    /// The sliders: moves buffer (display-only), release commits the
    /// buffered position (the libcosmic release rule — the buffer
    /// keeps it, cleared only at drawer close).
    pub(super) fn build_sliders(
        shell: &Entity<Shell>,
        config: &DropTermConfig,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<(ConfigKey, Entity<SliderState>)> {
        let mut sliders = Vec::new();
        for key in [
            ConfigKey::HeightPercent,
            ConfigKey::WidthPercent,
            ConfigKey::Opacity,
            ConfigKey::FontSize,
            // The image opacity's knob: the `_` band arm is already 0-100.
            ConfigKey::BackgroundImageOpacity,
        ] {
            let (min, max) = slider_band(key);
            let value = slider_value(key, &SettingsBuffer::default(), config);
            let state = cx.new(|cx| {
                let mut slider = SliderState::new().min(min).max(max);
                slider.set_value(value, window, cx);
                slider
            });
            let target = shell.clone();
            cx.subscribe(&state, move |_, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    if let gpui_component::slider::SliderValue::Single(position) = value {
                        target.update(cx, |shell, _| {
                            if !shell.settings.refreshing {
                                shell.settings.buffer.set_slider(key, *position);
                            }
                        });
                    }
                }
                SliderEvent::Release(_) => {
                    target.update(cx, |shell, _| {
                        let buffered = shell.settings.buffer.slider_value(key, &shell.config);
                        if let Some(write) =
                            settings::slider_release_write(key, buffered).map(|w| w.clamped())
                        {
                            shell.write_settings(&write);
                        }
                    });
                }
            })
            .detach();
            sliders.push((key, state));
        }
        sliders
    }

    /// The dropdowns: picks commit on change through the planner.
    pub(super) fn build_dropdowns(
        shell: &Entity<Shell>,
        config: &DropTermConfig,
        window: &mut Window,
        cx: &mut App,
    ) -> DropdownMap {
        let mut dropdowns = Vec::new();
        // The merged scheme vocabulary the scheme-keyed arms resolve
        // against: the shell's holder at build time.
        let user_schemes = shell.read(cx).user_schemes.clone();
        for key in DROPDOWN_KEYS {
            let key = *key;
            let options = dropdown_options(key);
            let selected = Some(dropdown_selected(key, config, &user_schemes).unwrap_or(0))
                .map(|row| gpui_component::IndexPath::default().row(row));
            let state = cx.new(|cx| SelectState::new(options, selected, window, cx));
            let target = shell.clone();
            let dropdown_user_schemes = user_schemes.clone();
            cx.subscribe(
                &state,
                move |_emitter: Entity<SelectState<Vec<SharedString>>>,
                      event: &SelectEvent<Vec<SharedString>>,
                      cx| {
                    if let SelectEvent::Confirm(Some(label)) = event {
                        let row = dropdown_row_of(key, label);
                        target.update(cx, |shell, _| {
                            if let Some(write) =
                                settings::dropdown_write(key, row, &dropdown_user_schemes)
                                    .map(|w| w.clamped())
                            {
                                shell.write_settings(&write);
                            }
                        });
                    }
                },
            )
            .detach();
            dropdowns.push((key, state));
        }
        dropdowns
    }

    /// The font picker over the startup family scan.
    pub(super) fn build_font_picker(
        shell: &Entity<Shell>,
        families: &[String],
        config: &DropTermConfig,
        window: &mut Window,
        cx: &mut App,
    ) -> FontPickerHandle {
        let target = shell.clone();
        let on_pick: pickers::FontPickFn = Rc::new(move |family, cx| {
            target.update(cx, |shell, _| {
                shell.write_settings(&settings::PlannedWrite::FontName(family));
            });
        });
        pickers::font_picker(families, &config.font_name, &on_pick, window, cx)
    }

    /// One global scheme picker over the registry.
    pub(super) fn build_scheme_picker(
        shell: &Entity<Shell>,
        stored: &str,
        key: ConfigKey,
        window: &mut Window,
        cx: &mut App,
    ) -> SchemePickerHandle {
        let target = shell.clone();
        let on_pick: pickers::SchemePickFn = Rc::new(move |name, cx| {
            let write = match key {
                ConfigKey::ColorSchemeDark => settings::PlannedWrite::ColorSchemeDark(name),
                _ => settings::PlannedWrite::ColorSchemeLight(name),
            };
            target.update(cx, |shell, _| shell.write_settings(&write));
        });
        let user_schemes = shell.read(cx).user_schemes.clone();
        pickers::scheme_picker(stored, &user_schemes, &on_pick, window, cx)
    }

    /// The shell field's control: the `/etc/shells` picker beside the
    /// custom-entry input.
    pub(super) fn build_shell_control(
        shell: &Entity<Shell>,
        config: &DropTermConfig,
        inputs: &InputMap,
        window: &mut Window,
        cx: &mut App,
    ) -> ShellControl {
        // The list is read when shown: the window's construction is one
        // open — off Windows the read answers at once.
        dropterm::core::wsl::refresh_list();
        let shell_rows = shell_dropdown_options();
        let shell_options: Vec<SharedString> = shell_rows
            .iter()
            .map(|path| SharedString::from(shell_label(path)))
            .collect();
        let shell_selected = shell_dropdown_selected(&shell_rows, config.shell.as_deref())
            .map(|row| gpui_component::IndexPath::default().row(row));
        let picker = cx.new(|cx| SelectState::new(shell_options, shell_selected, window, cx));
        let input = inputs
            .iter()
            .find(|(field, _)| *field == TextField::Shell)
            .map(|(_, state)| state.clone())
            .expect("the shell input is built beside it");
        let target = shell.clone();
        let subscription = cx.subscribe(
            &picker,
            move |_emitter: Entity<SelectState<Vec<SharedString>>>,
                  event: &SelectEvent<Vec<SharedString>>,
                  cx| {
                if let SelectEvent::Confirm(Some(label)) = event {
                    let options = shell_dropdown_options();
                    if let Some(row) = options
                        .iter()
                        .position(|path| shell_label(path) == label.as_ref())
                        && let Some(write) = settings::shell_pick_write(row).map(|w| w.clamped())
                    {
                        target.update(cx, |shell, _| shell.write_settings(&write));
                    }
                }
            },
        );
        ShellControl {
            picker,
            input,
            _subscription: subscription,
        }
    }

    /// One row of a section card: the key's label, its description,
    /// and its control.
    #[expect(
        clippy::too_many_lines,
        reason = "one row builder across the three control kinds plus the macOS hotkey status block, whose source lines count on every target"
    )]
    pub(super) fn control_row(
        &self,
        key: ConfigKey,
        config: &DropTermConfig,
        window: &mut Window,
        cx: &App,
    ) -> gpui::AnyElement {
        let shell = self.shell.clone();
        let label = key.label();
        let description = drawer_description(key);
        // The toggles the running verdict pins (owner ruling, 2026-11-29):
        // window mode pins the two — the slide reads off, the panel on; the
        // Windows drop-down pins the panel alone, the slide's switch free.
        // The switch reads its forced state, is disabled, and its
        // description carries the why.
        let shell_read = self.shell.read(cx);
        let (pinned, pin_note) = if shell_read.is_window_mode() {
            (pinned_toggle(key), pinned_note(key))
        } else if shell_read.is_windows_drop_down() {
            (windows_pinned_toggle(key), windows_pinned_note(key))
        } else {
            (None, None)
        };
        let description = match (pinned, pin_note) {
            (Some(_), Some(note)) => format!("{description} {note}"),
            _ => description,
        };
        let control: gpui::AnyElement = match control_kind(key) {
            ControlKind::Toggle => {
                let checked = pinned.unwrap_or_else(|| toggle_state(key, config));
                let toggle = Switch::new(key.key_name())
                    .checked(checked)
                    .disabled(pinned.is_some())
                    .on_click(move |next: &bool, _window, cx| {
                        if pinned.is_some() {
                            return;
                        }
                        if let Some(write) = toggle_write(key, *next) {
                            shell.update(cx, |shell, cx| {
                                shell.write_settings(&write);
                                cx.notify();
                            });
                        }
                    });
                h_flex()
                    .justify_end()
                    .debug_selector(move || format!("settings-toggle-{}", key.key_name()))
                    .child(toggle)
                    .into_any_element()
            }
            ControlKind::Slider => {
                let Some((_, state)) = self.sliders.iter().find(|(k, _)| *k == key) else {
                    return placeholder_row(key).into_any_element();
                };
                let value = slider_value(key, &self.shell.read(cx).settings.buffer, config);
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(Slider::new(state))
                    .child(
                        h_flex()
                            .justify_end()
                            .text_size(gpui::px(12.))
                            .child(format!("{value:.0}")),
                    )
                    .into_any_element()
            }
            ControlKind::Dropdown => {
                let Some((_, state)) = self.dropdowns.iter().find(|(k, _)| *k == key) else {
                    return placeholder_row(key).into_any_element();
                };
                Select::new(state).w_full().into_any_element()
            }
            ControlKind::Text => {
                let Some(field) = text_field_of(key) else {
                    return placeholder_row(key).into_any_element();
                };
                let Some((_, state)) = self.inputs.iter().find(|(f, _)| *f == field) else {
                    return placeholder_row(key).into_any_element();
                };
                // The summon hotkey's honest state (decision 4): the
                // registration verdict rides under the input — the chord's
                // own display when registered, the refusal's reason when
                // not. Invalid drafts need no line: the blur revert is
                // their refusal.
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                if key == ConfigKey::Hotkey {
                    let state_text = match &self.shell.read(cx).hotkey_state {
                        dropterm::core::hotkey::RegistrationState::Registered(spec) => {
                            Some(format!("registered: {spec}"))
                        }
                        dropterm::core::hotkey::RegistrationState::Refused(spec, reason) => {
                            Some(format!("not registered ({spec}): {reason}"))
                        }
                        dropterm::core::hotkey::RegistrationState::Inert => None,
                    };
                    let mut column = v_flex().w_full().gap_1().child(Input::new(state).w_full());
                    if let Some(text) = state_text {
                        column = column.child(
                            gpui::div()
                                .text_size(gpui::px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(text),
                        );
                    }
                    return column.into_any_element();
                }
                Input::new(state).w_full().into_any_element()
            }
            ControlKind::FontPicker => Select::new(&self.font_picker.state)
                .w_full()
                .into_any_element(),
            ControlKind::SchemePicker => {
                let state = if key == ConfigKey::ColorSchemeDark {
                    &self.scheme_dark.state
                } else {
                    &self.scheme_light.state
                };
                // The menu is wider than the trigger column: the
                // scheme row's strip plus its name don't share the
                // 208 px control (the name clipped away entirely —
                // pickers.rs's geometry test pins the budget).
                Select::new(state)
                    .menu_width(gpui::px(pickers::SCHEME_MENU_WIDTH_PX))
                    .w_full()
                    .into_any_element()
            }
            ControlKind::ShellPicker => v_flex()
                .w_full()
                .gap_1()
                .child(Select::new(&self.shell_control.picker).w_full())
                .child(Input::new(&self.shell_control.input).w_full())
                .into_any_element(),
        };
        let _ = window;
        row_card(label, description, control, cx).into_any_element()
    }
}
