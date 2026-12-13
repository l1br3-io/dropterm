// SPDX-License-Identifier: GPL-3.0-only

//! The settings window on GPUI: a plain toplevel hosted by the Kit's Root —
//! the drop-down hides while it is open and returns when it closes, the
//! exclusive pair. The pages, controls, and write contract are the drawer's
//! (ported, not redesigned): every control maps to its config key through
//! core's model, every commit is one write-through at its commit point —
//! toggles and dropdowns on change, texts on submit, sliders on release,
//! pickers on pick; never an Apply button, never a batch — and the config
//! watcher's echo drives every apply, so window writes and hand edits
//! remain one event stream. The view keeps its header and strip until the
//! nav column.
//!
//! The window's own state (the open page, the drafts buffer, the profile
//! draft, the keybind capture) lives on the shell, the libcosmic app's own
//! shape; this entity holds the Kit's stateful halves — the text inputs,
//! sliders, and pickers, built once at open — and renders the open page
//! from the shell's live state each frame. Their pages ride
//! [`SettingsPage::ALL`] in the strip.

use std::rc::Rc;

use dropterm::core::config::{
    DropTermConfig, MAX_HEIGHT_PERCENT, MAX_WIDTH_PERCENT, MIN_HEIGHT_PERCENT, MIN_WIDTH_PERCENT,
};
use dropterm::core::profile::Profile;
use dropterm::core::settings::{
    self, BACKGROUND_IMAGE_MODE_OPTIONS, BlurDecision, ConfigKey, EDGE_OPTIONS, FONT_SIZE_MAX,
    FONT_SIZE_MIN, H_ALIGN_OPTIONS, INPUT_MODE_OPTIONS, KEYBOARD_MODE_OPTIONS, LAYER_OPTIONS,
    NAV_GROUPS, NEW_TAB_CWD_OPTIONS, ProfileField, SearchRow, SettingsBuffer, SettingsPage,
    THEME_PREFERENCE_OPTIONS, TextField, blur_decision, command_search_rows, drawer_description,
    dropdown_selected, page_sections, page_title, profile_scheme_selected, row_matches,
    search_filter, search_rows, shell_dropdown_options, shell_dropdown_selected, shell_label,
    toggle_write,
};
use gpui::prelude::*;
use gpui::{
    App, Context, Entity, InteractiveElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Window,
};
use gpui_component::ActiveTheme as _;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputState, TextareaState};
use gpui_component::select::{Select, SelectEvent, SelectState};
use gpui_component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_component::spinner::Spinner;
use gpui_component::switch::Switch;
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex, v_flex};

use crate::app_shell::Shell;
use crate::pickers::{self, FontPickerHandle, SchemePickerHandle};

mod controls;
mod keybindings_page;
mod plugins_page;
mod profiles_page;
mod section_pages;

use controls::{reseed, shell_picker_seed};
use profiles_page::form_font_seed;

#[cfg(test)]
use controls::toggle_state;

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
    /// The font picker.
    FontPicker,
    /// A scheme picker — the dark or light global control.
    SchemePicker,
    /// The shell picker: `/etc/shells` rows plus the custom-entry
    /// text input, one control (the libcosmic `shell_control`'s
    /// shape).
    ShellPicker,
}

/// The closed-list keys the window builds a `SelectState` for, in build
/// order — the one list `build_dropdowns` draws from, pinned against
/// `control_kind`'s Dropdown arm by test: a key the arm classifies but this
/// list omits renders its row as a bare placeholder.
const DROPDOWN_KEYS: &[ConfigKey] = &[
    ConfigKey::HAlign,
    ConfigKey::Edge,
    ConfigKey::NewTabCwd,
    ConfigKey::Layer,
    ConfigKey::KeyboardMode,
    ConfigKey::ThemePreference,
    ConfigKey::InputMode,
    // The background fit: the three-option table.
    ConfigKey::BackgroundImageMode,
];

/// The control a section-hosted key renders. Every key a `Section`
/// lists resolves — pinned against `page_sections`'s partition below.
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
        // The background path's row: the `default_cwd` text shape.
        | ConfigKey::BackgroundImage => ControlKind::Text,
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

