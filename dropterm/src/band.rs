// SPDX-License-Identifier: GPL-3.0-only

//! One band of the drawer column (panel-bands spec): a slim strip at
//! the column's top or bottom edge where plugin views' chips lay. A
//! `RenderOnce` view in the tab strip's shape, one instance per
//! standing band: the shell composes it each frame over the pure fit
//! ([`crate::panels::fit_chips`]) and routes every press back through
//! itself. Kit first (the owner's ruling): a chip is the Kit `Tag`,
//! its badge a small `Tag`, and its hover tip the Kit `Tooltip`. The
//! Kit's `Badge` is declined: it has a count, a dot, or an icon, and
//! no text form. Two pieces are hand-rolled, each for its reason at
//! its place: the chip row's fit, and the copy flash.

use std::cell::Cell;
use std::rc::Rc;

use dropterm::core::slots::ChipAction;
use gpui::AppContext as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Bounds, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, StatefulInteractiveElement as _, Styled as _, TextRun, Window, canvas, div, px,
};
use gpui_component::{
    Sizable as _, Size,
    menu::{ContextMenuExt as _, PopupMenuItem},
    resizable::{HandleEdge, resize_handle},
    tag::Tag,
    tooltip::Tooltip,
};

use crate::panels::{BandEdge, ChipWidth, band_rows, fit_chips};
use crate::status_bar::StyledRun;
use crate::tab_bar;

/// One chip row's height unit, and so the default band's whole height.
pub(crate) const ROW_HEIGHT: f32 = 28.0;

/// The room the band's pane-facing edge keeps for its hairline and
/// the Kit's resize handle: the handle is 1 px plus 4 px of padding.
pub(crate) const HANDLE_ROOM: f32 = 5.0;

/// The chip's font size.
pub(crate) const CHIP_FONT_SIZE: f32 = 12.0;

/// The badge's font size: the Kit's small Tag draws at it.
const BADGE_FONT_SIZE: f32 = 10.0;

/// The gap between two chips in a row.
const CHIP_GAP: f32 = 6.0;

/// A chip's padding on each side.
const CHIP_PAD: f32 = 6.0;

/// The band's own padding at its ends.
const BAND_PAD: f32 = 8.0;

/// The gap between a chip's label and its badge.
const BADGE_GAP: f32 = 4.0;

/// What a copied chip shows for its flash.
const COPIED_MARK: &str = "✓";

/// A text's advance in px, at `size`, in the band's font.
type Measure<'a> = &'a dyn Fn(&str, f32) -> f32;

/// Every chip's click: the chip's address, what it does, and the
/// window and app the click landed in.
type ChipPressFn = dyn Fn(&ChipKey, &ChipClick, &mut Window, &mut App);

/// A callback from the band to the shell, with the band's id: `A` is
/// what the band reports.
type BandFn<A> = Rc<dyn Fn(&str, A, &mut Window, &mut App)>;

/// What a band's handle carries through its drag (panel-bands ruling
/// 5): whose it is, where the pointer stood when the drag began, the
/// height the band began from, and the edge the handle rode. The
/// payload outlives the frames a drag repaints, so the start lives
/// here and nowhere else. Its type is also what tells drags apart, so
/// the bands' roots hear `BandDrag` alone, and the pointer drags it as
/// nothing.
#[derive(Debug, Clone)]
pub(crate) struct BandDrag {
    /// The band whose handle began the drag: every band's root hears
    /// every band's drag, and the id says whose it is.
    id: String,
    /// The pointer's window y when the drag began: `NAN` until then.
    start_y: Cell<f32>,
    /// The band's height, as the frame the drag began in painted it.
    start_height: u32,
    /// The edge the handle rode: the one the pointer moves.
    edge: BandEdge,
}

impl BandDrag {
    /// The height the drag asks for once the pointer is at
    /// `pointer_y`: the start's height, grown by the pointer's travel
    /// toward the band's far edge and shrunk by its travel the other
    /// way. Unclamped, and it may ask for less than nothing: the
    /// band's own resize clamps.
    pub(crate) fn height_at(&self, pointer_y: f32) -> f32 {
        let travel = match self.edge {
            BandEdge::Bottom => self.start_y.get() - pointer_y,
            BandEdge::Top => pointer_y - self.start_y.get(),
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "a px height from a u32 memory: f32's mantissa is exact for any band height"
        )]
        {
            self.start_height as f32 + travel
        }
    }
}

impl gpui::Render for BandDrag {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// A chip's address: its view's id and its own, which is also the
/// press event's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChipKey {
    pub view: String,
    pub chip: String,
}

/// What a click on a chip does, all of it in the shell (panel-bands
/// decision 7): `copy` and `action` send nothing to Lua.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChipClick {
    Copy(String),
    Action(ChipAction),
    Press,
}

