// SPDX-License-Identifier: GPL-3.0-only

//! the edge rails: their sections, settings rows, order and paint

use std::time::Duration;

use super::resize::{DRAG_EDGE_PX, RAIL_DRAG_CURSOR, queue_shell_actions};
use super::{Context, Entity, Shell, resolve_theme};

use dropterm::core::lua_host::PanelSeat;

use crate::panels::{
    OutputChannels, PanelSectionVm, RailEdge, RailOrder, RailSectionRef, RailSettingRow,
    order_rail_sections, plan_rail_section_move, plan_rail_section_toggle, rail_setting_rows,
};

use gpui::div;
use gpui::prelude::*;

use gpui_component::ActiveTheme as _;

/// How long a reveal's ring stands (panel-float, the spec's open
/// question 11): long enough to be seen, short enough not to read as
/// a selection.
pub(super) const REVEAL_FLASH: Duration = Duration::from_millis(1500);

/// What one paint of the rail's sections has in hand (panel-float
/// spec): the standing palette, the theme, and the two style nodes
/// every section shares, resolved once per paint.
/// [`Shell::section_paint`] builds it; the rail and the floating
/// Panels both read it, so a section builds the same way in either.
pub(super) struct SectionPaint<'a> {
    pub(super) engine: &'a dropterm::core::style_engine::StyleSet,
    pub(super) palette: crate::band::ScriptPalette,
    pub(super) theme: &'a gpui_component::Theme,
    /// The `panel-input` node, every field's.
    pub(super) input_style: dropterm::core::style_engine::ResolvedStyle,
    /// The `output-line` node, every channel line's.
    pub(super) line_style: dropterm::core::style_engine::ResolvedStyle,
    /// The members wearing the reveal ring (panel-float), by address;
    /// empty when nothing flashes.
    pub(super) flashing: Vec<String>,
    pub(super) shell: Entity<Shell>,
}

impl SectionPaint<'_> {
    /// A resolved slot color through the standing palette: a token by
    /// its name, a hex as written, and unset as `None`.
    pub(super) fn color(
        &self,
        value: Option<&dropterm::core::slots::SlotColor>,
    ) -> Option<gpui::Hsla> {
        match value {
            Some(dropterm::core::slots::SlotColor::Token(token)) => self.palette.color(token),
            Some(dropterm::core::slots::SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
            None => None,
        }
    }
}

impl Shell {
    /// The side panel's toggle as one funnel (rail-settings spec): a
    /// bound chord and the palette's row write through the same planned
    /// setting as the Side panel page's switch.
    pub(super) fn toggle_panel_rail(&mut self, cx: &mut Context<Self>) {
        let next = !self.config.panel_rail_enabled;
        self.write_settings(&dropterm::core::settings::PlannedWrite::PanelRailEnabled(
            next,
        ));
        cx.notify();
    }

    /// The left side panel's toggle as one funnel (left-rail spec),
    /// the right rail's shape: a bound chord and the palette's row
    /// write through the same planned setting as the Side panel
    /// page's second switch.
    pub(super) fn toggle_left_rail_setting(&mut self, cx: &mut Context<Self>) {
        let next = !self.config.left_rail_enabled;
        self.write_settings(&dropterm::core::settings::PlannedWrite::LeftRailEnabled(
            next,
        ));
        cx.notify();
    }

    /// The rail's two gap lines (rail-sections spec): the resolver
    /// over the live state, handed to the memo, which returns a line
    /// when its list changed and is not empty. The tick loop calls it
    /// once per tick and prints what comes back, whatever the gate
    /// says, since a gap is the user's to see with the rail off too.
    /// Because the evaluation is per tick, any write to the list is
    /// seen at the next tick, through the config echo or not.
    pub(super) fn note_rail_sections(&mut self) -> Vec<String> {
        let views = self.panel_rail.rail_views();
        let order = order_rail_sections(
            &views,
            self.output_channels.sections(),
            self.config.panel_rail_sections.as_deref(),
        );
        self.rail_section_notices.note(&order)
    }

    /// The left rail's two gap lines (left-rail spec): the right's
    /// read one rail over, with no channel and the left list, latched
    /// by the same registry report. Its lines say `left rail
    /// sections`; the gate is not read, as the right's is not.
    pub(super) fn note_left_rail_sections(&mut self) -> Vec<String> {
        let views = self.panel_rail.views_on(PanelSeat::LeftRail);
        let order = self.rail_order(&views, &self.output_channels, PanelSeat::LeftRail);
        self.left_rail_section_notices.note(&order)
    }

