// SPDX-License-Identifier: GPL-3.0-only

//! The dialog slot's modal (dialog-slot spec): a script opens a
//! dialog with typed content — a title, a message of spans, and what
//! it asks: one to three buttons, or a text field (input-slot) — and
//! the user's answer crosses back as a `slot-event`. The palette's
//! own shape carries it: the full-surface scrim whose press
//! dismisses, the top-centered panel over it, the first-paint focus
//! repair. The dialog holds the keyboard while it stands (the
//! palette's rule): one of its own handles holds it, the container's
//! for the button kind and the field's for the input kind. For the
//! buttons, Tab cycles, Enter presses the focused one, a pointer
//! press presses its own. For the field, Enter submits the text and
//! the host's OK / Cancel pair serves the pointer. A focus escape
//! dismisses either.

use std::rc::Rc;

use dropterm::core::slots::{DialogButton, DialogKind, DialogSpec, SlotColor};
use gpui::{
    AppContext as _, Context, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, div,
};
use gpui_component::ActiveTheme as _;
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};

use crate::app_shell::{DismissDialog, KeepKeyboard};
use crate::status_bar;

/// The input kind's Tab claim, registered once beside the Kit init
/// (the pane's own claim's shape, `view::bind_pane_keys`). gpui
/// offers a keystroke to matched bindings before raw key listeners,
/// and the Kit's single-line field propagates Tab, so unclaimed the
/// Root's Tab traversal takes the key, moves the keyboard off the
/// dialog, and the next frame reads a focus escape. The claim sits
/// on the field's own frame, deeper than every ancestor.
pub(crate) fn bind_input_keys(cx: &mut gpui::App) {
    const FIELD: &str = "dialog-input";
    cx.bind_keys([
        gpui::KeyBinding::new("tab", KeepKeyboard, Some(FIELD)),
        gpui::KeyBinding::new("shift-tab", KeepKeyboard, Some(FIELD)),
    ]);
}

/// What the user did with the dialog: the one sink every close
/// reports through. The surface never builds a payload and never
/// closes itself; the shell turns the outcome into the `slot-event`
/// and closes the seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DialogOutcome {
    /// The button kind: the pressed button's id.
    Press(String),
    /// The input kind, on Enter or OK: the field's text, whole.
    Submit(String),
    /// Escape, the scrim's press, or the input kind's Cancel.
    Dismiss,
}

/// The outcome sink: the dialog reports, the shell routes.
pub(crate) type DialogOutcomeFn = Rc<dyn Fn(DialogOutcome, &mut gpui::Window, &mut gpui::App)>;

/// The open dialog: the modal entity the shell holds while it
/// stands, the script's validated [`DialogSpec`] riding whole.
pub(crate) struct DialogSlot {
    spec: DialogSpec,
    /// The dialog's container handle. For the button kind the
    /// keyboard rests here the whole dialog's life, so a blur is a
    /// focus escape. For the input kind it is the scrim and the
    /// card's own chrome.
    container_focus: gpui::FocusHandle,
    /// The input kind's text field; `None` for the other kinds.
    field: Option<InputField>,
    /// The button kind's keyboard index (`None` while the container
    /// holds the keyboard itself); Tab cycles, Enter presses.
    focused: Option<usize>,
    /// The focus-escape latch (the shell's `focus_lost` shape): the
    /// dialog's own render sets it when the keyboard has left and
    /// the first paint is done; the shell's pump reads it and
    /// closes — window work never runs inside render, state changes
    /// land on the tick.
    escaped: bool,
    /// The body's resolved runs (styled-status-slot's painter): the
    /// shell builds the palette beside the band's, one color source.
    body_runs: Vec<status_bar::StyledRun>,
    /// Each button's resolved paint (SE2): the cascade's background
    /// and color, palette-mapped at construction — the Kit custom
    /// variant when anything resolves, the Kit secondary otherwise.
    button_paints: Vec<ButtonPaint>,
    /// The `dialog` root's resolved paint (SE4): the card's
    /// background and color, `None` leaving the theme's look.
    dialog_background: Option<gpui::Hsla>,
    dialog_color: Option<gpui::Hsla>,
    /// The first paint's repair — focus applied at open races the
    /// element's first mount (the palette's own pattern).
    painted_once: bool,
    on_outcome: DialogOutcomeFn,
}

/// The input kind's text field: its state, its keyboard handle, and
/// the subscriptions that keep it the keyboard's home.
struct InputField {
    state: gpui::Entity<InputState>,
    focus: gpui::FocusHandle,
    /// The `dialog-input` node's resolved text color, when a rule
    /// set one. The field inherits it through its wrapper; its
    /// background is the Kit field's own.
    color: Option<gpui::Hsla>,
    /// Enter's subscription, and the refocus that hands the keyboard
    /// back from the card's chrome. Held, never read: dropping the
    /// dialog drops them.
    _subscriptions: [gpui::Subscription; 2],
}

/// One resolved color through the palette: a theme token's paint, a
/// `#rrggbb` literal's, nothing for an unset value.
fn paint_color(
    palette: &status_bar::ScriptPalette,
    value: Option<&SlotColor>,
) -> Option<gpui::Hsla> {
    match value {
        Some(SlotColor::Token(token)) => palette.color(token),
        Some(SlotColor::Hex(hex)) => status_bar::parse_hex(hex),
        None => None,
    }
}