/// One chip as the band paints it: the shell resolved its label and
/// its look.
#[derive(Debug, Clone)]
pub(crate) struct ChipVm {
    pub key: ChipKey,
    /// The label's runs, each with its resolved text color.
    pub runs: Vec<StyledRun>,
    pub badge: Option<String>,
    pub tip: Option<String>,
    /// The chip's fill, text, and outline.
    pub fill: gpui::Hsla,
    pub text: gpui::Hsla,
    pub outline: gpui::Hsla,
    pub click: ChipClick,
}

/// The Kit Tag's chrome around its text: its border and its padding,
/// on both sides.
fn tag_chrome() -> f32 {
    2.0 * (CHIP_PAD + 1.0)
}

/// The badge's whole width: its gap, its chrome, and its text.
fn badge_width(badge: Option<&str>, measure: Measure<'_>) -> f32 {
    badge.map_or(0.0, |badge| {
        BADGE_GAP + tag_chrome() + measure(badge, BADGE_FONT_SIZE)
    })
}

/// One chip's widths: the label measured at the chip's font, the
/// chrome and the badge added. Elided, the label keeps at least its
/// ellipsis and gives up the other half.
fn chip_width(chip: &ChipVm, flashing: bool, measure: Measure<'_>) -> ChipWidth {
    let label = if flashing {
        measure(COPIED_MARK, CHIP_FONT_SIZE)
    } else {
        chip.runs
            .iter()
            .map(|run| measure(&run.text, CHIP_FONT_SIZE))
            .sum()
    };
    ChipWidth {
        natural: tag_chrome() + label + badge_width(chip.badge.as_deref(), measure),
        elided: tag_chrome()
            + (label * 0.5).max(measure("…", CHIP_FONT_SIZE))
            + badge_width(chip.badge.as_deref(), measure),
    }
}

/// The band view: one standing band's chips, laid over the pure fit.
#[derive(IntoElement)]
pub(crate) struct BandView {
    id: String,
    edge: BandEdge,
    height_px: u32,
    /// The width the fit decides against: the band's own laid width
    /// as the last frame recorded it.
    width: f32,
    chips: Vec<ChipVm>,
    /// The strip pair the tab strip paints in.
    strip: gpui::Hsla,
    fg: gpui::Hsla,
    font: gpui::Font,
    /// The chip flashing its `✓` (the copy's confirm); the shell owns
    /// the timing and hands the fresh value per frame.
    copied: Option<ChipKey>,
    /// Where the band writes the width it was laid at, each frame: the
    /// next frame's fit reads it. A `RenderOnce` element cannot know
    /// its width before layout, so the fit is one frame late, and the
    /// shell hands the window's bounds until the first frame lands.
    /// The caller keeps one cell per band across frames: a fresh cell
    /// each frame reads as a width that always moved, and the recorder
    /// below asks for frames without end.
    laid_width: Rc<Cell<f32>>,
    /// Every chip's click, with the chip's address and what it does.
    on_press: Rc<ChipPressFn>,
    /// Every move of the handle's drag: the band's id and the height
    /// the pointer's travel asks for, unclamped.
    on_resize: BandFn<f32>,
    /// A press on a row of the band's menu: the band's id and the
    /// pick.
    on_menu_pick: BandFn<BandMenuPick>,
}

impl BandView {
    #[expect(
        clippy::too_many_arguments,
        reason = "one element's whole input, each field its own value: the view has no earlier caller to group them for"
    )]
    pub(crate) fn new(
        id: &str,
        edge: BandEdge,
        height_px: u32,
        width: f32,
        chips: Vec<ChipVm>,
        strip: gpui::Hsla,
        fg: gpui::Hsla,
        font: gpui::Font,
        laid_width: Rc<Cell<f32>>,
    ) -> Self {
        Self {
            id: id.to_owned(),
            edge,
            height_px,
            width,
            chips,
            strip,
            fg,
            font,
            copied: None,
            laid_width,
            on_press: Rc::new(|_, _, _, _: &mut gpui::App| {}),
            on_resize: Rc::new(|_, _, _, _: &mut gpui::App| {}),
            on_menu_pick: Rc::new(|_, _, _, _: &mut gpui::App| {}),
        }
    }

    pub(crate) fn copied(mut self, copied: Option<ChipKey>) -> Self {
        self.copied = copied;
        self
    }

    pub(crate) fn on_press(
        mut self,
        on_press: impl Fn(&ChipKey, &ChipClick, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_press = Rc::new(on_press);
        self
    }

    /// Every move of the handle's drag, with the band's id and the
    /// height the pointer's travel asks for, unclamped.
    pub(crate) fn on_resize(
        mut self,
        on_resize: impl Fn(&str, f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_resize = Rc::new(on_resize);
        self
    }

    /// A press on a row of the band's menu, with the band's id and
    /// the pick.
    pub(crate) fn on_menu_pick(
        mut self,
        on_menu_pick: impl Fn(&str, BandMenuPick, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_menu_pick = Rc::new(on_menu_pick);
        self
    }
}

/// What a press on a row of the band's menu does (panel-bands ruling
/// 30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BandMenuPick {
    MoveToTop,
    MoveToBottom,
    Hide,
    NewTab,
    PastedImages,
    Settings,
}

/// One row of the band's menu: its label, the pick a press publishes,
/// whether it renders active, and whether a separator renders above
/// it. Plain data, composed headless.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BandMenuRow {
    pub(crate) label: String,
    pub(crate) pick: BandMenuPick,
    pub(crate) enabled: bool,
    pub(crate) separated: bool,
}

