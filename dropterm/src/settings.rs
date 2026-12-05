// SPDX-License-Identifier: GPL-3.0-only

//! The settings window on GPUI (settings-window SW3): a plain
//! toplevel hosted by the Kit's Root — the drop-down hides while it
//! is open and returns when it closes, the exclusive pair. The pages,
//! controls, and write contract are the drawer's (ported, not
//! redesigned): every control maps to its config key through core's
//! model, every commit is one write-through at its commit point —
//! toggles and dropdowns on change, texts on submit, sliders on
//! release, pickers on pick; never an Apply button, never a batch —
//! and the config watcher's echo drives every apply, so window
//! writes and hand edits remain one event stream. The view keeps its
//! header and strip until SW5's nav column.
//!
//! The window's own state (the open page, the drafts buffer, the
//! profile draft, the keybind capture) lives on the shell, the
//! libcosmic app's own shape; this entity holds the Kit's stateful
//! halves — the text inputs, sliders, and pickers, built once at
//! open — and renders the open page from the shell's live state each
//! frame. Their pages ride [`SettingsPage::ALL`] in the strip.

use std::iter::once;
use std::rc::Rc;

use dropterm::core::config::{
    DropTermConfig, MAX_HEIGHT_PERCENT, MAX_WIDTH_PERCENT, MIN_HEIGHT_PERCENT, MIN_WIDTH_PERCENT,
};
use dropterm::core::font_list;
use dropterm::core::lua_host::PanelSeat;
use dropterm::core::profile::Profile;
use dropterm::core::settings::{
    self, BACKGROUND_IMAGE_MODE_OPTIONS, BlurDecision, ConfigKey, EDGE_OPTIONS, FONT_SIZE_MAX,
    FONT_SIZE_MIN, H_ALIGN_OPTIONS, INPUT_MODE_OPTIONS, KEYBOARD_MODE_OPTIONS, LAYER_OPTIONS,
    NAV_GROUPS, NEW_TAB_CWD_OPTIONS, ProfileField, SearchRow, SettingsBuffer, SettingsPage,
    THEME_PREFERENCE_OPTIONS, TextField, blur_decision, command_search_rows, drawer_description,
    dropdown_selected, page_section, page_title, profile_scheme_selected, row_matches,
    search_filter, search_rows, shell_dropdown_options, shell_dropdown_selected, shell_label,
    toggle_write,
};
use gpui::prelude::*;
use gpui::{
    App, Context, Entity, InteractiveElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Window,
};
use gpui_component::ActiveTheme as _;
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};
use gpui_component::select::{Select, SelectEvent, SelectState};
use gpui_component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_component::switch::Switch;
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex, v_flex};

use crate::app_shell::Shell;
use crate::panels::{RailSettingRow, rail_row_can_move};
use crate::pickers::{self, FontPickerHandle, SchemePickerHandle};

// --- the control map's rendering face ---

/// Which Kit control a key renders — the dispatch the libcosmic view
/// folded into its per-control builders, made one named table here so
/// the section pages render every key through it and the map's
/// rendering face is pinned headlessly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlKind {
    /// A switch, committed on change.
    Toggle,
    /// A slider, committed on release (moves are display-only).
    Slider,
    /// A closed-list dropdown over an option table, committed on
    /// change.
    Dropdown,
    /// A text input, committed on submit.
    Text,
    /// The font picker (Task 1's component).
    FontPicker,
    /// A scheme picker (Task 1's component) — the dark or light
    /// global control.
    SchemePicker,
    /// The shell picker: `/etc/shells` rows plus the custom-entry
    /// text input, one control (the libcosmic `shell_control`'s
    /// shape).
    ShellPicker,
}

/// The closed-list keys the window builds a `SelectState` for, in
/// build order — the one list `build_dropdowns` draws from, pinned
/// against `control_kind`'s Dropdown arm by test: a key the arm
/// classifies but this list omits renders its row as a bare
/// placeholder (the `AutoComplete` page's two input dropdowns did,
/// until the pin forced them in).
const DROPDOWN_KEYS: &[ConfigKey] = &[
    ConfigKey::HAlign,
    ConfigKey::Edge,
    ConfigKey::NewTabCwd,
    ConfigKey::Layer,
    ConfigKey::KeyboardMode,
    ConfigKey::ThemePreference,
    ConfigKey::InputMode,
    // The background fit (pane-background): the three-option table.
    ConfigKey::BackgroundImageMode,
];

/// The control a section-hosted key renders. Every key a `Section`
/// lists resolves — pinned against `page_section`'s partition below.
pub(crate) fn control_kind(key: ConfigKey) -> ControlKind {
    match key {
        ConfigKey::FontName => ControlKind::FontPicker,
        ConfigKey::ColorSchemeDark | ConfigKey::ColorSchemeLight => ControlKind::SchemePicker,
        ConfigKey::Shell => ControlKind::ShellPicker,
        ConfigKey::HeightPercent
        | ConfigKey::WidthPercent
        | ConfigKey::Opacity
        | ConfigKey::FontSize
        | ConfigKey::BackgroundImageOpacity => ControlKind::Slider,
        ConfigKey::HAlign
        | ConfigKey::Edge
        | ConfigKey::NewTabCwd
        | ConfigKey::Layer
        | ConfigKey::KeyboardMode
        | ConfigKey::ThemePreference
        | ConfigKey::InputMode
        | ConfigKey::BackgroundImageMode => ControlKind::Dropdown,
        ConfigKey::Args
        | ConfigKey::DefaultCwd
        | ConfigKey::ScrollbackLines
        | ConfigKey::CommandFinishNotificationAfterSecs
        | ConfigKey::AutosuggestionsDelayMs
        // The background path's row (pane-background): the
        // `default_cwd` text shape.
        | ConfigKey::BackgroundImage => ControlKind::Text,
        // The summon hotkey's field (macos-hotkey mh-4, mac only):
        // the parser-validated text row in the Dropdown section.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        ConfigKey::Hotkey => ControlKind::Text,
        // Every remaining exposed key is a toggle — the section map's
        // own exactly-once pin (core's tests) guarantees this arm is
        // exactly the toggle set.
        _ => ControlKind::Toggle,
    }
}

/// The option rows a dropdown key lists, in table order — the labels
/// the closed control and its popover both render.
fn dropdown_options(key: ConfigKey) -> Vec<SharedString> {
    let labels: Vec<&str> = match key {
        ConfigKey::HAlign => H_ALIGN_OPTIONS.iter().map(|(_, label)| *label).collect(),
        ConfigKey::Edge => EDGE_OPTIONS.iter().map(|(_, label)| *label).collect(),
        ConfigKey::NewTabCwd => NEW_TAB_CWD_OPTIONS
            .iter()
            .map(|(_, label)| *label)
            .collect(),
        ConfigKey::Layer => LAYER_OPTIONS.iter().map(|(_, label)| *label).collect(),
        ConfigKey::KeyboardMode => KEYBOARD_MODE_OPTIONS
            .iter()
            .map(|(_, label)| *label)
            .collect(),
        ConfigKey::ThemePreference => THEME_PREFERENCE_OPTIONS
            .iter()
            .map(|(_, label)| *label)
            .collect(),
        ConfigKey::InputMode => INPUT_MODE_OPTIONS.iter().map(|(_, label)| *label).collect(),
        ConfigKey::BackgroundImageMode => BACKGROUND_IMAGE_MODE_OPTIONS
            .iter()
            .map(|(_, label)| *label)
            .collect(),
        _ => Vec::new(),
    };
    labels.iter().map(|label| (*label).into()).collect()
}

/// A slider's band — the control's own range; the write path's
/// clamps are the model's (`clamped`), applied on commit whatever
/// the control produced.
fn slider_band(key: ConfigKey) -> (f32, f32) {
    match key {
        ConfigKey::HeightPercent => (f32::from(MIN_HEIGHT_PERCENT), f32::from(MAX_HEIGHT_PERCENT)),
        ConfigKey::WidthPercent => (f32::from(MIN_WIDTH_PERCENT), f32::from(MAX_WIDTH_PERCENT)),
        ConfigKey::FontSize => (f32::from(FONT_SIZE_MIN), f32::from(FONT_SIZE_MAX)),
        // Opacity's band is the model's clamp band, like every key
        // without its own arm here.
        _ => (0.0, 100.0),
    }
}

/// The slider's live value: the buffered position while one exists,
/// else the file's — the buffer rule, read once for the control and
/// the readout.
fn slider_value(key: ConfigKey, buffer: &SettingsBuffer, config: &DropTermConfig) -> f32 {
    buffer.slider_value(key, config)
}

// --- the Kit-state bundle built once at open ---

/// The text inputs (one per `TextField`, the six text keys' control).
type InputMap = Vec<(TextField, Entity<InputState>)>;

/// The dropdowns (one per closed-list key).
type DropdownMap = Vec<(ConfigKey, Entity<SelectState<Vec<SharedString>>>)>;

/// The shell field's control: the picker beside the custom-entry
/// input (one subscription keeping the picker's picks writing the
/// same key the input submits to).
struct ShellControl {
    picker: Entity<SelectState<Vec<SharedString>>>,
    input: Entity<InputState>,
    _subscription: gpui::Subscription,
}

/// The global-summon snapshot (global-toggle-guidance spec): the
/// environment, the custom map's own-stem toggle chords in their
/// display form, and whether the writer's own marker entry is
/// present (the Global row's revert affordance), loaded once at cold
/// startup. The Global row reads it, the wizard's boot decision reads
/// it, and the writer module's commits refresh it.
// The summon key's road is a Linux-session shape (windows-build, W8).
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg(target_os = "linux")]
pub(crate) struct SummonSnapshot {
    pub(crate) environment: dropterm::core::global_shortcut::Environment,
    pub(crate) display: Vec<String>,
    /// The writer's marker entry (the `DropTerm`-described toggle
    /// spawn of the running stem) exists, so the Global row offers
    /// the revert verb.
    pub(crate) marker: bool,
}

