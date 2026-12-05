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

use dropterm::core::slots::{ChipAction, SlotColor};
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

use crate::panels::{BandEdge, ChipWidth, band_rows, fit_chips_leading, rows_height};
use crate::tab_bar;

/// One chip row's height unit, and so the default band's whole height.
pub(crate) const ROW_HEIGHT: f32 = 28.0;

/// The room the band's pane-facing edge keeps for its hairline and
/// the Kit's resize handle: the handle is 1 px plus 4 px of padding.
pub(crate) const HANDLE_ROOM: f32 = 5.0;

/// The hairline a band draws on the edge facing the pane: taken out
/// of the content's lane, beside the handle's room.
pub(crate) const HAIRLINE: f32 = 1.0;

/// The height a band leaves its content (tab-rows spec): the band's
/// own less the hairline and the handle's lane, which no row lays in.
#[expect(
    clippy::cast_precision_loss,
    reason = "a px height from a u32 band height: f32's mantissa is exact for any band height"
)]
pub(crate) fn lane_height(band_height_px: u32) -> f32 {
    band_height_px as f32 - HAIRLINE - HANDLE_ROOM
}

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
pub(crate) type ChipPressFn = dyn Fn(&ChipKey, &ChipClick, &mut Window, &mut App);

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

/// A chip's address: the surface it lays on and its own id, which is
/// also the press event's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChipKey {
    pub seat: ChipSeat,
    pub chip: String,
}

/// Where a chip lays: a plugin view seated in a band, or a tab row
/// (tab-rows spec).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChipSeat {
    View(String),
    Tab(u32),
}

impl ChipSeat {
    /// The seat's name in a painted chip's selector and its log lines.
    pub(crate) fn label(&self) -> String {
        match self {
            Self::View(view) => view.clone(),
            Self::Tab(tab) => format!("tab-{tab}"),
        }
    }
}

/// What a click on a chip does, all of it in the shell (panel-bands
/// decision 7): `copy` and `action` send nothing to Lua.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChipClick {
    Copy(String),
    Action(ChipAction),
    Press,
    /// The shell's own progress chip (panel-bands decision 8): the
    /// shell forks on the standing item, the cancel intent while it is
    /// cancellable and a copy of the label otherwise.
    Progress,
    /// A chip with no verb: it reports a fact a click cannot act on, a
    /// paste's refusal verdict. It paints with no pointer and reports
    /// no press.
    Inert,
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
    /// How many of the leading chips drop first when the band
    /// overflows (panel-bands decision 8): the shell's own chips.
    drops_first: usize,
    /// The most the band grows to on its own, in px: the shell hands
    /// half the column, the cap a drag clamps to. A band's `height_px`
    /// is a floor under its chips (the owner's ruling of 2026-12-03):
    /// the fit takes a row for each row the taller of the two allows,
    /// and the band stands at the rows the fit took, so chips wrap
    /// until the cap and elide and drop past it. Unset, nothing caps
    /// the growth.
    cap_px: u32,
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
            drops_first: 0,
            cap_px: u32::MAX,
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

    /// The first `count` chips give their seats first, in order, when
    /// the band overflows.
    pub(crate) fn drops_first(mut self, count: usize) -> Self {
        self.drops_first = count;
        self
    }

    /// The most the band grows to on its own, in px.
    pub(crate) fn grows_to(mut self, cap_px: u32) -> Self {
        self.cap_px = cap_px;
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
/// Settings…: the pasted chip was the images panel's only mouse door.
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

/// The text measurer the chips are sized with: one run in the band's
/// font, laid at `size`.
fn chip_measure(
    font: gpui::Font,
    fg: gpui::Hsla,
    window: &Window,
) -> impl Fn(&str, f32) -> f32 + use<> {
    let text_system = window.text_system().clone();
    move |text: &str, size: f32| -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color: fg,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        text_system
            .shape_line(text.to_owned().into(), px(size), &[run], None)
            .width
            .as_f32()
    }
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
    let seat = chip.key.seat.label();
    let id = &chip.key.chip;
    let selector: Rc<str> = format!("band-chip-{seat}-{id}").into();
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
        .flex()
        .flex_none();
    if !matches!(chip.click, ChipClick::Inert) {
        element = element.cursor_pointer().on_click({
            let key = chip.key.clone();
            let click = chip.click.clone();
            let on_press = Rc::clone(on_press);
            move |_, window, cx| on_press(&key, &click, window, cx)
        });
    }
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
            this.child(badge_tag(badge))
        })
        .into_any_element()
}

/// A text badge, a chip's or a tab row's (panel-bands decision 13):
/// the Kit's small secondary `Tag`. The Kit's `Badge` has a count, a
/// dot, or an icon, and no text form.
pub(crate) fn badge_tag(badge: &str) -> Tag {
    Tag::secondary()
        .with_size(Size::Small)
        .text_size(px(BADGE_FONT_SIZE))
        .child(badge.to_owned())
}