    /// The Side panel page's rows for `seat`'s rail (rail-settings
    /// spec, left-rail spec): one read of that rail's running list,
    /// the registry's rows on that rail, and the open channels, which
    /// stand on the right rail alone. Nothing is stored: the page
    /// rebuilds the rows on every render and every press, so a second
    /// copy can never go stale.
    pub(crate) fn rail_setting_rows(&self, seat: PanelSeat) -> Vec<RailSettingRow> {
        let views = self.panel_rail.views_on(seat);
        match seat {
            PanelSeat::RightRail => rail_setting_rows(
                self.config.panel_rail_sections.as_deref(),
                &views,
                self.output_channels.sections(),
            ),
            PanelSeat::LeftRail => rail_setting_rows(
                self.config.left_rail_sections.as_deref(),
                &views,
                std::iter::empty(),
            ),
        }
    }

    /// The write a rail's list press commits (left-rail spec): the
    /// seat's own list key. Both presses write through it, so a press
    /// can never reach the other rail's list.
    pub(super) fn rail_sections_write(
        seat: PanelSeat,
        list: Vec<String>,
    ) -> dropterm::core::settings::PlannedWrite {
        match seat {
            PanelSeat::RightRail => dropterm::core::settings::PlannedWrite::PanelRailSections(list),
            PanelSeat::LeftRail => dropterm::core::settings::PlannedWrite::LeftRailSections(list),
        }
    }

    /// One press of a row's toggle on the Side panel page
    /// (rail-settings spec): the plan is drawn against the live rows,
    /// by address, and written through the one settings write path,
    /// which lands it on the running config at once. A press that
    /// changes nothing writes nothing.
    pub(crate) fn rail_section_toggle(
        &mut self,
        seat: PanelSeat,
        address: &str,
        ticked: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(list) = plan_rail_section_toggle(&self.rail_setting_rows(seat), address, ticked)
        {
            self.write_settings(&Self::rail_sections_write(seat, list));
        }
        cx.notify();
    }

    /// One press of a row's Up or Down on the Side panel page
    /// (rail-settings spec): the toggle's own shape over the move
    /// planner.
    pub(crate) fn rail_section_move(
        &mut self,
        seat: PanelSeat,
        address: &str,
        direction: dropterm::core::settings::ReorderDirection,
        cx: &mut Context<Self>,
    ) {
        if let Some(list) =
            plan_rail_section_move(&self.rail_setting_rows(seat), address, direction)
        {
            self.write_settings(&Self::rail_sections_write(seat, list));
        }
        cx.notify();
    }

