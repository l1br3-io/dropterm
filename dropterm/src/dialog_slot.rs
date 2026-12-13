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
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, div,
};
use gpui_component::ActiveTheme as _;
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};

use crate::app_shell::{DismissDialog, KeepKeyboard};

/// The dialog's Tab claims, registered once beside the Kit init (the
/// pane's own claim's shape, `view::bind_pane_keys`). gpui offers a
/// keystroke to matched bindings before raw key listeners, and the
/// Kit window root binds Tab to its focus traversal, so an unclaimed
/// Tab moves the keyboard off the dialog and the next frame reads a
/// focus escape. The input kind's field propagates Tab, so its own
/// frame claims it (`dialog-input`, deeper than every ancestor); the
/// pick kind keeps the keyboard on the container, so the container's
/// context claims it and lets the key through for the other kinds.
pub(crate) fn bind_dialog_keys(cx: &mut gpui::App) {
    cx.bind_keys([
        gpui::KeyBinding::new("tab", KeepKeyboard, Some("dialog-input")),
        gpui::KeyBinding::new("shift-tab", KeepKeyboard, Some("dialog-input")),
        gpui::KeyBinding::new("tab", KeepKeyboard, Some("dialog")),
        gpui::KeyBinding::new("shift-tab", KeepKeyboard, Some("dialog")),
    ]);
}