impl gpui::RenderOnce for BandView {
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
            drops_first,
            cap_px,
            laid_width,
            on_press,
            on_resize,
            on_menu_pick,
        } = self;
        let measure = chip_measure(font.clone(), fg, window);
        // No Kit component lays "the longest chip elides first, then
        // chips drop from the end": the fit is the module's own, in
        // panels.rs.
        let widths: Vec<ChipWidth> = chips
            .iter()
            .map(|chip| chip_width(chip, copied.as_ref() == Some(&chip.key), &measure))
            .collect();
        // A floor remembered from a taller column keeps its rows above
        // the cap: the fit lays against whichever of the two allows
        // more.
        let room = band_rows(height_px.max(cap_px));
        let rows = fit_chips_leading(
            width - 2.0 * BAND_PAD,
            room,
            CHIP_GAP,
            &widths,
            |&width| width,
            drops_first,
        );
        let height_px = height_px.max(rows_height(rows.len()));
        let mut content = div().flex().flex_col().size_full();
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
        // The recorder: an overlay the band's own size. It writes the
        // width it was laid at, and asks for one more frame only when
        // that width moved since the frame before, so the next
        // frame's fit reads the new width and then this stops. Asking
        // whenever the fit's width differed would never stop: an
        // update that redraws its windows would repaint, ask, and
        // repaint again for as long as the reader lags a frame.
        let content = content.child(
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
        BandFrame::new(
            &id,
            edge,
            height_px,
            strip,
            fg,
            font,
            content.into_any_element(),
        )
        .callbacks(on_resize, on_menu_pick)
    }
}

/// A plugin view's chip standing in the strip band (panel-bands
/// decision 12): a view docked there lays its chips beside the tab
/// rows, each at the width it is written. The strip is one row with
/// no fit of its own, so a docked chip neither elides nor drops.
#[derive(IntoElement)]
pub(crate) struct DockedChip {
    chip: ChipVm,
    /// Whether the chip flashes its `✓`, the copy's confirm.
    flashing: bool,
    font: gpui::Font,
    fg: gpui::Hsla,
    on_press: Rc<ChipPressFn>,
}

impl DockedChip {
    pub(crate) fn new(
        chip: ChipVm,
        flashing: bool,
        font: gpui::Font,
        fg: gpui::Hsla,
        on_press: Rc<ChipPressFn>,
    ) -> Self {
        Self {
            chip,
            flashing,
            font,
            fg,
            on_press,
        }
    }
}

impl gpui::RenderOnce for DockedChip {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let measure = chip_measure(self.font, self.fg, window);
        let width = chip_width(&self.chip, self.flashing, &measure);
        paint_chip(
            &self.chip,
            width,
            false,
            self.flashing,
            &measure,
            &self.on_press,
        )
    }
}

/// A tab row's chip (tab-rows spec): a replaced tab lays its rows
/// inside the app's own row, and a chip among them paints as a docked
/// one does, at the width it is written. Its left press stops at the
/// chip, as the close glyph's does, so the row's own select, drag, and
/// rename never run under it; the click still fires on release.
#[derive(IntoElement)]
pub(crate) struct TabChip {
    /// The row's tab: the selector's first part.
    tab: u32,
    chip: ChipVm,
    /// Whether the chip flashes its `✓`, the copy's confirm.
    flashing: bool,
    font: gpui::Font,
    fg: gpui::Hsla,
    on_press: Rc<ChipPressFn>,
}

impl TabChip {
    pub(crate) fn new(
        tab: u32,
        chip: ChipVm,
        flashing: bool,
        font: gpui::Font,
        fg: gpui::Hsla,
        on_press: Rc<ChipPressFn>,
    ) -> Self {
        Self {
            tab,
            chip,
            flashing,
            font,
            fg,
            on_press,
        }
    }
}

impl gpui::RenderOnce for TabChip {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let measure = chip_measure(self.font, self.fg, window);
        let width = chip_width(&self.chip, self.flashing, &measure);
        let selector: Rc<str> = format!("tab-chip-{}-{}", self.tab, self.chip.key.chip).into();
        div()
            .debug_selector({
                let selector = Rc::clone(&selector);
                move || selector.to_string()
            })
            .flex_none()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(paint_chip(
                &self.chip,
                width,
                false,
                self.flashing,
                &measure,
                &self.on_press,
            ))
    }
}

/// A band's frame (panel-bands): the root every band's content paints
/// in. The hairline draws on the edge facing the pane, the Kit's
/// resize handle rides that edge inside a lane no content lays in,
/// and a right press anywhere opens the band's menu. The content is
/// the band's own: the chips' rows, or the strip's section.
#[derive(IntoElement)]
pub(crate) struct BandFrame {
    id: String,
    edge: BandEdge,
    height_px: u32,
    strip: gpui::Hsla,
    fg: gpui::Hsla,
    font: gpui::Font,
    content: AnyElement,
    /// Every move of the handle's drag: the band's id and the height
    /// the pointer's travel asks for, unclamped.
    on_resize: BandFn<f32>,
    /// A press on a row of the band's menu: the band's id and the
    /// pick.
    on_menu_pick: BandFn<BandMenuPick>,
}

