// SPDX-License-Identifier: GPL-3.0-only

//! The floating Panel window on GPUI (panel-float spec): a Panel
//! popped out of the right rail, a titled window inside the drop-down.
//! A plain module of free functions, the images panel's pattern: no
//! entity and no `Render` of its own, the shell composing the element
//! every frame and owning every transition (float, dock, drag, raise).
//!
//! Kit first (the owner's ruling): the buttons are the Kit's `Button`,
//! the title its `Label`, the empty state its `Empty`, the resize
//! handles its `ResizeHandle`, and the frame the theme's tokens. Two
//! pieces are the app's own, each with its reason where it stands: the
//! header drag and the pointer capture, since no Kit component moves a
//! free box (`TitleBar` moves an OS window, and the dock has no
//! floating placement). Nothing here moves the keyboard: the window
//! claims no focus, and a field inside is the shared section painter's
//! own.

use std::cell::Cell;
use std::rc::Rc;

use gpui::AppContext as _;
use gpui::prelude::*;
use gpui::{App, Axis, MouseDownEvent, Pixels, Point, SharedString, Window, canvas, px};
use gpui_component::ActiveTheme as _;
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_component::empty::{Empty, EmptyHeader, EmptyTitle};
use gpui_component::label::Label;
use gpui_component::resizable::{HandleEdge, ResizeHandle, resize_handle};
use gpui_component::v_flex;
use gpui_component::{IconName, h_flex};

use crate::panels::{PanelBounds, ResizeAxis};

/// What a floating window's resize handle carries through its drag
/// (panel-float spec): whose it is, the edge it rides, and where the
/// pointer stood and how large the window was when the drag began. The
/// payload outlives the frames a drag repaints, so the start lives
/// here and nowhere else (the panel-bands drag lesson). Its type also
/// tells drags apart: every window's root hears every window's drag,
/// and the id says whose it is.
#[derive(Debug, Clone)]
pub(crate) struct PanelResizeDrag {
    pub id: String,
    pub axis: ResizeAxis,
    /// The window's size in the frame the drag began in.
    pub size: (f32, f32),
    /// The pointer's window place when the drag began: `NAN` until
    /// then.
    pub start: Cell<(f32, f32)>,
}

impl PanelResizeDrag {
    /// The move that begins the drag: where the pointer stands is the
    /// drag's start.
    pub fn begin(&self, pointer: Point<Pixels>) {
        self.start.set((pointer.x.as_f32(), pointer.y.as_f32()));
    }
}