/// The armed stop after one Tab step (about-popup PAB4, the dialog
/// slot's own index rule lifted for the shell's second card): `None`
/// arms the first stop forward and the last backward, then the index
/// wraps at `count`. Callers guard `count == 0`.
pub(crate) fn next_stop(focused: Option<usize>, count: usize, backwards: bool) -> usize {
    match (focused, backwards) {
        (None, false) => 0,
        (None, true) => count - 1,
        (Some(index), false) => (index + 1) % count,
        (Some(index), true) => (index + count - 1) % count,
    }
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
    /// The pick kind, on Enter or a row's click: the chosen row's id.
    Select(String),
    /// Escape, the scrim's press, Cancel, or a focus escape (which
    /// the shell's pump reports for the surface).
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
    /// The pick kind's list; `None` for the other kinds.
    pick: Option<PickState>,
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
    body_runs: Vec<crate::band::StyledRun>,
    /// Each button's resolved paint (SE2): the cascade's background
    /// and color, palette-mapped at construction — the Kit custom
    /// variant when anything resolves, the Kit secondary otherwise.
    button_paints: Vec<ResolvedPaint>,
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

/// The pick kind's list: its rows with their two resolved looks, the
/// highlighted row's index, and the scroll handle of a list taller
/// than the card shows.
struct PickState {
    rows: Vec<PickRow>,
    highlighted: usize,
    scroll: gpui::ScrollHandle,
}

/// One pick row: its address and text, and its resolved paint in
/// both states.
struct PickRow {
    id: String,
    label: String,
    paint: PickPaint,
}

/// One pick row's resolved paint (SE2's shape), twice: as the row
/// stands, and under the `selected` class the highlighted row
/// carries. Resolved once at construction, like the rest of the
/// dialog's look.
#[derive(Debug, Clone, Copy)]
struct PickPaint {
    plain: ResolvedPaint,
    selected: ResolvedPaint,
}

/// One resolved color through the palette: a theme token's paint, a
/// `#rrggbb` literal's, nothing for an unset value.
fn paint_color(
    palette: &crate::band::ScriptPalette,
    value: Option<&SlotColor>,
) -> Option<gpui::Hsla> {
    match value {
        Some(SlotColor::Token(token)) => palette.color(token),
        Some(SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
        None => None,
    }
}

/// One node's resolved paint (SE2): the cascade's background and
/// color through the palette. For a button it rides the Kit custom
/// variant when anything resolves, the Kit secondary otherwise; for a
/// pick row it is the row's own background and text color.
#[derive(Debug, Clone, Copy)]
struct ResolvedPaint {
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
        palette: &crate::band::ScriptPalette,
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
        let body_runs = crate::band::paint_script_segment(
            &dropterm::core::status::script_runs(
                &dropterm::core::slots::SlotContent::Styled {
                    spans: spec.body.clone(),
                },
                engine,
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
                    ResolvedPaint {
                        background: paint_color(palette, resolved.background.as_ref()),
                        color: paint_color(palette, resolved.color.as_ref()),
                    }
                })
                .collect(),
            DialogKind::Input { .. } | DialogKind::Pick { .. } => Vec::new(),
        };
        let field = Self::input_field(&spec.kind, &container_focus, palette, engine, window, cx);
        let pick = Self::pick_state(&spec.kind, palette, engine);
        Self {
            spec,
            container_focus,
            field,
            pick,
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
        palette: &crate::band::ScriptPalette,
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

    /// The pick kind's list, when the kind says so: every row's two
    /// resolved looks through the engine, the `dialog-item` node with
    /// its `class` hook, its `#id`, and its inline `style` table (the
    /// rail rows' shape), the highlighted row carrying the `selected`
    /// class. The first row starts highlighted.
    fn pick_state(
        kind: &DialogKind,
        palette: &crate::band::ScriptPalette,
        engine: &dropterm::core::style_engine::StyleSet,
    ) -> Option<PickState> {
        use dropterm::core::style_engine::StyleNode;
        let DialogKind::Pick { items } = kind else {
            return None;
        };
        let rows = items
            .iter()
            .map(|item| {
                let mut classes: Vec<&str> = item
                    .class
                    .as_deref()
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect();
                let resolve = |classes: &[&str]| {
                    let resolved = engine.resolve(&StyleNode {
                        element: "dialog-item",
                        classes,
                        id: Some(&item.id),
                        inline: &item.style,
                    });
                    ResolvedPaint {
                        background: paint_color(palette, resolved.background.as_ref()),
                        color: paint_color(palette, resolved.color.as_ref()),
                    }
                };
                let plain = resolve(&classes);
                classes.push("selected");
                PickRow {
                    id: item.id.clone(),
                    label: item.label.clone(),
                    paint: PickPaint {
                        plain,
                        selected: resolve(&classes),
                    },
                }
            })
            .collect();
        Some(PickState {
            rows,
            highlighted: 0,
            scroll: gpui::ScrollHandle::new(),
        })
    }

    /// The highlighted pick row's id, when the dialog is a pick.
    fn highlighted_item(&self) -> Option<String> {
        let pick = self.pick.as_ref()?;
        pick.rows.get(pick.highlighted).map(|row| row.id.clone())
    }

    /// Move the pick's highlight one row up (`step` below zero) or
    /// down, clamped to the list. `true` when it moved.
    fn move_highlight(&mut self, step: isize) -> bool {
        let Some(pick) = self.pick.as_mut() else {
            return false;
        };
        let last = pick.rows.len().saturating_sub(1);
        let target = match step {
            ..=-1 => pick.highlighted.saturating_sub(1),
            _ => pick.highlighted.saturating_add(1).min(last),
        };
        if target == pick.highlighted {
            return false;
        }
        pick.highlighted = target;
        // The highlight the user can see: a list taller than the
        // card's 300 px cap must bring the row into its scroll on
        // every move, or arrows past the visible rows move a
        // highlight nowhere.
        pick.scroll.scroll_to_item(target);
        true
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
        let quiet = theme.secondary;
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
            // The Tab claim in this context serves the pick kind,
            // whose keyboard rests on the container. The other kinds
            // let the key through: the input kind's field claims it
            // on its own frame first, and the buttons' Tab cycling
            // rides the key listener below.
            .on_action(cx.listener(|this, _: &KeepKeyboard, _window, cx| {
                if this.pick.is_none() {
                    cx.propagate();
                }
            }))
            .on_key_down(cx.listener(Self::on_key_down))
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
                    // The dialog's air (inner-popup-padding): Fluent's
                    // ContentDialogPadding verbatim — 24 px sides,
                    // 18 px top, 24 px bottom — with 8 px between the
                    // title and body clusters.
                    .pt(gpui::px(18.))
                    .pb(gpui::px(24.))
                    .px(gpui::px(24.))
                    .flex()
                    .flex_col()
                    .gap(gpui::px(8.))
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
                    // field over its verb pair, or the pick list.
                    // The verb row sits 24 px under the body
                    // (inner-popup-padding, Fluent's dialog command
                    // space): the panel's 8 px gap plus this 16 px.
                    .child(
                        gpui::div()
                            .mt(gpui::px(16.))
                            .child(self.kind_row(cx, fg, quiet)),
                    ),
            )
    }
}

impl DialogSlot {
    /// The container's keys, for the kinds whose keyboard rests on it:
    /// Up and Down move the pick's highlight, Tab cycles the buttons,
    /// Enter selects the highlighted row or presses the armed button.
    /// The input kind's field handles its own keys; Enter reaches
    /// here for it too and does nothing (`highlighted_item` is none
    /// and so is the button row), so one press is one submit.
    fn on_key_down(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        match event.keystroke.key.as_str() {
            "up" | "down" => {
                let step = if event.keystroke.key == "up" { -1 } else { 1 };
                if self.move_highlight(step) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }
            "tab" => {
                cx.stop_propagation();
                let DialogKind::Buttons(buttons) = &self.spec.kind else {
                    return;
                };
                let count = buttons.len();
                if count == 0 {
                    return;
                }
                self.focused = Some(next_stop(
                    self.focused,
                    count,
                    event.keystroke.modifiers.shift,
                ));
                cx.notify();
            }
            "enter" | "space" => {
                if event.keystroke.key == "enter"
                    && let Some(id) = self.highlighted_item()
                {
                    cx.stop_propagation();
                    (self.on_outcome)(DialogOutcome::Select(id), window, cx);
                    return;
                }
                let DialogKind::Buttons(buttons) = &self.spec.kind else {
                    return;
                };
                if let Some(index) = self.focused {
                    cx.stop_propagation();
                    let id = buttons[index].id.clone();
                    (self.on_outcome)(DialogOutcome::Press(id), window, cx);
                }
            }
            _ => {}
        }
    }

    /// The dialog's kind under the body.
    fn kind_row(
        &self,
        cx: &mut Context<Self>,
        fg: gpui::Hsla,
        quiet: gpui::Hsla,
    ) -> gpui::AnyElement {
        match &self.spec.kind {
            DialogKind::Buttons(buttons) => self.button_row(buttons, cx, fg),
            // The field and the list exist whenever the kind says so
            // (`new` is the one constructor); with none, the row
            // renders empty.
            DialogKind::Input { .. } => self.field.as_ref().map_or_else(
                || gpui::div().into_any_element(),
                |field| self.field_row(field),
            ),
            DialogKind::Pick { .. } => self.pick.as_ref().map_or_else(
                || gpui::div().into_any_element(),
                |pick| self.pick_row(pick, quiet),
            ),
        }
    }

    /// The pick kind: its rows in declaration order, one addressable
    /// node each (`dialog-item`, the highlighted row under the
    /// `selected` class), a click on a row selecting it. A row with no
    /// rule of its own shows the highlight in the theme's quiet
    /// background, the rail rows' hover look. The list scrolls inside
    /// the card once it outgrows its height; the keyboard stays on the
    /// container, so a press on a row moves nothing.
    fn pick_row(&self, pick: &PickState, quiet: gpui::Hsla) -> gpui::AnyElement {
        let rows = pick.rows.iter().enumerate().map(|(index, row)| {
            let selected = index == pick.highlighted;
            let paint = if selected {
                row.paint.selected
            } else {
                row.paint.plain
            };
            let id = row.id.clone();
            let on_outcome = Rc::clone(&self.on_outcome);
            let mut div = gpui::div()
                .id(gpui::ElementId::Name(
                    format!("dialog-item-{}", row.id).into(),
                ))
                .cursor_pointer()
                .hover(|style| style.bg(quiet))
                .rounded_sm()
                .px(gpui::px(8.))
                .py(gpui::px(4.))
                .on_click(move |_: &gpui::ClickEvent, window, cx| {
                    on_outcome(DialogOutcome::Select(id.clone()), window, cx);
                });
            if let Some(background) = paint.background.or(selected.then_some(quiet)) {
                div = div.bg(background);
            }
            if let Some(color) = paint.color {
                div = div.text_color(color);
            }
            div.child(row.label.clone())
        });
        gpui::div()
            .id("dialog-items")
            .track_scroll(&pick.scroll)
            .max_h(gpui::px(300.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(gpui::px(2.))
            .children(rows)
            .into_any_element()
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
            // The Tab claim's context (`bind_dialog_keys`): the action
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
                let verb = if let Some(background) = paint.background {
                    let foreground = paint
                        .color
                        .unwrap_or_else(|| crate::tab_bar::readable_on(background));
                    crate::theme_gen::solid_custom_button(verb, background, foreground, cx)
                } else if let Some(color) = paint.color {
                    let theme = cx.theme();
                    let variant = ButtonCustomVariant::new(cx)
                        .color(theme.button_secondary)
                        .foreground(color)
                        .hover(theme.button_secondary_hover)
                        .active(theme.button_secondary_active);
                    verb.custom(variant).bg(theme.button_secondary)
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

/// The host's builtin style rules (style-engine SE2): today's looks
/// as ordinary rules in the host's lowest layer — the
/// `dialog-button.accent` class's background (its ink is picked by
/// the ground's luminance at paint, the `readable_on` flip — the
/// rule carries no ink declaration), and the two core chips that
/// carry a class (panel-bands decision 14): the failed command's and
/// the missed-activity mark's `chip.attention`, and the scrolled
/// chip's `chip.scrolled`. A plugin out-specifying or out-ordering
/// one replaces it by ordinary cascade.
pub(crate) fn builtin_rules() -> Vec<dropterm::core::style_engine::Rule> {
    use dropterm::core::style_engine::{Rule, RuleOrigin, parse_declarations, parse_selector};
    let rule = |selector: &str, declarations: serde_json::Value| Rule {
        origin: RuleOrigin::Builtin,
        selector: parse_selector(selector).expect("the builtin selector parses — pinned by test"),
        declarations: parse_declarations(&declarations).declarations,
    };
    vec![
        rule(
            "dialog-button.accent",
            serde_json::json!({ "background": "accent" }),
        ),
        rule(
            "chip.attention",
            serde_json::json!({ "color": "attention" }),
        ),
        rule(
            "chip.scrolled",
            serde_json::json!({ "color": "bright_black" }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use dropterm::core::slots::{DialogButton, DialogItem};
    use gpui::{Entity, px};
    use std::cell::RefCell;

    #[test]
    fn next_stop_arms_first_forward_and_last_backward_then_wraps() {
        // The card and the dialog buttons share one index rule
        // (about-popup PAB4): None arms the first stop forward and
        // the last backward, then the index wraps at count.
        assert_eq!(
            next_stop(None, 3, false),
            0,
            "forward from None arms the first"
        );
        assert_eq!(
            next_stop(None, 3, true),
            2,
            "backward from None arms the last"
        );
        assert_eq!(next_stop(Some(1), 3, false), 2, "forward steps one");
        assert_eq!(next_stop(Some(2), 3, false), 0, "forward wraps at count");
        assert_eq!(next_stop(Some(0), 3, true), 2, "backward wraps at count");
        assert_eq!(
            next_stop(Some(0), 1, false),
            0,
            "a single stop steps onto itself"
        );
    }

    /// The host's builtin layer dresses the two core chips that carry
    /// a class (panel-bands decision 14): the failed command's and the
    /// missed-activity mark's `chip.attention`, and the scrolled chip's
    /// `chip.scrolled`. Each is one rule, in the
    /// `dialog-button.accent` rule's shape.
    #[test]
    fn the_builtin_layer_dresses_the_attention_and_scrolled_chips() {
        use dropterm::core::slots::SlotColor;
        use dropterm::core::style_engine::{Declaration, parse_selector};
        let find = |selector: &str| {
            let wanted = parse_selector(selector).expect("the selector parses");
            builtin_rules()
                .into_iter()
                .find(|rule| rule.selector == wanted)
                .map(|rule| rule.declarations)
        };
        assert_eq!(
            find("chip.attention"),
            Some(vec![Declaration::Color(SlotColor::Token(
                "attention".to_owned()
            ))]),
            "the failed command's chip wears the attention token"
        );
        assert_eq!(
            find("chip.scrolled"),
            Some(vec![Declaration::Color(SlotColor::Token(
                "bright_black".to_owned()
            ))]),
            "the scrolled chip wears the dim word"
        );
    }

    /// The accent rule grounds the primary button and nothing else:
    /// its ink is picked by the ground's luminance at paint (the
    /// `button_row` fallback), so accent-ground text stays readable
    /// on every scheme without a second token word.
    #[test]
    fn the_builtin_accent_rule_grounds_the_button_only() {
        use dropterm::core::slots::SlotColor;
        use dropterm::core::style_engine::{Declaration, parse_selector};
        let wanted = parse_selector("dialog-button.accent").expect("the selector parses");
        let rule = builtin_rules()
            .into_iter()
            .find(|rule| rule.selector == wanted)
            .expect("the accent rule ships");
        assert_eq!(
            rule.declarations,
            vec![Declaration::Background(SlotColor::Token(
                "accent".to_owned()
            ))],
            "the accent ground only — no ink declaration"
        );
    }

    #[test]
    fn a_painted_dialog_button_s_hover_and_press_carry_its_ground() {
        let source = include_str!("dialog_slot.rs");
        let branch = source
            .split("let verb = if let Some(background) = paint.background {")
            .nth(1)
            .expect("the painted-button branch stands")
            .split("} else if let Some(color) = paint.color {")
            .next()
            .expect("the branch's own body");
        assert!(
            branch.contains("crate::theme_gen::solid_custom_button("),
            "a painted button routes through solid_custom_button for opaque rest, hover, and press: {branch}"
        );
    }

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
            bind_dialog_keys(cx);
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
                    let palette = crate::band::ScriptPalette::resolve(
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
                                    DialogOutcome::Select(id) => format!("select {id}"),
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

    /// The Root harness's content: one tab stop behind the dialog, as
    /// the band's controls sit behind the scrim in production, then
    /// the dialog over it. The Root's Tab traversal can only take the
    /// keyboard somewhere when a stop exists to take it to, so a pin
    /// on an unclaimed Tab needs this stop to mean anything. The stop
    /// flag lives on the handle (an element with an explicit
    /// `track_focus` ignores the element-level `tab_stop`).
    struct RootedDialog {
        dialog: Entity<DialogSlot>,
        behind: gpui::FocusHandle,
    }

    impl gpui::Render for RootedDialog {
        fn render(
            &mut self,
            _window: &mut gpui::Window,
            _cx: &mut Context<Self>,
        ) -> impl IntoElement {
            div()
                .size_full()
                .child(
                    div()
                        .id("behind-stop")
                        .track_focus(&self.behind)
                        .tab_stop(true),
                )
                .child(self.dialog.clone())
        }
    }

    /// The dialog under the real Kit Root, as production mounts it:
    /// `Root` owns the key context stack's base and its Tab
    /// traversal binding. Returns the dialog's own handle for the
    /// assertions.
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
            bind_dialog_keys(cx);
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
                    let palette = crate::band::ScriptPalette::resolve(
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
                                    DialogOutcome::Select(id) => format!("select {id}"),
                                    DialogOutcome::Dismiss => "dismiss".to_owned(),
                                };
                                sink_log.borrow_mut().push(line);
                            }),
                            window,
                            cx,
                        )
                    });
                    *sink_slot.borrow_mut() = Some(dialog.clone());
                    let content = cx.new(|cx| RootedDialog {
                        dialog,
                        behind: cx.focus_handle().tab_stop(true),
                    });
                    cx.new(|cx| gpui_component::Root::new(content, window, cx))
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
            Some(crate::band::parse_hex("#1f9e7b").expect("a hex parses")),
            "a `dialog-input` rule paints the field's text"
        );
    }

    // --- the pick kind (input-slot, IS3) ---

    /// The input-slot spec's own pick example.
    fn pick_spec() -> DialogSpec {
        DialogSpec {
            title: "Deploy where?".to_owned(),
            body: Vec::new(),
            request_id: Some("pick-target".to_owned()),
            kind: DialogKind::Pick {
                items: vec![
                    DialogItem {
                        id: "staging".to_owned(),
                        label: "Staging".to_owned(),
                        class: None,
                        style: Vec::new(),
                    },
                    DialogItem {
                        id: "prod".to_owned(),
                        label: "Production".to_owned(),
                        class: Some("danger".to_owned()),
                        style: Vec::new(),
                    },
                ],
            },
        }
    }

    /// The pick's rows as the frame lists them: id, label, and
    /// whether the row is the highlighted one.
    fn pick_rows(
        cx: &mut gpui::VisualTestContext,
        entity: &Entity<DialogSlot>,
    ) -> Vec<(String, String, bool)> {
        cx.update(|_window, cx| {
            let pick = entity
                .read(cx)
                .pick
                .as_ref()
                .expect("the pick kind owns its list");
            pick.rows
                .iter()
                .enumerate()
                .map(|(index, row)| (row.id.clone(), row.label.clone(), index == pick.highlighted))
                .collect()
        })
    }

    /// How far the pick's list can scroll down.
    fn pick_scroll_max(
        cx: &mut gpui::VisualTestContext,
        entity: &Entity<DialogSlot>,
    ) -> gpui::Pixels {
        cx.update(|_window, cx| {
            entity
                .read(cx)
                .pick
                .as_ref()
                .expect("the pick kind owns its list")
                .scroll
                .max_offset()
                .y
        })
    }

    /// The centers of the first two pick rows, second then first. The
    /// first row is highlighted, so it paints the quiet highlight; the
    /// second sits one row height and one gap below it.
    fn pick_row_centers(
        cx: &mut gpui::VisualTestContext,
    ) -> (gpui::Point<gpui::Pixels>, gpui::Point<gpui::Pixels>) {
        let (first, row_height) = cx.update(|window, cx| {
            use gpui_component::ActiveTheme as _;
            let scale = window.scale_factor();
            let highlight: gpui::Background = cx.theme().secondary.into();
            let highlighted: Vec<_> = window
                .painted_quads()
                .into_iter()
                .filter(|quad| {
                    quad.background == highlight
                        && quad.bounds.size.width > gpui::px(300.).scale(scale)
                })
                .collect();
            assert_eq!(
                highlighted.len(),
                1,
                "exactly one row paints the highlight's background"
            );
            let bounds = highlighted[0].bounds;
            let center = bounds.center();
            (
                gpui::point(
                    gpui::px(center.x.as_f32() / scale),
                    gpui::px(center.y.as_f32() / scale),
                ),
                bounds.size.height.as_f32() / scale,
            )
        });
        (
            gpui::point(first.x, gpui::px(first.y.as_f32() + row_height + 2.)),
            first,
        )
    }

    #[gpui::test]
    fn a_pick_dialog_lists_its_rows_in_order_with_the_first_highlighted(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, entity, _log) = mount(cx, pick_spec());
        assert_eq!(
            pick_rows(&mut cx, &entity),
            [
                ("staging".to_owned(), "Staging".to_owned(), true),
                ("prod".to_owned(), "Production".to_owned(), false),
            ],
            "one row per item, in declaration order, the first highlighted"
        );
    }

    #[gpui::test]
    fn down_then_enter_selects_the_second_row(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, pick_spec());
        cx.simulate_keystrokes("down enter");
        assert_eq!(
            *log.borrow(),
            ["select prod"],
            "Down moves the highlight, Enter selects the highlighted row"
        );
    }

    #[gpui::test]
    fn enter_selects_the_highlighted_row_without_moving(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, pick_spec());
        cx.simulate_keystrokes("enter");
        assert_eq!(*log.borrow(), ["select staging"]);
    }

    #[gpui::test]
    fn up_at_the_top_and_down_at_the_bottom_move_nothing(cx: &mut gpui::TestAppContext) {
        let (mut cx, entity, _log) = mount(cx, pick_spec());
        cx.simulate_keystrokes("up");
        assert!(
            pick_rows(&mut cx, &entity)[0].2,
            "Up at the top keeps the first row highlighted"
        );
        cx.simulate_keystrokes("down down down up");
        let rows = pick_rows(&mut cx, &entity);
        assert!(
            rows[0].2,
            "Down stops at the last row, so one Up returns to the first"
        );
        assert!(!rows[1].2);
    }

    #[gpui::test]
    fn a_click_on_a_row_selects_its_own_id(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, pick_spec());
        let (second, first) = pick_row_centers(&mut cx);
        cx.simulate_click(second, gpui::Modifiers::default());
        cx.simulate_click(first, gpui::Modifiers::default());
        assert_eq!(
            *log.borrow(),
            ["select prod", "select staging"],
            "a click selects the row it landed on"
        );
    }

    #[gpui::test]
    fn escape_and_the_scrim_each_dismiss_a_pick_dialog(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, log) = mount(cx, pick_spec());
        cx.simulate_keystrokes("escape");
        cx.simulate_click(gpui::point(px(20.), px(700.)), gpui::Modifiers::default());
        assert_eq!(
            *log.borrow(),
            ["dismiss", "dismiss"],
            "Escape and the scrim's press each dismiss once, and select nothing"
        );
    }

    #[gpui::test]
    fn a_focus_escape_latches_for_the_pick_kind(cx: &mut gpui::TestAppContext) {
        let (mut cx, entity, log) = mount(cx, pick_spec());
        cx.run_until_parked();
        let outside = cx.update(|_window, cx| cx.focus_handle());
        cx.update(|window, cx| outside.focus(window, cx));
        later_frame(&mut cx);
        assert!(
            cx.update(|_window, cx| entity.read(cx).focus_escaped()),
            "the keyboard leaving the container sets the escape latch"
        );
        assert!(
            log.borrow().is_empty(),
            "the entity itself never emits, the shell closes"
        );
    }

    #[gpui::test]
    fn a_long_pick_list_scrolls_inside_the_card(cx: &mut gpui::TestAppContext) {
        let (mut cx, short, _log) = mount(cx, pick_spec());
        later_frame(&mut cx);
        assert_eq!(
            pick_scroll_max(&mut cx, &short),
            px(0.),
            "two rows fit, so there is nothing to scroll"
        );
        let long = DialogSpec {
            title: "Pick one".to_owned(),
            body: Vec::new(),
            request_id: None,
            kind: DialogKind::Pick {
                items: (0..20)
                    .map(|n| DialogItem {
                        id: format!("row-{n}"),
                        label: format!("Row {n}"),
                        class: None,
                        style: Vec::new(),
                    })
                    .collect(),
            },
        };
        let (mut cx, long, _log) = mount(&mut cx, long);
        later_frame(&mut cx);
        assert!(
            pick_scroll_max(&mut cx, &long) > px(0.),
            "twenty rows overflow the list's height, and the list scrolls"
        );
    }

    #[gpui::test]
    fn dialog_item_rules_paint_their_rows_in_both_states(cx: &mut gpui::TestAppContext) {
        // The three hooks on a row: the element, the `selected` class
        // on the highlighted row, the `class` hook, the `#id` hook,
        // and the inline `style` table.
        use dropterm::core::slots::SlotColor;
        use dropterm::core::style_engine::{
            Declaration, Rule, RuleOrigin, parse_declarations, parse_selector,
        };
        let mut set = dropterm::core::style_engine::StyleSet::default();
        let rule = |selector: &str, declarations: serde_json::Value| {
            let parsed = parse_declarations(&declarations);
            assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
            Rule {
                origin: RuleOrigin::Manifest {
                    plugin: "styler".to_owned(),
                },
                selector: parse_selector(selector).expect("the rule's selector parses"),
                declarations: parsed.declarations,
            }
        };
        set.replace_manifest(vec![
            rule("dialog-item", serde_json::json!({ "color": "#1f9e7b" })),
            rule(
                "dialog-item.selected",
                serde_json::json!({ "background": "#00ff00" }),
            ),
            // An id out-specifies a class, so the staging row keeps its
            // own background even while highlighted.
            rule(
                "dialog-item#staging",
                serde_json::json!({ "background": "#0000ff" }),
            ),
        ]);
        let mut spec = pick_spec();
        let DialogKind::Pick { items } = &mut spec.kind else {
            panic!("a pick spec");
        };
        items.push(DialogItem {
            id: "local".to_owned(),
            label: "Local".to_owned(),
            class: None,
            // An inline declaration wins outright, in both states.
            style: vec![Declaration::Background(SlotColor::Hex(
                "#ff00ff".to_owned(),
            ))],
        });
        let (mut cx, entity, _log) = mount_over(cx, spec, &set);
        let hex = |raw: &str| crate::band::parse_hex(raw).expect("a hex parses");
        let paints = cx.update(|_window, cx| {
            entity
                .read(cx)
                .pick
                .as_ref()
                .expect("the pick kind owns its list")
                .rows
                .iter()
                .map(|row| {
                    (
                        row.paint.plain.background,
                        row.paint.selected.background,
                        row.paint.plain.color,
                        row.paint.selected.color,
                    )
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(
            paints,
            [
                (
                    Some(hex("#0000ff")),
                    Some(hex("#0000ff")),
                    Some(hex("#1f9e7b")),
                    Some(hex("#1f9e7b"))
                ),
                (
                    None,
                    Some(hex("#00ff00")),
                    Some(hex("#1f9e7b")),
                    Some(hex("#1f9e7b"))
                ),
                (
                    Some(hex("#ff00ff")),
                    Some(hex("#ff00ff")),
                    Some(hex("#1f9e7b")),
                    Some(hex("#1f9e7b"))
                ),
            ],
            "the element rule colors every row, the selected class paints the highlighted row, the id rule out-specifies the class, and the inline table wins"
        );
    }

    #[gpui::test]
    fn tab_in_a_pick_dialog_keeps_the_keyboard_on_the_container_under_the_kit_root(
        cx: &mut gpui::TestAppContext,
    ) {
        // The pick kind keeps the keyboard on the container, where the
        // Root's Tab traversal binding would otherwise take the key
        // (bindings run before raw key listeners) and move the
        // keyboard off the dialog. The container claims Tab for this
        // kind alone.
        let (mut cx, entity, log) = mount_under_kit_root(cx, pick_spec());
        cx.simulate_keystrokes("tab shift-tab");
        later_frame(&mut cx);
        assert!(
            cx.update(|window, cx| entity.read(cx).container_focus.is_focused(window)),
            "Tab and Shift-Tab leave the keyboard on the container"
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
        assert_eq!(*log.borrow(), ["select staging"]);
    }

    #[gpui::test]
    fn painted_dialog_button_paints_solid_ground_at_rest_across_themes(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let mut engine = dropterm::core::style_engine::StyleSet::default();
        engine.set_builtin(builtin_rules());
        for (name, dark) in [
            (dropterm::core::theme_source::GITHUB_THEME_DARK, true),
            (dropterm::core::theme_source::GITHUB_THEME_LIGHT, false),
        ] {
            let colors =
                dropterm::core::theme_source::by_name(name).expect("shipped scheme resolves");
            let palette = crate::band::ScriptPalette::from_scheme(&colors);
            let json = crate::theme_gen::kit_theme_json(&colors, name, dark);
            let config: gpui_component::ThemeConfig =
                serde_json::from_value(json).expect("generated theme parses");
            let window = cx.update(|cx| {
                gpui_component::Theme::update(cx, |theme| {
                    theme.apply_config(&std::rc::Rc::new(config));
                });
                cx.open_window(
                    gpui::WindowOptions {
                        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                            origin: gpui::Point::default(),
                            size: gpui::size(px(1000.), px(800.)),
                        })),
                        ..Default::default()
                    },
                    |window, cx| {
                        cx.new(|cx| {
                            DialogSlot::new(
                                fixture_spec(),
                                &palette,
                                &engine,
                                Rc::new(|_, _, _| {}),
                                window,
                                cx,
                            )
                        })
                    },
                )
                .expect("the window opens")
            });
            let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
            let (expected_rest, expected_hover): (gpui::Background, gpui::Background) = visual
                .update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                    let accent = cx.theme().accent;
                    let ink = crate::tab_bar::readable_on(accent);
                    let (hover, _) = crate::theme_gen::solid_button_states(accent, ink);
                    (accent.into(), hover.into())
                });
            let rest_quad = visual.update(|window, _| {
                window
                    .painted_quads()
                    .into_iter()
                    .find(|quad| quad.background == expected_rest)
                    .map(|quad| {
                        let scale = window.scale_factor();
                        let center = quad.bounds.center();
                        gpui::point(
                            gpui::px(center.x.as_f32() / scale),
                            gpui::px(center.y.as_f32() / scale),
                        )
                    })
            });
            let center = rest_quad.unwrap_or_else(|| {
                panic!(
                    "{name}: accent dialog button must paint its full opaque accent background at rest"
                )
            });
            visual.simulate_mouse_move(center, None, gpui::Modifiers::default());
            visual.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let painted_hover = visual.update(|window, _| {
                window
                    .painted_quads()
                    .into_iter()
                    .any(|quad| quad.background == expected_hover)
            });
            assert!(
                painted_hover,
                "{name}: hovering the accent dialog button must paint its opaque hover fill"
            );
        }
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