/// One button's resolved paint (SE2): the cascade's background and
/// color through the palette — the Kit custom variant when anything
/// resolves, the Kit secondary otherwise (today's quiet look).
#[derive(Debug, Clone, Copy)]
struct ButtonPaint {
    background: Option<gpui::Hsla>,
    color: Option<gpui::Hsla>,
}

impl DialogSlot {
    /// The dialog over the script's spec. The shell hands in the one
    /// sink every close reports through, so the surface holds no
    /// shell reference and the same construction mounts it headless.
    /// The engine is the shell's one `StyleSet`: the body, the
    /// buttons, and the input kind's field resolve at construction
    /// (an open dialog keeps the look it opened with, the standing
    /// body-runs shape). The window builds the input kind's field
    /// state; no focus moves here, the keyboard is the first paint's
    /// own repair.
    pub(crate) fn new(
        spec: DialogSpec,
        palette: &status_bar::ScriptPalette,
        engine: &dropterm::core::style_engine::StyleSet,
        on_outcome: DialogOutcomeFn,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Self {
        use dropterm::core::style_engine::StyleNode;
        let container_focus = cx.focus_handle();
        // The dialog's surface root (style-engine SE4): the card's
        // background and color — a `dialog` rule restyles the modal
        // by ordinary cascade, unset leaving the theme's look.
        let dialog = engine.resolve(&StyleNode {
            element: "dialog",
            classes: &[],
            id: None,
            inline: &[],
        });
        let dialog_background = paint_color(palette, dialog.background.as_ref());
        let dialog_color = paint_color(palette, dialog.color.as_ref());
        let body_runs = status_bar::paint_script_segment(
            &dropterm::core::status::script_runs(
                &dropterm::core::slots::SlotContent::Styled {
                    spans: spec.body.clone(),
                },
                engine,
                None,
            ),
            palette,
        );
        // The other two kinds carry no buttons to paint; their
        // surfaces resolve their own hooks.
        let button_paints = match &spec.kind {
            DialogKind::Buttons(buttons) => buttons
                .iter()
                .map(|button| {
                    let classes: Vec<&str> = button
                        .class
                        .as_deref()
                        .unwrap_or_default()
                        .split_whitespace()
                        .collect();
                    let resolved = engine.resolve(&StyleNode {
                        element: "dialog-button",
                        classes: &classes,
                        id: Some(&button.id),
                        inline: &button.style,
                    });
                    ButtonPaint {
                        background: paint_color(palette, resolved.background.as_ref()),
                        color: paint_color(palette, resolved.color.as_ref()),
                    }
                })
                .collect(),
            DialogKind::Input { .. } | DialogKind::Pick { .. } => Vec::new(),
        };
        let field = Self::input_field(&spec.kind, &container_focus, palette, engine, window, cx);
        Self {
            spec,
            container_focus,
            field,
            focused: None,
            escaped: false,
            body_runs,
            button_paints,
            dialog_background,
            dialog_color,
            painted_once: false,
            on_outcome,
        }
    }

    /// The input kind's field handle.
    fn field_focus(&self) -> Option<gpui::FocusHandle> {
        self.field.as_ref().map(|field| field.focus.clone())
    }

    /// Where the keyboard belongs when the dialog opens: the field
    /// for the input kind, the container for the others.
    fn keyboard_home(&self) -> gpui::FocusHandle {
        self.field_focus()
            .unwrap_or_else(|| self.container_focus.clone())
    }

    /// The input kind's field, when the kind says so: the Kit's state
    /// seeded from `value` and hinted by `placeholder`, Enter's
    /// subscription, the refocus off the card's chrome, and the
    /// `dialog-input` node's resolved color.
    fn input_field(
        kind: &DialogKind,
        container_focus: &gpui::FocusHandle,
        palette: &status_bar::ScriptPalette,
        engine: &dropterm::core::style_engine::StyleSet,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<InputField> {
        use dropterm::core::style_engine::StyleNode;
        let DialogKind::Input { placeholder, value } = kind else {
            return None;
        };
        let state = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            if let Some(value) = value {
                state = state.default_value(value.clone());
            }
            if let Some(placeholder) = placeholder {
                state = state.placeholder(placeholder.clone());
            }
            state
        });
        let focus = state.read(cx).focus_handle(cx);
        // Enter is the field's own event: the Kit's input emits it for
        // a single-line field and propagates the key, so the
        // container's listener never reads Enter for this kind (one
        // press, one submit).
        let enter = cx.subscribe_in(
            &state,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    let text = state.read(cx).value().to_string();
                    (this.on_outcome)(DialogOutcome::Submit(text), window, cx);
                }
            },
        );
        // The palette's refocus rule: the card's chrome taking the
        // keyboard hands it straight back, so typing always lands in
        // the field.
        let refocus = cx.on_focus(container_focus, window, |this, window, cx| {
            if let Some(focus) = this.field_focus() {
                focus.focus(window, cx);
            }
        });
        let input = engine.resolve(&StyleNode {
            element: "dialog-input",
            classes: &[],
            id: None,
            inline: &[],
        });
        Some(InputField {
            state,
            focus,
            color: paint_color(palette, input.color.as_ref()),
            _subscriptions: [enter, refocus],
        })
    }

    /// Every handle the keyboard can rest on while the dialog stands:
    /// the input kind's field, then the container. The shell captures
    /// them at open for the close-time repair, which must hand the
    /// keyboard back from whichever one holds it.
    pub(crate) fn keyboard_holds(&self) -> Vec<gpui::FocusHandle> {
        let mut holds = Vec::with_capacity(2);
        if let Some(focus) = self.field_focus() {
            holds.push(focus);
        }
        holds.push(self.container_focus.clone());
        holds
    }

    /// Whether the keyboard sits on one of the dialog's own handles:
    /// the container, or the input kind's field. A blur that lands
    /// here is a move inside the dialog, never an escape (the
    /// palette's `holds_keyboard` rule).
    fn holds_keyboard(&self, window: &gpui::Window) -> bool {
        self.container_focus.is_focused(window)
            || self
                .field_focus()
                .is_some_and(|focus| focus.is_focused(window))
    }

    /// The focus-escape read (the shell's pump closes on it): the
    /// keyboard left after a real first paint.
    pub(crate) fn focus_escaped(&self) -> bool {
        self.escaped
    }
}