impl BandFrame {
    pub(crate) fn new(
        id: &str,
        edge: BandEdge,
        height_px: u32,
        strip: gpui::Hsla,
        fg: gpui::Hsla,
        font: gpui::Font,
        content: AnyElement,
    ) -> Self {
        Self {
            id: id.to_owned(),
            edge,
            height_px,
            strip,
            fg,
            font,
            content,
            on_resize: Rc::new(|_, _, _, _: &mut gpui::App| {}),
            on_menu_pick: Rc::new(|_, _, _, _: &mut gpui::App| {}),
        }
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

    /// Both callbacks as a band view holds them, shared.
    pub(crate) fn callbacks(
        mut self,
        on_resize: BandFn<f32>,
        on_menu_pick: BandFn<BandMenuPick>,
    ) -> Self {
        self.on_resize = on_resize;
        self.on_menu_pick = on_menu_pick;
        self
    }
}

impl gpui::RenderOnce for BandFrame {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            edge,
            height_px,
            strip,
            fg,
            font,
            content,
            on_resize,
            on_menu_pick,
        } = self;
        #[expect(
            clippy::cast_precision_loss,
            reason = "a px height from a u32 memory: f32's mantissa is exact for any band height"
        )]
        let height = height_px as f32;
        let band_id = id.clone();
        // The root has no padding, so an overlay the size of it (the
        // chips' recorder) is the band's own width.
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
        // resize handle hugs that same edge from inside.
        let hairline = gpui::Hsla {
            a: tab_bar::BORDER_ALPHA,
            ..fg
        };
        let handle_edge = match edge {
            BandEdge::Bottom => {
                band = band.border_t(px(HAIRLINE)).border_color(hairline);
                HandleEdge::Leading
            }
            BandEdge::Top => {
                band = band.border_b(px(HAIRLINE)).border_color(hairline);
                HandleEdge::Trailing
            }
        };
        // Every content lays inside the handle's lane (panel-bands
        // decision 25): the Kit's handle rides the pane-facing edge
        // from inside and takes the press there, so a chip or a tab
        // row never lays under it.
        let mut lane = div().flex().flex_col().size_full();
        match edge {
            BandEdge::Bottom => lane = lane.pt(px(HANDLE_ROOM)),
            BandEdge::Top => lane = lane.pb(px(HANDLE_ROOM)),
        }
        let band = band.child(lane.child(content));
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

// --- the color words (styled-status-slot, style-engine SE2) ---

/// The styled runs' palette (styled-status-slot, style-engine SE2):
/// the script-facing color words a chip's class resolves through. The
/// scheme's ANSI words; `accent`, which rides the scheme's
/// `BrightBlue` (`theme_gen`'s own accent mapping); `attention`, the
/// scheme's red by the strip's luminance; `fg`, the pane-derived
/// foreground an unstyled run paints with; and `bg`, the worn scheme's
/// background (the one addition chrome rules need).
/// One source, built once per render at the band's composition site;
/// resolution never invents a second theme path.
pub(crate) struct ScriptPalette {
    /// The pane-derived foreground, the unstyled run's color.
    pub fg: gpui::Hsla,
    /// The worn scheme's background, the `bg` token's color.
    pub bg: gpui::Hsla,
    /// The `attention` token: the scheme's red, picked by the
    /// background's luminance ([`attention_color`]).
    attention: gpui::Hsla,
    black: gpui::Hsla,
    red: gpui::Hsla,
    green: gpui::Hsla,
    yellow: gpui::Hsla,
    blue: gpui::Hsla,
    magenta: gpui::Hsla,
    cyan: gpui::Hsla,
    white: gpui::Hsla,
    bright_black: gpui::Hsla,
    bright_red: gpui::Hsla,
    bright_green: gpui::Hsla,
    bright_yellow: gpui::Hsla,
    bright_blue: gpui::Hsla,
    bright_magenta: gpui::Hsla,
    bright_cyan: gpui::Hsla,
    bright_white: gpui::Hsla,
}

impl ScriptPalette {
    /// Resolve from the pane's effective scheme (the same `Colors`
    /// the strip pair derives from), the band's foreground, and the
    /// worn scheme's background, the `bg` token's color. A scheme
    /// slot standing empty resolves to the foreground: the word is
    /// known, the scheme just has nothing for it.
    pub fn resolve(
        colors: &alacritty_terminal::term::color::Colors,
        fg: gpui::Hsla,
        bg: gpui::Hsla,
    ) -> Self {
        use alacritty_terminal::vte::ansi::NamedColor::{
            Black, Blue, BrightBlack, BrightBlue, BrightCyan, BrightGreen, BrightMagenta,
            BrightRed, BrightWhite, BrightYellow, Cyan, Green, Magenta, Red, White, Yellow,
        };
        let scheme = |named: alacritty_terminal::vte::ansi::NamedColor| {
            colors[named].map(|rgb| tab_bar::hsla(rgb.r, rgb.g, rgb.b))
        };
        let pick = |named: alacritty_terminal::vte::ansi::NamedColor| scheme(named).unwrap_or(fg);
        Self {
            fg,
            bg,
            attention: attention_color(scheme(Red), scheme(BrightRed), fg, bg),
            black: pick(Black),
            red: pick(Red),
            green: pick(Green),
            yellow: pick(Yellow),
            blue: pick(Blue),
            magenta: pick(Magenta),
            cyan: pick(Cyan),
            white: pick(White),
            bright_black: pick(BrightBlack),
            bright_red: pick(BrightRed),
            bright_green: pick(BrightGreen),
            bright_yellow: pick(BrightYellow),
            bright_blue: pick(BrightBlue),
            bright_magenta: pick(BrightMagenta),
            bright_cyan: pick(BrightCyan),
            bright_white: pick(BrightWhite),
        }
    }