/// The drawer's shell-owned state (the libcosmic app's own shape):
/// the open flag, the open page, the display-only drafts buffer
/// (core's), and the guard that keeps an echo's programmatic input
/// refresh from counting as typing.
pub(crate) struct SettingsState {
    pub(crate) open: bool,
    pub(crate) page: SettingsPage,
    pub(crate) buffer: SettingsBuffer,
    pub(crate) refreshing: bool,
    /// Fields awaiting a blur-revert (the audit's F1): an invalid
    /// blur'd edit's stored text. The input subscriber has no
    /// `Window`, so the reseed rides the render path's echo pass —
    /// the one place that already reseeds Kit states.
    pub(crate) pending_reverts: Vec<(TextField, String)>,
    /// Bumped on every config reload the shell drains: the drawer's
    /// cue to re-seed its un-drafted Kit states from the new file —
    /// a hand edit mid-open reaches the controls the next frame.
    pub(crate) config_epoch: u64,
    /// The Profiles page's selection (the row the edit form seeds
    /// from), the open transactional draft, and the armed delete row
    /// (`armed_profile_delete_row`'s state machine over presses).
    pub(crate) profile_selection: Option<usize>,
    pub(crate) profile_draft: Option<dropterm::core::settings::ProfileDraft>,
    pub(crate) profile_delete_armed: Option<usize>,
    /// The font families the drawer's last open scanned
    /// (`font_list::load_monospace_families`). The global page's
    /// picker and the profile form's family dropdown are both built
    /// from it, and a form pick resolves its row against it, so a
    /// click never reads a list the dropdown did not show. Empty
    /// until the drawer first opens.
    pub(crate) font_families: Vec<String>,
    /// The Keybindings page's search (display-only; the page
    /// re-filters its rows), the armed capture's row id, and the
    /// standing conflict (the arming row and the holder). Owned ids:
    /// a script-command row's id (`script/<name>`) is runtime state.
    pub(crate) keybind_search: String,
    pub(crate) keybind_capture: Option<String>,
    pub(crate) keybind_conflict: Option<(String, String)>,
    /// The sidebar's search query (settings-search SS2) and the two
    /// pages its selection rule needs: the page open when the query
    /// started (`search_origin`) and the page the user chose while
    /// searching (`search_picked`). Display only — never written,
    /// never persisted — and dropped with the window.
    pub(crate) search: String,
    pub(crate) search_origin: SettingsPage,
    pub(crate) search_picked: Option<SettingsPage>,
    /// The page list's shape at the popup's current width
    /// (settings-popup spec, R2): the shell writes it every frame
    /// from `nav_mode`, and the view lays the column or the header's
    /// dropdown by it.
    pub(crate) nav: dropterm::core::popup::NavMode,
    /// The global-summon snapshot (global-toggle-guidance spec):
    /// loaded at cold startup, read-only here — the writer module's
    /// commits are the one future refresher.
    // The summon key's road is a Linux-session shape (windows-build, W8).
    #[cfg(target_os = "linux")]
    pub(crate) summon: SummonSnapshot,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            open: false,
            page: SettingsPage::Appearance,
            buffer: SettingsBuffer::default(),
            refreshing: false,
            pending_reverts: Vec::new(),
            config_epoch: 0,
            profile_selection: None,
            profile_draft: None,
            profile_delete_armed: None,
            font_families: Vec::new(),
            keybind_search: String::new(),
            keybind_capture: None,
            keybind_conflict: None,
            search: String::new(),
            search_origin: SettingsPage::Appearance,
            search_picked: None,
            nav: dropterm::core::popup::NavMode::Column,
            #[cfg(target_os = "linux")]
            summon: SummonSnapshot::default(),
        }
    }
}

/// The profile form's "Input and suggestions" states (per-profile
/// settings, profile-pane-options O5).
struct PickInputs {
    /// One dropdown per dropdown row of `PROFILE_PICK_ROWS`, in table
    /// order, each with its confirm subscription.
    dropdowns: Vec<(Entity<SelectState<Vec<SharedString>>>, gpui::Subscription)>,
    /// The autosuggestion-delay input.
    delay: Entity<InputState>,
}

/// The profile form's Kit states, rebuilt whenever the draft's
/// identity changes (a fresh Add/Clone/Edit, or an env-row count
/// change): every field input seeded from the draft, the scheme
/// picker with its leading Inherit row, the family dropdown with its
/// leading global row, the opacity slider, and the "Input and
/// suggestions" section.
struct FormInputs {
    name: Entity<InputState>,
    command: Entity<InputState>,
    cwd: Entity<InputState>,
    font_size: Entity<InputState>,
    scrollback: Entity<InputState>,
    env: Vec<(Entity<InputState>, Entity<InputState>)>,
    scheme: Entity<SelectState<Vec<SharedString>>>,
    _scheme_subscription: gpui::Subscription,
    font: Entity<SelectState<Vec<SharedString>>>,
    _font_subscription: gpui::Subscription,
    opacity: Entity<SliderState>,
    _opacity_subscription: gpui::Subscription,
    picks: PickInputs,
}

/// Which draft the form's inputs were built for — the mode/index
/// discriminator plus the env-row count (a row edit rebuilds); `None`
/// while no draft is open.
type FormIdentity = Option<(String, usize)>;

/// The drawer's Kit halves: the stateful controls, built once per
/// open from the live config, seeded on the file's values (drafts
/// are empty at open — the buffer's reopen-fresh rule).
/// The page's class word (style-engine SE4): the addressable tree's
/// `settings-page.<word>` — one word per page, kebab-case.
fn page_word(page: dropterm::core::settings::SettingsPage) -> &'static str {
    use dropterm::core::settings::SettingsPage;
    match page {
        SettingsPage::Appearance => "appearance",
        SettingsPage::Window => "window",
        SettingsPage::Tabs => "tabs",
        SettingsPage::Dropdown => "dropdown",
        SettingsPage::Terminal => "terminal",
        SettingsPage::AutoComplete => "auto-complete",
        SettingsPage::Profiles => "profiles",
        SettingsPage::Keybindings => "keybindings",
        SettingsPage::Advanced => "general",
        SettingsPage::Plugins => "plugins",
        SettingsPage::SidePanel => "side-panel",
    }
}

pub(crate) struct SettingsWindow {
    shell: Entity<Shell>,
    inputs: InputMap,
    sliders: Vec<(ConfigKey, Entity<SliderState>)>,
    dropdowns: DropdownMap,
    font_picker: FontPickerHandle,
    scheme_dark: SchemePickerHandle,
    scheme_light: SchemePickerHandle,
    shell_control: ShellControl,
    /// The epoch the Kit states were last seeded from; a change
    /// triggers the echo-refresh pass in render.
    seen_epoch: u64,
    /// The Keybindings page's search box.
    keybind_search: Entity<InputState>,
    /// The sidebar's search box (settings-search SS2) — the nav's
    /// header slot's input, its text riding the shell's
    /// display-only query state.
    search_input: Entity<InputState>,
    /// The profile form's inputs, with the draft identity they were
    /// built for (mode/index hash and env-row count).
    form: (FormIdentity, Option<FormInputs>),
    /// The default-profile picker.
    default_picker: Entity<SelectState<Vec<SharedString>>>,
    /// The Plugins page's text editors (string and number rows),
    /// keyed `(plugin id, row key)` — built lazily per row on first
    /// render, seeded from the row source (plugin-manifest PM5).
    plugin_text_inputs: Vec<((String, String), Entity<InputState>)>,
    /// The Plugins page's JSON editors (array and object rows), the
    /// same keying.
    plugin_json_inputs: Vec<((String, String), Entity<TextareaState>)>,
    _default_subscription: gpui::Subscription,
    /// The narrow layout's page dropdown (settings-popup spec, R2,
    /// PSP7): one `Select` over the page titles, shown in the header
    /// below the column's width.
    page_select: Entity<SelectState<Vec<SharedString>>>,
    /// The items the page dropdown last carried, and the title it
    /// last asked the selection to be (the narrow layout): the state
    /// is rewritten only when either moves, so an open popover is not
    /// reset every frame. What was asked is kept, not what the Kit's
    /// selection reads back: under a query no page matches, the list
    /// is empty and nothing can be selected, and that is settled.
    page_options_applied: Vec<SharedString>,
    page_selected_applied: Option<SharedString>,
    _page_subscription: gpui::Subscription,
    _observe: gpui::Subscription,
}

impl SettingsWindow {
    /// The drawer's one font scan per open, handed to the shell on the
    /// way: the profile form's family dropdown and its picks read it.
    fn scan_font_families(shell: &Entity<Shell>, cx: &mut App) -> Vec<String> {
        let families = font_list::load_monospace_families();
        shell.update(cx, |shell, _| {
            shell.settings.font_families.clone_from(&families);
        });
        families
    }

    /// Build every Kit state against the shell's live config. The
    /// event subscriptions route to the shell's funnels (the buffer,
    /// the write path) — the drawer never applies anything itself,
    /// the echo drives every apply.
    pub(crate) fn new(shell: Entity<Shell>, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let config = shell.read(cx).config.clone();
        let families = Self::scan_font_families(&shell, cx);
        let inputs = Self::build_inputs(&shell, &config, window, cx);
        let sliders = Self::build_sliders(&shell, &config, window, cx);
        let dropdowns = Self::build_dropdowns(&shell, &config, window, cx);
        let font_picker = Self::build_font_picker(&shell, &families, &config, window, cx);
        let scheme_dark = Self::build_scheme_picker(
            &shell,
            &config.color_scheme_dark,
            ConfigKey::ColorSchemeDark,
            window,
            cx,
        );
        let scheme_light = Self::build_scheme_picker(
            &shell,
            &config.color_scheme_light,
            ConfigKey::ColorSchemeLight,
            window,
            cx,
        );
        let shell_control = Self::build_shell_control(&shell, &config, &inputs, window, cx);
        let default_options: Vec<SharedString> = settings::default_picker_options(&config.profiles)
            .into_iter()
            .map(SharedString::from)
            .collect();
        let default_selected =
            settings::default_picker_selected(&config.profiles, config.default_profile.as_deref());
        let default_picker = cx.new(|cx| {
            SelectState::new(
                default_options,
                Some(gpui_component::IndexPath::default().row(default_selected)),
                window,
                cx,
            )
        });
        let keybind_search = {
            let target = shell.clone();
            let query = shell.read(cx).settings.keybind_search.clone();
            let state = cx.new(|cx| InputState::new(window, cx).default_value(query));
            cx.subscribe(
                &state,
                move |emitter: Entity<InputState>,
                      event: &gpui_component::input::InputEvent,
                      cx| {
                    if matches!(event, gpui_component::input::InputEvent::Change) {
                        let value = emitter.read(cx).value().to_string();
                        target.update(cx, |shell, cx| shell.keybind_search(value, cx));
                    }
                },
            )
            .detach();
            state
        };
        // The sidebar search box (settings-search SS2): a keystroke
        // updates the shell's display-only query — nothing here
        // writes, and the window's close drops the state.
        let search_input = Self::build_search_box(&shell, window, cx);
        let default_target = shell.clone();
        let default_subscription = cx.subscribe(
            &default_picker,
            move |_emitter: Entity<SelectState<Vec<SharedString>>>,
                  event: &SelectEvent<Vec<SharedString>>,
                  cx| {
                if let SelectEvent::Confirm(Some(label)) = event {
                    // The row resolves against the authoritative
                    // options list, never the popover's snapshot.
                    let options =
                        settings::default_picker_options(&default_target.read(cx).config.profiles);
                    if let Some(row) = options.iter().position(|option| option == label.as_ref()) {
                        default_target.update(cx, |shell, cx| {
                            shell.profile_pick_default(row, cx);
                        });
                    }
                }
            },
        );
        let page_select = Self::build_page_select(&shell, window, cx);
        cx.new(|cx| {
            let observe = cx.observe(&shell, |_, _, cx| cx.notify());
            let page_subscription = cx.subscribe(&page_select, Self::page_selected);
            Self {
                shell,
                inputs,
                sliders,
                dropdowns,
                font_picker,
                scheme_dark,
                scheme_light,
                shell_control,
                keybind_search,
                search_input,
                seen_epoch: 0,
                form: (None, None),
                default_picker,
                plugin_text_inputs: Vec::new(),
                plugin_json_inputs: Vec::new(),
                _default_subscription: default_subscription,
                page_select,
                page_options_applied: Vec::new(),
                page_selected_applied: None,
                _page_subscription: page_subscription,
                _observe: observe,
            }
        })
    }