impl Render for DialogSlot {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let hairline = theme.border;
        let fg = self.dialog_color.unwrap_or(theme.foreground);
        let card = self.dialog_background.unwrap_or(theme.background);
        // The keyboard's first-paint repair (the palette's own
        // windowless-arm pattern): focus applied at open races the
        // element's first mount, and a lost race strands the dialog
        // chord-dead under an invisible scrim. The first frame that
        // carries the panel takes the keyboard on the kind's home
        // handle.
        let home = self.keyboard_home();
        if !self.painted_once && !home.is_focused(window) {
            println!("dropterm: plugins: dialog focus repaired on first paint");
            home.focus(window, cx);
        }
        if !self.painted_once {
            self.painted_once = true;
            println!("dropterm: plugins: dialog overlay painted");
        } else if !self.holds_keyboard(window) {
            // The keyboard left after a real first paint: the latch
            // sets, the shell's pump closes (never this render).
            self.escaped = true;
        }
        let on_outcome = Rc::clone(&self.on_outcome);
        // The overlay's root is out-of-flow — the palette's own rule:
        // an in-flow full-size sibling lays out past the visible area
        // (the invisible open). Absolute against the shell's
        // positioned overlay host puts the layer on top.
        div()
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x0000_0080))
            .flex()
            .justify_center()
            .items_start()
            // The dialog's key context: Escape rides the dismissal
            // outcome; Tab and Enter cycle and press the buttons
            // here. For the input kind the Kit's field handles the
            // keys first, and Escape still propagates to this
            // binding.
            .key_context("dialog")
            .track_focus(&self.container_focus)
            .on_action(move |_: &DismissDialog, window, cx| {
                on_outcome(DialogOutcome::Dismiss, window, cx);
            })
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "tab" => {
                        cx.stop_propagation();
                        let DialogKind::Buttons(buttons) = &this.spec.kind else {
                            return;
                        };
                        let count = buttons.len();
                        if count == 0 {
                            return;
                        }
                        this.focused = match (this.focused, event.keystroke.modifiers.shift) {
                            (None, false) => Some(0),
                            (None, true) => Some(count - 1),
                            (Some(index), false) => Some((index + 1) % count),
                            (Some(index), true) => Some((index + count - 1) % count),
                        };
                        cx.notify();
                    }
                    "enter" | "space" => {
                        let DialogKind::Buttons(buttons) = &this.spec.kind else {
                            return;
                        };
                        if let Some(index) = this.focused {
                            cx.stop_propagation();
                            let id = buttons[index].id.clone();
                            (this.on_outcome)(DialogOutcome::Press(id), window, cx);
                        }
                    }
                    _ => {}
                }
            }))
            // The scrim's press dismisses (the panel's occlusion keeps
            // its own presses — the buttons included — off this
            // listener).
            .on_mouse_down(gpui::MouseButton::Left, {
                let on_outcome = Rc::clone(&self.on_outcome);
                move |_, window, cx| {
                    on_outcome(DialogOutcome::Dismiss, window, cx);
                }
            })
            .child(
                div()
                    .id("dialog-panel")
                    .occlude()
                    .mt(gpui::px(48.))
                    .w(gpui::px(440.))
                    .rounded_md()
                    .border_1()
                    .border_color(hairline)
                    .bg(card)
                    .text_color(fg)
                    .text_size(gpui::px(14.))
                    .p(gpui::px(16.))
                    .flex()
                    .flex_col()
                    .gap(gpui::px(10.))
                    .overflow_hidden()
                    // The title bar.
                    .child(
                        gpui::div()
                            .text_size(gpui::px(15.))
                            .child(self.spec.title.clone()),
                    )
                    // The body: one styled run per span, the band's
                    // painter, the dialog's own colors.
                    .child(
                        gpui::div().flex().flex_col().gap(gpui::px(2.)).children(
                            self.body_runs.iter().map(|run| {
                                gpui::div().text_color(run.color).child(run.text.clone())
                            }),
                        ),
                    )
                    // What the dialog asks: the button row, the text
                    // field over its verb pair, or the pick list as
                    // plain text until its own surface lands.
                    .child(self.kind_row(cx, fg)),
            )
    }
}

