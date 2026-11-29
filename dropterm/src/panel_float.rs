// SPDX-License-Identifier: GPL-3.0-only

//! The floating Panel window on GPUI (panel-float spec): a Panel
//! popped out of the right rail, a titled window inside the drop-down.
//! A plain module of free functions, the images panel's pattern: no
//! entity and no `Render` of its own, the shell composing the element
//! every frame and owning every transition (float, dock, the layer).
//!
//! Kit first (the owner's ruling): the buttons are the Kit's `Button`,
//! the title its `Label`, the empty state its `Empty`, and the frame
//! the theme's tokens. Nothing here moves the keyboard: the window
//! claims no focus, and a field inside is the shared section painter's
//! own.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{App, SharedString, Window, px};
use gpui_component::ActiveTheme as _;
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::empty::{Empty, EmptyHeader, EmptyTitle};
use gpui_component::label::Label;
use gpui_component::v_flex;
use gpui_component::{IconName, h_flex};

use crate::panels::PanelBounds;

/// One verb of the floating windows and of the pop-out icon, routed by
/// the shell: it owns every transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FloatVerb {
    /// The pop-out icon on a rail section: float the section's Panel.
    PopOut(String),
    /// A window's dock button: the Panel returns to the rail.
    Dock(String),
}

/// The floating windows' verb callback shape.
pub(crate) type FloatVerbFn = Rc<dyn Fn(FloatVerb, &mut Window, &mut App)>;

/// The floating layer (decision 11): the band beneath, the windows
/// above it in the order given, and no scrim, so the terminal stays
/// usable around them. The palette and every dialog are composed over
/// this by the shell.
pub(crate) fn overlay(band: gpui::AnyElement, windows: Vec<gpui::AnyElement>) -> gpui::AnyElement {
    gpui::div()
        .size_full()
        .relative()
        .child(band)
        .children(windows)
        .into_any_element()
}

/// The pop-out icon of a rail section's title row (ruling 23): the
/// Kit's ghost button with the "open in a new window" picture, tipped
/// "Float this panel". Its press is the float verb for the Panel the
/// section belongs to, which the shell names.
pub(crate) fn pop_out_icon(view: &str, panel: &str, verb: &FloatVerbFn) -> gpui::AnyElement {
    let verb = Rc::clone(verb);
    let panel = panel.to_owned();
    let selector: SharedString = format!("panel-pop-out-{view}").into();
    Button::new(selector.clone())
        .ghost()
        .xsmall()
        .icon(IconName::ExternalLink)
        .tooltip("Float this panel")
        .on_click(move |_, window: &mut Window, cx: &mut App| {
            verb(FloatVerb::PopOut(panel.clone()), window, cx);
        })
        .debug_selector(move || selector.to_string())
        .into_any_element()
}

/// One floating Panel's window: an absolute box at `bounds` that
/// occludes, its frame in the theme's tokens; a header of the title
/// and the dock button (a close cross tipped "Dock this panel"); the
/// members' sections in a scrolling column, or the Kit's empty state
/// when nothing paints (decision 10). Selectors `panel-float-{id}`,
/// `panel-float-dock-{id}`, and `panel-float-content-{id}`.
pub(crate) fn window(
    id: &str,
    title: &str,
    bounds: PanelBounds,
    content: Vec<gpui::AnyElement>,
    verb: &FloatVerbFn,
    cx: &App,
) -> gpui::AnyElement {
    let theme = cx.theme();
    let dock_selector: SharedString = format!("panel-float-dock-{id}").into();
    let dock_verb = Rc::clone(verb);
    let dock_id = id.to_owned();
    let dock = Button::new(dock_selector.clone())
        .ghost()
        .xsmall()
        .icon(IconName::Close)
        .tooltip("Dock this panel")
        .on_click(move |_, window, cx| dock_verb(FloatVerb::Dock(dock_id.clone()), window, cx))
        .debug_selector(move || dock_selector.to_string());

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
        .child(
            h_flex()
                .h_7()
                .flex_none()
                .items_center()
                .justify_between()
                .px_2()
                .border_b_1()
                .border_color(theme.border)
                .child(Label::new(title.to_owned()).text_sm())
                .child(dock),
        )
        .child(content_column)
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