    /// The narrow layout's page dropdown (settings-popup spec, R2,
    /// PSP7): every page in order, the open page selected. Its confirm
    /// is wired where the view is built, since the handler is the
    /// view's.
    fn build_page_select(
        shell: &Entity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<SelectState<Vec<SharedString>>> {
        let open_page = shell.read(cx).settings.page;
        let selected = SettingsPage::ALL
            .iter()
            .position(|page| *page == open_page)
            .map(|row| gpui_component::IndexPath::default().row(row));
        cx.new(|cx| SelectState::new(page_options(None), selected, window, cx))
    }

    /// The sidebar search box's input state (settings-search SS2):
    /// its changes ride the shell's display-only `settings_search`
    /// funnel — never a write. It opens on the shell's own query: the
    /// shell is the ledger, and a view built for a shown window (the
    /// show reset drops the last) opens with the query in its box.
    fn build_search_box(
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
    fn build_inputs(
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
            // The background path's draft (pane-background): the
            // default_cwd shape — empty clears the image.
            TextField::BackgroundImage,
            // The summon hotkey's draft (macos-hotkey mh-4): the
            // generic submit/blur machinery handles it — submit_write
            // runs the parser's gate, the blur revert is the refusal.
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
                            target.update(cx, |shell, _| {
                                if let Some(write) =
                                    settings::submit_write(field, &raw).map(|w| w.clamped())
                                {
                                    shell.write_settings(&write);
                                }
                                shell.settings.buffer.clear_text(field);
                            });
                        }
                        // The blur commit (the audit's F1): focus
                        // leaving the field commits a valid edit
                        // through Enter's own path; an invalid edit
                        // parks its revert — the field must never
                        // show a value the app doesn't hold.
                        gpui_component::input::InputEvent::Blur => {
                            let raw = emitter.read(cx).value().to_string();
                            let revert = target.update(cx, |shell, _| {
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
    fn build_sliders(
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
            // The image opacity's knob (pane-background): the `_`
            // band arm is already 0-100.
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
    fn build_dropdowns(
        shell: &Entity<Shell>,
        config: &DropTermConfig,
        window: &mut Window,
        cx: &mut App,
    ) -> DropdownMap {
        let mut dropdowns = Vec::new();
        // The merged scheme vocabulary the scheme-keyed arms resolve
        // against (theme-files F3): the shell's holder at build time.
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
    fn build_font_picker(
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
    fn build_scheme_picker(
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
    fn build_shell_control(
        shell: &Entity<Shell>,
        config: &DropTermConfig,
        inputs: &InputMap,
        window: &mut Window,
        cx: &mut App,
    ) -> ShellControl {
        // The list is read when shown (windows-wsl, P64): the
        // window's construction is one open — off Windows the read
        // answers at once.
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
}

impl SettingsWindow {
    /// One row of a section card: the key's label, its description,
    /// and its control.
    #[expect(
        clippy::too_many_lines,
        reason = "one row builder across the three control kinds plus the macOS hotkey status block, whose source lines count on every target"
    )]
    fn control_row(
        &self,
        key: ConfigKey,
        config: &DropTermConfig,
        window: &mut Window,
        cx: &App,
    ) -> gpui::AnyElement {
        let shell = self.shell.clone();
        let label = key.label();
        let description = drawer_description(key);
        // The toggles the running verdict pins (owner ruling,
        // 2026-11-29; windows-surface task 11, P53): window mode pins
        // the two — the slide reads off, the panel on; the Windows
        // drop-down pins the panel alone, the slide's switch free.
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
                            shell.update(cx, |shell, _| shell.write_settings(&write));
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
                // The summon hotkey's honest state (macos-hotkey mh-4,
                // decision 4): the registration verdict rides under
                // the input — the chord's own display when registered,
                // the refusal's reason when not. Invalid drafts need
                // no line: the blur revert is their refusal.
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

    /// The Plugins page (plugin-manifest PM5): the scan's declared
    /// rows over the store's current values, grouped by plugin
    /// (display name over dir id) in dir order — no interpreter, no
    /// host activity. Each row's editor matches its declared kind:
    /// a toggle, a text field, a number field, a choice strip, or a
    /// JSON text area; a rejected write sets the row's inline error
    /// and keeps the prior store value standing.
    fn plugins_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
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
        if groups.is_empty() {
            let plugins_dir = self.shell.read(cx).plugins_dir().to_path_buf();
            return v_flex()
                .gap_2()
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
                )
                .child(
                    small_button(
                        "plugins-empty-open-folder",
                        "Open plugins folder",
                        move |_, _| open_plugins_dir(&plugins_dir),
                    )
                    .debug_selector(|| "plugins-empty-open-folder".to_string()),
                )
                .into_any_element();
        }
        let mut page = v_flex().gap_4().min_w_0();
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

    /// One plugin's group card: the display name over the dir id, the
    /// declared rows in a bordered group with hairlines between them
    /// (the section pages' own shape), and — when the plugin offers
    /// profiles — the **Offered profiles** block after them
    /// (profile-contrib PR3). The JSON rows' text areas are full-width
    /// editors, so their cards gap the tail below the label rather than
    /// holding it beside. A plugin that only offers renders no empty
    /// rows box. Each permission the plugin declares (clipboard-signal
    /// spec) is a muted line under the name, the id line's own style.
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

    /// The **Offered profiles** block (profile-contrib PR3): one card
    /// per offer under a heading, hairlines between them — the trust
    /// review, where every other plugin declaration is reviewed. Each
    /// card carries the command in full.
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

    /// One offered profile's card (profile-contrib PR3): the name, the
    /// declaration's lines — the command in the terminal's monospace,
    /// wrapping rather than truncating — and the state: a button **Add
    /// to profiles**, the label **Added**, a button **Update** with the
    /// hint naming the profile it replaces, or the refusal's reason
    /// with no button. Update is the quiet button: it replaces the
    /// user's own copy, so it never shouts louder than Add.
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

    /// The text editors' lazy build (plugin-manifest PM5): one
    /// `InputState` per `(plugin id, key)`, seeded from the row source,
    /// subscribed to the shell's write path — string rows write their
    /// text verbatim, number rows write the parsed number and let a
    /// non-parseable string fall to the shell's wrong-type error.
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

    /// The standing palette (style-engine SE4): the scheme's words
    /// the declarations resolve through, the band's own source —
    /// built per render beside the resolves.
    fn style_palette(&self, cx: &App) -> crate::band::ScriptPalette {
        let shell = self.shell.read(cx);
        let colors = crate::app_shell::resolve_theme(&shell.config, &shell.user_schemes).colors;
        crate::band::ScriptPalette::from_scheme(&colors)
    }

    /// The open page: the section cards (the Profiles and
    /// Keybindings pages carry their own bodies — their increments).
    fn page_element(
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
        // The page root's rules (style-engine SE4): `settings-page`
        // + the page's class — its background and color, unset
        // leaving the theme's look.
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
        // The page's air (inner-popup-padding): 24 px sides and top
        // and 16 px bottom, groups 24 px apart. The surveyed surfaces
        // (VS Code's row gutter, libadwaita's preference margin,
        // COSMIC's space_m) all sit at or above 24 px; the uniform
        // 16 px the page carried before was that survey's floor.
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
        // The no-match state (settings-search SS2): under a query
        // with no matching page, the pane names the query and shows
        // nothing else.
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
                // The General block (settings-general spec): the
                // Advanced page opens on it, above the section rows;
                // under a query the block stands down — its rows are
                // display verbs, never a config key's answer.
                if page == SettingsPage::Advanced && !searching {
                    content = content.child(self.general_card(cx));
                }
                if let Some(section) = page_section(page) {
                    content = content
                        .child(self.section_group(section, &config, window, cx, query, rows));
                }
            }
        }
        content.into_any_element()
    }

    /// The Advanced page's General information card (settings-general
    /// spec): the page opens on the block — the version, the Open
    /// config file button, the Run setup again row (Linux, the
    /// wizard's own gate), the About button, and the project link —
    /// above the Advanced section. The opens are the About card's
    /// precedent (about-popup R4, the images panel's Open): the
    /// system viewer detached, one line on refusal, the render loop
    /// never waiting.
    #[expect(
        clippy::too_many_lines,
        reason = "one card, its five rows — version, config, the wizard's gate, About, the link — one bordered group, one hairline fold"
    )]
    fn general_card(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let config_path = dropterm::core::config::store::store_dir()
            .join(dropterm::core::config::store::SETTINGS_FILE);
        let config_label = config_path.display().to_string();
        let about_shell = self.shell.clone();
        // The rows in display order; the platform's gate slots its row
        // in before the fold, so the hairlines recompute over what
        // actually renders.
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
        #[cfg(target_os = "linux")]
        {
            // The wizard row, moved up from the retired Setup card
            // (onboarding-wizard spec; the review's ruling keeps the
            // row's shape): one press opens the wizard from its first
            // askable page (R11), an answer settling the page like a
            // first-run answer.
            let setup_shell = self.shell.clone();
            rows.push(
                row_card(
                    "First-run setup",
                    "Opens each setup question again, one page at a time. An answer applies at once."
                        .to_string(),
                    standalone_button(
                        "settings-run-setup-again",
                        small_button("settings-run-setup-again", "Run setup again", move |_, cx| {
                            crate::onboarding::open_onboarding(
                                cx,
                                &setup_shell,
                                crate::onboarding::Origin::Replay,
                            );
                        }),
                    )
                    .into_any_element(),
                    cx,
                )
                .into_any_element(),
            );
        }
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

    /// One section page's content: the section's title over one
    /// bordered, rounded group of its rows with hairlines between
    /// them (settings-window SW5, the Obsidian shape). The fold-away
    /// cards retired: a window has the room for every row at once.
    /// Under a query (settings-search SS2) only the keys whose row
    /// answers render — a control in a filtered row edits exactly as
    /// it does unfiltered. Every row carries the test hook
    /// `settings-row-<key name>`.
    fn section_group(
        &self,
        section: dropterm::core::settings::Section,
        config: &DropTermConfig,
        window: &mut Window,
        cx: &App,
        query: &str,
        rows: &[SearchRow],
    ) -> gpui::AnyElement {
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
        v_flex()
            .gap_3()
            .min_w_0()
            .child(
                gpui::div()
                    .min_w_0()
                    .text_size(gpui::px(15.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(cx.theme().popover_foreground)
                    .child(section.title()),
            )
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
            .into_any_element()
    }

    /// The Side panel page (rail-settings spec, left-rail spec): the
    /// right rail's switch in one bordered card and under it the
    /// right rail's sections, one row each; then the left rail's own
    /// pair below, its switch first. The page holds no state; it reads
    /// the shell on every frame, like every other page.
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

/// A rail's words on the Side panel page (left-rail spec): the prefix
/// of its hooks, and its three element ids' names. The page's two lists
/// are siblings, and siblings that share an element id share element
/// state, so each rail's ids are its own.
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

/// One card of the Side panel page (rail-settings spec): a bordered,
/// rounded group on the popover surface, the section pages' own card,
/// carrying `hook` so a pin can find it.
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

/// One rail's sections as the Side panel page lists them
/// (rail-settings spec, left-rail spec): a row per section in page
/// order. A listed id nothing stands behind is marked "not loaded"; a
/// section the list leaves out is unticked and marked "hidden". With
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

/// One of a row's two move buttons, Up or Down (rail-settings spec):
/// its press plans against the live rows by address, and it renders
/// disabled when that press would write nothing.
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

/// The toggle keys' file state — the libcosmic `toggle_state`'s table
/// over the moved model.
fn toggle_state(key: ConfigKey, config: &DropTermConfig) -> bool {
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
        // The background path's field (pane-background).
        ConfigKey::BackgroundImage => TextField::BackgroundImage,
        // The summon hotkey's field (macos-hotkey mh-4, mac only).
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

/// The General block's project link (settings-general spec): the
/// repo homepage, the one URL the block opens.
const GENERAL_PROJECT_URL: &str = "https://github.com/l1br3-io/dropterm";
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
fn pinned_toggle(key: ConfigKey) -> Option<bool> {
    match key {
        ConfigKey::SlideAnimationEnabled => Some(false),
        ConfigKey::RespectPanel => Some(true),
        _ => None,
    }
}

/// The drop-down's one pin (windows-surface task 11, P53): the
/// taskbar is always kept clear — `respect_panel` reads on, and the
/// slide's switch stays free (the app draws the slide itself). The
/// setting is not read on Windows — the usable area is the work
/// area and the `PopUp` executor translates a `Rezone` to nothing —
/// so the pin is the switch's honesty.
fn windows_pinned_toggle(key: ConfigKey) -> Option<bool> {
    match key {
        ConfigKey::RespectPanel => Some(true),
        _ => None,
    }
}

/// The pinned toggles' one-line why, shown beside the forced state in
/// window mode. `None` for a key the mode does not pin.
fn pinned_note(key: ConfigKey) -> Option<&'static str> {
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

/// The drop-down pin's own note (windows-surface task 11, P53's
/// sentence): the taskbar is always kept clear, whatever the file
/// says. `None` for a key the verdict does not pin.
fn windows_pinned_note(key: ConfigKey) -> Option<&'static str> {
    match key {
        ConfigKey::RespectPanel => Some(
            "The taskbar is always kept clear: on Windows the drawer places inside the work area, the panel never covered.",
        ),
        _ => None,
    }
}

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

fn row_card(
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
fn small_button(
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
fn standalone_button(selector: &'static str, button: Button) -> gpui::Div {
    h_flex()
        .self_start()
        .debug_selector(move || selector.to_string())
        .child(button)
}

/// `small_button` in the primary style — a page's one standard verb.
fn primary_button(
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
fn danger_button(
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

/// The keybind rows' binding chip — a Kit button in the accent custom
/// variant, focusable with a visible ring and Enter/Space pressable,
/// where a mouse-only div stood (the UI audit's keyboard pass:
/// arming a capture was the one bindable action a keyboard could not
/// reach). The keybind, script-command, and panel rows share it over
/// their own ids and chords.
fn capture_chip(
    id: impl Into<gpui::ElementId>,
    chord: impl Into<gpui::SharedString>,
    target: &Entity<Shell>,
    capture_id: String,
    cx: &App,
) -> Button {
    let target = target.clone();
    let variant = ButtonCustomVariant::new(cx)
        .color(cx.theme().accent)
        .foreground(cx.theme().accent_foreground);
    Button::new(id)
        .label(chord)
        .xsmall()
        .custom(variant)
        .on_click(move |_: &gpui::ClickEvent, window, cx| {
            target.update(cx, |shell, cx| {
                shell.keybind_capture_start(capture_id.clone(), window, cx);
            });
        })
}

/// The Plugins page's empty-state button verb: the plugins folder in
/// the system's file manager. The folder is made first — a missing
/// dir is the boot posture's first-run norm, which is exactly the
/// empty state's usual case, and every platform's opener refuses a
/// missing path — so the press opens the folder it names. `open`
/// picks each platform's opener (the `OpenHyperlink` precedent: one
/// warn on refusal, nothing opened).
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

/// The profile form's font-family dropdown: its leading row, which
/// unsets the field (follow the global family).
const PROFILE_FONT_GLOBAL_ROW: &str = "Use the global font";

/// The whole-number opacity a slider position stands for: the global
/// slider's own release conversion ([`settings::slider_release_write`]),
/// so a profile figure and a global commit round alike. `None` for a
/// range value, which the form's single-thumb slider never carries.
fn opacity_figure(value: SliderValue) -> Option<u8> {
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
fn field_row(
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

fn placeholder_row(key: ConfigKey) -> impl IntoElement {
    h_flex().child(key.label())
}

/// One profile row's action cluster, right of the name: Clone, the
/// delete pair (Arm → Confirm/Keep, the confirm in the danger
/// style), and the reorder pair — one Vec so [`SettingsWindow::
/// profile_row`] stays a layout function.
fn profile_action_buttons(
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
    fn profiles_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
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
    fn profile_row(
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
    fn ensure_form(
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
        // The scheme select's vocabulary is the merged registry
        // (theme-files F3): Inherit, then the builtins, then the
        // loaded user schemes — the shell's holder at form-build time.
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
    /// settings, profile-pane-options O5): the delay's text input
    /// through the form's own input builder, and one dropdown per
    /// dropdown row of `PROFILE_PICK_ROWS`, in table order, each built
    /// from its row list and opened on the draft's pick. A confirmed
    /// row resolves against the list the options were built from
    /// (never the popover's snapshot) and hands its row to the shell's
    /// one pick handler, keyed by the row's field.
    fn build_picks(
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
    /// leading, then the global page's font list (the drawer's scan,
    /// held by the shell), opened on the draft's pick. A confirmed row
    /// resolves against the list the options were built from (never
    /// the popover's snapshot) and hands its row to the shell.
    fn build_font_select(
        shell: &Entity<Shell>,
        draft: &settings::ProfileDraft,
        window: &mut Window,
        cx: &mut App,
    ) -> (Entity<SelectState<Vec<SharedString>>>, gpui::Subscription) {
        let families = shell.read(cx).settings.font_families.clone();
        let options: Vec<SharedString> = once(PROFILE_FONT_GLOBAL_ROW.to_string())
            .chain(families.iter().cloned())
            .map(SharedString::from)
            .collect();
        let selected = gpui_component::IndexPath::default().row(settings::profile_font_selected(
            draft.font_name.as_deref(),
            &families,
        ));
        let select = cx.new(|cx| SelectState::new(options, Some(selected), window, cx));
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
                    families
                        .iter()
                        .position(|family| *family == label.as_ref())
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
    fn build_opacity_slider(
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
    fn form_inputs_element(&self, draft: &settings::ProfileDraft, cx: &App) -> gpui::AnyElement {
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

    /// The "Input and suggestions" section (per-profile settings,
    /// profile-pane-options O5), rendered from the row table alone: a
    /// caption, then each dropdown and the delay input in form order,
    /// the delay's error under its field.
    fn suggestions_element(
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
    fn env_rows_element(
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

    /// The profile form's Plugins section (profile-plugin-scope): one
    /// checkbox per plugin the scan knows, a listed id nothing scans
    /// checked and marked not installed, and the one-line rule. The
    /// boxes hold no state: each paints its row's checked state off
    /// the draft, and a press hands the next value to the shell.
    fn plugin_picks_element(&self, draft: &settings::ProfileDraft, cx: &App) -> impl IntoElement {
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

    /// The Keybindings page: the search box, the grouped rows (a
    /// row's binding text is the arm affordance; the Clear rides
    /// beside it while the row has a chord, the Revert while a custom
    /// entry exists), the armed hint, and
    /// the conflict's inline error — core's registry rendering,
    /// core's verdicts writing. Under the sidebar's query
    /// (settings-search SS3) the page answers it with its own rows
    /// and its own box hides for the duration.
    fn keybindings_page(&self, cx: &App) -> gpui::AnyElement {
        let shell = self.shell.read(cx);
        let custom = shell.config.custom_key_binds.clone();
        // The query the page answers (settings-search SS3): the
        // sidebar's query while it stands — the page's own box hides
        // so the two never compete — else the page's own text. The
        // own text survives the detour untouched and governs again on
        // the global query's clear.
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
            let target = self.shell.clone();
            page = page.child(
                h_flex()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(cx.theme().secondary)
                    .text_size(gpui::px(13.))
                    .child("Press the chord to bind — Escape cancels")
                    .child(small_button(
                        "keybind-capture-cancel",
                        "Cancel",
                        move |window, cx| {
                            target.update(cx, |shell, cx| shell.keybind_capture_end(window, cx));
                        },
                    )),
            );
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
        // The Global group (global-toggle-guidance spec) above the
        // in-app groups, answering the page's search like every row.
        // The summon key's road is a Linux-session shape (windows-build, W8).
        #[cfg(target_os = "linux")]
        if search.is_empty() || "toggle the overlay".contains(&search.to_lowercase()) {
            page = page.child(self.summon_group(cx));
        }
        let mut row_ix = 0;
        for row in dropterm::core::keybinds::binding_rows() {
            if !dropterm::core::keybinds::row_matches_search(row, &search) {
                continue;
            }
            // The row's hook (settings-search SS3): the test
            // platform reads the page's filtered rows through it.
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
        // The runtime section (script-commands spec): one row per live
        // command, beside the builtins — the capture flow serves it
        // exactly as the builtin rows (a command ships unbound, so
        // only a custom entry can hold its chord). The search matches
        // a command's name or description, the builtin rows' own rule.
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

    /// A keybind row's Clear (keybind-clear KC3, KD2): the Kit's small
    /// secondary button, Revert's own style, ahead of Revert on the row.
    /// Every row builder adds it under its own predicate, so the three
    /// row kinds offer one button and the shell's one verb.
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

    /// One script-command row (script-commands spec): the command's
    /// slug and its description stacked in the label column, the
    /// binding chip beside it, with the capture, clear, and revert
    /// affordances identical to [`Self::keybind_row`]'s, over the
    /// owned `script/<name>` id.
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

    /// The Global group: the summon key's row — the custom map's
    /// own-stem toggle chords read-only (`None` while unbound), the
    /// environment's walk beneath, and on COSMIC the keyboard page's
    /// deep link. The writer module's capture replaces the read-only
    /// chip with the arm affordance (global-toggle-cosmic-writer).
    // The summon key's road is a Linux-session shape (windows-build, W8).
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
        // The summon page alone (onboarding-wizard spec, R11):
        // "Set up the summon key…" opens the wizard's summon page from
        // the settings panel, with a Close button and no forward
        // button. Closing from this origin persists nothing. The
        // dropdown leaves first (the summon-onboarding spec's
        // assumption 8): the wizard opens as a popup over the standing
        // Settings (onboarding-popup spec, R5) — nothing is left to
        // dismiss, and a commit or a "Check again" there refreshes the
        // Global group's chord through the snapshot this popup already
        // reads.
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

    /// The revert verb (global-toggle-cosmic-writer spec): offered
    /// only while the writer's own marker entry exists; it removes
    /// exactly that entry through the seam and refreshes this row's
    /// read in the same pass.
    // The summon key's road is a Linux-session shape (windows-build, W8).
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

    /// One keybindings row: the action's label in a filling,
    /// truncating column, the binding chip (the arm affordance) at
    /// the right edge, the Clear ahead of the Revert while the row has
    /// a chord (keybind-clear), the Revert while a custom entry
    /// exists, the armed hint while it captures.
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

    /// The echo-refresh pass: after a config reload (a write's echo
    /// or a hand edit), re-seed every Kit state that has no draft
    /// buffered for it — the drawer's un-drafted controls always
    /// read the file, exactly the per-frame re-render the libcosmic
    /// drawer's stateless controls get by construction.
    fn refresh_from_echo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The blur-revert pass (the audit's F1): the subscriber has
        // no `Window`, so an invalid blur'd edit's stored text rides
        // this pass — the same guarded reseed the echo uses.
        let reverts = self.shell.update(cx, |shell, _| {
            std::mem::take(&mut shell.settings.pending_reverts)
        });
        if !reverts.is_empty() {
            self.shell
                .update(cx, |shell, _| shell.settings.refreshing = true);
            for (field, live) in &reverts {
                if let Some((_, state)) = self.inputs.iter().find(|(f, _)| f == field) {
                    state.update(cx, |state, cx| state.set_value(live.clone(), window, cx));
                }
            }
            self.shell
                .update(cx, |shell, _| shell.settings.refreshing = false);
        }
        let epoch = self.shell.read(cx).settings.config_epoch;
        if epoch == self.seen_epoch {
            return;
        }
        self.seen_epoch = epoch;
        let (texts, sliders_live) = {
            let shell = self.shell.read(cx);
            let config = shell.config.clone();
            let buffer = &shell.settings.buffer;
            let texts: Vec<(TextField, String)> = self
                .inputs
                .iter()
                .map(|(field, _)| (*field, buffer.text(*field, &config)))
                .collect();
            let sliders_live: Vec<(ConfigKey, f32)> = self
                .sliders
                .iter()
                .map(|(key, _)| (*key, buffer.slider_value(*key, &config)))
                .collect();
            (texts, sliders_live)
        };
        self.shell
            .update(cx, |shell, _| shell.settings.refreshing = true);
        for (field, state) in &self.inputs {
            let Some(live) = texts
                .iter()
                .find(|(f, _)| f == field)
                .map(|(_, t)| t.clone())
            else {
                continue;
            };
            if state.read(cx).value() != live.as_str() {
                state.update(cx, |state, cx| state.set_value(live, window, cx));
            }
        }
        for (key, state) in &self.sliders {
            let Some(live) = sliders_live.iter().find(|(k, _)| k == key).map(|(_, v)| *v) else {
                continue;
            };
            if state.read(cx).value().to_string() != format!("{live:.0}") {
                state.update(cx, |state, cx| state.set_value(live, window, cx));
            }
        }
        self.shell
            .update(cx, |shell, _| shell.settings.refreshing = false);
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh_from_echo(window, cx);
        let shell = self.shell.clone();
        let page = self.shell.read(cx).settings.page;
        // The sidebar search (settings-search SS2): while a query
        // stands, the searchable rows build from the live config (a
        // description can carry live state) and the filter decides
        // both the nav's pages and the pane's page. An empty query
        // skips the build — the unfiltered window renders from the
        // nav's single source alone.
        let search = self.shell.read(cx).settings.search.clone();
        let search_rows_all = if search.is_empty() {
            Vec::new()
        } else {
            let config = self.shell.read(cx).config.clone();
            let commands = self.shell.read(cx).script_commands.clone();
            let mut rows = search_rows(&config);
            rows.extend(command_search_rows(&commands));
            rows
        };
        let filter = (!search.is_empty()).then(|| search_filter(&search_rows_all, &search, page));
        let shown_page = filter.as_ref().map_or(page, |filter| filter.show);
        // The nav column (settings-window SW5, the Obsidian shape):
        // two headers with their pages in `NAV_GROUPS` order, the
        // open page marked with the accent band — the tab strip's
        // idiom, hand-composed because the Kit's `Sidebar` family
        // takes its active colors from `sidebar_accent` tokens the
        // scheme generator does not produce. A click swaps the page
        // and writes nothing: navigation, never a write path. Below
        // the column's width (settings-popup spec, R2) the column is
        // gone and the header carries the page dropdown: its items
        // follow the filter under a query, and the open page is its
        // selection, applied only when either moves.
        let nav = match self.shell.read(cx).settings.nav {
            dropterm::core::popup::NavMode::Column => {
                Some(self.nav_column(shown_page, &search, &search_rows_all, cx))
            }
            dropterm::core::popup::NavMode::Dropdown => {
                self.sync_page_select(filter.as_ref(), shown_page, window, cx);
                None
            }
        };
        let armed = self.shell.read(cx).settings.keybind_capture.is_some();
        let target = self.shell.clone();
        // The window root's rules (style-engine SE4): `settings` —
        // the window's background and color, unset leaving the
        // theme's look.
        let palette = self.style_palette(cx);
        let engine = self.shell.read(cx).style_engine.borrow();
        let root = engine.resolve(&dropterm::core::style_engine::StyleNode {
            element: "settings",
            classes: &[],
            id: None,
            inline: &[],
        });
        drop(engine);
        let root_paint = |value: Option<&dropterm::core::slots::SlotColor>| match value {
            Some(dropterm::core::slots::SlotColor::Token(token)) => palette.color(token),
            Some(dropterm::core::slots::SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
            None => None,
        };
        // The row the window showed: the nav column and the content
        // pane beside it, under the popup's header.
        let mut row = h_flex().flex_1().min_h_0();
        if let Some(nav) = nav {
            row = row.child(nav);
        }
        let row = row
            // The content pane: the open page's rows, the full width
            // beside the nav. `h_full` is load-bearing: the Kit's
            // `h_flex` installs `items_center`, so a pane without a
            // height hugs its content and centers vertically instead
            // of filling the row.
            .child(
                v_flex()
                    .id("settings-content")
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.page_element(window, cx, shown_page, &search, &search_rows_all)),
            );
        // The popup's root (settings-popup spec, R1): the header over
        // that row, absolute against the shell's popup layer so it
        // covers the terminal whole. The id and the context keep the
        // window's names: the Escape binding and the per-open chord
        // binding resolve by context.
        v_flex()
            .id("settings-window")
            .key_context("settings-window")
            .track_focus(&self.shell.read(cx).settings_capture_focus)
            .debug_selector(|| "settings-popup-root".to_owned())
            .on_action({
                let target = shell.clone();
                move |_: &crate::app_shell::DismissSettings,
                      _window: &mut gpui::Window,
                      cx: &mut gpui::App| {
                    // Escape peels one layer at a time (settings-window
                    // SW7; settings-search SS3, assumption 6; the
                    // popup's R6). An armed keybind capture comes
                    // first, then an open profile draft cancels — the
                    // popup stands — then a non-empty query clears,
                    // the popup standing with it, and only with neither
                    // does Escape close, through the shell's one close.
                    target.update(cx, |shell, cx| {
                        if shell.settings.keybind_capture.is_some() {
                            // Escape peels the capture first: the
                            // binding dispatches before this root's own
                            // key listener and consumes the key, so the
                            // cancel is the action's first layer. The
                            // popup's handle already holds the keyboard
                            // (arming focused it), so nothing moves.
                            shell.keybind_capture_disarm(cx);
                            return;
                        }
                        if shell.settings.profile_draft.is_some()
                            || shell.settings.profile_delete_armed.is_some()
                        {
                            shell.settings.profile_draft = None;
                            shell.settings.profile_delete_armed = None;
                            cx.notify();
                        } else if !shell.settings.search.is_empty() {
                            shell.settings_search(String::new(), cx);
                        } else {
                            shell.close_settings(cx);
                        }
                    });
                }
            })
            .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                target.update(cx, |shell, cx| {
                    shell.keybind_capture_key(&event.keystroke, window, cx);
                });
            })
            .when(armed, gpui::Styled::border_1)
            .absolute()
            .inset_0()
            // One thing over the terminal (settings-popup spec): the
            // popup covers the terminal whole and stops the mouse, so
            // nothing beneath it takes a press, a drag, or the band's
            // right-click menu, the way every full-cover overlay does.
            .occlude()
            .min_w_0()
            .bg(root_paint(root.background.as_ref()).unwrap_or(cx.theme().background))
            .text_color(root_paint(root.color.as_ref()).unwrap_or(cx.theme().foreground))
            .child(self.header(self.shell.read(cx).settings.nav))
            .child(row)
    }
}

/// The narrow layout's dropdown items (settings-popup spec, R2,
/// PSP7): every page's title in page order or, under a query, only
/// the pages with a match, as the column lists them.
pub(crate) fn page_options(
    filter: Option<&dropterm::core::settings::SearchFilter>,
) -> Vec<SharedString> {
    let pages: &[SettingsPage] = match filter {
        Some(filter) => filter.pages.as_slice(),
        None => &SettingsPage::ALL[..],
    };
    pages.iter().map(|page| page_title(*page).into()).collect()
}

impl SettingsWindow {
    /// The narrow layout's page dropdown, for a test to drive.
    #[cfg(test)]
    pub(crate) fn page_select(&self) -> Entity<SelectState<Vec<SharedString>>> {
        self.page_select.clone()
    }

    /// The search box's text and focus handle, and a text field's, for
    /// a test to read and drive the popup's own inputs.
    #[cfg(test)]
    pub(crate) fn search_box_text(&self, cx: &App) -> String {
        self.search_input.read(cx).value().to_string()
    }

    #[cfg(test)]
    pub(crate) fn search_box_focus(&self, cx: &App) -> gpui::FocusHandle {
        gpui::Focusable::focus_handle(self.search_input.read(cx), cx)
    }

    #[cfg(test)]
    pub(crate) fn field_text(&self, field: TextField, cx: &App) -> Option<String> {
        self.inputs
            .iter()
            .find(|(held, _)| held == &field)
            .map(|(_, state)| state.read(cx).value().to_string())
    }

    #[cfg(test)]
    pub(crate) fn field_focus(&self, field: TextField, cx: &App) -> gpui::FocusHandle {
        self.inputs
            .iter()
            .find(|(held, _)| held == &field)
            .map(|(_, state)| gpui::Focusable::focus_handle(state.read(cx), cx))
            .expect("the field's input stands")
    }

    /// The narrow layout keeps its dropdown true (settings-popup spec,
    /// R2): the items follow the filter under a query, the open page is
    /// the selection, and the state is rewritten only when either
    /// moves, by what was last applied, so an open popover is not reset
    /// every frame and a query nothing matches is not a rewrite a
    /// frame.
    fn sync_page_select(
        &mut self,
        filter: Option<&dropterm::core::settings::SearchFilter>,
        shown_page: SettingsPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = page_options(filter);
        let open: SharedString = page_title(shown_page).into();
        let stale = self.page_options_applied != options
            || self.page_selected_applied.as_ref() != Some(&open);
        if stale {
            self.page_options_applied.clone_from(&options);
            self.page_selected_applied = Some(open.clone());
            self.page_select.update(cx, |state, cx| {
                state.set_items(options, window, cx);
                state.set_selected_value(&open, window, cx);
            });
        }
    }

    /// The dropdown's confirm lands in the page pick.
    fn page_selected(
        &mut self,
        _: Entity<SelectState<Vec<SharedString>>>,
        event: &SelectEvent<Vec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if let SelectEvent::Confirm(Some(title)) = event {
            self.page_pick(title, cx);
        }
    }

    /// The dropdown's confirm (settings-popup spec, R2): the picked
    /// title names a page, and the page swap is the nav's own door,
    /// which writes nothing.
    fn page_pick(&mut self, title: &SharedString, cx: &mut Context<Self>) {
        let Some(page) = SettingsPage::ALL
            .iter()
            .copied()
            .find(|page| page_title(*page) == title.as_ref())
        else {
            return;
        };
        self.shell
            .update(cx, |shell, cx| shell.set_settings_page(page, cx));
    }

    /// The popup's header (settings-popup spec, R2, R6): a bar across
    /// the top, the title at its left and the close button at its
    /// right end, in the images panel header's shape. Below the
    /// column's width the title gives way to the search box and the
    /// page dropdown. The button closes through the shell's one close.
    fn header(&self, nav: dropterm::core::popup::NavMode) -> impl IntoElement {
        let target = self.shell.clone();
        let lead = match nav {
            dropterm::core::popup::NavMode::Column => gpui::div()
                .debug_selector(|| "settings-popup-title".to_owned())
                .text_size(gpui::px(16.))
                .child("Settings")
                .into_any_element(),
            // The search box takes the lead's spare width up to 220 px
            // and gives way first when the terminal is narrow; the
            // dropdown keeps its own width, and the close button (a
            // flex-none child below) is never squeezed out: at the
            // config's floor, 30% of the output, the button still lays
            // whole at the header's right end.
            dropterm::core::popup::NavMode::Dropdown => h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(
                    gpui::div()
                        .flex_1()
                        .min_w_0()
                        .max_w(gpui::px(220.))
                        .child(self.search_slot()),
                )
                .child(
                    gpui::div()
                        .debug_selector(|| "settings-popup-nav".to_owned())
                        .flex_none()
                        .child(Select::new(&self.page_select).w_full()),
                )
                .into_any_element(),
        };
        h_flex()
            .h_10()
            .flex_none()
            .justify_between()
            .px_4()
            .debug_selector(|| "settings-popup-header".to_owned())
            .child(lead)
            .child(
                gpui::div()
                    .debug_selector(|| "settings-popup-close".to_owned())
                    .flex_none()
                    .child(
                        Button::new("settings-popup-close-button")
                            .icon(IconName::Close)
                            .small()
                            .ghost()
                            .on_click(move |_, _, cx| {
                                target.update(cx, crate::app_shell::Shell::close_settings);
                            }),
                    ),
            )
    }
    /// The nav column's slug for a page — the test hook's suffix,
    /// lowercase and hyphenated ("Side panel" reads `side-panel`).
    fn page_slug(page: SettingsPage) -> String {
        page_title(page).to_lowercase().replace(' ', "-")
    }

    /// The nav column's header slot: the search box
    /// (`settings-search`), its icon prefix marking it — the Kit's
    /// plain `Input` has no placeholder API in the carried 0.9.1.
    fn search_slot(&self) -> impl IntoElement {
        h_flex()
            .px_2()
            .pt_1()
            .pb_2()
            .debug_selector(|| "settings-search".to_string())
            .child(
                Input::new(&self.search_input)
                    .small()
                    .prefix(Icon::new(IconName::Search))
                    .w_full(),
            )
    }

    /// The nav column: 240px of sidebar carrying the search box in
    /// its header slot, then the two headers and their pages, the
    /// open page marked with the accent band. Under a query
    /// (settings-search SS2) only the pages with a match render, and
    /// a header with no visible page hides. Rows carry the test hooks
    /// `settings-nav-<slug>` and, on the open page,
    /// `settings-nav-active` (the mark sits inside the row's own
    /// bounds); the two headers carry `settings-nav-header-<group>`.
    fn nav_column(
        &self,
        page: SettingsPage,
        query: &str,
        rows: &[SearchRow],
        cx: &App,
    ) -> gpui::AnyElement {
        let shell = self.shell.clone();
        let searching = !query.is_empty();
        let filter = searching.then(|| search_filter(rows, query, page));
        let visible = |page: &SettingsPage| filter.as_ref().is_none_or(|f| f.pages.contains(page));
        let mut column = v_flex()
            .id("settings-nav")
            .debug_selector(|| "settings-nav".to_owned())
            .w(gpui::px(240.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .pt_2()
            .pb_4()
            .child(self.search_slot());
        for (group_index, (header, pages)) in NAV_GROUPS.iter().enumerate() {
            if !pages.iter().any(visible) {
                continue;
            }
            let header_hook = format!(
                "settings-nav-header-{}",
                // "Profiles & keys" reads `profiles-keys`: the ampersand
                // drops, the words join on hyphens.
                header
                    .to_lowercase()
                    .replace('&', "")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join("-")
            );
            column = column.child(
                gpui::div()
                    .min_w_0()
                    .px_3()
                    .pt_3()
                    .pb_1()
                    .text_size(gpui::px(11.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(cx.theme().sidebar_foreground)
                    .child(*header)
                    .debug_selector(move || header_hook.clone()),
            );
            for (row_index, listed) in pages.iter().enumerate() {
                if !visible(listed) {
                    continue;
                }
                let selected = *listed == page;
                let target = shell.clone();
                let slug = Self::page_slug(*listed);
                let row_hook = format!("settings-nav-{slug}");
                column = column.child(
                    gpui::div()
                        .id(("settings-nav-row", group_index + row_index))
                        .min_w_0()
                        .mx_2()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .text_size(gpui::px(13.))
                        .when(selected, |row| {
                            // The accent band: the tab strip's idiom
                            // carried over — filled, not tinted.
                            row.bg(cx.theme().accent)
                                .text_color(cx.theme().accent_foreground)
                        })
                        .when(!selected, |row| {
                            row.text_color(cx.theme().sidebar_foreground)
                                .hover(|row| row.text_color(cx.theme().popover_foreground))
                        })
                        .child(
                            gpui::div()
                                .min_w_0()
                                .max_w_full()
                                .truncate()
                                .child(page_title(*listed))
                                .when(selected, |mark| {
                                    mark.debug_selector(|| "settings-nav-active".to_string())
                                }),
                        )
                        .debug_selector(move || row_hook.clone())
                        .on_mouse_down(gpui::MouseButton::Left, {
                            let target = target.clone();
                            move |_, _window, cx| {
                                target.update(cx, |shell, cx| {
                                    shell.set_settings_page(*listed, cx);
                                });
                            }
                        }),
                );
            }
        }
        column.into_any_element()
    }
}

// --- the Plugins page's copy (profile-contrib PR3) ---

/// The one trust sentence above the first offered profile on the
/// Plugins page (the spec's open question 5, on its default). An offer
/// is a command that will run as the user: the sentence says so before
/// the first one they can add.
const OFFER_TRUST_SENTENCE: &str =
    "Profiles a plugin offers run nothing until you add them. Read the command.";

/// The Plugins page's empty-state lead: nothing declared - no settings
/// row, no profile, no permission.
const PLUGINS_EMPTY_LEAD: &str = "No plugin declares settings, profiles, or permissions yet.";

// --- the Side panel page's copy (rail-settings RT3) ---

/// The Side panel page's empty line: nothing stands in the rail, so
/// there is no row to tick or move.
const RAIL_EMPTY_LEAD: &str = "No plugin has a side panel section yet.";

/// The mark on a listed id nothing stands behind.
const RAIL_NOT_LOADED_MARK: &str = "not loaded";

/// The mark on a section the user's list leaves out, which the rail
/// therefore hides.
const RAIL_HIDDEN_MARK: &str = "hidden";

// --- the offered profile's card lines (profile-contrib PR3) ---

/// One line an offered profile's card shows under its name
/// (profile-contrib PR3). Pure, so the card's texts are pinned
/// headlessly and the render pins only ask that the lines laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
enum OfferLine<'a> {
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
    fn text(&self) -> String {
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
fn offer_lines(declared: &dropterm::core::plugins_manifest::DeclaredProfile) -> Vec<OfferLine<'_>> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use dropterm::core::settings::Section;

    /// Every key the drawer classifies as a dropdown is one
    /// `build_dropdowns` builds a state for, and every built state
    /// serves a dropdown-classified key — the partition between
    /// `control_kind`'s Dropdown arm and `DROPDOWN_KEYS`. A key on
    /// one side only renders as a bare placeholder row (the
    /// `AutoComplete` page's Input mode / Input strip position did,
    /// until this pin forced them into the build list), and a
    /// stale list entry would build a state nothing renders.
    #[test]
    fn every_dropdown_key_has_a_built_state() {
        let classified: Vec<ConfigKey> = Section::ALL
            .iter()
            .flat_map(|section| section.keys().iter().copied())
            .filter(|key| control_kind(*key) == ControlKind::Dropdown)
            .collect();
        for key in &classified {
            assert!(
                DROPDOWN_KEYS.contains(key),
                "{key:?} is dropdown-classified but DROPDOWN_KEYS never builds its state"
            );
            assert!(
                !dropdown_options(*key).is_empty(),
                "{key:?} builds a dropdown over no options"
            );
        }
        for key in DROPDOWN_KEYS {
            assert!(
                classified.contains(key),
                "DROPDOWN_KEYS builds a state for {key:?}, which no section lists as a dropdown"
            );
        }
    }

    /// The retired rich-input keys (suggest-overlay SO-9): no
    /// section lists them, so no page renders a control for them. By
    /// name, because the variants themselves are gone.
    #[test]
    fn no_page_lists_the_retired_input_keys() {
        let listed: Vec<&str> = Section::ALL
            .iter()
            .flat_map(|section| section.keys().iter())
            .map(|key| key.key_name())
            .collect();
        assert!(
            listed.contains(&"input_mode"),
            "the control: the mode's own row stands"
        );
        assert!(
            !listed.contains(&"input_position"),
            "the strip's dock has no control: {listed:?}"
        );
        assert!(
            !listed.contains(&"input_highlight"),
            "the highlight has no control: {listed:?}"
        );
    }

    /// The dispatch's classes spot-pinned: the pickers and the shell
    /// control, the five sliders, the eight dropdowns, the six texts,
    /// and one toggle representative — the full partition is the
    /// section-map tests' own exactly-once pin, and the dropdown
    /// set's own partition is `every_dropdown_key_has_a_built_state`.
    #[test]
    fn the_control_classes_dispatch_as_the_libcosmic_drawer_drew_them() {
        assert_eq!(control_kind(ConfigKey::FontName), ControlKind::FontPicker);
        assert_eq!(
            control_kind(ConfigKey::ColorSchemeDark),
            ControlKind::SchemePicker
        );
        assert_eq!(control_kind(ConfigKey::Shell), ControlKind::ShellPicker);
        for key in [
            ConfigKey::HeightPercent,
            ConfigKey::WidthPercent,
            ConfigKey::Opacity,
            ConfigKey::FontSize,
            ConfigKey::BackgroundImageOpacity,
        ] {
            assert_eq!(control_kind(key), ControlKind::Slider);
        }
        for key in DROPDOWN_KEYS {
            assert_eq!(control_kind(*key), ControlKind::Dropdown);
        }
        for key in [
            ConfigKey::Args,
            ConfigKey::DefaultCwd,
            ConfigKey::ScrollbackLines,
            ConfigKey::CommandFinishNotificationAfterSecs,
            ConfigKey::AutosuggestionsDelayMs,
            ConfigKey::BackgroundImage,
        ] {
            assert_eq!(control_kind(key), ControlKind::Text);
        }
        assert_eq!(
            control_kind(ConfigKey::HideOnFocusLoss),
            ControlKind::Toggle
        );
    }

    /// The two toggles window mode pins (owner ruling, 2026-11-29),
    /// each at its forced state and each carrying its why, and no
    /// other toggle pinned or noted.
    #[test]
    fn the_window_mode_pins_are_the_slide_off_and_the_panel_respected() {
        assert_eq!(pinned_toggle(ConfigKey::SlideAnimationEnabled), Some(false));
        assert_eq!(pinned_toggle(ConfigKey::RespectPanel), Some(true));
        assert_eq!(pinned_toggle(ConfigKey::HideOnFocusLoss), None);
        assert!(pinned_note(ConfigKey::SlideAnimationEnabled).is_some());
        assert!(pinned_note(ConfigKey::RespectPanel).is_some());
        assert_eq!(pinned_note(ConfigKey::HideOnFocusLoss), None);
    }

    /// The drop-down's one pin (windows-surface task 11, P53): the
    /// taskbar is always kept clear — `respect_panel` reads on with
    /// its own note, and no other toggle is pinned or noted; the
    /// slide's switch stays free, the app draws it itself.
    #[test]
    fn the_windows_verdict_pins_the_panel_alone() {
        assert_eq!(
            windows_pinned_toggle(ConfigKey::SlideAnimationEnabled),
            None
        );
        assert_eq!(windows_pinned_toggle(ConfigKey::RespectPanel), Some(true));
        assert_eq!(windows_pinned_toggle(ConfigKey::HideOnFocusLoss), None);
        assert!(windows_pinned_note(ConfigKey::RespectPanel).is_some());
        assert_eq!(windows_pinned_note(ConfigKey::SlideAnimationEnabled), None);
        assert_eq!(windows_pinned_note(ConfigKey::HideOnFocusLoss), None);
    }

    /// The gate a switch reads (rail-settings spec). `toggle_state`
    /// falls through to `false` for a key it does not name, so its
    /// arm is pinned: a switch for an unnamed key would read off
    /// forever, whatever the file said.
    #[test]
    fn toggle_state_reads_the_rail_gate_both_ways() {
        let on = DropTermConfig {
            panel_rail_enabled: true,
            ..DropTermConfig::default()
        };
        assert!(toggle_state(ConfigKey::PanelRailEnabled, &on));
        assert!(!toggle_state(
            ConfigKey::PanelRailEnabled,
            &DropTermConfig::default()
        ));
    }

    /// The gate the left side panel's switch reads (left-rail spec),
    /// the same table's arm: a key it does not name reads off forever.
    #[test]
    fn toggle_state_reads_the_left_rail_gate_both_ways() {
        let on = DropTermConfig {
            left_rail_enabled: true,
            ..DropTermConfig::default()
        };
        assert!(toggle_state(ConfigKey::LeftRailEnabled, &on));
        assert!(!toggle_state(
            ConfigKey::LeftRailEnabled,
            &DropTermConfig::default()
        ));
        assert!(
            !toggle_state(ConfigKey::PanelRailEnabled, &on),
            "and the right rail's switch reads its own gate, not the left's"
        );
    }

    /// The gate the hide button's switch reads (close-button spec),
    /// the same table's arm: a key it does not name reads off forever,
    /// and this one ships on.
    #[test]
    fn toggle_state_reads_the_hide_button_both_ways() {
        assert!(
            toggle_state(ConfigKey::HideButtonEnabled, &DropTermConfig::default()),
            "the switch reads on at the default"
        );
        let off = DropTermConfig {
            hide_button_enabled: false,
            ..DropTermConfig::default()
        };
        assert!(!toggle_state(ConfigKey::HideButtonEnabled, &off));
    }

    /// The gate the scrollbar's switch reads (terminal-scrollbar
    /// spec), the same table's arm: ships on, flips off through the
    /// key it names.
    #[test]
    fn toggle_state_reads_the_scrollbar_both_ways() {
        assert!(
            toggle_state(ConfigKey::ScrollbarVisible, &DropTermConfig::default()),
            "the switch reads on at the default"
        );
        let off = DropTermConfig {
            scrollbar_visible: false,
            ..DropTermConfig::default()
        };
        assert!(!toggle_state(ConfigKey::ScrollbarVisible, &off));
    }

    /// The Side panel page's class word (rail-settings spec), the
    /// `page_slug` rule's spelling: the addressable tree's
    /// `settings-page.side-panel`, the word `docs/docs/styling.md` names.
    #[test]
    fn the_side_panel_page_s_class_word_is_side_panel() {
        assert_eq!(page_word(SettingsPage::SidePanel), "side-panel");
    }

    /// The General block's project link (settings-general spec): the
    /// repo homepage, the one URL the block opens.
    #[test]
    fn the_general_block_s_project_url_is_the_repo_homepage() {
        assert_eq!(GENERAL_PROJECT_URL, "https://github.com/l1br3-io/dropterm");
    }

    // --- the offered profile's card lines (profile-contrib PR3) ---

    #[test]
    fn an_offers_lines_are_the_command_then_the_directory_then_each_env_pair() {
        // The card's texts, exactly: the full command line, the
        // working directory when the declaration sets one, then each
        // pair in the map's order — what the user reads before adding.
        let example = dropterm::core::plugins_manifest::DeclaredProfile {
            id: "web-prod".to_owned(),
            profile: Profile {
                cwd: Some(std::path::PathBuf::from("/srv/web")),
                env: Some(std::collections::BTreeMap::from([
                    ("TERM".to_string(), "xterm-256color".to_string()),
                    ("LC_ALL".to_string(), "C".to_string()),
                ])),
                ..bare_profile("web-prod", "ssh web-prod")
            },
        };
        assert_eq!(
            offer_lines(&example),
            vec![
                OfferLine::Command("ssh web-prod"),
                OfferLine::WorkingDirectory(std::path::Path::new("/srv/web")),
                OfferLine::Env {
                    key: "LC_ALL",
                    value: "C",
                },
                OfferLine::Env {
                    key: "TERM",
                    value: "xterm-256color",
                },
            ]
        );
    }

    #[test]
    fn a_bare_offers_lines_are_its_command_alone() {
        let bare = dropterm::core::plugins_manifest::DeclaredProfile {
            id: "top".to_owned(),
            profile: bare_profile("top", "htop"),
        };
        assert_eq!(offer_lines(&bare), vec![OfferLine::Command("htop")]);
    }

    #[test]
    fn each_offer_line_renders_its_own_text() {
        assert_eq!(
            OfferLine::Env {
                key: "TERM",
                value: "xterm-256color"
            }
            .text(),
            "TERM=xterm-256color"
        );
        assert_eq!(
            OfferLine::WorkingDirectory(std::path::Path::new("/srv/web")).text(),
            "Working directory: /srv/web"
        );
        assert_eq!(OfferLine::Command("ssh web-prod").text(), "ssh web-prod");
    }

    // --- the Plugins page's copy (profile-contrib PR3) ---

    #[test]
    fn the_trust_sentence_and_the_empty_states_lead_are_the_chunks_copy() {
        // The card's copy is part of the trust mediation (Checkpoint
        // PR-B reviews it), so the two sentences are pinned as text.
        assert_eq!(
            OFFER_TRUST_SENTENCE,
            "Profiles a plugin offers run nothing until you add them. Read the command."
        );
        assert_eq!(
            PLUGINS_EMPTY_LEAD,
            "No plugin declares settings, profiles, or permissions yet."
        );
    }

    /// The empty state's button hands the folder to the system's
    /// opener (`open::that_detached`), and the folder stands before
    /// the open: the fresh install's absent folder is the empty
    /// state's normal case, and every platform's opener refuses a
    /// missing path. A press cannot run headless (it would open a
    /// file manager), so the wiring is read from the source — the
    /// production half alone, so the pin cannot match its own text.
    #[test]
    fn the_empty_state_button_makes_the_folder_before_the_system_open() {
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/settings.rs"))
                .expect("the window's source beside the crate root");
        let production = source
            .split("#[cfg(test)]\nmod tests {")
            .next()
            .expect("the window's test module closes the file");
        let start = production
            .find("fn open_plugins_dir(")
            .expect("the verb beside its doc");
        let end = start
            + production[start..]
                .find("\n}\n")
                .expect("the verb's closing brace");
        let body = &production[start..end];
        let made = body.find("create_dir_all").expect("the folder is made");
        let opened = body
            .find("open::that_detached")
            .expect("the open is the system's");
        assert!(made < opened, "the folder is made before the open:\n{body}");
    }

    /// The Side panel page's copy (rail-settings RT3) is part of what
    /// the owner reviews before the docs freeze it, so the empty line
    /// and the two marks are pinned as text.
    #[test]
    fn the_rail_empty_line_and_its_two_marks_are_the_chunks_copy() {
        assert_eq!(RAIL_EMPTY_LEAD, "No plugin has a side panel section yet.");
        assert_eq!(RAIL_NOT_LOADED_MARK, "not loaded");
        assert_eq!(RAIL_HIDDEN_MARK, "hidden");
    }

    /// The move buttons take their disabled state from the disabled
    /// rule (rail-settings RT4), so a press that would write nothing
    /// cannot be made. A disabled button shows nothing a render pin can
    /// read, so the wiring is read from the source.
    #[test]
    fn the_rail_row_buttons_take_their_disabled_state_from_the_disabled_rule() {
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/settings.rs"))
                .expect("the window's source beside the crate root");
        let start = source
            .find("fn rail_row_button(")
            .expect("the move button beside its doc");
        let end = start
            + source[start..]
                .find("\n}\n")
                .expect("the move button's closing brace");
        let body = &source[start..end];
        assert_eq!(
            body.matches(".disabled(").count(),
            1,
            "one disabled state, on the button:\n{body}"
        );
        assert_eq!(
            body.matches("rail_row_can_move(").count(),
            1,
            "the disabled state reads the rule:\n{body}"
        );
    }

    /// A profile with a name and a command and nothing else.
    fn bare_profile(name: &str, command: &str) -> Profile {
        Profile {
            name: name.to_string(),
            command: command.to_string(),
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

    // --- the Panels' rows in the Keybindings editor (panel-float, PF7) ---

    /// A standing Panel `id` titled `title`, memberless.
    fn panel(id: &str, title: &str) -> crate::panels::PanelRow {
        crate::panels::PanelRow {
            id: id.to_owned(),
            title: title.to_owned(),
            on_summon: dropterm::core::plugins_manifest::SummonAct::Reveal,
            declared: true,
            members: Vec::new(),
        }
    }

    /// One editor row as the pins compare it.
    fn editor_row(
        id: &str,
        label: &str,
        chord: &str,
        customized: bool,
        clearable: bool,
    ) -> PanelKeybindRow {
        PanelKeybindRow {
            id: id.to_owned(),
            label: label.to_owned(),
            chord: chord.to_owned(),
            customized,
            clearable,
        }
    }

    #[test]
    fn the_editor_lists_one_row_per_standing_panel_in_registry_order() {
        let rows = panel_keybind_rows(
            &[panel("walk", "Walk"), panel("review", "Review")],
            &std::collections::BTreeMap::new(),
            "",
        );
        assert_eq!(
            rows,
            vec![
                editor_row("panel/walk", "Walk", "None", false, false),
                editor_row("panel/review", "Review", "None", false, false),
            ],
            "the registry's order, the title the label, `panel/<id>` the id, unbound"
        );
    }

    #[test]
    fn a_bound_panel_row_shows_its_chord_and_its_revert() {
        let custom = std::collections::BTreeMap::from([(
            "panel/review".to_owned(),
            dropterm::core::keybinds::Binding {
                modifiers: vec![
                    dropterm::core::keybinds::ModifierName::Ctrl,
                    dropterm::core::keybinds::ModifierName::Alt,
                ],
                key: "R".to_owned(),
            },
        )]);
        let rows = panel_keybind_rows(
            &[panel("walk", "Walk"), panel("review", "Review")],
            &custom,
            "",
        );
        assert_eq!(
            rows[0],
            editor_row("panel/walk", "Walk", "None", false, false)
        );
        assert_eq!(
            rows[1],
            editor_row("panel/review", "Review", "Ctrl + Alt + R", true, true),
            "the chip reads the effective chord, and the Revert stands on a custom entry"
        );
    }

    /// A cleared Panel row is the unbound row with a Revert (keybind-clear
    /// KD1, KD2): the chip reads `None`, the custom entry keeps the
    /// Revert standing, and no Clear shows, since there is no chord to
    /// clear.
    #[test]
    fn a_cleared_panel_row_reads_none_keeps_its_revert_and_shows_no_clear() {
        let custom = std::collections::BTreeMap::from([(
            "panel/review".to_owned(),
            dropterm::core::keybinds::Binding::cleared(),
        )]);
        let rows = panel_keybind_rows(&[panel("review", "Review")], &custom, "");
        assert_eq!(
            rows,
            vec![editor_row("panel/review", "Review", "None", true, false)]
        );
    }

    #[test]
    fn the_editor_s_search_narrows_the_panel_rows_by_title() {
        let panels = [panel("walk", "Walk"), panel("review", "Review")];
        let none = std::collections::BTreeMap::new();
        let titles = |search: &str| {
            panel_keybind_rows(&panels, &none, search)
                .into_iter()
                .map(|row| row.label)
                .collect::<Vec<_>>()
        };
        assert_eq!(titles("rev"), vec!["Review".to_owned()], "by the title");
        assert_eq!(titles("WALK"), vec!["Walk".to_owned()], "case-blind");
        assert_eq!(titles("zzz"), Vec::<String>::new());
        assert_eq!(titles("").len(), 2, "an empty query shows every row");
    }

    #[test]
    fn with_no_panel_standing_the_editor_s_section_is_empty() {
        assert!(
            panel_keybind_rows(&[], &std::collections::BTreeMap::new(), "").is_empty(),
            "the section stands only while a Panel does"
        );
    }

    /// The section's place and guard in the page's source (panel-float
    /// decision 13): after "Script commands", only while a row stands,
    /// and the row's capture arms the row's own `panel/<id>`.
    #[test]
    fn the_editor_s_panel_section_follows_the_script_commands_under_its_guard() {
        let source = include_str!("settings.rs");
        let page = source
            .split("    fn keybindings_page(&self, cx: &App) -> gpui::AnyElement {")
            .nth(1)
            .expect("the page stands")
            .split("\n    fn panel_section(")
            .next()
            .expect("the page's own body");
        let script = page
            .find("live_section_heading(\"Script commands\", cx)")
            .expect("the script commands");
        let panels = page
            .find("self.panel_section(shell,")
            .expect("the Panels' section");
        assert!(script < panels, "after the script commands");
        let section = source
            .split("    fn panel_section(")
            .nth(1)
            .expect("the section stands")
            .split("\n    }\n")
            .next()
            .expect("the section's own body");
        assert!(
            section.contains("if rows.is_empty() {"),
            "the section stands only while a Panel does: {section}"
        );
        assert!(
            section.contains("live_section_heading(\"Plugin panels\", cx)"),
            "under its own heading"
        );
        let row = source
            .split("    fn panel_row(")
            .nth(1)
            .expect("the Panel row stands")
            .split("\n    }\n")
            .next()
            .expect("the row's own body");
        let helper = source
            .split("fn capture_chip(")
            .nth(1)
            .expect("the shared capture chip stands")
            .split("\n}\n")
            .next()
            .expect("the helper's own body");
        assert!(
            helper.contains("shell.keybind_capture_start(capture_id.clone(), window, cx)"),
            "the chip arms a capture through the shared button: {helper}"
        );
        assert!(
            row.contains("capture_chip(") && row.contains("row.chord.clone()"),
            "the row's chip is the shared button and shows the chip the row data names: {row}"
        );
        assert!(
            row.contains("row.id.clone()"),
            "the row's chip arms a capture on the row's own id: {row}"
        );
    }

    /// Every row builder offers the Clear on the shell's verb, behind the
    /// has-a-chord gate (keybind-clear KC1, KD1, KD2): the builtin rows,
    /// the script-command rows, and the Panel rows each add the one
    /// button behind their own gate, and the button calls `keybind_clear`.
    #[test]
    fn every_row_builder_offers_the_clear_on_the_shell_verb() {
        let source = include_str!("settings.rs");
        for (builder, gate) in [
            ("keybind_row", "effective_binding(row.id, custom).is_some()"),
            ("command_row", "effective_binding(&id, custom).is_some()"),
            ("panel_row", "if row.clearable"),
        ] {
            let body = source
                .split(&format!("    fn {builder}("))
                .nth(1)
                .unwrap_or_else(|| panic!("the {builder} builder stands"))
                .split("\n    }\n")
                .next()
                .unwrap_or_else(|| panic!("the {builder} builder's own body"));
            assert!(
                body.contains("self.keybind_clear_button("),
                "{builder} adds no Clear button:\n{body}"
            );
            assert!(
                body.contains(gate),
                "{builder} adds its Clear behind no has-a-chord gate:\n{body}"
            );
        }
        let button = source
            .split("    fn keybind_clear_button(")
            .nth(1)
            .expect("the Clear button's builder stands")
            .split("\n    }\n")
            .next()
            .expect("the button builder's own body");
        assert!(
            button.contains("shell.keybind_clear(") && button.contains("settings-keybind-clear-"),
            "the button calls the verb and carries its selector:\n{button}"
        );
    }
}