    /// Resolve from the pane's effective scheme alone: the `fg` token
    /// is the strip pair's foreground (picked by the background's
    /// luminance), the `bg` token the pane's own background — the one
    /// construction every shell surface shares, so a token can never
    /// disagree between the band, the rails, and Settings. Callers
    /// that also paint the strip keep `strip_pair`'s first slot
    /// themselves.
    pub fn from_scheme(colors: &alacritty_terminal::term::color::Colors) -> Self {
        let pane_background = colors[alacritty_terminal::vte::ansi::NamedColor::Background];
        let (_, fg) = tab_bar::strip_pair(pane_background);
        let bg = pane_background.map_or(tab_bar::hsla(0, 0, 0), |rgb| {
            tab_bar::hsla(rgb.r, rgb.g, rgb.b)
        });
        Self::resolve(colors, fg, bg)
    }

    /// The palette's word → its color; an unknown word is `None`
    /// (the caller renders the run unstyled).
    pub fn color(&self, token: &str) -> Option<gpui::Hsla> {
        let color = match token {
            "accent" | "bright_blue" => self.bright_blue,
            "attention" => self.attention,
            "bg" => self.bg,
            "fg" => self.fg,
            "black" => self.black,
            "red" => self.red,
            "green" => self.green,
            "yellow" => self.yellow,
            "blue" => self.blue,
            "magenta" => self.magenta,
            "cyan" => self.cyan,
            "white" => self.white,
            "bright_black" => self.bright_black,
            "bright_red" => self.bright_red,
            "bright_green" => self.bright_green,
            "bright_yellow" => self.bright_yellow,
            "bright_magenta" => self.bright_magenta,
            "bright_cyan" => self.bright_cyan,
            "bright_white" => self.bright_white,
            _ => return None,
        };
        Some(color)
    }
}

/// One styled run the painter mounts (styled-status-slot, SE2): the
/// run's composed text (the `icon` declaration's glyph already in),
/// its resolved color, and the rest of the resolved cascade in
/// engine words, which the view maps onto the gpui styled-text
/// methods.
#[derive(Debug, Clone)]
pub(crate) struct StyledRun {
    pub text: String,
    pub color: gpui::Hsla,
    pub background: Option<gpui::Hsla>,
    pub weight: Option<dropterm::core::style_engine::FontWeight>,
    pub slant: Option<dropterm::core::style_engine::FontSlant>,
    pub decoration: Option<dropterm::core::style_engine::TextDecoration>,
}

/// Parse the contract's `#rrggbb` form to a color. The port
/// validated it; a hand-built bad literal falls back to unstyled at
/// the paint (never a raise). Shared with the dialog's
/// button paints (one color vocabulary, one parser).
pub(crate) fn parse_hex(hex: &str) -> Option<gpui::Hsla> {
    let raw = hex.strip_prefix('#')?;
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channels = |range: std::ops::Range<usize>| u8::from_str_radix(&raw[range], 16).ok();
    Some(tab_bar::hsla(
        channels(0..2)?,
        channels(2..4)?,
        channels(4..6)?,
    ))
}

/// The attention token's GPUI resolution: the live terminal
/// scheme's red, the bright variant on dark strips and the plain on
/// light, the same luminance flip the foreground performs over its
/// strip. A chosen variant the scheme leaves unset falls back to its
/// sibling, and a scheme with no red at all degrades to the pane
/// foreground: monochrome, never an invented hue.
pub(crate) fn attention_color(
    scheme_red: Option<gpui::Hsla>,
    scheme_bright_red: Option<gpui::Hsla>,
    pane_fg: gpui::Hsla,
    strip: gpui::Hsla,
) -> gpui::Hsla {
    let rgba = gpui::Rgba::from(strip);
    let (chosen, sibling) = if tab_bar::relative_luminance(rgba.r, rgba.g, rgba.b) > 0.5 {
        (scheme_red, scheme_bright_red)
    } else {
        (scheme_bright_red, scheme_red)
    };
    chosen.or(sibling).unwrap_or(pane_fg)
}