/// The band's menu rows for a band at `edge` (panel-bands ruling 30):
/// the band's three doors, Move to top, Move to bottom, and Hide, then
/// a divider and the strip's own three, New Tab, Pasted Images…, and
/// Settings… — the pasted chip was the images panel's only mouse door.
/// A move to the edge the band stands at is muted, the tab menu's rule.
pub(crate) fn band_menu_rows(edge: BandEdge) -> Vec<BandMenuRow> {
    let row = |label: &str, pick: BandMenuPick, enabled: bool, separated: bool| BandMenuRow {
        label: label.to_owned(),
        pick,
        enabled,
        separated,
    };
    vec![
        row(
            "Move to top",
            BandMenuPick::MoveToTop,
            edge != BandEdge::Top,
            false,
        ),
        row(
            "Move to bottom",
            BandMenuPick::MoveToBottom,
            edge != BandEdge::Bottom,
            false,
        ),
        row("Hide", BandMenuPick::Hide, true, false),
        row("New Tab", BandMenuPick::NewTab, true, true),
        row("Pasted Images…", BandMenuPick::PastedImages, true, false),
        row("Settings…", BandMenuPick::Settings, true, false),
    ]
}

/// One chip as an element: the Kit Tag carrying the label, in a box
/// the fit sized when it elided the chip; the small Tag carrying the
/// badge; and the wrapper that takes the click and the hover, since
/// the Tag itself carries no id.
fn paint_chip(
    chip: &ChipVm,
    width: ChipWidth,
    elided: bool,
    flashing: bool,
    measure: Measure<'_>,
    on_press: &Rc<ChipPressFn>,
) -> AnyElement {
    let ChipKey { view, chip: id } = &chip.key;
    let selector: Rc<str> = format!("band-chip-{view}-{id}").into();
    let mut label = div().flex().flex_row().items_center();
    if elided {
        let box_width = width.elided - tag_chrome() - badge_width(chip.badge.as_deref(), measure);
        label = label.w(px(box_width)).truncate();
    }
    if flashing {
        label = label.child(COPIED_MARK.to_owned());
    } else {
        label = label.children(
            chip.runs
                .iter()
                .map(|run| div().child(run.text.clone()).text_color(run.color)),
        );
    }
    // The chip is the Kit Tag, its class resolved into the Tag's
    // custom colors; the padding and size are the band's own so the
    // measured width and the painted one agree.
    let tag = Tag::custom(chip.fill, chip.text, chip.outline)
        .px(px(CHIP_PAD))
        .py(px(2.))
        .text_size(px(CHIP_FONT_SIZE))
        .child(label);
    let mut element = div()
        .id(ElementId::Name(selector.to_string().into()))
        .debug_selector({
            let selector = Rc::clone(&selector);
            move || selector.to_string()
        })
        .cursor_pointer()
        .flex()
        .flex_none()
        .on_click({
            let key = chip.key.clone();
            let click = chip.click.clone();
            let on_press = Rc::clone(on_press);
            move |_, window, cx| on_press(&key, &click, window, cx)
        });
    if let Some(tip) = &chip.tip {
        // The hover tip is the Kit Tooltip, through gpui's own.
        let tip: Rc<str> = tip.as_str().into();
        element = element.tooltip({
            move |window, cx| {
                let tip = Rc::clone(&tip);
                Tooltip::element(move |_, _| {
                    div()
                        .debug_selector(|| "band-tip".to_owned())
                        .child(tip.as_ref().to_owned())
                })
                .build(window, cx)
            }
        });
    }
    element
        .child(tag)
        .when_some(chip.badge.as_deref(), |this, badge| {
            this.child(
                Tag::secondary()
                    .with_size(Size::Small)
                    .text_size(px(BADGE_FONT_SIZE))
                    .child(badge.to_owned()),
            )
        })
        .into_any_element()
}