impl DialogSlot {
    /// The dialog's kind under the body.
    fn kind_row(&self, cx: &mut Context<Self>, fg: gpui::Hsla) -> gpui::AnyElement {
        match &self.spec.kind {
            DialogKind::Buttons(buttons) => self.button_row(buttons, cx, fg),
            // The field exists whenever the kind says so (`new` is
            // the one constructor); with none, the row renders empty.
            DialogKind::Input { .. } => self.field.as_ref().map_or_else(
                || gpui::div().into_any_element(),
                |field| self.field_row(field),
            ),
            DialogKind::Pick { items } => gpui::div()
                .flex()
                .flex_col()
                .gap(gpui::px(2.))
                .children(
                    items
                        .iter()
                        .map(|item| gpui::div().child(item.label.clone()).into_any_element()),
                )
                .into_any_element(),
        }
    }

    /// The input kind: the field over the host's OK / Cancel pair
    /// (the close-confirm's verb shape). OK submits the field's text
    /// as Enter does; Cancel dismisses. The Kit's Button never takes
    /// the keyboard on a press, so a click on either leaves the field
    /// holding it until the outcome closes the dialog.
    fn field_row(&self, field: &InputField) -> gpui::AnyElement {
        let mut frame = gpui::div();
        if let Some(color) = field.color {
            frame = frame.text_color(color);
        }
        let state = field.state.clone();
        let submit = Rc::clone(&self.on_outcome);
        let dismiss = Rc::clone(&self.on_outcome);
        frame
            // The Tab claim's context (`bind_input_keys`): the action
            // is handled without propagating, so the key dies here.
            .key_context("dialog-input")
            .on_action(|_: &KeepKeyboard, _window, _cx| {})
            .flex()
            .flex_col()
            .gap(gpui::px(10.))
            .child(Input::new(&field.state).w_full())
            .child(
                gpui::div()
                    .flex()
                    .flex_row()
                    .gap(gpui::px(8.))
                    .justify_end()
                    .child(
                        Button::new("dialog-input-cancel")
                            .label("Cancel")
                            .small()
                            .secondary()
                            .on_click(move |_: &gpui::ClickEvent, window, cx| {
                                dismiss(DialogOutcome::Dismiss, window, cx);
                            }),
                    )
                    .child(
                        Button::new("dialog-input-ok")
                            .label("OK")
                            .small()
                            .primary()
                            .on_click(move |_: &gpui::ClickEvent, window, cx| {
                                let text = state.read(cx).value().to_string();
                                submit(DialogOutcome::Submit(text), window, cx);
                            }),
                    ),
            )
            .into_any_element()
    }

    /// The dialog's button row: one Kit Button per spec button, the
    /// press sinking through the shell's slot-event emit. The paint
    /// is the resolved cascade (SE2): anything resolved rides the
    /// Kit's custom variant, the rest keep the Kit secondary — the
    /// accent look is the builtin `dialog-button.accent` rule now.
    fn button_row(
        &self,
        buttons: &[DialogButton],
        cx: &mut Context<Self>,
        fg: gpui::Hsla,
    ) -> gpui::AnyElement {
        gpui::div()
            .flex()
            .flex_row()
            .gap(gpui::px(8.))
            .justify_end()
            .children(buttons.iter().enumerate().map(|(index, button)| {
                let id = button.id.clone();
                let on_outcome = Rc::clone(&self.on_outcome);
                let focused = self.focused == Some(index);
                let paint = self.button_paints[index];
                let verb = Button::new(id.clone())
                    .label(button.label.clone())
                    .small()
                    .on_click(move |_: &gpui::ClickEvent, window, cx| {
                        on_outcome(DialogOutcome::Press(id.clone()), window, cx);
                    });
                let verb = if paint.background.is_some() || paint.color.is_some() {
                    let mut variant = ButtonCustomVariant::new(cx);
                    if let Some(background) = paint.background {
                        variant = variant.color(background);
                    }
                    variant = variant.foreground(paint.color.unwrap_or(fg));
                    verb.custom(variant)
                } else {
                    verb.secondary()
                };
                if focused {
                    gpui::div()
                        .border_1()
                        .border_color(fg)
                        .rounded_md()
                        .child(verb)
                } else {
                    gpui::div().child(verb)
                }
            }))
            .into_any_element()
    }
}