impl gpui::Render for PanelResizeDrag {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// One verb of the floating windows, routed by the shell: it owns
/// every transition. The buttons and the header press ride the window
/// `verb`; the pointer's three raw events ride [`capture`].
#[derive(Debug, Clone)]
pub(crate) enum FloatVerb {
    /// The pop-out icon on a rail section: float the section's Panel.
    PopOut(String),
    /// A window's dock button: the Panel returns to the rail.
    Dock(String),
    /// A left press on a window's header, at the pointer: the drag's
    /// start.
    HeaderPress { id: String, pointer: Point<Pixels> },
    /// A resize handle's drag reached the window's root: the start,
    /// copied off the payload (which borrows the app for as long as it
    /// is read), says whose and from where; the pointer says to where.
    Resize {
        id: String,
        start: crate::panels::ResizeStart,
        pointer: Point<Pixels>,
    },
    /// The pointer moved over the drop-down.
    PointerMove(Point<Pixels>),
    /// A button was released over the drop-down.
    PointerRelease,
    /// A button was pressed over the drop-down.
    PointerPress(Point<Pixels>),
}

/// The floating windows' verb callback shape.
pub(crate) type FloatVerbFn = Rc<dyn Fn(FloatVerb, &mut Window, &mut App)>;

/// The floating layer (decision 11): the band beneath, the windows
/// above it in the order given, and no scrim, so the terminal stays
/// usable around them. The palette and every dialog are composed over
/// this by the shell. The capture rides beside the windows.
pub(crate) fn overlay(
    band: gpui::AnyElement,
    windows: Vec<gpui::AnyElement>,
    verb: &FloatVerbFn,
) -> gpui::AnyElement {
    gpui::div()
        .size_full()
        .relative()
        .child(band)
        .children(windows)
        .child(capture(verb))
        .into_any_element()
}

/// The floating windows' pointer capture (panel-float spec), the
/// drawer's drag capture's shape. An element's own move and up
/// listeners fire inside its hitbox alone, and a drag leaves its
/// window on the first pixel; these raw window listeners (registered
/// again each paint by this canvas) reach the pressed window wherever
/// the pointer roams. Capture phase only, so one event drives one
/// verb. The raise is decided here too: gpui-pre has no capture-phase
/// mouse-down listener on an element, and a bubble-phase one on a
/// root would miss a press a field's own listener stops. The shell
/// gates each verb on a drag being armed before any update.
pub(crate) fn capture(verb: &FloatVerbFn) -> gpui::AnyElement {
    let move_verb = Rc::clone(verb);
    let up_verb = Rc::clone(verb);
    let down_verb = Rc::clone(verb);
    canvas(
        |_, _, _| (),
        move |_, (), window: &mut Window, _: &mut App| {
            window.on_mouse_event(
                move |event: &gpui::MouseMoveEvent,
                      phase: gpui::DispatchPhase,
                      window: &mut Window,
                      cx: &mut App| {
                    if phase != gpui::DispatchPhase::Capture {
                        return;
                    }
                    move_verb(FloatVerb::PointerMove(event.position), window, cx);
                },
            );
            window.on_mouse_event(
                move |_event: &gpui::MouseUpEvent,
                      phase: gpui::DispatchPhase,
                      window: &mut Window,
                      cx: &mut App| {
                    if phase != gpui::DispatchPhase::Capture {
                        return;
                    }
                    up_verb(FloatVerb::PointerRelease, window, cx);
                },
            );
            window.on_mouse_event(
                move |event: &gpui::MouseDownEvent,
                      phase: gpui::DispatchPhase,
                      window: &mut Window,
                      cx: &mut App| {
                    if phase != gpui::DispatchPhase::Capture {
                        return;
                    }
                    down_verb(FloatVerb::PointerPress(event.position), window, cx);
                },
            );
        },
    )
    .flex_none()
    .into_any_element()
}

/// The pop-out icon of a rail section's title row (ruling 23): the
/// Kit's ghost button with the "open in a new window" picture, tipped
/// "Float this panel". Its press is the float verb for the Panel the
/// section belongs to, which the shell names.
pub(crate) fn pop_out_icon(
    view: &str,
    panel: &str,
    verb: &FloatVerbFn,
    ghost: ButtonCustomVariant,
) -> gpui::AnyElement {
    let verb = Rc::clone(verb);
    let panel = panel.to_owned();
    let selector: SharedString = format!("panel-pop-out-{view}").into();
    Button::new(selector.clone())
        .custom(ghost)
        .xsmall()
        .icon(IconName::ExternalLink)
        .tooltip("Float this panel")
        .on_click(move |_, window: &mut Window, cx: &mut App| {
            verb(FloatVerb::PopOut(panel.clone()), window, cx);
        })
        .debug_selector(move || selector.to_string())
        .into_any_element()
}

/// The window's header (panel-float): the dock button (a close cross
/// tipped "Dock this panel") and the drag zone around the title. The
/// zone is the title's filling area and not the whole row: the Kit's
/// Button stops no press of its own (a loading one alone), so a
/// listener on the row would arm a drag from the dock button too. The
/// header drag is the app's own, since no Kit component moves a free
/// box: `TitleBar` moves an OS window, and the dock has no floating
/// placement.
fn header(id: &str, title: &str, verb: &FloatVerbFn, cx: &App) -> gpui::AnyElement {
    let theme = cx.theme();
    let dock_selector: SharedString = format!("panel-float-dock-{id}").into();
    let dock_verb = Rc::clone(verb);
    let dock_id = id.to_owned();
    let dock = Button::new(dock_selector.clone())
        .custom(crate::theme_gen::ghost_button_variant(cx))
        .xsmall()
        .icon(IconName::Close)
        .tooltip("Dock this panel")
        .on_click(move |_, window: &mut Window, cx: &mut App| {
            dock_verb(FloatVerb::Dock(dock_id.clone()), window, cx);
        })
        .debug_selector(move || dock_selector.to_string());

    // The header's left press begins the drag, on the title's filling
    // area alone: the Kit's Button stops no press of its own (a
    // loading one alone), so a listener on the whole row would arm a
    // drag from the dock button too.
    let header_verb = Rc::clone(verb);
    let header_id = id.to_owned();
    let drag_zone = h_flex()
        .flex_1()
        .h_full()
        .items_center()
        .on_mouse_down(
            gpui::MouseButton::Left,
            move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                header_verb(
                    FloatVerb::HeaderPress {
                        id: header_id.clone(),
                        pointer: event.position,
                    },
                    window,
                    cx,
                );
            },
        )
        .child(Label::new(title.to_owned()).text_sm());
    let header = h_flex()
        .h_7()
        .flex_none()
        .items_center()
        .justify_between()
        .px_2()
        .border_b_1()
        .border_color(theme.border)
        .child(drag_zone)
        .child(dock);
    header.into_any_element()
}