/// Paint styled runs (styled-status-slot, SE2): each run carries its
/// cascade-resolved style, the engine having resolved at the
/// composition ([`dropterm::core::status::script_runs`]). The painter
/// maps it: an uncolored run is the foreground, a token resolves
/// through the palette, a hex parses direct, and an unknown token
/// paints unstyled. No run ever drops for a color failure.
pub(crate) fn paint_script_segment(
    runs: &[dropterm::core::status::BandScriptRunVm],
    palette: &ScriptPalette,
) -> Vec<StyledRun> {
    runs.iter()
        .map(|run| {
            let color = match run.color.as_ref() {
                None => palette.fg,
                Some(SlotColor::Token(token)) => palette.color(token).unwrap_or(palette.fg),
                Some(SlotColor::Hex(hex)) => parse_hex(hex).unwrap_or(palette.fg),
            };
            StyledRun {
                text: run.text.clone(),
                color,
                background: run.background.as_ref().and_then(|value| match value {
                    SlotColor::Token(token) => palette.color(token),
                    SlotColor::Hex(hex) => parse_hex(hex),
                }),
                weight: run.weight,
                slant: run.slant,
                decoration: run.decoration,
            }
        })
        .collect()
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
        /// The most the band may grow to on its own.
        cap_px: u32,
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
            .grows_to(self.cap_px)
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
                seat: ChipSeat::View(view.to_owned()),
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
            cap_px: u32::MAX,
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
        // the window's, the next fits against the column. The band is
        // capped at one row, where a chip past the elision drops: left
        // to grow, it would wrap instead.
        let mut probe = probe(vec![
            chip("v", "a", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            chip("v", "b", "bbbbbbbbbbbbbbbbbbbb"),
            chip("v", "c", "cccccccccccc"),
        ]);
        probe.width = Some(150.0);
        probe.cap_px = 28;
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

    /// A chip of the view `v`'s selector, as the band paints it. A
    /// test keeps it for its reads of the frame.
    fn selector(id: &str) -> &'static str {
        Box::leak(format!("band-chip-v-{id}").into_boxed_str())
    }

    /// Eight chips of one short label, more than a 300 px row holds
    /// and fewer than a 900 px one needs a second row for.
    fn eight_chips() -> Vec<ChipVm> {
        (0..8)
            .map(|i| chip("v", &format!("c{i}"), "chip"))
            .collect()
    }

    /// A band grows to wrap its chips (the owner's ruling of
    /// 2026-12-03, which retires the band's fixed height): chips past
    /// one row stand on further rows inside the band, in reading
    /// order, and none drops. The height the band was given is a
    /// floor, and the band shrinks back to it when its chips come to
    /// fit one row again, here in a window grown wider.
    #[gpui::test]
    fn a_band_grows_to_wrap_its_chips_and_shrinks_back_when_they_fit(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let ids: Vec<&'static str> = (0..8).map(|i| selector(&format!("c{i}"))).collect();
        let (mut visual, _, _) = open(cx, probe(eight_chips()), 300.0);
        let band = visual.debug_bounds("band-test").expect("the band painted");
        assert!(
            band.size.height > px(ROW_HEIGHT),
            "eight chips too many for one row grow the band: {band:?}"
        );
        assert_eq!(
            f32::from(band.size.height) % ROW_HEIGHT,
            0.0,
            "the band stands at whole rows: {band:?}"
        );
        let seats: Vec<(Pixels, Pixels)> = ids
            .iter()
            .map(|selector| {
                let bounds = visual
                    .debug_bounds(selector)
                    .unwrap_or_else(|| panic!("{selector} wraps, none drops"));
                assert!(
                    bounds.origin.y >= band.origin.y
                        && bounds.origin.y + bounds.size.height <= band.origin.y + band.size.height
                        && bounds.origin.x >= band.origin.x
                        && bounds.origin.x + bounds.size.width <= band.origin.x + band.size.width,
                    "{selector} paints inside the band: {bounds:?} in {band:?}"
                );
                (bounds.origin.y, bounds.origin.x)
            })
            .collect();
        for pair in seats.windows(2) {
            assert!(
                pair[0].0 <= pair[1].0,
                "registration order, top to bottom: {seats:?}"
            );
            if pair[0].0 == pair[1].0 {
                assert!(
                    pair[0].1 < pair[1].1,
                    "registration order, left to right on a row: {seats:?}"
                );
            }
        }
        visual.simulate_resize(gpui::size(px(900.0), px(80.0)));
        draw(&mut visual);
        draw(&mut visual);
        let band = visual.debug_bounds("band-test").expect("the band painted");
        assert_eq!(
            band.size.height,
            px(ROW_HEIGHT),
            "the chips fit one row again, and the band is back at its floor: {band:?}"
        );
        for selector in ids {
            let bounds = visual
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} still paints"));
            assert!(
                bounds.origin.y < px(ROW_HEIGHT),
                "{selector} on the one row: {bounds:?}"
            );
        }
    }

    /// The height a band is given stands under fewer chips: a band
    /// dragged to 100 px keeps it with two chips one row would lay.
    #[gpui::test]
    fn a_dragged_height_stands_under_fewer_chips(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let mut probe = probe(vec![chip("v", "a", "alpha"), chip("v", "b", "bravo")]);
        probe.height_px = 100;
        let (mut visual, _, _) = open(cx, probe, 600.0);
        assert_eq!(
            visual
                .debug_bounds("band-test")
                .expect("the band painted")
                .size
                .height,
            px(100.0),
            "the dragged height, under two chips"
        );
    }

    /// A drag of a grown band's handle starts at the height the band
    /// paints at: the rows it grew to, moved by the pointer's travel,
    /// so the band follows the pointer without a jump.
    #[gpui::test]
    fn a_drag_on_a_grown_band_s_handle_starts_at_its_painted_height(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let probe = probe(eight_chips());
        let resized = Rc::clone(&probe.resized);
        let (mut visual, _, _) = open(cx, probe, 300.0);
        let painted = f32::from(
            visual
                .debug_bounds("band-test")
                .expect("the band painted")
                .size
                .height,
        );
        assert!(
            painted > ROW_HEIGHT,
            "the band grew past one row: {painted}"
        );
        // The move that begins the drag reports nothing and stands as
        // its start, so two moves: the second reports the travel from
        // the first.
        drag_the_handle(&mut visual, &[-20., -40.], false);
        assert_eq!(
            *resized.borrow(),
            vec![painted + 20.],
            "the painted height grown by the travel"
        );
    }

    /// A band grows no further than its cap: thirty chips under a cap
    /// of two rows stand in two rows, the rest drop as past a last row
    /// they always did, and what lays stays inside the band.
    #[gpui::test]
    fn a_band_grows_no_further_than_its_cap(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let chips: Vec<ChipVm> = (0..30)
            .map(|i| chip("v", &format!("c{i}"), "chip"))
            .collect();
        let mut probe = probe(chips);
        probe.cap_px = 56;
        let (mut visual, _, _) = open(cx, probe, 300.0);
        let band = visual.debug_bounds("band-test").expect("the band painted");
        assert_eq!(band.size.height, px(56.0), "two rows, the cap: {band:?}");
        let painted = (0..30)
            .filter(|i| {
                let name = selector(&format!("c{i}"));
                let bounds = visual.debug_bounds(name);
                if let Some(bounds) = bounds {
                    assert!(
                        bounds.origin.y >= band.origin.y
                            && bounds.origin.y + bounds.size.height
                                <= band.origin.y + band.size.height,
                        "{name} paints inside the band: {bounds:?} in {band:?}"
                    );
                }
                bounds.is_some()
            })
            .count();
        assert!(
            painted > 0 && painted < 30,
            "two rows seat some of the thirty and drop the rest: {painted} painted"
        );
    }

    /// A floor above the cap keeps its rows: a band dragged to 100 px
    /// under a cap of two rows lays the third row its height already
    /// holds, and none of its chips drops while that room stands
    /// empty.
    #[gpui::test]
    fn a_floor_above_the_cap_keeps_its_rows(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let chips: Vec<ChipVm> = (0..16)
            .map(|i| chip("v", &format!("c{i}"), "chip"))
            .collect();
        let mut probe = probe(chips);
        probe.height_px = 100;
        probe.cap_px = 56;
        let (mut visual, _, _) = open(cx, probe, 300.0);
        let band = visual.debug_bounds("band-test").expect("the band painted");
        assert!(
            f32::from(band.size.height) >= 100.0,
            "the dragged floor stands: {band:?}"
        );
        for i in 0..16 {
            let name = selector(&format!("c{i}"));
            assert!(
                visual.debug_bounds(name).is_some(),
                "{name} lays: the third row is the floor's own"
            );
        }
    }

    /// A chip with no verb reports no press, and its neighbours still
    /// report theirs.
    #[gpui::test]
    fn an_inert_chip_reports_no_press(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let mute = ChipVm {
            click: ChipClick::Inert,
            ..chip("v", "mute", "refused")
        };
        let probe = probe(vec![mute, chip("v", "live", "alive")]);
        let pressed = Rc::clone(&probe.pressed);
        let (mut visual, _, _) = open(cx, probe, 600.0);
        let at = center(&mut visual, "band-chip-v-mute");
        visual.simulate_click(at, gpui::Modifiers::default());
        visual.run_until_parked();
        assert!(
            pressed.borrow().is_empty(),
            "an inert chip reports no press: {:?}",
            pressed.borrow()
        );
        let at = center(&mut visual, "band-chip-v-live");
        visual.simulate_click(at, gpui::Modifiers::default());
        visual.run_until_parked();
        assert_eq!(pressed.borrow().len(), 1, "its neighbour still reports");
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

    // --- the color words' pins (styled-status-slot, moved with them) ---

    // --- the styled painter (styled-status-slot, task ST2) ---

    /// A palette over a fixed scheme: every ANSI word a distinct gray
    /// step, so a resolved run's color is identifiable by value.
    fn fixture_palette() -> ScriptPalette {
        use alacritty_terminal::term::color::Colors;
        use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
        let mut colors = Colors::default();
        let mut set = |named: NamedColor, r: u8, g: u8, b: u8| {
            colors[named] = Some(Rgb { r, g, b });
        };
        set(NamedColor::BrightBlue, 16, 16, 16); // "accent"
        set(NamedColor::Foreground, 240, 240, 240); // "fg"'s scheme word
        set(NamedColor::Red, 200, 40, 40);
        set(NamedColor::Green, 40, 200, 40);
        let fg = tab_bar::hsla(245, 245, 245);
        ScriptPalette::resolve(&colors, fg, tab_bar::hsla(10, 10, 10))
    }

    #[test]
    fn the_palette_resolves_the_scheme_words_and_the_accent() {
        let palette = fixture_palette();
        assert_eq!(palette.color("red"), Some(tab_bar::hsla(200, 40, 40)));
        assert_eq!(palette.color("green"), Some(tab_bar::hsla(40, 200, 40)));
        assert_eq!(
            palette.color("accent"),
            Some(tab_bar::hsla(16, 16, 16)),
            "the accent rides the scheme's BrightBlue (theme_gen's own mapping)"
        );
        assert_eq!(palette.color("fg"), Some(palette.fg));
        assert_eq!(
            palette.color("nope"),
            None,
            "a word outside the palette is unknown, not a fallback"
        );
    }

    #[test]
    fn from_scheme_picks_the_fg_token_by_the_pane_background() {
        use alacritty_terminal::term::color::Colors;
        use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
        // A dark pane (GitHub Dark's #0d1117): the fg token reads
        // near-white, the bg token the pane's own color.
        let mut colors = Colors::default();
        colors[NamedColor::Background] = Some(Rgb {
            r: 0x0d,
            g: 0x11,
            b: 0x17,
        });
        let dark = ScriptPalette::from_scheme(&colors);
        assert_eq!(dark.fg, tab_bar::hsla(0xF5, 0xF5, 0xFF));
        assert_eq!(dark.bg, tab_bar::hsla(0x0d, 0x11, 0x17));
        // A light pane flips the fg token near-black.
        colors[NamedColor::Background] = Some(Rgb {
            r: 0xff,
            g: 0xff,
            b: 0xff,
        });
        let light = ScriptPalette::from_scheme(&colors);
        assert_eq!(light.fg, tab_bar::hsla(0x1B, 0x1B, 0x22));
        assert_eq!(light.bg, tab_bar::hsla(0xff, 0xff, 0xff));
        // No pane background: the dark-drawer default pair.
        let fallback = ScriptPalette::from_scheme(&Colors::default());
        assert_eq!(
            (fallback.fg, fallback.bg),
            (tab_bar::hsla(0xF5, 0xF5, 0xFF), tab_bar::hsla(0, 0, 0)),
            "the fallback is strip_pair's own pair, in the right slots"
        );
    }

    #[test]
    fn paint_script_segment_maps_the_resolved_cascade() {
        use dropterm::core::slots::{SlotColor, SlotContent, Span};
        use dropterm::core::style_engine::Declaration;

        let palette = fixture_palette();
        let styled = SlotContent::Styled {
            spans: vec![
                Span {
                    text: "▼".to_owned(),
                    class: None,
                    id: None,
                    style: vec![
                        Declaration::Color(SlotColor::Token("red".to_owned())),
                        Declaration::Icon("↓".to_owned()),
                    ],
                },
                Span {
                    text: " 1.2 MB/s".to_owned(),
                    class: None,
                    id: None,
                    style: vec![Declaration::Color(SlotColor::Hex("#1f9e7b".to_owned()))],
                },
                Span {
                    text: " plain".to_owned(),
                    class: None,
                    id: None,
                    style: Vec::new(),
                },
            ],
        };

        // Per-run colors resolve through the palette; the glyph prefix
        // rode the composition (`script_runs`).
        let runs = dropterm::core::status::script_runs(
            &styled,
            &dropterm::core::style_engine::StyleSet::default(),
        );
        let painted = paint_script_segment(&runs, &palette);
        assert_eq!(painted.len(), 3, "one styled run per span, none dropped");
        assert_eq!(painted[0].text, "↓ ▼", "the glyph prefix rides the run");
        assert_eq!(painted[0].color, tab_bar::hsla(200, 40, 40), "token red");
        assert_eq!(painted[1].text, " 1.2 MB/s");
        assert_eq!(
            painted[1].color,
            tab_bar::hsla(0x1f, 0x9e, 0x7b),
            "hex parses direct"
        );
        assert_eq!(painted[2].text, " plain");
        assert_eq!(painted[2].color, palette.fg, "an uncolored span is fg");

        // An unknown token renders the span unstyled (fg) and never
        // drops it.
        let unknown = SlotContent::Styled {
            spans: vec![
                Span {
                    text: "a".to_owned(),
                    class: None,
                    id: None,
                    style: vec![Declaration::Color(SlotColor::Token("nope".to_owned()))],
                },
                Span {
                    text: "b".to_owned(),
                    class: None,
                    id: None,
                    style: Vec::new(),
                },
            ],
        };
        let painted = paint_script_segment(
            &dropterm::core::status::script_runs(
                &unknown,
                &dropterm::core::style_engine::StyleSet::default(),
            ),
            &palette,
        );
        assert_eq!(painted.len(), 2, "no span drops for a color failure");
        assert_eq!(
            painted[0].color, palette.fg,
            "unknown token renders unstyled"
        );

        // The string arm: one run, in the foreground's color.
        let painted = paint_script_segment(
            &dropterm::core::status::script_runs(
                &SlotContent::Text("git:1".to_owned()),
                &dropterm::core::style_engine::StyleSet::default(),
            ),
            &palette,
        );
        assert_eq!(painted.len(), 1);
        assert_eq!(painted[0].text, "git:1");
        assert_eq!(painted[0].color, palette.fg);
    }

    #[test]
    fn attention_red_picks_by_strip_luminance_and_degrades_honestly() {
        let plain = gpui::Hsla {
            h: 0.,
            s: 1.,
            l: 0.4,
            a: 1.,
        };
        let bright = gpui::Hsla {
            h: 0.,
            s: 1.,
            l: 0.6,
            a: 1.,
        };
        let fg = gpui::Hsla {
            h: 0.9,
            s: 0.1,
            l: 0.8,
            a: 1.,
        };
        let dark_strip = gpui::Hsla {
            h: 0.,
            s: 0.,
            l: 0.1,
            a: 1.,
        };
        let light_strip = gpui::Hsla {
            h: 0.,
            s: 0.,
            l: 0.9,
            a: 1.,
        };
        // The bright red on dark strips, the plain on light: the
        // foreground's own luminance flip.
        assert_eq!(
            attention_color(Some(plain), Some(bright), fg, dark_strip),
            bright
        );
        assert_eq!(
            attention_color(Some(plain), Some(bright), fg, light_strip),
            plain
        );
        // A missing chosen variant falls back to its sibling.
        assert_eq!(attention_color(None, Some(bright), fg, dark_strip), bright);
        assert_eq!(attention_color(Some(plain), None, fg, light_strip), plain);
        // A scheme with no red at all degrades to the pane foreground:
        // monochrome, never an invented hue.
        assert_eq!(attention_color(None, None, fg, dark_strip), fg);
    }

    /// The palette's known words: its docs pin's list. Additive: a
    /// word joins `color`, this list, and the docs row together.
    const SLOT_TOKENS: [&str; 20] = [
        "accent",
        "attention",
        "bg",
        "fg",
        "black",
        "red",
        "green",
        "yellow",
        "blue",
        "magenta",
        "cyan",
        "white",
        "bright_black",
        "bright_red",
        "bright_green",
        "bright_yellow",
        "bright_blue",
        "bright_magenta",
        "bright_cyan",
        "bright_white",
    ];

    /// The label's palette words are the band palette's own wordset
    /// (tab-labels TL-1): every word the palette answers is a word a
    /// label accepts, so an author is never refused a color the style
    /// engine can paint.
    #[test]
    fn the_label_palette_words_are_the_palette_s_whole_wordset() {
        let palette = fixture_palette();
        for word in dropterm::core::tabs::PALETTE_WORDS {
            assert!(
                palette.color(word).is_some(),
                "the label accepts `{word}`, so the palette must resolve it"
            );
        }
        for word in SLOT_TOKENS {
            assert!(
                dropterm::core::tabs::PALETTE_WORDS.contains(&word),
                "`{word}` is a palette word the label must accept"
            );
        }
        assert_eq!(dropterm::core::tabs::PALETTE_WORDS.len(), SLOT_TOKENS.len());
    }

    /// The `attention` token (panel-bands decision 31): the scheme's
    /// red through the strip's luminance flip, the rule
    /// `attention_color` states. A dark strip takes the bright red, a
    /// light one the plain, and a scheme with no red degrades to the
    /// pane foreground.
    #[test]
    fn the_palette_answers_the_attention_token_by_the_strip_s_luminance() {
        use alacritty_terminal::term::color::Colors;
        use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
        let mut colors = Colors::default();
        colors[NamedColor::Red] = Some(Rgb {
            r: 200,
            g: 40,
            b: 40,
        });
        colors[NamedColor::BrightRed] = Some(Rgb {
            r: 255,
            g: 90,
            b: 90,
        });
        let fg = tab_bar::hsla(245, 245, 245);
        let dark = tab_bar::hsla(10, 10, 10);
        let light = tab_bar::hsla(240, 240, 240);
        assert_eq!(
            ScriptPalette::resolve(&colors, fg, dark).color("attention"),
            Some(tab_bar::hsla(255, 90, 90)),
            "a dark strip wears the bright red"
        );
        assert_eq!(
            ScriptPalette::resolve(&colors, fg, light).color("attention"),
            Some(tab_bar::hsla(200, 40, 40)),
            "a light strip wears the plain red"
        );
        assert_eq!(
            ScriptPalette::resolve(&Colors::default(), fg, dark).color("attention"),
            Some(fg),
            "a scheme with no red degrades to the pane foreground"
        );
    }

    /// The palette's own docs pin (the `every_..._is_documented`
    /// pattern, styled-status-slot ST3): every color word the palette
    /// answers appears backticked in docs/docs/plugin-runtime.md's
    /// typed-answers section, so the closed wordset cannot drift from
    /// its docs.
    #[test]
    fn every_slot_token_word_is_documented() {
        let docs = include_str!("../../docs/docs/plugin-runtime.md");
        let (_, rest) = docs
            .split_once("## Typed answers")
            .expect("docs/docs/plugin-runtime.md carries the typed-answers section");
        let section = rest
            .split_once("\n## ")
            .map_or(rest, |(section, _)| section);
        for word in SLOT_TOKENS {
            assert!(
                fixture_palette().color(word).is_some(),
                "every listed word is one the palette answers for: `{word}`"
            );
            assert!(
                section.contains(&format!("`{word}`")),
                "the palette word `{word}` is not documented in docs/docs/plugin-runtime.md"
            );
        }
    }
}