/// The global-summon snapshot: the environment, the custom map's own-stem
/// toggle chords in their display form, and whether the writer's own marker
/// entry is present (the Global row's revert affordance), loaded once at
/// cold startup. The Global row reads it, the wizard's boot decision reads
/// it, and the writer module's commits refresh it.
// The summon key's road is a Linux-session shape.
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

/// Which of the Settings open's two background reads are still in
/// flight. A slot means a read is running, not that Settings is open,
/// so a read that outlives a close lands and clears its slot, and the
/// next open starts no second read beside it. The header carries the
/// loading mark while either stands.
#[derive(Clone, Copy, Default)]
pub(crate) struct SettingsReads {
    pub(crate) fonts: bool,
    pub(crate) shells: bool,
}

impl SettingsReads {
    /// Whether one of the open's reads is still in flight.
    pub(crate) fn loading(self) -> bool {
        self.fonts || self.shells
    }
}

/// The drawer's shell-owned state (the libcosmic app's own shape):
/// the open flag, the open page, the display-only drafts buffer
/// (core's), and the guard that keeps an echo's programmatic input
/// refresh from counting as typing.
/// Capture id for the macOS/Windows Global summon-hotkey row in
/// Settings -> Keybindings. Uses the `"global/"` prefix so it can never
/// collide with built-in action ids, `"script/..."`, or `"panel/..."`.
pub(crate) const SUMMON_HOTKEY_CAPTURE_ID: &str = "global/summon_hotkey";