/// The window's two resize handles (panel-float default 8): the Kit's
/// standalone handle on the right edge and on the bottom edge, each
/// hugging its edge from inside. Where they meet, a press reaches the
/// one painted last, the bottom's; there is no corner piece. Each
/// payload names its window and carries the drag's start: every root
/// hears every drag, and reports its own.
fn resize_handles(
    id: &str,
    bounds: PanelBounds,
) -> (
    ResizeHandle<PanelResizeDrag, PanelResizeDrag>,
    ResizeHandle<PanelResizeDrag, PanelResizeDrag>,
) {
    let begin =
        |drag: &PanelResizeDrag, _position: &Point<Pixels>, window: &mut Window, cx: &mut App| {
            // The constructor's own position is relative to the handle,
            // so the window's is read.
            drag.begin(window.mouse_position());
            cx.new(|_| drag.clone())
        };
    let right = resize_handle::<PanelResizeDrag, PanelResizeDrag>(
        SharedString::from(format!("panel-float-right-{id}")),
        Axis::Horizontal,
    )
    .inside(HandleEdge::Trailing)
    .on_drag(
        PanelResizeDrag {
            id: id.to_owned(),
            axis: ResizeAxis::Width,
            size: (bounds.w, bounds.h),
            start: Cell::new((f32::NAN, f32::NAN)),
        },
        begin,
    );
    let bottom = resize_handle::<PanelResizeDrag, PanelResizeDrag>(
        SharedString::from(format!("panel-float-bottom-{id}")),
        Axis::Vertical,
    )
    .inside(HandleEdge::Trailing)
    .on_drag(
        PanelResizeDrag {
            id: id.to_owned(),
            axis: ResizeAxis::Height,
            size: (bounds.w, bounds.h),
            start: Cell::new((f32::NAN, f32::NAN)),
        },
        begin,
    );
    (right, bottom)
}

/// One floating Panel's window: an absolute box at `bounds` that
/// occludes, its frame in the theme's tokens; a header of the title
/// and the dock button (a close cross tipped "Dock this panel") whose
/// left press begins the window's drag; the members' sections in a
/// scrolling column, or the Kit's empty state when nothing paints
/// (decision 10); the Kit's resize handles on the right and bottom
/// edges. Selectors `panel-float-{id}`, `panel-float-dock-{id}`, and
/// `panel-float-content-{id}`.
pub(crate) fn window(
    id: &str,
    title: &str,
    bounds: PanelBounds,
    content: Vec<gpui::AnyElement>,
    verb: &FloatVerbFn,
    cx: &App,
) -> gpui::AnyElement {
    let theme = cx.theme();
    let header = header(id, title, verb, cx);
    let (right, bottom) = resize_handles(id, bounds);

    let empty = content.is_empty();
    let content_selector: SharedString = format!("panel-float-content-{id}").into();
    let content_column = v_flex()
        .id(content_selector.clone())
        .debug_selector(move || content_selector.to_string())
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .gap_2()
        .p_2()
        .when(empty, |column| column.child(empty_state(id)))
        .children(content);

    let resize_verb = Rc::clone(verb);
    let resize_id = id.to_owned();
    let window_selector: SharedString = format!("panel-float-{id}").into();
    v_flex()
        .id(window_selector.clone())
        .debug_selector(move || window_selector.to_string())
        .absolute()
        .left(px(bounds.x))
        .top(px(bounds.y))
        .w(px(bounds.w))
        .h(px(bounds.h))
        .occlude()
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .shadow_md()
        .bg(theme.background)
        .text_color(theme.foreground)
        .on_drag_move(
            move |event: &gpui::DragMoveEvent<PanelResizeDrag>,
                  window: &mut Window,
                  cx: &mut App| {
                let drag = event.drag(cx);
                if drag.id != resize_id {
                    return;
                }
                let start = crate::panels::ResizeStart {
                    axis: drag.axis,
                    pointer: drag.start.get(),
                    size: drag.size,
                };
                resize_verb(
                    FloatVerb::Resize {
                        id: resize_id.clone(),
                        start,
                        pointer: event.event.position,
                    },
                    window,
                    cx,
                );
            },
        )
        .child(header)
        .child(content_column)
        .child(right)
        .child(bottom)
        .into_any_element()
}

/// The empty state of a Panel with nothing to paint (decision 10): the
/// Kit's `Empty` with the line "Nothing in this panel yet". The column
/// around it carries the render pins' selector, and lays nothing else.
fn empty_state(id: &str) -> gpui::AnyElement {
    let selector: SharedString = format!("panel-float-empty-{id}").into();
    v_flex()
        .debug_selector(move || selector.to_string())
        .flex_1()
        .justify_center()
        .child(
            Empty::new().header(
                EmptyHeader::new().title(EmptyTitle::new().child("Nothing in this panel yet")),
            ),
        )
        .into_any_element()
}