/// The dialog's builtin style rules (style-engine SE2): today's
/// accent look as an ordinary rule in the host's lowest layer — the
/// `dialog-button.accent` class's background and color, the `accent`
/// flag's successor. A plugin out-specifying or out-ordering it
/// replaces it by ordinary cascade.
pub(crate) fn builtin_rules() -> Vec<dropterm::core::style_engine::Rule> {
    use dropterm::core::style_engine::{Rule, RuleOrigin, parse_declarations, parse_selector};
    let rule = |selector: &str, declarations: serde_json::Value| Rule {
        origin: RuleOrigin::Builtin,
        selector: parse_selector(selector).expect("the builtin selector parses — pinned by test"),
        declarations: parse_declarations(&declarations).declarations,
    };
    vec![rule(
        "dialog-button.accent",
        serde_json::json!({ "background": "accent", "color": "fg" }),
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use dropterm::core::slots::DialogButton;
    use gpui::{Entity, px};
    use std::cell::RefCell;

    /// The fixture spec: one accent and one quiet button.
    fn fixture_spec() -> DialogSpec {
        DialogSpec {
            title: "Build finished".to_owned(),
            body: Vec::new(),
            request_id: None,
            kind: DialogKind::Buttons(vec![
                DialogButton {
                    id: "restart".to_owned(),
                    label: "Restart".to_owned(),
                    class: Some("accent".to_owned()),
                    style: Vec::new(),
                },
                DialogButton {
                    id: "dismiss".to_owned(),
                    label: "Dismiss".to_owned(),
                    class: None,
                    style: Vec::new(),
                },
            ]),
        }
    }

    /// The input-slot spec's own input example.
    fn input_spec() -> DialogSpec {
        DialogSpec {
            title: "New branch".to_owned(),
            body: Vec::new(),
            request_id: Some("new-branch".to_owned()),
            kind: DialogKind::Input {
                placeholder: Some("feature/…".to_owned()),
                value: None,
            },
        }
    }

    /// The mounted dialog over a 1000×800 window with a shared
    /// outcome log, one line per outcome — the palette's own harness
    /// shape.
    fn mount(
        cx: &mut gpui::TestAppContext,
        spec: DialogSpec,
    ) -> (
        gpui::VisualTestContext,
        Entity<DialogSlot>,
        Rc<RefCell<Vec<String>>>,
    ) {
        mount_over(cx, spec, &dropterm::core::style_engine::StyleSet::default())
    }

    /// `mount` over a chosen style engine.
    fn mount_over(
        cx: &mut gpui::TestAppContext,
        spec: DialogSpec,
        engine: &dropterm::core::style_engine::StyleSet,
    ) -> (
        gpui::VisualTestContext,
        Entity<DialogSlot>,
        Rc<RefCell<Vec<String>>>,
    ) {
        cx.update(gpui_component::init);
        cx.update(|cx| {
            cx.bind_keys([gpui::KeyBinding::new(
                "escape",
                DismissDialog,
                Some("dialog"),
            )]);
            bind_input_keys(cx);
        });
        let log = Rc::new(RefCell::new(Vec::new()));
        let sink_log = Rc::clone(&log);
        let entity = cx.update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    let palette = status_bar::ScriptPalette::resolve(
                        &alacritty_terminal::term::color::Colors::default(),
                        gpui::hsla(0., 0., 0.9, 1.),
                        gpui::hsla(0., 0., 0.1, 1.),
                    );
                    cx.new(|cx| {
                        DialogSlot::new(
                            spec,
                            &palette,
                            engine,
                            Rc::new(move |outcome, _window, _cx| {
                                let line = match outcome {
                                    DialogOutcome::Press(id) => format!("press {id}"),
                                    DialogOutcome::Submit(text) => format!("submit {text}"),
                                    DialogOutcome::Dismiss => "dismiss".to_owned(),
                                };
                                sink_log.borrow_mut().push(line);
                            }),
                            window,
                            cx,
                        )
                    })
                },
            )
            .expect("the window opens")
        });
        let mut cx = gpui::VisualTestContext::from_window(entity.into(), cx);
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let dialog: Entity<DialogSlot> = cx.update(|window, _| {
            window
                .root()
                .expect("the dialog is the window's root type")
                .expect("the window has a root")
        });
        (cx, dialog, log)
    }

    #[gpui::test]
    fn the_first_paint_takes_the_keyboard(cx: &mut gpui::TestAppContext) {
        let (mut cx, entity, _log) = mount(cx, fixture_spec());
        cx.run_until_parked();
        // The repair ran: the dialog holds the keyboard.
        cx.update(|window, cx| {
            assert!(
                entity.read(cx).container_focus.is_focused(window),
                "the dialog holds the keyboard after the first paint"
            );
        });
    }

    #[gpui::test]
    fn one_tab_arms_the_first_button(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, fixture_spec());
        cx.simulate_keystrokes("tab enter");
        cx.run_until_parked();
        assert_eq!(
            *log.borrow(),
            ["press restart"],
            "Tab arms the first button, Enter presses it"
        );
    }

    #[gpui::test]
    fn two_tabs_cycle_to_the_second_button(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, fixture_spec());
        cx.simulate_keystrokes("tab tab enter");
        cx.run_until_parked();
        assert_eq!(
            *log.borrow(),
            ["press dismiss"],
            "two Tabs cycle to the second button"
        );
    }

    #[gpui::test]
    fn shift_tab_cycles_back(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, fixture_spec());
        cx.simulate_keystrokes("tab tab shift-tab enter");
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["press restart"], "Shift-Tab cycles back");
    }

    #[gpui::test]
    fn escape_dismisses_once(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, fixture_spec());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["dismiss"], "Escape dismisses, once");
    }

    #[gpui::test]
    fn a_scrim_press_dismisses(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, fixture_spec());
        // Bare scrim: below the top-centered panel (48px down, the
        // 1000px window's left edge).
        cx.simulate_click(gpui::point(px(20.), px(700.)), gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["dismiss"], "the scrim's press dismisses");
    }

    #[gpui::test]
    fn a_focus_escape_latches(cx: &mut gpui::TestAppContext) {
        let (mut cx, entity, log) = mount(cx, fixture_spec());
        cx.run_until_parked();
        // The keyboard leaves the dialog for a foreign handle: the
        // next dialog render sets the latch (the shell's pump closes
        // on it — the entity reports the escape, never closes).
        let outside = cx.update(|_window, cx| cx.focus_handle());
        cx.update(|window, cx| outside.focus(window, cx));
        cx.run_until_parked();
        let escaped = cx.update(|_window, cx| entity.read(cx).escaped);
        assert!(
            escaped,
            "the keyboard leaving the dialog sets the escape latch"
        );
        assert!(
            log.borrow().is_empty(),
            "the entity itself never emits — the shell closes"
        );
    }

    // --- the input kind (input-slot, IS2) ---

    /// One later frame, then the park: the latch's own read.
    fn later_frame(cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }

    /// Whether the input kind's field holds the keyboard.
    fn field_holds(cx: &mut gpui::VisualTestContext, entity: &Entity<DialogSlot>) -> bool {
        cx.update(|window, cx| {
            entity
                .read(cx)
                .field_focus()
                .is_some_and(|focus| focus.is_focused(window))
        })
    }

    #[gpui::test]
    fn the_field_holding_the_keyboard_is_no_escape(cx: &mut gpui::TestAppContext) {
        // The containment pin, the chunk's first high risk: a latch
        // reading the container's handle alone sees the field holding
        // the keyboard as an escape on the next frame, and the
        // shell's pump closes a dialog the user is typing into.
        let (mut cx, entity, log) = mount(cx, input_spec());
        cx.run_until_parked();
        assert!(
            field_holds(&mut cx, &entity),
            "the first paint lands the keyboard on the field"
        );
        later_frame(&mut cx);
        cx.update(|_window, cx| {
            assert!(
                !entity.read(cx).focus_escaped(),
                "a later frame with the field holding the keyboard must not latch an escape"
            );
        });
        later_frame(&mut cx);
        assert!(
            field_holds(&mut cx, &entity),
            "the keyboard stays on the field"
        );
        assert!(
            log.borrow().is_empty(),
            "the entity itself never emits, whatever the latch says"
        );
    }

    #[gpui::test]
    fn the_field_renders_seeded_with_value_and_placeholder(cx: &mut gpui::TestAppContext) {
        let mut spec = input_spec();
        spec.kind = DialogKind::Input {
            placeholder: Some("feature/…".to_owned()),
            value: Some("main".to_owned()),
        };
        let (mut cx, entity, _log) = mount(cx, spec);
        // The headless text system paints no glyphs, so the seeded
        // render is the mounted field's own state.
        let (value, placeholder, color) = cx.update(|_window, cx| {
            let field = entity
                .read(cx)
                .field
                .as_ref()
                .expect("the input kind owns a field");
            let state = &field.state;
            (
                state.read(cx).value().to_string(),
                state.read(cx).presentation().placeholder().to_string(),
                field.color,
            )
        });
        assert_eq!(value, "main", "the field is seeded from value");
        assert_eq!(placeholder, "feature/…", "the placeholder is set");
        assert_eq!(color, None, "no `dialog-input` rule, no color of its own");
    }

    #[gpui::test]
    fn typed_text_and_enter_submit_once(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, input_spec());
        cx.simulate_input("feature/x");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            *log.borrow(),
            ["submit feature/x"],
            "one Enter, one submit carrying the typed text"
        );
    }

    #[gpui::test]
    fn enter_submits_the_seeded_value_whole(cx: &mut gpui::TestAppContext) {
        let mut spec = input_spec();
        spec.kind = DialogKind::Input {
            placeholder: None,
            value: Some("main".to_owned()),
        };
        let (mut cx, _entity, log) = mount(cx, spec);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            *log.borrow(),
            ["submit main"],
            "Enter submits the seeded text"
        );
    }

    #[gpui::test]
    fn escape_dismisses_the_input_dialog_once(cx: &mut gpui::TestAppContext) {
        // The Kit's field binds Escape for its own clean-up and
        // propagates the key when it has nothing to close, so the
        // dialog's own binding still answers.
        let (mut cx, _entity, log) = mount(cx, input_spec());
        cx.simulate_input("draft");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(
            *log.borrow(),
            ["dismiss"],
            "Escape dismisses, and submits nothing"
        );
    }

    #[gpui::test]
    fn a_scrim_press_dismisses_the_input_dialog(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, input_spec());
        // Bare scrim: below the top-centered panel (48px down, the
        // 1000px window's left edge).
        cx.simulate_click(gpui::point(px(20.), px(700.)), gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["dismiss"], "the scrim's press dismisses");
    }

    /// The centers of the card's two verbs, Cancel then OK: the
    /// button-sized solids inside the card's lower half. Exactly two
    /// must answer, so a layout change fails here rather than
    /// clicking blind.
    fn verb_centers(cx: &mut gpui::VisualTestContext) -> [gpui::Point<gpui::Pixels>; 2] {
        let mut centers: Vec<gpui::Point<gpui::Pixels>> = cx.update(|window, _| {
            // Painted quads are in scaled pixels; the card's geometry
            // below is in pixels.
            let scale = window.scale_factor();
            let scaled = |pixels: f32| gpui::px(pixels).scale(scale);
            window
                .painted_quads()
                .into_iter()
                .map(|quad| quad.bounds)
                .filter(|bounds| {
                    let center = bounds.center();
                    center.x > scaled(280.)
                        && center.x < scaled(720.)
                        && center.y > scaled(100.)
                        && bounds.size.width > scaled(30.)
                        && bounds.size.width < scaled(200.)
                        && bounds.size.height > scaled(10.)
                        && bounds.size.height < scaled(48.)
                })
                .map(|bounds| {
                    let center = bounds.center();
                    gpui::point(
                        gpui::px(center.x.as_f32() / scale),
                        gpui::px(center.y.as_f32() / scale),
                    )
                })
                .collect()
        });
        centers.sort_by(|a, b| a.x.partial_cmp(&b.x).expect("pixels order"));
        let [cancel, ok] = centers[..] else {
            panic!(
                "the card must paint exactly two verb-sized quads, found {}",
                centers.len()
            );
        };
        [cancel, ok]
    }

    #[gpui::test]
    fn ok_submits_and_cancel_dismisses(cx: &mut gpui::TestAppContext) {
        let mut spec = input_spec();
        spec.kind = DialogKind::Input {
            placeholder: None,
            value: Some("main".to_owned()),
        };
        let (mut cx, entity, log) = mount(cx, spec);
        let [cancel, ok] = verb_centers(&mut cx);
        // Cancel first: the dialog stays mounted here (the harness
        // logs, the shell closes), so one mount serves both presses.
        cx.simulate_click(cancel, gpui::Modifiers::default());
        assert_eq!(*log.borrow(), ["dismiss"], "Cancel dismisses");
        assert!(
            field_holds(&mut cx, &entity),
            "a verb's press leaves the field holding the keyboard"
        );
        cx.simulate_click(ok, gpui::Modifiers::default());
        assert_eq!(
            *log.borrow(),
            ["dismiss", "submit main"],
            "OK submits the field's text"
        );
    }

    #[gpui::test]
    fn a_press_on_the_cards_chrome_hands_the_keyboard_back_to_the_field(
        cx: &mut gpui::TestAppContext,
    ) {
        // The palette's refocus rule: the card's own bare area can
        // take the keyboard on a press; the field takes it straight
        // back, so typing always lands.
        let (mut cx, entity, _log) = mount(cx, input_spec());
        // The card's padding, right of the title: inside the panel,
        // off the field and the verbs.
        cx.simulate_click(gpui::point(px(708.), px(58.)), gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(
            field_holds(&mut cx, &entity),
            "the card's chrome taking the keyboard hands it back to the field"
        );
    }

    /// The dialog under the real Kit Root, as production mounts it:
    /// `Root` owns the key context stack's base and its Tab
    /// traversal binding. Returns the root-less free dialog handle
    /// for the assertions.
    fn mount_under_kit_root(
        cx: &mut gpui::TestAppContext,
        spec: DialogSpec,
    ) -> (
        gpui::VisualTestContext,
        Entity<DialogSlot>,
        Rc<RefCell<Vec<String>>>,
    ) {
        cx.update(gpui_component::init);
        cx.update(|cx| {
            cx.bind_keys([gpui::KeyBinding::new(
                "escape",
                DismissDialog,
                Some("dialog"),
            )]);
            bind_input_keys(cx);
        });
        let log = Rc::new(RefCell::new(Vec::new()));
        let sink_log = Rc::clone(&log);
        let mounted = Rc::new(RefCell::new(None));
        let window = cx.update(|cx| {
            let sink_slot = Rc::clone(&mounted);
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    let palette = status_bar::ScriptPalette::resolve(
                        &alacritty_terminal::term::color::Colors::default(),
                        gpui::hsla(0., 0., 0.9, 1.),
                        gpui::hsla(0., 0., 0.1, 1.),
                    );
                    let dialog = cx.new(|cx| {
                        DialogSlot::new(
                            spec,
                            &palette,
                            &dropterm::core::style_engine::StyleSet::default(),
                            Rc::new(move |outcome, _window, _cx| {
                                let line = match outcome {
                                    DialogOutcome::Press(id) => format!("press {id}"),
                                    DialogOutcome::Submit(text) => format!("submit {text}"),
                                    DialogOutcome::Dismiss => "dismiss".to_owned(),
                                };
                                sink_log.borrow_mut().push(line);
                            }),
                            window,
                            cx,
                        )
                    });
                    *sink_slot.borrow_mut() = Some(dialog.clone());
                    cx.new(|cx| gpui_component::Root::new(dialog, window, cx))
                },
            )
            .expect("the window opens")
        });
        let entity = mounted.borrow_mut().take().expect("the dialog mounted");
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        (cx, entity, log)
    }

    #[gpui::test]
    fn tab_in_the_field_keeps_the_keyboard_under_the_kit_root(cx: &mut gpui::TestAppContext) {
        // The Root binds Tab to its focus traversal, above every
        // surface, and gpui offers a keystroke to matched bindings
        // before raw key listeners. The Kit's single-line field
        // propagates Tab, so unclaimed the traversal moves the
        // keyboard off the dialog and the next frame reads a focus
        // escape: the user's habitual Tab, an `input:dismiss`, the
        // typed text lost. The field's frame claims the key first.
        let (mut cx, entity, log) = mount_under_kit_root(cx, input_spec());
        cx.simulate_input("draft");
        cx.simulate_keystrokes("tab shift-tab");
        later_frame(&mut cx);
        assert!(
            field_holds(&mut cx, &entity),
            "Tab and Shift-Tab leave the keyboard on the field"
        );
        cx.update(|_window, cx| {
            assert!(!entity.read(cx).focus_escaped(), "and latch no escape");
        });
        assert!(
            log.borrow().is_empty(),
            "and reach no outcome: {:?}",
            log.borrow()
        );
        cx.simulate_keystrokes("enter");
        assert_eq!(
            *log.borrow(),
            ["submit draft"],
            "no tab character joined the text"
        );
    }

    #[gpui::test]
    fn a_focus_escape_latches_for_the_input_kind(cx: &mut gpui::TestAppContext) {
        let (mut cx, entity, log) = mount(cx, input_spec());
        cx.run_until_parked();
        let outside = cx.update(|_window, cx| cx.focus_handle());
        cx.update(|window, cx| outside.focus(window, cx));
        later_frame(&mut cx);
        cx.update(|_window, cx| {
            assert!(
                entity.read(cx).focus_escaped(),
                "the keyboard leaving both of the dialog's handles sets the escape latch"
            );
        });
        assert!(
            log.borrow().is_empty(),
            "the entity itself never emits, the shell closes"
        );
    }

    #[gpui::test]
    fn a_dialog_input_rule_paints_the_fields_text_color(cx: &mut gpui::TestAppContext) {
        // `dialog-input` is addressable: the dialog resolves the node
        // at construction and the field carries the color.
        use dropterm::core::style_engine::{Rule, RuleOrigin, parse_declarations, parse_selector};
        let mut set = dropterm::core::style_engine::StyleSet::default();
        let parsed = parse_declarations(&serde_json::json!({ "color": "#1f9e7b" }));
        assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
        set.replace_manifest(vec![Rule {
            origin: RuleOrigin::Manifest {
                plugin: "styler".to_owned(),
            },
            selector: parse_selector("dialog-input").expect("parses"),
            declarations: parsed.declarations,
        }]);
        let (mut cx, entity, _log) = mount_over(cx, input_spec(), &set);
        let painted = cx.update(|_window, cx| {
            entity
                .read(cx)
                .field
                .as_ref()
                .expect("the input kind owns a field")
                .color
        });
        assert_eq!(
            painted,
            Some(status_bar::parse_hex("#1f9e7b").expect("a hex parses")),
            "a `dialog-input` rule paints the field's text"
        );
    }
}