pub(crate) struct SettingsState {
    pub(crate) open: bool,
    pub(crate) page: SettingsPage,
    pub(crate) buffer: SettingsBuffer,
    pub(crate) refreshing: bool,
    /// Fields awaiting a blur-revert: an invalid blur'd edit's stored text.
    /// The input subscriber has no `Window`, so the reseed rides the render
    /// path's echo pass — the one place that already reseeds Kit states.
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
    /// The font families the last scan to land listed
    /// (`font_list::load_monospace_families`, run off the UI thread
    /// from the view's build). The global page's picker and the
    /// profile form's family dropdown are both seeded from it, and a
    /// form pick resolves its row against it, so a click never reads
    /// a list the dropdown did not show. Empty until the first scan
    /// lands.
    pub(crate) font_families: Vec<String>,
    /// The open's reads still in flight ([`SettingsReads`]).
    pub(crate) reads: SettingsReads,
    /// Bumped on every list a read lands: the view's cue to re-seed
    /// the selects a landed list feeds, the config echo's own shape.
    pub(crate) lists_epoch: u64,
    /// The Keybindings page's search (display-only; the page
    /// re-filters its rows), the armed capture's row id, and the
    /// standing conflict (the arming row and the holder). Owned ids:
    /// a script-command row's id (`script/<name>`) is runtime state.
    pub(crate) keybind_search: String,
    pub(crate) keybind_capture: Option<String>,
    pub(crate) keybind_conflict: Option<(String, String)>,
    /// Inline refusal message while the Global summon-hotkey chip is armed.
    pub(crate) summon_hotkey_error: Option<String>,
    /// The sidebar's search query and the two pages its selection rule
    /// needs: the page open when the query started (`search_origin`) and
    /// the page the user chose while searching (`search_picked`). Display
    /// only — never written, never persisted — and dropped with the window.
    pub(crate) search: String,
    pub(crate) search_origin: SettingsPage,
    pub(crate) search_picked: Option<SettingsPage>,
    /// The page list's shape at the popup's current width: the shell writes
    /// it every frame from `nav_mode`, and the view lays the column or the
    /// header's dropdown by it.
    pub(crate) nav: dropterm::core::popup::NavMode,
    /// The global-summon snapshot: loaded at cold startup, read-only here —
    /// the writer module's commits are the one future refresher.
    // The summon key's road is a Linux-session shape.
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
            reads: SettingsReads::default(),
            lists_epoch: 0,
            keybind_search: String::new(),
            keybind_capture: None,
            keybind_conflict: None,
            summon_hotkey_error: None,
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
/// settings).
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

/// The drawer's Kit halves: the stateful controls, built once per open from
/// the live config, seeded on the file's values (drafts are empty at open —
/// the buffer's reopen-fresh rule). The page's class word: the addressable
/// tree's `settings-page.<word>` — one word per page, kebab-case.
fn page_word(page: dropterm::core::settings::SettingsPage) -> &'static str {
    use dropterm::core::settings::SettingsPage;
    match page {
        SettingsPage::Appearance => "appearance",
        SettingsPage::Window => "window",
        SettingsPage::Tabs => "tabs",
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
    /// The lists epoch the selects were last seeded from, the echo
    /// pass's shape: a change triggers the lists pass in render, and
    /// a view built behind the epoch re-seeds once at its first
    /// render.
    seen_lists_epoch: u64,
    /// The Keybindings page's search box.
    keybind_search: Entity<InputState>,
    /// The sidebar's search box — the nav's header slot's input, its text
    /// riding the shell's display-only query state.
    search_input: Entity<InputState>,
    /// The profile form's inputs, with the draft identity they were
    /// built for (mode/index hash and env-row count).
    form: (FormIdentity, Option<FormInputs>),
    /// The default-profile picker.
    default_picker: Entity<SelectState<Vec<SharedString>>>,
    /// The Plugins page's text editors (string and number rows), keyed
    /// `(plugin id, row key)` — built lazily per row on first render,
    /// seeded from the row source.
    plugin_text_inputs: Vec<((String, String), Entity<InputState>)>,
    /// The Plugins page's JSON editors (array and object rows), the
    /// same keying.
    plugin_json_inputs: Vec<((String, String), Entity<TextareaState>)>,
    _default_subscription: gpui::Subscription,
    /// The narrow layout's page dropdown: one `Select` over the page
    /// titles, shown in the header below the column's width.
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
    /// Build every Kit state against the shell's live config. The
    /// event subscriptions route to the shell's funnels (the buffer,
    /// the write path) — the drawer never applies anything itself,
    /// the echo drives every apply.
    ///
    /// The build reads the shell's ledger and nothing slower: the
    /// font scan and the shell list read are started beside it, off
    /// the UI thread, and reach the selects they feed through
    /// [`Self::refresh_from_lists`] when they land. A picker built
    /// before its list lands opens on the last one that did.
    pub(crate) fn new(shell: Entity<Shell>, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let config = shell.read(cx).config.clone();
        let families = shell.read(cx).settings.font_families.clone();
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
        // The sidebar search box: a keystroke updates the shell's
        // display-only query — nothing here writes, and the window's close
        // drops the state.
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
                seen_lists_epoch: 0,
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

    /// The narrow layout's page dropdown: every page in order, the open
    /// page selected. Its confirm is wired where the view is built, since
    /// the handler is the view's.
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
}

impl SettingsWindow {
    /// The standing palette: the scheme's words the declarations resolve
    /// through, the band's own source — built per render beside the
    /// resolves.
    fn style_palette(&self, cx: &App) -> crate::band::ScriptPalette {
        let shell = self.shell.read(cx);
        let colors = crate::app_shell::resolve_theme(&shell.config, &shell.user_schemes).colors;
        crate::band::ScriptPalette::from_scheme(&colors)
    }
}

impl SettingsWindow {
    /// The echo-refresh pass: after a config reload (a write's echo
    /// or a hand edit), re-seed every Kit state that has no draft
    /// buffered for it — the drawer's un-drafted controls always
    /// read the file, exactly the per-frame re-render the libcosmic
    /// drawer's stateless controls get by construction.
    fn refresh_from_echo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The blur-revert pass: the subscriber has no `Window`, so an
        // invalid blur'd edit's stored text rides this pass — the same
        // guarded reseed the echo uses.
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

impl SettingsWindow {
    /// The lists pass: when a read has landed since the view last
    /// looked (the open's font scan, the shell list), re-seed every
    /// select a landed list feeds from the shell's ledger. A select
    /// built while its read was in flight opened on the last list
    /// that landed, and this is where the new rows reach it.
    fn refresh_from_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let epoch = self.shell.read(cx).settings.lists_epoch;
        if epoch == self.seen_lists_epoch {
            return;
        }
        self.seen_lists_epoch = epoch;
        let (families, stored, draft_font) = {
            let shell = self.shell.read(cx);
            (
                shell.settings.font_families.clone(),
                shell.config.font_name.clone(),
                shell
                    .settings
                    .profile_draft
                    .as_ref()
                    .and_then(|draft| draft.font_name.clone()),
            )
        };
        // The stored family is always among the picker's rows (the
        // planner's leading row covers a family the list lacks), so
        // the re-seed carries the selection by value.
        self.font_picker.state.update(cx, |state, cx| {
            state.set_items(pickers::font_delegate(&families, &stored), window, cx);
        });
        let (labels, row) = shell_picker_seed(&self.shell.read(cx).config);
        reseed(&self.shell_control.picker, labels, row, window, cx);
        if let Some(form) = &self.form.1 {
            let (labels, row) = form_font_seed(&families, draft_font.as_deref());
            reseed(&form.font, labels, Some(row), window, cx);
        }
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh_from_echo(window, cx);
        self.refresh_from_lists(window, cx);
        let shell = self.shell.clone();
        let page = self.shell.read(cx).settings.page;
        // The sidebar search: while a query stands, the searchable rows
        // build from the live config (a description can carry live state)
        // and the filter decides both the nav's pages and the pane's page.
        // An empty query skips the build — the unfiltered window renders
        // from the nav's single source alone.
        let search = self.shell.read(cx).settings.search.clone();
        let search_rows_all = if search.is_empty() {
            Vec::new()
        } else {
            self.build_search_rows(cx)
        };
        let filter = (!search.is_empty()).then(|| search_filter(&search_rows_all, &search, page));
        let shown_page = filter.as_ref().map_or(page, |filter| filter.show);
        // The nav column (the Obsidian shape): two headers with their pages
        // in `NAV_GROUPS` order, the open page marked with the accent band
        // — the tab strip's idiom, hand-composed because the Kit's
        // `Sidebar` family takes its active colors from `sidebar_accent`
        // tokens the scheme generator does not produce. A click swaps the
        // page and writes nothing: navigation, never a write path. Below
        // the column's width the column is gone and the header carries the
        // page dropdown: its items follow the filter under a query, and the
        // open page is its selection, applied only when either moves.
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
        // The window root's rules: `settings` — the window's background and
        // color, unset leaving the theme's look.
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
        // The popup's root: the header over that row, absolute against the
        // shell's popup layer so it covers the terminal whole. The id and
        // the context keep the window's names: the Escape binding and the
        // per-open chord binding resolve by context.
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
                    // Escape peels one layer at a time. An armed keybind
                    // capture comes first, then an open profile draft
                    // cancels — the popup stands — then a non-empty query
                    // clears, the popup standing with it, and only with
                    // neither does Escape close, through the shell's one
                    // close.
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
            // One thing over the terminal: the popup covers the terminal
            // whole and stops the mouse, so nothing beneath it takes a
            // press, a drag, or the band's right-click menu, the way every
            // full-cover overlay does.
            .occlude()
            .min_w_0()
            .bg(root_paint(root.background.as_ref()).unwrap_or(cx.theme().background))
            .text_color(root_paint(root.color.as_ref()).unwrap_or(cx.theme().foreground))
            .child(self.header(self.shell.read(cx).settings.nav, cx))
            .child(row)
    }
}

/// The search rows without the Advanced section's when the platform
/// hides that section, so a match never leads to a row no page draws.
/// The rows leave by key, not by page: the General page also hosts the
/// Dropdown section, whose rows stay searchable on every platform.
fn retain_visible_search_rows(rows: &mut Vec<SearchRow>, show_advanced: bool) {
    if !show_advanced {
        let hidden = dropterm::core::settings::Section::Advanced.keys();
        rows.retain(|row| !row.key.is_some_and(|key| hidden.contains(&key)));
    }
}

impl SettingsWindow {
    fn build_search_rows(&self, cx: &Context<Self>) -> Vec<SearchRow> {
        let config = self.shell.read(cx).config.clone();
        let commands = self.shell.read(cx).script_commands.clone();
        let mut rows = search_rows(&config);
        retain_visible_search_rows(&mut rows, section_pages::show_advanced_section());
        rows.extend(command_search_rows(&commands));
        rows
    }
}

/// The narrow layout's dropdown items: every page's title in page order or,
/// under a query, only the pages with a match, as the column lists them.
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

    /// The font picker's state, for a test to read a landed list
    /// reaching the picker.
    #[cfg(test)]
    pub(crate) fn font_picker(&self) -> &FontPickerHandle {
        &self.font_picker
    }

    /// The profile form's family dropdown, and what it shows: `None`
    /// while no form stands.
    #[cfg(test)]
    pub(crate) fn form_font_select(&self) -> Option<Entity<SelectState<Vec<SharedString>>>> {
        self.form.1.as_ref().map(|form| form.font.clone())
    }

    #[cfg(test)]
    pub(crate) fn form_font_selected(&self, cx: &App) -> Option<SharedString> {
        self.form_font_select()?.read(cx).selected_value().cloned()
    }

    /// The narrow layout keeps its dropdown true: the items follow the
    /// filter under a query, the open page is the selection, and the state
    /// is rewritten only when either moves, by what was last applied, so an
    /// open popover is not reset every frame and a query nothing matches is
    /// not a rewrite a frame.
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

    /// The dropdown's confirm: the picked title names a page, and the page
    /// swap is the nav's own door, which writes nothing.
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

    /// The popup's header: a bar across the top, the title at its left and
    /// the close button at its right end, in the images panel header's
    /// shape. Below the column's width the title gives way to the search
    /// box and the page dropdown. The button closes through the shell's one
    /// close.
    fn header(&self, nav: dropterm::core::popup::NavMode, cx: &App) -> impl IntoElement {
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
            .when(self.shell.read(cx).settings.reads.loading(), |header| {
                header.child(Self::loading_mark(cx))
            })
            .child(
                gpui::div()
                    .debug_selector(|| "settings-popup-close".to_owned())
                    .flex_none()
                    .child(
                        Button::new("settings-popup-close-button")
                            .icon(IconName::Close)
                            .small()
                            .custom(crate::theme_gen::ghost_button_variant(cx))
                            .on_click(move |_, _, cx| {
                                target.update(cx, crate::app_shell::Shell::close_settings);
                            }),
                    ),
            )
    }

    /// The header's loading mark while one of the open's reads is in
    /// flight: the Kit's spinner and one word, in the header so it
    /// shows on every page. Under reduced motion the spinner stands
    /// still and the word still says it.
    fn loading_mark(cx: &App) -> impl IntoElement {
        h_flex()
            .flex_none()
            .gap_2()
            .items_center()
            .text_size(gpui::px(12.))
            .text_color(cx.theme().muted_foreground)
            .debug_selector(|| "settings-popup-loading".to_owned())
            .child(Spinner::new().small())
            .child("Loading…")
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

    /// The nav column: 240px of sidebar carrying the search box in its
    /// header slot, then the two headers and their pages, the open page
    /// marked with the accent band. Under a query only the pages with a
    /// match render, and a header with no visible page hides. Rows carry
    /// the test hooks `settings-nav-<slug>` and, on the open page,
    /// `settings-nav-active` (the mark sits inside the row's own bounds);
    /// the two headers carry `settings-nav-header-<group>`.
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

#[cfg(test)]
use keybindings_page::{PanelKeybindRow, panel_keybind_rows};

#[cfg(test)]
use plugins_page::{OFFER_TRUST_SENTENCE, OfferLine, PLUGINS_EMPTY_LEAD, offer_lines};

#[cfg(test)]
use section_pages::{
    GENERAL_PROJECT_URL, RAIL_EMPTY_LEAD, RAIL_HIDDEN_MARK, RAIL_NOT_LOADED_MARK, pinned_note,
    pinned_toggle, windows_pinned_note, windows_pinned_toggle,
};

#[cfg(test)]
mod tests;