    /// What one paint of the rail's sections has in hand (panel-float
    /// spec): built once per paint of the rail and once per paint of
    /// the floating layer, so every section of either shares the
    /// resolves.
    pub(super) fn section_paint<'a>(
        &'a self,
        engine: &'a dropterm::core::style_engine::StyleSet,
        cx: &'a Context<Self>,
    ) -> SectionPaint<'a> {
        // The rail's rules resolve through the standing palette (SE4):
        // the scheme words the declarations carry, one color source
        // with the band's. Unset values leave today's look.
        fn node(element: &str) -> dropterm::core::style_engine::StyleNode<'_> {
            dropterm::core::style_engine::StyleNode {
                element,
                classes: &[],
                id: None,
                inline: &[],
            }
        }
        let colors = resolve_theme(&self.config, &self.user_schemes).colors;
        SectionPaint {
            engine,
            palette: crate::band::ScriptPalette::from_scheme(&colors),
            theme: cx.theme(),
            // Every field is the same `panel-input` node
            // (panel-controls), and every channel line the same
            // `output-line` node: each resolved once for them all.
            input_style: engine.resolve(&node("panel-input")),
            line_style: engine.resolve(&node("output-line")),
            flashing: self.flash_addresses(),
            shell: cx.entity(),
        }
    }

    /// Whether `seat`'s rail stands: each rail reads its own config
    /// gate (left-rail spec).
    pub(super) fn rail_gate(&self, seat: PanelSeat) -> bool {
        match seat {
            PanelSeat::RightRail => self.config.panel_rail_enabled,
            PanelSeat::LeftRail => self.config.left_rail_enabled,
        }
    }

    /// One rail's order (left-rail spec): [`order_rail_sections`] over
    /// `views` and that rail's key, with the channels on the right
    /// rail alone: the left rail lays views and nothing else. The
    /// answer borrows `views` and `channels` and nothing else of the
    /// shell, so a caller may go on to mutate the shell while it lives.
    pub(super) fn rail_order<'a>(
        &self,
        views: &'a [dropterm::core::lua_host::PanelViewRow],
        channels: &'a OutputChannels,
        seat: PanelSeat,
    ) -> RailOrder<'a> {
        let key = match seat {
            PanelSeat::RightRail => &self.config.panel_rail_sections,
            PanelSeat::LeftRail => &self.config.left_rail_sections,
        };
        match seat {
            PanelSeat::RightRail => order_rail_sections(views, channels.sections(), key.as_deref()),
            PanelSeat::LeftRail => order_rail_sections(views, std::iter::empty(), key.as_deref()),
        }
    }

    /// The rails' mount (panel-containers PC3, left-rail spec): both
    /// gates off passes the column through byte-identically (the
    /// composition pin's law); a gate on lays the column beside that
    /// rail at its remembered width, the left rail before the column
    /// and the right after it. The rails are shell chrome — the
    /// hairline the column already carries stays on the column. Each
    /// rail's sections lay in the order [`order_rail_sections`]
    /// resolves for it (rail-sections spec): this paints what it
    /// returns and builds no order of its own.
    pub(super) fn rail_column(
        &self,
        column: impl gpui::IntoElement,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let left = self.config.left_rail_enabled;
        let right = self.config.panel_rail_enabled;
        if !left && !right {
            return column.into_any_element();
        }
        let mount = div().size_full().flex().flex_row();
        let mount = if left {
            match self.rail_element(PanelSeat::LeftRail, cx) {
                Some(rail) => mount.child(rail),
                None => mount,
            }
        } else {
            mount
        };
        let mount = mount.child(column.into_any_element());
        if !right {
            return mount.into_any_element();
        }
        match self.rail_element(PanelSeat::RightRail, cx) {
            Some(rail) => mount.child(rail).into_any_element(),
            None => mount.into_any_element(),
        }
    }

    /// One edge rail's scroll container (left-rail spec): the seat
    /// gives the edge (so the border side and the element id), the
    /// sections, and the scroll handle; the seat's own container gives
    /// the width. The border faces the column. `None` when the
    /// container is no edge rail, which no shell constructs.
    pub(super) fn rail_element(
        &self,
        seat: PanelSeat,
        cx: &Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let container = match seat {
            PanelSeat::RightRail => &self.rail,
            PanelSeat::LeftRail => &self.left_rail,
        };
        // The seat decides the edge; the container says it is a rail,
        // and how wide.
        let (_, width) = container.rail()?;
        let edge = RailEdge::of(seat);
        let engine = self.style_engine.borrow();
        let shared = self.section_paint(&engine, cx);
        let panel = engine.resolve(&dropterm::core::style_engine::StyleNode {
            element: "panel",
            classes: &[],
            id: None,
            inline: &[],
        });
        let sections = self.panel_rail.sections_laid(&engine);
        let views = self.panel_rail.views_on(seat);
        let order = self.rail_order(&views, &self.output_channels, seat);
        let scroll = match seat {
            PanelSeat::RightRail => &self.reveal_scroll,
            PanelSeat::LeftRail => &self.left_reveal_scroll,
        };
        // One painter per tenant. The list decides which sections lay
        // and in what order (rail-sections spec); neither painter
        // sorts, and a section the list leaves out is never painted,
        // though its seat and its content stand. A member of a
        // floating Panel paints in its window and not here
        // ([`Shell::rail_sections`]).
        //
        // `flex_none()`: a rail lays at exactly its container's width
        // and the column takes the rest. Both shrink by default, which
        // laid a standing rail narrower than the width the docs
        // promise.
        let mut scroll = div()
            .id(edge.element_id())
            .track_scroll(scroll)
            .h_full()
            .overflow_y_scroll()
            .flex_1()
            // The flex item's automatic minimum is the content's
            // natural width (overflow-x is still visible here), which
            // let a long line stretch the scroller past the seat box -
            // the wrap test caught it. The width cap is the seat's.
            .min_w_0();
        scroll = if edge.is_left() {
            scroll.border_r_1()
        } else {
            scroll.border_l_1()
        };
        let scroll = scroll
            .border_color(shared.theme.border)
            .bg(shared
                .color(panel.background.as_ref())
                .unwrap_or(shared.theme.background))
            .text_color(
                shared
                    .color(panel.color.as_ref())
                    .unwrap_or(shared.theme.foreground),
            )
            .text_size(gpui::px(13.))
            .p(gpui::px(8.))
            .flex()
            .flex_col()
            .gap(gpui::px(8.))
            .children(
                self.rail_sections(&order)
                    .filter_map(|section| match section {
                        // A listed view that stands without content this round
                        // has no laid section, so it paints nothing.
                        RailSectionRef::View(id) => {
                            let section = sections.iter().find(|laid| laid.id == id)?;
                            Some(self.paint_panel_view(&shared, section).into_any_element())
                        }
                        RailSectionRef::Channel { plugin, name } => {
                            let section = self
                                .output_channels
                                .sections()
                                .find(|channel| channel.plugin == plugin && channel.name == name)?;
                            Some(Self::paint_output_section(&shared, section).into_any_element())
                        }
                    }),
            );
        // Both rails' selectors let a pin read their bounds, off the
        // same ids the scroll containers wear (rail-resize spec: the
        // right rail gained its own when the width became draggable).
        let scroll = scroll.debug_selector(|| edge.element_id().to_string());
        // The width strip (rail-resize spec): an 8 px hit zone on the
        // rail's inner edge, laid out of flow over the scroll
        // container — a child of the scroller would travel with the
        // content, and a vertical scroll would take the strip away.
        // At rest it wears `RAIL_DRAG_CURSOR`, announcing what it
        // resizes before it is pressed; the press arms the drag
        // anchored at the rail's standing width.
        let strip_shell = cx.entity();
        let strip = gpui::div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(gpui::px(DRAG_EDGE_PX))
            .cursor(RAIL_DRAG_CURSOR)
            .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                let window_width = window.viewport_size().width.as_f32();
                let pointer_x = event.position.x.as_f32();
                queue_shell_actions(&strip_shell, cx, |shell, _| {
                    shell.rail_drag_press(edge, pointer_x, window_width);
                });
            });
        let strip = if edge.is_left() {
            strip.right_0()
        } else {
            strip.left_0()
        };
        // The seat's box: the width and the strip ride it, the scroll
        // container fills it.
        drop(engine);
        Some(
            div()
                .h_full()
                .w(gpui::px(width))
                .flex_none()
                .relative()
                .flex()
                .flex_row()
                .child(scroll)
                .child(strip)
                .into_any_element(),
        )
    }

    /// The pointer entered or left the rail section `hovered`
    /// (panel-float): the pop-out icon's rule. One notify, on a change,
    /// so a hover never asks for frames without end.
    pub(super) fn note_section_hover(&mut self, hovered: Option<String>, cx: &mut Context<Self>) {
        if self.section_hovered != hovered {
            self.section_hovered = hovered;
            cx.notify();
        }
    }

    /// A view section's title row (panel-float): the title, and, in
    /// the rail alone, the pop-out icon while the pointer is over the
    /// section. The icon is absolute at the row's right end, so it
    /// takes no space and no section's bounds move (the spec's open
    /// question 10). A view that belongs to no Panel carries no icon,
    /// and a floating member's section has the window's dock button
    /// instead (decision 9).
    pub(super) fn panel_section_title(
        &self,
        section: &PanelSectionVm,
        theme: &gpui_component::Theme,
        shell: &Entity<Shell>,
    ) -> gpui::AnyElement {
        let title = gpui::div()
            .text_size(gpui::px(11.))
            .text_color(theme.muted_foreground)
            .child(section.title.clone());
        let Some(panel) = self
            .panel_of_view(&section.id)
            .filter(|panel| !self.floating.floats(panel))
        else {
            return title.into_any_element();
        };
        if self.section_hovered.as_deref() != Some(section.id.as_str()) {
            return title.into_any_element();
        }
        let verb = Self::float_verb(shell);
        gpui::div()
            .relative()
            .child(title)
            .child(
                gpui::div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .child(crate::panel_float::pop_out_icon(&section.id, panel, &verb)),
            )
            .into_any_element()
    }

    /// The Panel the view `view` is a member of, when it is one.
    pub(super) fn panel_of_view(&self, view: &str) -> Option<&str> {
        self.panels
            .rows()
            .iter()
            .find(|row| row.has_view(view))
            .map(|row| row.id.as_str())
    }

    /// Whether `section` is a member of a floating Panel (decision 8):
    /// such a section paints in its window and nowhere in the rail.
    pub(super) fn section_floats(&self, section: &RailSectionRef<'_>) -> bool {
        self.floating
            .floating()
            .iter()
            .filter_map(|id| self.panels.row(id))
            .any(|panel| panel.members.iter().any(|member| member.names(section)))
    }

    /// The sections the rail lays: the resolver's order minus every
    /// member of a floating Panel. The list, the hidden set, and the
    /// two gap lines are computed before this step, so nothing in
    /// `rail-sections` changes when a Panel floats or docks (default
    /// 11).
    pub(super) fn rail_sections<'a>(
        &'a self,
        order: &'a RailOrder<'a>,
    ) -> impl Iterator<Item = RailSectionRef<'a>> + 'a {
        order
            .sections
            .iter()
            .copied()
            .filter(move |section| !self.section_floats(section))
    }
}