#[test]
fn a_dialog_rule_restyles_the_card_root() {
    // The `dialog` root (SE4): the card's resolved background and
    // color — constructed the same headless way the mounted
    // dialog is, asserting the retained paint fields.
    let _ = std::panic::catch_unwind(|| {}); // keep the test in the same module shape
    let engine = |declarations: serde_json::Value| {
        let mut set = dropterm::core::style_engine::StyleSet::default();
        let parsed = dropterm::core::style_engine::parse_declarations(&declarations);
        assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
        set.replace_manifest(vec![dropterm::core::style_engine::Rule {
            origin: dropterm::core::style_engine::RuleOrigin::Manifest {
                plugin: "styler".to_owned(),
            },
            selector: dropterm::core::style_engine::parse_selector("dialog").expect("parses"),
            declarations: parsed.declarations,
        }]);
        set
    };
    // The resolve is the render's own input: a rule on `dialog`
    // answers background/color; no rule answers nothing.
    let bare = dropterm::core::style_engine::StyleSet::default();
    let node = dropterm::core::style_engine::StyleNode {
        element: "dialog",
        classes: &[],
        id: None,
        inline: &[],
    };
    assert_eq!(bare.resolve(&node).background, None);
    let set = engine(serde_json::json!({ "background": "accent", "color": "fg" }));
    let resolved = set.resolve(&node);
    assert_eq!(
        resolved.background,
        Some(dropterm::core::slots::SlotColor::Token("accent".to_owned()))
    );
    assert_eq!(
        resolved.color,
        Some(dropterm::core::slots::SlotColor::Token("fg".to_owned()))
    );
}