impl gpui::RenderOnce for BandView {
    #[expect(
        clippy::too_many_lines,
        reason = "one frame's whole paint: measure, fit, and one element per chip"
    )]
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            edge,
            height_px,
            width,
            chips,
            strip,
            fg,
            font,
            copied,
            laid_width,
            on_press,
            on_resize,
            on_menu_pick,
        } = self;
        let text_system = window.text_system().clone();
        let measure_font = font.clone();
        let measure = move |text: &str, size: f32| -> f32 {
            if text.is_empty() {
                return 0.0;
            }
            let run = TextRun {
                len: text.len(),
                font: measure_font.clone(),
                color: fg,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            text_system
                .shape_line(text.to_owned().into(), px(size), &[run], None)
                .width
                .as_f32()
        };
        // No Kit component lays "the longest chip elides first, then
        // chips drop from the end": the fit is the module's own, in
        // panels.rs.
        let widths: Vec<ChipWidth> = chips
            .iter()
            .map(|chip| chip_width(chip, copied.as_ref() == Some(&chip.key), &measure))
            .collect();
        #[expect(
            clippy::cast_precision_loss,
            reason = "a px height from a u32 memory: f32's mantissa is exact for any band height"
        )]
        let height = height_px as f32;
        let rows = fit_chips(
            width - 2.0 * BAND_PAD,
            band_rows(height_px),
            CHIP_GAP,
            &widths,
            |&width| width,
        );
        let band_id = id.clone();
        // The root has no padding, so the recorder's overlay below is
        // the band's own width. The rows live in a padded child,
        // which keeps the handle its room at the band's edge.
        let mut band = div()
            .id(ElementId::Name(format!("band-{id}").into()))
            .debug_selector(move || format!("band-{band_id}"))
            .relative()
            .w_full()
            .h(px(height))
            .flex_none()
            .overflow_hidden()
            .bg(strip)
            .font(font.clone());
        // The hairline always draws on the edge facing the pane: the
        // band's top when it sits at the column's bottom, its bottom
        // otherwise, the tab strip's own rule. The Kit's standalone
        // resize handle hugs that same edge from inside, so the rows
        // keep it its room there.
        let hairline = gpui::Hsla {
            a: tab_bar::BORDER_ALPHA,
            ..fg
        };
        let mut content = div().flex().flex_col().size_full();
        let handle_edge = match edge {
            BandEdge::Bottom => {
                band = band.border_t(px(1.)).border_color(hairline);
                content = content.pt(px(HANDLE_ROOM));
                HandleEdge::Leading
            }
            BandEdge::Top => {
                band = band.border_b(px(1.)).border_color(hairline);
                content = content.pb(px(HANDLE_ROOM));
                HandleEdge::Trailing
            }
        };
        for row in rows {
            let mut line = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(CHIP_GAP))
                .h(px(ROW_HEIGHT - HANDLE_ROOM))
                .px(px(BAND_PAD))
                .flex_none();
            for place in row {
                let chip = &chips[place.index];
                line = line.child(paint_chip(
                    chip,
                    widths[place.index],
                    place.elided,
                    copied.as_ref() == Some(&chip.key),
                    &measure,
                    &on_press,
                ));
            }
            content = content.child(line);
        }
        let band = band.child(content);
        // The handle's drag: the band's root hears the `BandDrag` the
        // handle carries, and each move reaches the shell with the
        // height the pointer's travel asks for. What a drag resizes is
        // the shell's. A root hears every band's drag, inside or
        // outside the band, so long as one is on: the payload's id
        // says whose it is, and another band's is not this one's.
        let drag_id = id.clone();
        let band = band
            .on_drag_move(move |event: &gpui::DragMoveEvent<BandDrag>, window, cx| {
                let drag = event.drag(cx);
                if drag.id != *drag_id {
                    return;
                }
                let height = drag.height_at(f32::from(event.event.position.y));
                on_resize(&drag_id, height, window, cx);
            })
            .child(
                resize_handle::<BandDrag, BandDrag>(
                    ElementId::Name(format!("band-handle-{id}").into()),
                    gpui::Axis::Vertical,
                )
                .inside(handle_edge)
                .on_drag(
                    BandDrag {
                        id: id.clone(),
                        start_y: Cell::new(f32::NAN),
                        start_height: height_px,
                        edge,
                    },
                    |drag: &BandDrag, _position: &gpui::Point<Pixels>, window, cx: &mut App| {
                        // The move that begins the drag is none of the
                        // root's: it has no drag to hear yet. It needs no
                        // report, its travel being none; where the pointer
                        // stands is the drag's start. The constructor's own
                        // position is relative to the handle, so the
                        // window's is read.
                        drag.start_y.set(f32::from(window.mouse_position().y));
                        cx.new(|_| drag.clone())
                    },
                ),
            );
        // The recorder: an overlay the band's own size. It writes the
        // width it was laid at, and asks for one more frame only when
        // that width moved since the frame before, so the next
        // frame's fit reads the new width and then this stops. Asking
        // whenever the fit's width differed would never stop: an
        // update that redraws its windows would repaint, ask, and
        // repaint again for as long as the reader lags a frame.
        let band = band.child(
            canvas(
                move |bounds: Bounds<Pixels>, _, cx: &mut App| {
                    let laid = f32::from(bounds.size.width);
                    if laid > 0.0 && (laid - laid_width.replace(laid)).abs() > 0.5 {
                        cx.refresh_windows();
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .size_full(),
        );
        // The band's menu hangs on the band's root, so a right press
        // anywhere in the band opens it; a chip takes no menu of its
        // own. Nothing here stands it down: a pick dismisses it, the
        // Kit's own rule after an item's handler, and its open state is
        // the window's element state, which the drawer's hide takes
        // with the window.
        let menu_id = id.clone();
        band.context_menu(move |menu, _window, _cx| {
            let mut menu = menu;
            for row in band_menu_rows(edge) {
                if row.separated {
                    menu = menu.separator();
                }
                let (pick, on_menu_pick, menu_id) =
                    (row.pick, Rc::clone(&on_menu_pick), menu_id.clone());
                menu = menu.item(
                    PopupMenuItem::new(row.label)
                        .disabled(!row.enabled)
                        .on_click(move |_event, window, cx| {
                            on_menu_pick(&menu_id, pick, window, cx);
                        }),
                );
            }
            menu
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        Bounds, Context, Render, TestAppContext, VisualTestContext, WindowBounds, WindowOptions,
        point, px,
    };
    use std::cell::RefCell;
    use std::time::Duration;

    /// What the probe's chips reported, in click order.
    type Pressed = Rc<RefCell<Vec<(ChipKey, ChipClick)>>>;

    /// A window root that paints one band, built fresh each frame from
    /// what the probe holds.
    struct BandProbe {
        width: Option<f32>,
        chips: Vec<ChipVm>,
        height_px: u32,
        edge: BandEdge,
        copied: Option<ChipKey>,
        laid_width: Rc<Cell<f32>>,
        pressed: Pressed,
        /// The height each report of the handle's drag asked for.
        resized: Rc<RefCell<Vec<f32>>>,
        /// Whether a second band, `other`, stands under the first:
        /// its root hears a drag of the first one's handle too.
        neighbor: bool,
        /// What the neighbor's handle reported.
        neighbor_resized: Rc<RefCell<Vec<f32>>>,
        /// The neighbor's recorder, one cell across its frames, as a
        /// band's always is.
        neighbor_laid: Rc<Cell<f32>>,
    }

    impl Render for BandProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let pressed = Rc::clone(&self.pressed);
            let band = BandView::new(
                "test",
                self.edge,
                self.height_px,
                // The first frame guesses; the cell's width, once a
                // frame landed, is the fit's.
                if self.laid_width.get() > 0.0 {
                    self.laid_width.get()
                } else {
                    600.0
                },
                self.chips.clone(),
                gpui::black(),
                gpui::white(),
                gpui::Font::default(),
                Rc::clone(&self.laid_width),
            )
            .copied(self.copied.clone())
            .on_resize({
                let resized = Rc::clone(&self.resized);
                move |_, height, _, _| resized.borrow_mut().push(height)
            })
            .on_press(move |key, click, _, _| {
                pressed.borrow_mut().push((key.clone(), click.clone()));
            });
            let column = match self.width {
                Some(width) => div().w(px(width)),
                None => div().size_full(),
            };
            let column = column
                .debug_selector(|| "probe-column".to_owned())
                .child(band);
            let column = if self.neighbor {
                let neighbor_resized = Rc::clone(&self.neighbor_resized);
                column.child(
                    BandView::new(
                        "other",
                        BandEdge::Bottom,
                        28,
                        600.0,
                        Vec::new(),
                        gpui::black(),
                        gpui::white(),
                        gpui::Font::default(),
                        Rc::clone(&self.neighbor_laid),
                    )
                    .on_resize(move |_, height, _, _| neighbor_resized.borrow_mut().push(height)),
                )
            } else {
                column
            };
            div()
                .size_full()
                .debug_selector(|| "probe-root".to_owned())
                .child(column)
        }
    }

    /// A chip of one run, clicking through to its owner.
    fn chip(view: &str, id: &str, text: &str) -> ChipVm {
        ChipVm {
            key: ChipKey {
                view: view.to_owned(),
                chip: id.to_owned(),
            },
            runs: vec![StyledRun {
                text: text.to_owned(),
                color: gpui::white(),
                background: None,
                weight: None,
                slant: None,
                decoration: None,
            }],
            badge: None,
            tip: None,
            fill: gpui::rgb(0x30_30_30).into(),
            text: gpui::white(),
            outline: gpui::rgb(0x60_60_60).into(),
            click: ChipClick::Press,
        }
    }

    /// Open the probe over `chips`, and paint one frame.
    fn open(
        cx: &mut TestAppContext,
        probe: BandProbe,
        width: f32,
    ) -> (VisualTestContext, Rc<Cell<f32>>, Pressed) {
        let (laid, pressed) = (Rc::clone(&probe.laid_width), Rc::clone(&probe.pressed));
        let probe = cx.update(|cx| cx.new(|_| probe));
        let window = cx.update(|cx| {
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: point(px(0.), px(0.)),
                        size: gpui::size(px(width), px(80.)),
                    })),
                    ..Default::default()
                },
                |_window, _cx| probe.clone(),
            )
            .expect("the window opens")
        });
        let visual = VisualTestContext::from_window(window.into(), cx);
        // No draw of the helper's own: opening the window painted the
        // first frame on the window's guessed width, and a working
        // recorder asked for the frame that fits against the column,
        // which the open painted before it returned. A draw here
        // would repaint whatever the recorder did.
        (visual, laid, pressed)
    }

    fn draw(visual: &mut VisualTestContext) {
        visual.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    /// A named element's center.
    fn center(visual: &mut VisualTestContext, selector: &'static str) -> gpui::Point<Pixels> {
        let bounds = visual
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted"));
        bounds.center()
    }

    fn probe(chips: Vec<ChipVm>) -> BandProbe {
        BandProbe {
            width: None,
            chips,
            height_px: 28,
            edge: BandEdge::Bottom,
            copied: None,
            laid_width: Rc::new(Cell::new(0.0)),
            pressed: Rc::new(RefCell::new(Vec::new())),
            resized: Rc::new(RefCell::new(Vec::new())),
            neighbor: false,
            neighbor_resized: Rc::new(RefCell::new(Vec::new())),
            neighbor_laid: Rc::new(Cell::new(0.0)),
        }
    }

    #[gpui::test]
    fn a_band_lays_its_chips_in_order_inside_itself(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (mut visual, laid, _) = open(
            cx,
            probe(vec![
                chip("v", "a", "alpha"),
                chip("v", "b", "bravo"),
                chip("v", "c", "charlie"),
            ]),
            600.0,
        );
        let band = visual.debug_bounds("band-test").expect("the band painted");
        assert_eq!(band.size.width, px(600.0), "the band spans its column");
        assert_eq!(band.size.height, px(28.0), "one row at the default height");
        assert_eq!(laid.get(), 600.0, "the recorder holds the laid width");
        let last = ["band-chip-v-a", "band-chip-v-b", "band-chip-v-c"].map(|selector| {
            let bounds = visual
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector}"));
            assert!(
                bounds.origin.x >= band.origin.x
                    && bounds.origin.x + bounds.size.width <= band.origin.x + band.size.width
                    && bounds.origin.y >= band.origin.y
                    && bounds.origin.y + bounds.size.height <= band.origin.y + band.size.height,
                "{selector} paints inside the band: {bounds:?} in {band:?}"
            );
            bounds
        });
        assert!(
            last[0].origin.x < last[1].origin.x && last[1].origin.x < last[2].origin.x,
            "registration order, left to right"
        );
    }

    #[gpui::test]
    fn a_click_on_a_chip_reports_its_key_and_its_click(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let copy = ChipVm {
            click: ChipClick::Copy("/tmp/x".to_owned()),
            ..chip("v", "copy", "⧗ cargo")
        };
        let jump = ChipVm {
            click: ChipClick::Action(ChipAction::ScrollToBottom),
            ..chip("v", "jump", "↑ 12")
        };
        let (mut visual, _, pressed) = open(
            cx,
            probe(vec![copy, jump, chip("v", "plain", "idle")]),
            600.0,
        );
        for selector in ["band-chip-v-copy", "band-chip-v-jump", "band-chip-v-plain"] {
            let at = center(&mut visual, selector);
            visual.simulate_click(at, gpui::Modifiers::default());
            visual.run_until_parked();
        }
        assert_eq!(
            *pressed.borrow(),
            vec![
                (
                    chip("v", "copy", "").key,
                    ChipClick::Copy("/tmp/x".to_owned())
                ),
                (
                    chip("v", "jump", "").key,
                    ChipClick::Action(ChipAction::ScrollToBottom)
                ),
                (chip("v", "plain", "").key, ChipClick::Press),
            ],
            "each click reports its own chip and what it does"
        );
    }

    #[gpui::test]
    fn a_narrow_band_elides_then_drops_and_the_laid_width_feeds_the_next_frame(
        cx: &mut TestAppContext,
    ) {
        cx.update(gpui_component::init);
        // A wide window, a narrow column: the first frame's guess is
        // the window's, the next fits against the column.
        let mut probe = probe(vec![
            chip("v", "a", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            chip("v", "b", "bbbbbbbbbbbbbbbbbbbb"),
            chip("v", "c", "cccccccccccc"),
        ]);
        probe.width = Some(150.0);
        let (mut visual, laid, _) = open(cx, probe, 800.0);
        assert_eq!(
            laid.get(),
            150.0,
            "the recorder holds the column's width, not the window's"
        );
        let band = visual.debug_bounds("band-test").expect("the band painted");
        assert!(
            visual.debug_bounds("band-chip-v-c").is_none(),
            "the row overflowed past one elision: the last chip dropped"
        );
        for selector in ["band-chip-v-a", "band-chip-v-b"] {
            if let Some(bounds) = visual.debug_bounds(selector) {
                assert!(
                    bounds.origin.x + bounds.size.width <= band.origin.x + band.size.width,
                    "{selector} ends inside the band: {bounds:?} in {band:?}"
                );
            }
        }
    }

    #[gpui::test]
    fn a_taller_band_wraps_onto_a_second_row(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let mut probe = probe(vec![
            chip("v", "a", "alpha"),
            chip("v", "b", "bravo"),
            chip("v", "c", "charlie"),
            chip("v", "d", "delta"),
        ]);
        probe.width = Some(150.0);
        probe.height_px = 56;
        let (mut visual, _, _) = open(cx, probe, 800.0);
        assert_eq!(
            visual.debug_bounds("band-test").expect("band").size.height,
            px(56.0)
        );
        let (c, d) = (
            visual.debug_bounds("band-chip-v-c").expect("c wraps"),
            visual.debug_bounds("band-chip-v-d").expect("d wraps"),
        );
        assert!(
            c.origin.y >= px(28.0) && d.origin.y >= px(28.0),
            "the second row: {c:?} {d:?}"
        );
    }

    #[gpui::test]
    fn a_chips_tip_paints_on_hover(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let tip = ChipVm {
            tip: Some("Click to copy".to_owned()),
            ..chip("v", "cwd", "~/src")
        };
        let (mut visual, _, _) = open(cx, probe(vec![tip]), 600.0);
        assert!(
            visual.debug_bounds("band-tip").is_none(),
            "no tip before the hover"
        );
        let at = center(&mut visual, "band-chip-v-cwd");
        visual.simulate_mouse_move(at, None, gpui::Modifiers::default());
        visual.executor().advance_clock(Duration::from_secs(1));
        visual.run_until_parked();
        draw(&mut visual);
        assert!(
            visual.debug_bounds("band-tip").is_some(),
            "the hover tip stands"
        );
    }

    // --- the band's controls (panel-bands, PB8) ---

    /// The menu's rows as `(label, enabled, separated)`.
    fn menu_rows(edge: BandEdge) -> Vec<(String, bool, bool)> {
        band_menu_rows(edge)
            .into_iter()
            .map(|row| (row.label, row.enabled, row.separated))
            .collect()
    }

    #[test]
    fn the_band_menu_lists_its_three_doors_then_the_strip_s() {
        assert_eq!(
            band_menu_rows(BandEdge::Bottom)
                .into_iter()
                .map(|row| row.pick)
                .collect::<Vec<_>>(),
            [
                BandMenuPick::MoveToTop,
                BandMenuPick::MoveToBottom,
                BandMenuPick::Hide,
                BandMenuPick::NewTab,
                BandMenuPick::PastedImages,
                BandMenuPick::Settings,
            ],
            "six rows: the band's three, then the strip's doors"
        );
        assert_eq!(
            menu_rows(BandEdge::Bottom),
            [
                ("Move to top".to_owned(), true, false),
                ("Move to bottom".to_owned(), false, false),
                ("Hide".to_owned(), true, false),
                ("New Tab".to_owned(), true, true),
                ("Pasted Images…".to_owned(), true, false),
                ("Settings…".to_owned(), true, false),
            ],
            "a band at the bottom edge cannot move to the bottom: muted, the tab menu's rule"
        );
        assert_eq!(
            menu_rows(BandEdge::Top),
            [
                ("Move to top".to_owned(), false, false),
                ("Move to bottom".to_owned(), true, false),
                ("Hide".to_owned(), true, false),
                ("New Tab".to_owned(), true, true),
                ("Pasted Images…".to_owned(), true, false),
                ("Settings…".to_owned(), true, false),
            ]
        );
    }

    /// The height a drag asks for is the start's, moved by the
    /// pointer's travel: toward the band's far edge it grows the band,
    /// away it shrinks, and past that edge it asks for less than
    /// nothing, which the band's clamp floors.
    #[test]
    fn a_drag_grows_the_band_by_the_pointer_s_travel_toward_its_far_edge() {
        let began = |edge| BandDrag {
            id: "test".to_owned(),
            start_y: Cell::new(500.),
            start_height: 28,
            edge,
        };
        let bottom = began(BandEdge::Bottom);
        assert_eq!(bottom.height_at(472.), 56., "the pointer 28 px up");
        assert_eq!(bottom.height_at(528.), 0., "28 px down: the whole height");
        assert_eq!(
            bottom.height_at(600.),
            -72.,
            "72 px down: past the far edge"
        );
        let top = began(BandEdge::Top);
        assert_eq!(top.height_at(528.), 56., "the pointer 28 px down");
        assert_eq!(top.height_at(472.), 0., "28 px up: the whole height");
    }

    /// Press the band's handle, drag through `offsets` from the
    /// press, a draw after each move, and release. The handle hugs
    /// the band's top edge, its pane-facing one for a band at the
    /// column's bottom, and its bottom edge for a band at the top:
    /// the hairline and 4 px.
    fn drag_the_handle(visual: &mut VisualTestContext, offsets: &[f32], at_bottom: bool) {
        let band = visual.debug_bounds("band-test").expect("the band painted");
        let y = if at_bottom {
            band.origin.y + band.size.height - px(2.)
        } else {
            band.origin.y + px(2.)
        };
        let press = point(band.origin.x + px(100.), y);
        visual.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
        draw(visual);
        for offset in offsets {
            visual.simulate_mouse_move(
                point(press.x, press.y + px(*offset)),
                Some(gpui::MouseButton::Left),
                gpui::Modifiers::default(),
            );
            draw(visual);
        }
        visual.simulate_mouse_up(press, gpui::MouseButton::Left, gpui::Modifiers::default());
        draw(visual);
    }

    #[gpui::test]
    fn a_drag_on_the_handle_asks_for_a_height_per_move_until_the_release(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        // A neighbor stands under the band: its root hears the drag
        // as well, and keeps still, the drag not being its own.
        let mut bottom = probe(vec![chip("v", "a", "alpha")]);
        bottom.neighbor = true;
        let resized = Rc::clone(&bottom.resized);
        let neighbor = Rc::clone(&bottom.neighbor_resized);
        let (mut visual, _, _) = open(cx, bottom, 600.0);
        drag_the_handle(&mut visual, &[-20., -40., -60.], false);
        assert_eq!(
            *resized.borrow(),
            vec![48., 68.],
            "the band's 28 px grown by each move's travel: the move that begins the drag has none, and reports nothing"
        );
        assert!(
            neighbor.borrow().is_empty(),
            "another band's root hears the drag and reports nothing: {:?}",
            neighbor.borrow()
        );
        // A press off the handle is a chip's business: no report.
        let before = resized.borrow().len();
        let on_chip = center(&mut visual, "band-chip-v-a");
        visual.simulate_mouse_down(on_chip, gpui::MouseButton::Left, gpui::Modifiers::default());
        draw(&mut visual);
        visual.simulate_mouse_move(
            point(on_chip.x, on_chip.y - px(30.)),
            Some(gpui::MouseButton::Left),
            gpui::Modifiers::default(),
        );
        draw(&mut visual);
        visual.simulate_mouse_up(on_chip, gpui::MouseButton::Left, gpui::Modifiers::default());
        draw(&mut visual);
        assert_eq!(
            resized.borrow().len(),
            before,
            "the chip's area is no handle"
        );

        // A band at the column's top keeps its handle at its bottom
        // edge: a drag down grows it, and its top edge is no handle.
        let mut top = probe(vec![chip("v", "a", "alpha")]);
        top.edge = BandEdge::Top;
        let resized = Rc::clone(&top.resized);
        let (mut visual, _, _) = open(cx, top, 600.0);
        drag_the_handle(&mut visual, &[-20., -40.], false);
        assert!(
            resized.borrow().is_empty(),
            "the top edge of a band at the top is no handle"
        );
        drag_the_handle(&mut visual, &[20., 40., 60.], true);
        assert_eq!(
            *resized.borrow(),
            vec![48., 68.],
            "grown by the travel down"
        );
    }
}
