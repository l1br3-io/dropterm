// SPDX-License-Identifier: GPL-3.0-only

//! the band column: standing bands, chips, the tab strip, the column's
//! children

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::{App, Context, Entity, Shell, Window};

use dropterm::core::config::Edge;
use dropterm::core::status::{self, StatusInputs};
use dropterm::core::tabs::TabId;

use crate::band::{BandMenuPick, BandView, ChipClick, ChipKey, ChipSeat, ChipVm};
use crate::panels::LaidItem;
use crate::tab_bar;
use crate::terminal::view::TerminalPane;

use gpui::div;
use gpui::prelude::*;

use gpui_component::ActiveTheme as _;
use gpui_component::menu::ContextMenuExt as _;

/// Whether the drag handlers may act: the decision layer's
/// [`dropterm::core::surface_lifecycle::grab_bar_acts_on`] guard, read
/// through (shown and at rest — no drag arms while a slide animates).
/// A copied chip's `✓` window: 800 ms, owned by the shell, which
/// clears the seat on the tick.
pub(super) const STATUS_COPY_FLASH: Duration = Duration::from_millis(800);

/// The shell's own chips' view id: the
/// progress chip and the paste-refusal verdict are the shell's, so
/// their address names this view rather than a plugin's.
pub(super) const SHELL_CHIPS: &str = "shell";

/// The progress chip's glyph: a half-filled circle, the progress mark.
pub(super) const PROGRESS_GLYPH: &str = "\u{25D0}";

/// How long a drag's moves wait before the state file is written
///, the session save's own shape: a burst
/// coalesces on at most one write per this interval.
pub(super) const BANDS_WRITE_DEBOUNCE: Duration = Duration::from_millis(400);

/// A px height as the band's u32 memory, the mirror of the rail's
/// `width_px`: rounded to the nearest pixel, never under one, and a
/// height past u32 saturates, which the clamp then takes as unbounded.
pub(super) fn px_height(height: f32) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a px height of at least one, rounded: the u32 is the band's memory unit, and a float-to-int cast saturates"
    )]
    let px = height.max(1.0).round() as u32;
    px
}

/// The directory `git_branch` walks for the active tab: a standing local
/// OSC 7 report outranks the `/proc` cwd on Unix (matching the directory
/// chip), a remote report walks nothing on the local filesystem, and no
/// report falls back to `cwd`.
pub(super) fn branch_dir<'a>(
    cwd: Option<&'a std::path::Path>,
    reported: Option<&'a dropterm::core::terminal::ReportedCwd>,
    hostname: Option<&str>,
) -> Option<&'a std::path::Path> {
    let Some(report) = reported else {
        return cwd;
    };
    if report.names_remote_host(hostname) {
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        // On Windows `Terminal::working_directory()` already derives the
        // Windows-form path from `reported_cwd`.
        cwd
    }
    #[cfg(not(target_os = "windows"))]
    {
        Some(std::path::Path::new(&report.path))
    }
}

/// The shell name the status mirror carries for the active tab: the pane's
/// own spawned shell when it was spawned as a known shell (so a `zsh` or
/// `fish` profile shows its own shell when idle), else the config's
/// resolved shell (the interactive tail of a wrapped profile).
pub(super) fn active_shell_name(
    spawned: &str,
    config: &dropterm::core::config::DropTermConfig,
) -> String {
    if dropterm::core::spawn::is_known_shell(spawned) {
        spawned.to_owned()
    } else {
        config.resolved_shell()
    }
}

/// The paste-refusal verdict's window — readable,
/// unlike the copy flash: a verdict the user must read to learn
/// their paste failed.
pub(super) const STATUS_REFUSAL_FLASH: Duration = Duration::from_secs(3);

/// One laid chip as a band paints it: its label's runs
/// and the look its class resolves to through the engine, a `chip`
/// node, with the palette the rail resolves through. A plain-text
/// chip wears the resolved text color on its one run; a spans chip
/// keeps each span's own style, the row's way.
pub(super) fn chip_vm(
    seat: ChipSeat,
    chip: &dropterm::core::slots::PanelChip,
    engine: &dropterm::core::style_engine::StyleSet,
    palette: &crate::band::ScriptPalette,
    fg: gpui::Hsla,
) -> ChipVm {
    use dropterm::core::slots::SlotColor;
    let paint = |value: Option<&SlotColor>| match value {
        Some(SlotColor::Token(token)) => palette.color(token),
        Some(SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
        None => None,
    };
    let classes: Vec<&str> = chip
        .class
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    let style = engine.resolve(&dropterm::core::style_engine::StyleNode {
        element: "chip",
        classes: &classes,
        id: None,
        inline: &[],
    });
    let text_color = paint(style.color.as_ref()).unwrap_or(fg);
    let runs = match (&chip.text, &chip.spans) {
        (Some(text), _) => vec![crate::band::StyledRun {
            text: text.clone(),
            color: text_color,
            background: None,
            weight: None,
            slant: None,
            decoration: None,
        }],
        (None, spans) => crate::band::paint_script_segment(
            &dropterm::core::status::script_runs(
                &dropterm::core::slots::SlotContent::Styled {
                    spans: spans.clone().unwrap_or_default(),
                },
                engine,
            ),
            palette,
        ),
    };
    let fill = paint(style.background.as_ref()).unwrap_or(gpui::Hsla { a: 0.1, ..fg });
    ChipVm {
        key: ChipKey {
            seat,
            chip: chip.chip.clone(),
        },
        runs,
        badge: chip.badge.clone(),
        tip: chip.tip.clone(),
        outline: paint(style.background.as_ref()).unwrap_or(gpui::Hsla { a: 0.25, ..fg }),
        text: text_color,
        fill,
        click: if let Some(payload) = &chip.copy {
            ChipClick::Copy(payload.clone())
        } else if let Some(action) = chip.action {
            ChipClick::Action(action)
        } else {
            ChipClick::Press
        },
    }
}

/// A filled tab's text row, laid as a view's is: the
/// spans' runs, and the `row` node's resolved color and background. A
/// span that set no color keeps none here: the tab's own text color
/// paints it, which only the strip's row knows.
pub(super) fn tab_text(
    row: &dropterm::core::slots::PanelRow,
    engine: &dropterm::core::style_engine::StyleSet,
    palette: &crate::band::ScriptPalette,
) -> tab_bar::RowText {
    use dropterm::core::slots::SlotColor;
    let paint = |value: Option<&SlotColor>| match value {
        Some(SlotColor::Token(token)) => palette.color(token),
        Some(SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
        None => None,
    };
    let classes: Vec<&str> = row
        .class
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    let id = row.id.map(|id| id.to_string());
    let style = engine.resolve(&dropterm::core::style_engine::StyleNode {
        element: "row",
        classes: &classes,
        id: id.as_deref(),
        inline: &row.style,
    });
    tab_bar::RowText {
        runs: dropterm::core::status::script_runs(
            &dropterm::core::slots::SlotContent::Styled {
                spans: row.spans.clone(),
            },
            engine,
        )
        .into_iter()
        .map(|run| tab_bar::RowRun {
            text: run.text,
            color: paint(run.color.as_ref()),
            background: paint(run.background.as_ref()),
            weight: run.weight,
            slant: run.slant,
            decoration: run.decoration,
        })
        .collect(),
        color: paint(style.color.as_ref()),
        background: paint(style.background.as_ref()),
    }
}

impl Shell {
    /// The bands the column lays: the set's bands that
    /// stand, each at its resolved edge. A band stands on content:
    /// the strip band by its own rule, any tab or one docked view
    /// (decision 2, superseded 2026-12-02 at the owner's call); the
    /// chips band on the shell's own chips or a seated view (decision
    /// 8); every other band on a seated view.
    /// A band the user hid stands in no list.
    pub(super) fn standing(
        &self,
        anchor: Edge,
    ) -> Vec<(&crate::panels::BandContainer, crate::panels::BandEdge)> {
        self.bands.standing(anchor, |id| self.band_stands(id))
    }

    /// Whether the band `id` has content to lay, the rule `standing`
    /// reads: what stands is what the column builds an element for.
    pub(super) fn band_stands(&self, id: &str) -> bool {
        let views = self.panel_rail.band_views(id);
        if id == dropterm::core::plugins_manifest::SHELL_BAND_ID {
            return crate::panels::strip_stands(self.tabs.records().len(), views.len());
        }
        !views.is_empty()
            || (id == dropterm::core::plugins_manifest::CHIPS_BAND_ID && self.has_native_chips())
    }

    /// The chip flashing its `✓`, the copy's confirm, when it is one
    /// of `chips`: a band paints the flash only on a chip it lays.
    pub(super) fn copied_among(&self, chips: &[ChipVm]) -> Option<ChipKey> {
        self.chip_copied
            .as_ref()
            .filter(|(key, _)| chips.iter().any(|chip| chip.key == *key))
            .map(|(key, _)| key.clone())
    }

    /// Whether the shell holds a chip of its own, so `native_chips`
    /// lays one and the chips band stands on it (panel-bands decision
    /// 8): a progress item, a paste's refusal still in its window, or
    /// a link verdict standing (link-hooks task 6).
    pub(super) fn has_native_chips(&self) -> bool {
        self.script_progress.is_some()
            || self.paste_refusal.is_some()
            || self.link_verdict.is_some()
    }

    /// The standing bands' elements, in declaration
    /// order, each under its band's id: the column's rows take theirs
    /// by name. A chips band is the chips of the shell's own and of
    /// its seated views in registration order; the strip band is the
    /// band's frame around the tab section. A band's fit width is its
    /// own laid width as its last frame recorded it; until a frame
    /// lands the window's bounds stand in. A band grows to wrap its
    /// chips up to half the column, the cap its handle's drag clamps
    /// to (the owner's ruling of 2026-12-03).
    pub(super) fn standing_bands(
        &mut self,
        pane_background: Option<alacritty_terminal::vte::ansi::Rgb>,
        cx: &mut Context<Self>,
    ) -> Vec<(String, gpui::AnyElement)> {
        let colors = self.chrome_theme().colors;
        let (strip, fg) = tab_bar::strip_pair(pane_background);
        let bg = pane_background.map_or(tab_bar::hsla(0, 0, 0), |rgb| {
            tab_bar::hsla(rgb.r, rgb.g, rgb.b)
        });
        let palette = crate::band::ScriptPalette::resolve(&colors, fg, bg);
        let anchor = self.inputs.geometry.edge;
        let red = colors[alacritty_terminal::vte::ansi::NamedColor::Red]
            .map(|rgb| tab_bar::hsla(rgb.r, rgb.g, rgb.b));
        let bright = colors[alacritty_terminal::vte::ansi::NamedColor::BrightRed]
            .map(|rgb| tab_bar::hsla(rgb.r, rgb.g, rgb.b));
        let attention = crate::band::attention_color(red, bright, fg, strip);
        // The chips band stands on the shell's own chips too (panel-
        // bands decision 8): a progress item is content before any
        // plugin view answers.
        let mut own = self.native_chips(attention, fg);
        let standing: Vec<(String, crate::panels::BandEdge, u32)> = self
            .standing(anchor)
            .into_iter()
            .map(|(band, edge)| (band.id.clone(), edge, band.height_px))
            .collect();
        let window_width = self
            .last_bounds
            .map_or(0.0, |bounds| f32::from(bounds.size.width));
        let cap_px = crate::panels::BandContainer::cap(self.column_px());
        let shell = cx.entity();
        // The engine is borrowed off its own handle, so the closure
        // below can still reach the shell's other fields.
        let engine = Rc::clone(&self.style_engine);
        let engine = engine.borrow();
        standing
            .into_iter()
            .map(|(id, edge, height_px)| {
                let on_resize = Self::band_on_resize(&shell);
                let on_menu_pick = Self::band_on_menu_pick(&shell);
                if id == dropterm::core::plugins_manifest::SHELL_BAND_ID {
                    let section = self.strip_section(
                        strip,
                        fg,
                        &engine,
                        &palette,
                        edge,
                        crate::band::lane_height(height_px),
                        cx,
                    );
                    let frame = crate::band::BandFrame::new(
                        &id,
                        edge,
                        height_px,
                        strip,
                        fg,
                        self.band_font.clone(),
                        section,
                    )
                    .on_resize(on_resize)
                    .on_menu_pick(on_menu_pick);
                    return (id, frame.into_any_element());
                }
                // The shell's own chips lead the chips band, and are
                // the chips that drop first.
                let (chips, drops_first) = if id == dropterm::core::plugins_manifest::CHIPS_BAND_ID
                {
                    let mut all = std::mem::take(&mut own);
                    let drops_first = all.len();
                    all.extend(self.band_chips(&id, &engine, &palette, fg));
                    (all, drops_first)
                } else {
                    (self.band_chips(&id, &engine, &palette, fg), 0)
                };
                let (laid, width) = self.band_fit_width(&id, window_width);
                let copied = self.copied_among(&chips);
                let shell_for_press = shell.clone();
                let band = BandView::new(
                    &id,
                    edge,
                    height_px,
                    width,
                    chips,
                    strip,
                    fg,
                    self.band_font.clone(),
                    laid,
                )
                .copied(copied)
                .drops_first(drops_first)
                .grows_to(cap_px)
                .on_resize(on_resize)
                .on_menu_pick(on_menu_pick)
                .on_press(move |key, click, _window, cx| {
                    shell_for_press.update(cx, |shell, cx| shell.band_chip_pressed(key, click, cx));
                });
                (id, band.into_any_element())
            })
            .collect()
    }

    /// A band's handle drag, aimed back at the shell entity.
    pub(super) fn band_on_resize(
        shell: &Entity<Self>,
    ) -> impl Fn(&str, f32, &mut Window, &mut App) + 'static {
        let shell = shell.clone();
        move |id: &str, height: f32, _window: &mut Window, cx: &mut App| {
            shell.update(cx, |shell, cx| shell.band_resized(id, height, cx));
        }
    }

    /// A band's menu pick, aimed back at the shell entity.
    pub(super) fn band_on_menu_pick(
        shell: &Entity<Self>,
    ) -> impl Fn(&str, BandMenuPick, &mut Window, &mut App) + 'static {
        let shell = shell.clone();
        move |id: &str, pick: BandMenuPick, _window: &mut Window, cx: &mut App| {
            Self::band_menu_pick(&shell, id, pick, cx);
        }
    }

    /// A band's fit width is its own laid width as its last frame
    /// recorded it; until a frame lands the window's bounds stand in.
    /// Returns the laid cell too, the frame keeps teaching it.
    pub(super) fn band_fit_width(&mut self, id: &str, window_width: f32) -> (Rc<Cell<f32>>, f32) {
        let laid = self
            .band_widths
            .entry(id.to_owned())
            .or_insert_with(|| Rc::new(Cell::new(0.0)))
            .clone();
        let width = if laid.get() > 0.0 {
            laid.get()
        } else {
            window_width
        };
        (laid, width)
    }

    /// The strip band's section: the tab
    /// strip, with the chips of the views docked in the band in its
    /// slot after the last tab row. The band's frame around it is the
    /// caller's: the section owns its rows alone, and `row_height` is
    /// the lane the frame leaves them (tab-rows spec: a wrapping tab
    /// takes the lines that fit from it).
    #[expect(
        clippy::too_many_arguments,
        reason = "the section's whole composition beside its inputs: one element, one wiring site"
    )]
    pub(super) fn strip_section(
        &self,
        strip: gpui::Hsla,
        fg: gpui::Hsla,
        engine: &dropterm::core::style_engine::StyleSet,
        palette: &crate::band::ScriptPalette,
        edge: crate::panels::BandEdge,
        row_height: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let chips = self.band_chips(
            dropterm::core::plugins_manifest::SHELL_BAND_ID,
            engine,
            palette,
            fg,
        );
        let copied = self.copied_among(&chips);
        let on_press = Self::chip_press_route(cx.entity());
        let docked: Vec<gpui::AnyElement> = chips
            .into_iter()
            .map(|chip| {
                let flashing = copied.as_ref() == Some(&chip.key);
                crate::band::DockedChip::new(
                    chip,
                    flashing,
                    self.band_font.clone(),
                    fg,
                    Rc::clone(&on_press),
                )
                .into_any_element()
            })
            .collect();
        self.tab_strip(cx, strip, fg, edge, row_height)
            .docked(docked)
            .into_any_element()
    }

    /// The shell's own chips: the progress
    /// chip while a script progress item stands, then the paste-refusal
    /// verdict while its window stands. Both lead the chips band and
    /// drop before the plugin chips do. The verdict reads in the
    /// scheme's attention red, the pair resolved through the strip's
    /// own luminance flip.
    pub(super) fn native_chips(&self, attention: gpui::Hsla, fg: gpui::Hsla) -> Vec<ChipVm> {
        let chip = |id: &str, text: String, color: gpui::Hsla, tip, click| ChipVm {
            key: ChipKey {
                seat: ChipSeat::View(SHELL_CHIPS.to_owned()),
                chip: id.to_owned(),
            },
            runs: vec![crate::band::StyledRun {
                text,
                color,
                background: None,
                weight: None,
                slant: None,
                decoration: None,
            }],
            badge: None,
            tip,
            fill: gpui::Hsla { a: 0.1, ..fg },
            text: color,
            outline: gpui::Hsla { a: 0.25, ..fg },
            click,
        };
        let mut chips = Vec::new();
        if let Some(item) = &self.script_progress {
            chips.push(chip(
                "progress",
                format!("{PROGRESS_GLYPH} {}", item.display()),
                fg,
                Some(item.tip()),
                ChipClick::Progress,
            ));
        }
        if let Some((refusal, _)) = self.paste_refusal {
            chips.push(chip(
                "refusal",
                status::refusal_display(refusal),
                attention,
                None,
                ChipClick::Inert,
            ));
        }
        // The link verdict:
        // one chip after the refusal's, the refusal's own look — the
        // seat a refused paste uses, the links' text.
        if let Some((verdict, _)) = &self.link_verdict {
            chips.push(chip(
                "link-verdict",
                verdict.clone(),
                attention,
                None,
                ChipClick::Inert,
            ));
        }
        chips
    }

    /// A band's chips: its seated views' chip entries
    /// in registration order, each with the look the engine resolves
    /// for its class, through the palette the rail and the strip
    /// resolve through.
    pub(super) fn band_chips(
        &self,
        band: &str,
        engine: &dropterm::core::style_engine::StyleSet,
        palette: &crate::band::ScriptPalette,
        fg: gpui::Hsla,
    ) -> Vec<ChipVm> {
        // The sections lay once per band per paint, not once per
        // seated view: `sections_laid` re-lays and clones every
        // section's rows, and this loop runs it inside the view's own
        // filter_map — O(views × all-rows) allocations each frame.
        let laid = self.panel_rail.sections_laid(engine);
        self.panel_rail
            .band_views(band)
            .into_iter()
            .filter_map(|view| {
                let section = laid.iter().find(|section| section.id == view.id)?;
                Some(section.rows.iter().filter_map(|item| match item {
                    LaidItem::Chip(chip) => Some(chip_vm(
                        ChipSeat::View(view.id.clone()),
                        chip,
                        engine,
                        palette,
                        fg,
                    )),
                    _ => None,
                }))
            })
            .flatten()
            .collect()
    }

    /// Where every chip's click goes, a band's or a tab row's
    /// (panel-bands decision 7; tab-rows spec): the shell's one press
    /// fork.
    pub(super) fn chip_press_route(shell: Entity<Self>) -> Rc<crate::band::ChipPressFn> {
        Rc::new(move |key, click, _window, cx| {
            shell.update(cx, |shell, cx| shell.band_chip_pressed(key, click, cx));
        })
    }

    /// A chip's click (panel-bands decision 7; tab-rows spec, R6). In
    /// a band, `copy` writes the clipboard, `action` runs its host verb
    /// on the active pane, and a chip with neither reaches its view's
    /// owning plugin alone. Inside a tab, `action` runs on the chip's
    /// own tab, active or not, and a press reaches the plugin holding
    /// the tab rows seat. The first two send nothing to Lua.
    pub(super) fn band_chip_pressed(
        &mut self,
        key: &ChipKey,
        click: &ChipClick,
        cx: &mut Context<Self>,
    ) {
        match (&key.seat, click) {
            (ChipSeat::View(view), ChipClick::Press) => {
                self.lua_host.panel_chip(view, &key.chip);
            }
            (ChipSeat::Tab(tab), ChipClick::Press) => {
                self.lua_host.tab_chip(*tab, &key.chip);
            }
            (_, ChipClick::Copy(payload)) => self.chip_copy(key, payload, cx),
            (
                ChipSeat::Tab(tab),
                ChipClick::Action(dropterm::core::slots::ChipAction::ScrollToBottom),
            ) => {
                self.scroll_tab_to_bottom(TabId(*tab), cx);
            }
            (_, ChipClick::Action(dropterm::core::slots::ChipAction::ScrollToBottom)) => {
                self.scroll_active_to_bottom(cx);
            }
            // The images panel's word: the panel opens
            // over the active tab, wherever the chip sits — the door
            // the band menu row and the chord ride.
            (_, ChipClick::Action(dropterm::core::slots::ChipAction::OpenImagesPanel)) => {
                self.open_images_panel(cx);
            }
            // The progress chip's click forks on the standing item
            //: the cancel intent while the
            // item is cancellable, and the copy otherwise.
            (_, ChipClick::Progress) => {
                let Some(item) = self.script_progress.clone() else {
                    return;
                };
                if let Some(cancel) = status::progress_cancel(&item) {
                    self.emit_slot_event(&cancel);
                } else {
                    self.chip_copy(key, &item.display(), cx);
                }
            }
            // A verdict reports; a click on it does nothing.
            (_, ChipClick::Inert) => {}
        }
    }

    /// A chip's copy: the clipboard write
    /// and the `✓` flash.
    pub(super) fn chip_copy(&mut self, key: &ChipKey, payload: &str, cx: &mut Context<Self>) {
        println!(
            "dropterm: band chip copy {}.{} ({} bytes) at +{}ms",
            key.seat.label(),
            key.chip,
            payload.len(),
            self.boot.elapsed().as_millis()
        );
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(payload.to_owned()));
        self.chip_copied = Some((key.clone(), Instant::now() + STATUS_COPY_FLASH));
        cx.notify();
    }

    /// A move of a band's handle: the height
    /// the pointer's travel asks for, which the band reports
    /// unclamped, lands in the clamp (a 20 px floor and half the
    /// column), and the file's write waits the debounce out, so a
    /// drag's moves coalesce.
    pub(super) fn band_resized(&mut self, id: &str, height: f32, cx: &mut Context<Self>) {
        if !height.is_finite() {
            return;
        }
        let column_px = self.column_px();
        let Some(band) = self.bands.get_mut(id) else {
            return;
        };
        band.resize(px_height(height), column_px);
        self.bands_changed(BANDS_WRITE_DEBOUNCE);
        cx.notify();
    }

    /// The column's height in px, as the window's bounds last gave it:
    /// `u32::MAX` until a frame lands, so a clamp has no cap.
    pub(super) fn column_px(&self) -> u32 {
        self.last_bounds
            .map_or(u32::MAX, |bounds| px_height(f32::from(bounds.size.height)))
    }

    /// A press on a row of a band's menu, at
    /// the App level: the Settings door opens a window, which no
    /// shell update may wrap, the way the strip's gear does it. Every
    /// other pick lands in the shell.
    pub(super) fn band_menu_pick(shell: &Entity<Self>, id: &str, pick: BandMenuPick, cx: &mut App) {
        if pick == BandMenuPick::Settings {
            Self::open_settings(
                shell,
                dropterm::core::settings::SettingsPage::Appearance,
                cx,
            );
            return;
        }
        shell.update(cx, |shell, cx| shell.band_menu_pick_in(id, pick, cx));
    }

    /// The menu's other picks: the band's
    /// three doors change the band and write its state, and the two
    /// of the strip's doors that ride the shell take its own paths.
    pub(super) fn band_menu_pick_in(
        &mut self,
        id: &str,
        pick: BandMenuPick,
        cx: &mut Context<Self>,
    ) {
        match pick {
            BandMenuPick::MoveToTop => {
                if let Some(band) = self.bands.get_mut(id) {
                    band.move_to(crate::panels::BandEdge::Top);
                }
                self.bands_changed(Duration::ZERO);
                cx.notify();
            }
            BandMenuPick::MoveToBottom => {
                if let Some(band) = self.bands.get_mut(id) {
                    band.move_to(crate::panels::BandEdge::Bottom);
                }
                self.bands_changed(Duration::ZERO);
                cx.notify();
            }
            BandMenuPick::Hide => self.hide_band(id, cx),
            BandMenuPick::NewTab => self.new_tab(cx),
            BandMenuPick::PastedImages => self.open_images_panel(cx),
            // The App-level door took it before this ran.
            BandMenuPick::Settings => {}
        }
    }

    /// Hide a band: its flag turns, its seat and its
    /// views' content stand, and the state is written.
    pub(super) fn hide_band(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(band) = self.bands.get_mut(id) {
            band.hide();
        }
        self.bands_changed(Duration::ZERO);
        cx.notify();
    }

    /// A band's toggle: the `Ctrl+Shift+B`
    /// chord for the chips band, a bound `toggle_band_<id>` chord, and
    /// the palette's row all land here. The flag flips in the band set
    /// and the state file is written; `config.ron` is not touched. A
    /// band nothing declares any more plans nothing, at one line: its
    /// id still resolves, since the ids parse structurally.
    pub(crate) fn toggle_band(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(band) = self.bands.get_mut(id) else {
            println!(
                "dropterm: panels: no band {id} to toggle at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return;
        };
        band.hidden = !band.hidden;
        self.bands_changed(Duration::ZERO);
        cx.notify();
    }

    /// A change to a band: the state file is
    /// written at the tick's apply point, `delay` from now at the
    /// latest. The session save's shape: a change inside a pending
    /// debounce brings its write no later than `delay` allows, never
    /// postpones it.
    pub(super) fn bands_changed(&mut self, delay: Duration) {
        let due = Instant::now() + delay;
        self.bands_due = Some(self.bands_due.map_or(due, |pending| pending.min(due)));
    }

    /// The tab-chips reply's landing step,
    /// the titles' own shape: a matched reply writes each tab's
    /// decoration (`None` clears it), a tab the source malformed is
    /// absent and keeps its prior, and a stale or superseded reply
    /// drops whole.
    pub(super) fn land_tab_chips(
        &mut self,
        token: u64,
        stale: bool,
        values: Vec<dropterm::core::tabs::TabChipValue>,
        cx: &mut Context<Self>,
    ) {
        if let Some(values) = self.tab_chips.apply_reply(token, stale, values) {
            for value in values {
                self.tabs
                    .note_decoration(TabId(value.tab), value.decoration);
            }
            cx.notify();
        }
    }

    /// The tab rows reply's landing step, the
    /// decoration's own shape: a matched reply writes each tab's
    /// content (`None` is the app's own tab and clears it), a tab the
    /// source malformed is absent and keeps its prior, and a stale or
    /// superseded reply drops whole.
    pub(super) fn land_tab_rows(
        &mut self,
        token: u64,
        stale: bool,
        values: Vec<dropterm::core::tabs::TabRowValue>,
        cx: &mut Context<Self>,
    ) {
        if let Some(values) = self.tab_rows.apply_reply(token, stale, values) {
            for value in values {
                self.tabs.note_content(TabId(value.tab), value.content);
            }
            cx.notify();
        }
    }

    /// The status gather: the tick's snapshot of the
    /// active tab's facts, read off the engine and the filesystem
    /// once, which the mirror carries to every band view's ctx. The
    /// render path performs zero filesystem reads by construction.
    /// The tick also clears the refusal verdict's and the copied
    /// chip's seats when their windows pass, keeps the clock's text,
    /// and logs the command timer's boundary rows.
    #[expect(
        clippy::too_many_lines,
        reason = "the reference app's own assembly shape: every seat's read beside its gate, one StatusInputs build"
    )]
    pub(super) fn refresh_status_band(&mut self, cx: &mut Context<Self>) {
        // The refusal verdict's expiry: the tick
        // clears the chip when its 3 s window passes.
        if let Some((_, until)) = self.paste_refusal
            && Instant::now() >= until
        {
            self.paste_refusal = None;
            cx.notify();
        }
        // The link verdict's expiry (clickable-text spec, link-hooks
        // task 6): the refusal's own window, the same tick.
        if let Some((_, until)) = self.link_verdict
            && Instant::now() >= until
        {
            self.link_verdict = None;
            cx.notify();
        }
        // A band chip's copy flash: the copy's own
        // window.
        if let Some((_, until)) = self.chip_copied
            && Instant::now() >= until
        {
            self.chip_copied = None;
            cx.notify();
        }
        // The clock recomputes each tick and flips exactly at the
        // minute boundary (a pure format of now, never a timer of
        // this shell's own; the tick is the wake). Always gathered:
        // a band view's ctx carries it.
        let text = status::clock_text(&jiff::Zoned::now());
        if self.status_clock.as_deref() != Some(text.as_str()) {
            // The minute-boundary row (gn-1's walk evidence): the
            // text flips only at a boundary, so each logged flip
            // names the tick the clock turned on.
            println!(
                "dropterm: status clock flipped to {text} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            // The flip is the paint the clock chip needs: notify
            // here, not every tick (the scaffold's unconditional
            // notify rebuilt the tree ten times a second busy or
            // idle).
            cx.notify();
        }
        self.status_clock = Some(text);
        let Some(pane) = self.active_pane() else {
            // No pane, no facts: the mirror a band view reads empties.
            self.status_mirror = serde_json::Value::Null;
            return;
        };
        // Every engine read the inputs need, under one guard — then
        // the two filesystem reads outside it (the reference's own
        // split: the comm read and the `.git` walk are the band's
        // lone syscalls, refreshed at event points, never per
        // frame). Every read is ungated: the mirror a
        // band view's ctx carries needs every fact whatever the old
        // band's keys hide, and those keys gate their own seats at
        // the resolve.
        let engine = pane.read(cx).terminal.clone();
        let (
            foreground,
            cwd,
            zoom_adj,
            grid,
            spawn_grid,
            scrolled_back,
            reported_cwd,
            exit_status,
            (live_running, running_elapsed),
            frozen_duration,
            progress,
            program_status,
            missed_activity,
            attention_red,
            attention_bright_red,
        ) = {
            let mut engine = engine.lock().expect("engine lock");
            // A dead reporter's last number never outlives its
            // window: the decay lands at the tick within 100 ms of
            // the deadline (the reference sleeps to the instant;
            // this shell's tick is the wake).
            engine.expire_progress();
            let frozen_duration = engine.command_frozen();
            let colors = engine.colors();
            let scheme_red = |rgb: alacritty_terminal::vte::ansi::Rgb| {
                (
                    f32::from(rgb.r) / 255.0,
                    f32::from(rgb.g) / 255.0,
                    f32::from(rgb.b) / 255.0,
                )
            };
            (
                engine.foreground_process_name(),
                engine.working_directory(),
                engine.zoom_adj(),
                engine.grid(),
                engine.spawn_grid(),
                engine.scrolled_back_lines(),
                // The path seat's authoritative source (osc7-cwd
                // spec), gathered ungated like the ssh stand-in it
                // outranks: the branch rule reads the fact even when
                // the path key hides the seat.
                engine.reported_cwd(),
                engine.command_exit(),
                engine.command_live(),
                frozen_duration,
                engine.reported_progress(),
                engine.program_status(),
                engine.missed_activity(),
                colors[alacritty_terminal::vte::ansi::NamedColor::Red as usize].map(scheme_red),
                colors[alacritty_terminal::vte::ansi::NamedColor::BrightRed as usize]
                    .map(scheme_red),
            )
        };
        // The live elapsed's figure flips per second while a command
        // runs: that flip is the paint the command chip needs, so the
        // tick notifies on it (the scaffold notified every 100 ms
        // unconditionally). Frozen pairs are static — nothing ticks.
        let elapsed_figure = running_elapsed.map(|elapsed| elapsed.as_secs());
        if self.status_elapsed_figure != elapsed_figure {
            self.status_elapsed_figure = elapsed_figure;
            cx.notify();
        }
        // The ssh stand-in: the cmdline read
        // waits for an ssh foreground, and the engine re-verifies the
        // comm before the read itself. Always gathered: the mirror
        // carries it.
        let ssh_destination = (foreground.as_deref() == Some("ssh"))
            .then(|| engine.lock().expect("engine lock").ssh_destination())
            .flatten();
        // The narration name for the frozen pairing (command-lifecycle
        // OQ-1): the last comm sampled running on this tab, kept
        // per-tab so a switch can never pair one tab's name with
        // another's duration.
        if let (Some(id), Some(name)) = (self.tabs.active_id(), foreground.as_deref()) {
            self.tabs.note_running_comm(id, name.to_string());
        }
        let frozen_name = self
            .tabs
            .active_id()
            .and_then(|id| self.tabs.running_comm(id));
        // Always gathered, the `.git` walk included: the mirror
        // carries the branch.
        let branch = status::git_branch(branch_dir(
            cwd.as_deref(),
            reported_cwd.as_ref(),
            self.hostname.as_deref(),
        ));
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let shell = active_shell_name(pane.read(cx).spawn_program(), &self.config);
        let frozen =
            frozen_duration.map(|duration| (frozen_name.clone().unwrap_or_default(), duration));
        // The inputs, built once a tick and ungated:
        // the mirror a band view's ctx carries needs every fact.
        let inputs = StatusInputs {
            home: home.as_deref(),
            cwd: cwd.as_deref(),
            reported_cwd: reported_cwd.clone(),
            hostname: self.hostname.as_deref(),
            shell: &shell,
            // The profile seat: the active tab's id resolved
            // against the live config — a deleted or renamed profile
            // reads absent, never a stale name.
            profile_name: self
                .tabs
                .active_id()
                .and_then(|id| self.tabs.profile_id_of(id))
                .and_then(|id| dropterm::core::profile::find(&self.config.profiles, id))
                .map(|profile| profile.name.as_str()),
            zoom_adj,
            // The zoom step every spawn builds from — core's own
            // default, the same leg the libcosmic assembly reads.
            zoom_step_mul_100: dropterm::core::terminal::TerminalOptions::default()
                .font_size_zoom_step_mul_100,
            foreground: foreground.as_deref(),
            branch: branch.as_deref(),
            grid: Some(grid),
            spawn_grid: Some(spawn_grid),
            tab_position: self.tabs.position().map(|(index, total)| {
                (
                    u16::try_from(index + 1).unwrap_or(u16::MAX),
                    u16::try_from(total).unwrap_or(u16::MAX),
                )
            }),
            clock: self.status_clock.as_deref(),
            running_elapsed: live_running.then_some(running_elapsed).flatten(),
            frozen: frozen
                .as_ref()
                .map(|(name, duration)| (name.as_str(), *duration)),
            exit_status,
            scrolled_back: Some(scrolled_back),
            // The pasted chip: the active tab's ledger count —
            // the chip's visibility is its conditionality, zero
            // pastes reads the same as absent.
            pasted: self
                .tabs
                .active_id()
                .and_then(|id| self.tabs.pasted_images(id))
                .map(<[dropterm::core::tabs::PastedImage]>::len),
            progress,
            program_status,
            ssh_destination: ssh_destination.as_deref(),
            missed_activity,
            attention_red,
            attention_bright_red,
            // The host's last progress report:
            // a store, never a gather; the resolver gates it on its key.
            script_progress: self.script_progress.as_ref(),
        };
        // The mirror: every fact, ungated, as a band
        // view's ctx carries it.
        self.status_mirror = dropterm::core::lua_host::status_ctx(&inputs);
        // The command timer's boundary rows (the duration rows' walk
        // evidence): one row at each start (the live elapsed's first
        // stand) and each finish (the frozen pair's landing), never
        // per tick.
        let timer_state = (
            live_running.then_some(running_elapsed).flatten().is_some(),
            frozen.clone(),
            exit_status,
        );
        if timer_state != self.command_timer_logged {
            println!(
                "dropterm: status timer live={} frozen={:?} exit={:?} at +{}ms",
                timer_state.0,
                timer_state.1,
                timer_state.2,
                self.boot.elapsed().as_millis()
            );
            self.command_timer_logged = timer_state;
        }
    }

    /// The strip element with every interaction wired (the strip is
    /// view-only: each callback routes one shell call, itself routed
    /// through core).
    #[expect(
        clippy::let_and_return,
        reason = "the one binding names the built element between the long builder chain and the return"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "one builder chain wires the strip's whole gesture surface: rows, corner, rename, the drag's three reports"
    )]
    pub(super) fn tab_strip(
        &self,
        cx: &mut Context<Self>,
        strip: gpui::Hsla,
        fg: gpui::Hsla,
        edge: crate::panels::BandEdge,
        row_height: f32,
    ) -> tab_bar::TabBarView {
        let shell = cx.entity();
        // The strip's palette beside the band's: same scheme,
        // the strip's own fg and background — one color source.
        let colors = self.chrome_theme().colors;
        let bg = colors[alacritty_terminal::vte::ansi::NamedColor::Background]
            .map_or(strip, |rgb| tab_bar::hsla(rgb.r, rgb.g, rgb.b));
        let palette = crate::band::ScriptPalette::resolve(&colors, fg, bg);
        let scroll = std::rc::Rc::clone(&self.strip_scroll);
        let rows = self.laid_rows(&palette, fg);
        let copied = self.chip_copied.as_ref().map(|(key, _)| key.clone());
        let on_press = Self::chip_press_route(shell.clone());
        let bar = tab_bar::TabBarView::new(rows, strip, fg, scroll)
            .styled(std::rc::Rc::clone(&self.style_engine), palette)
            .row_height(row_height)
            .edge(edge)
            .chip_press(self.band_font.clone(), copied, on_press)
            .on_select({
                let shell = shell.clone();
                move |id, window, cx: &mut App| {
                    let pointer_x = f32::from(window.mouse_position().x);
                    shell.update(cx, |shell, cx| {
                        shell.note_tab_press(id, pointer_x);
                        shell.select_tab(id, cx);
                    });
                }
            })
            .on_close({
                let shell = shell.clone();
                move |id, window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.request_close(id, window, cx));
                }
            })
            .on_rename({
                let shell = shell.clone();
                move |id, window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.start_rename(id, window, cx));
                }
            })
            // The drag's reports: the lift, each
            // move over the strip, and the drop, all into the shell
            // that owns the drag.
            .on_drag_start({
                let shell = shell.clone();
                move |dragged, grab_x, window, cx: &mut App| {
                    shell.update(cx, |shell, cx| {
                        shell.tab_drag_started(dragged, grab_x, window, cx);
                    });
                }
            })
            .on_drag_hover({
                let shell = shell.clone();
                move |dragged, to, pointer_x, _window, cx: &mut App| {
                    shell.update(cx, |shell, cx| {
                        shell.tab_drag_hover(dragged, to, pointer_x, cx);
                    });
                }
            })
            .on_move({
                let shell = shell.clone();
                move |dragged, _window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.tab_drag_dropped(dragged, cx));
                }
            })
            .on_menu_pick({
                let shell = shell.clone();
                move |id, pick, window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.tab_menu_pick(id, pick, window, cx));
                }
            })
            .on_cancel_rename({
                let shell = shell.clone();
                move |_window, cx: &mut App| {
                    shell.update(cx, Shell::cancel_open_rename);
                }
            })
            .on_new_tab({
                let shell = shell.clone();
                move |_window, cx: &mut App| {
                    shell.update(cx, Shell::new_tab);
                }
            })
            // The `+` dropdown's pick: the plain row rides the
            // `+`'s own funnel, a profile row launches the preset.
            .on_plus_menu({
                let shell = shell.clone();
                move |profile, _window, cx: &mut App| match profile {
                    None => shell.update(cx, Shell::new_tab),
                    Some(index) => {
                        shell.update(cx, |shell, cx| shell.open_profile_tab(index, cx));
                    }
                }
            })
            .profile_names(
                self.config
                    .profiles
                    .iter()
                    .map(|profile| profile.name.clone())
                    .collect(),
            )
            // Each tab's plugin rows, composed
            // per tab under that tab's own scope at the render.
            .plugin_menu_rows(self.tab_plugin_rows())
            // The drag in flight: the shell's
            // preview, when there is one.
            .drag(self.tab_drag)
            // The hide button: shown while the
            // key is on, its arrow by the edge, its tip naming the
            // chord the keybind table holds for the hide action.
            .hide_button(self.hide_button())
            .settings_tip(Some("Settings".into()))
            .on_settings({
                let shell = shell.clone();
                move |_window: &mut gpui::Window, cx: &mut App| {
                    Self::open_settings(
                        &shell,
                        dropterm::core::settings::SettingsPage::Appearance,
                        cx,
                    );
                }
            })
            .on_hide({
                let shell = shell.clone();
                move |_window, cx: &mut App| {
                    shell.update(cx, |shell, _| shell.request_hide());
                }
            })
            .when_some(
                self.rename
                    .as_ref()
                    .map(|edit| (edit.tab, edit.state.clone())),
                |bar, (tab, state)| bar.renaming(tab, state),
            );
        bar
    }

    /// The strip's rows, each wearing the content the tab rows source
    /// answered for its tab.
    pub(super) fn laid_rows(
        &self,
        palette: &crate::band::ScriptPalette,
        fg: gpui::Hsla,
    ) -> Vec<tab_bar::RowVm> {
        let engine = self.style_engine.borrow();
        let mut rows = self.tabs.rows();
        for (row, record) in rows.iter_mut().zip(self.tabs.records()) {
            row.content = record
                .content
                .as_ref()
                .map(|content| Self::lay_tab_content(record.id.0, content, &engine, palette, fg));
        }
        rows
    }

    /// One tab's content as the strip lays it (tab-rows spec, R4,
    /// R10): each chip through the band's chip painter under the tab's
    /// address, each text row as a view's is laid, and the class and
    /// the wrap choice as the source gave them.
    pub(super) fn lay_tab_content(
        tab: u32,
        content: &dropterm::core::tabs::TabContent,
        engine: &dropterm::core::style_engine::StyleSet,
        palette: &crate::band::ScriptPalette,
        fg: gpui::Hsla,
    ) -> tab_bar::RowContent {
        use dropterm::core::slots::PanelItem;
        tab_bar::RowContent {
            class: content.class.clone(),
            wrap: content.wrap,
            items: content
                .rows
                .iter()
                .flatten()
                .filter_map(|item| match item {
                    PanelItem::Chip(chip) => Some(tab_bar::RowItem::Chip(chip_vm(
                        ChipSeat::Tab(tab),
                        chip,
                        engine,
                        palette,
                        fg,
                    ))),
                    PanelItem::Row(row) => {
                        Some(tab_bar::RowItem::Text(tab_text(row, engine, palette)))
                    }
                    // The parse refuses a field row inside a tab (TR9).
                    PanelItem::Field(_) => None,
                })
                .collect(),
        }
    }

    /// The hide button the strip is handed (close-button spec, R1 to
    /// R3, 2026-11-30): nothing while the key is off; otherwise the
    /// arrow by the terminal's edge and a tip naming the chord the
    /// keybind table holds for the hide action, the default or a
    /// rebound one. A cleared `hide` names no chord: the bare label.
    pub(super) fn hide_button(&self) -> Option<tab_bar::HideButton> {
        self.config
            .hide_button_enabled
            .then(|| tab_bar::HideButton {
                icon: tab_bar::hide_button_icon(self.inputs.geometry.edge),
                tip: dropterm::core::keybinds::effective_binding(
                    "hide",
                    &self.config.custom_key_binds,
                )
                .map_or_else(
                    || "Hide DropTerm".to_owned(),
                    |chord| format!("Hide DropTerm ({chord})"),
                )
                .into(),
            })
    }

    /// The pane's slot in the column (gpui-tabs Task 1's content
    /// half): the flex-grown pane, wrapped for the terminal context
    /// menu (gpui-chrome, py-5 the profile folders) — the pane's
    /// default-mode right press bubbles to this wrap and opens
    /// core's rows through the Kit's popover path, the same route
    /// the per-tab menu rides, over the live profile list (the
    /// folders' own ruling: zero profiles keep the flat menu).
    pub(super) fn pane_area(
        &mut self,
        pane: Entity<TerminalPane>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let shell = cx.entity();
        let pick: crate::context_menu::PickFn =
            std::rc::Rc::new(move |pick, window: &mut Window, cx: &mut App| {
                // The Settings row must not enter a shell update (the
                // drawer's build reads the shell — the gc2 finding):
                // it rides the same App-level toggle the gear uses,
                // before the update borrow begins.
                if pick == crate::context_menu::Pick::Item(crate::context_menu::Item::Settings) {
                    Self::open_settings(
                        &shell,
                        dropterm::core::settings::SettingsPage::Appearance,
                        cx,
                    );
                    return;
                }
                shell.update(cx, |shell, cx| shell.context_menu_pick(pick, window, cx));
            });
        // The menu composes at the open (context-menu-rows): the Kit
        // asks once per open, in a defer after the press, and the
        // pointer's position is the click for both of its open paths
        // (a right press, a touch long press), so nothing stored can
        // go stale. The shell and the pane are held weakly: the closure
        // outlives the frame it was built in, and a pane already gone
        // gives an empty site.
        let menu_shell = cx.entity();
        let menu_pane = pane.downgrade();
        let menu_profiles = self.config.profiles.clone();
        div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(pane)
            .context_menu(move |menu, window, cx| {
                let site = menu_pane
                    .upgrade()
                    .map(|pane| pane.read(cx).menu_site(window.mouse_position()))
                    .unwrap_or_default();
                let (entries, more) = menu_shell.read_with(cx, |shell, _| {
                    // The pane shown is the active tab's, so the menu
                    // opens under that tab's scope.
                    let scope = shell.tab_scope(shell.tabs.active_id());
                    let (entries, _) = shell.menu_entries(&site, Some(&scope));
                    (entries, shell.more_state())
                });
                crate::context_menu::build_menu(
                    menu,
                    &entries,
                    &site,
                    &menu_profiles,
                    more,
                    &pick,
                    window,
                    cx,
                )
            })
            .into_any_element()
    }

    /// The column's children, top to bottom:
    /// the top rows above the pane and the bottom rows under it, each
    /// row taking its own band's element and the strip row the
    /// strip's. Every row's band stands among `bands`: both read one
    /// stand rule.
    pub(super) fn column_children(
        rows: &crate::panels::ColumnRows,
        pane: gpui::AnyElement,
        mut bands: Vec<(String, gpui::AnyElement)>,
    ) -> Vec<gpui::AnyElement> {
        let mut children = Vec::with_capacity(rows.top.len() + rows.bottom.len() + 1);
        for row in &rows.top {
            children.push(Self::take_band(&mut bands, row));
        }
        children.push(pane);
        for row in &rows.bottom {
            children.push(Self::take_band(&mut bands, row));
        }
        children
    }

    /// The element of the band one column `row` names, taken out of
    /// the standing `bands`: a row's element is laid once.
    pub(super) fn take_band(
        bands: &mut Vec<(String, gpui::AnyElement)>,
        row: &crate::panels::ColumnRow,
    ) -> gpui::AnyElement {
        let id = match row {
            crate::panels::ColumnRow::Strip => dropterm::core::plugins_manifest::SHELL_BAND_ID,
            crate::panels::ColumnRow::Band(id) => id.as_str(),
        };
        let at = bands
            .iter()
            .position(|(band, _)| band == id)
            .unwrap_or_else(|| {
                panic!("the band `{id}` stands in the column but no element was built for it")
            });
        bands.swap_remove(at).1
    }

    pub(super) fn band_column(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        // The drawer's content is the column: the active pane, the
        // strip band beside it, and the other bands beyond (panel-
        // bands decision 4) — and the same slide translation carries
        // the whole column.
        let pane_background =
            self.chrome_theme().colors[alacritty_terminal::vte::ansi::NamedColor::Background];
        let (strip, _) = tab_bar::strip_pair(pane_background);
        let Some(pane) = self.active_pane() else {
            return div().size_full().into_any_element();
        };
        let pane_area = self.pane_area(pane, cx);
        // The column's rows are read from the band state before the
        // bands' elements are built: a row names what stands, and
        // takes the element built for it. This drawer has no grab bar
        // element (the layer surface's edges are its own), so the
        // bands take the slot beside the pane directly.
        let rows = crate::panels::column_rows(&self.standing(self.inputs.geometry.edge));
        let bands = self.standing_bands(pane_background, cx);
        let mut children = Self::column_children(&rows, pane_area, bands);
        // The drag edge (the grab bar's port, sr-2's funnel fed real
        // input): a thin grab strip at the drawer's free edge, the
        // press arming the machine's drag; the live move and release
        // ride the column itself so the drag tracks the pointer
        // wherever it roams — the reference bar's own capture shape.
        // Windows's arm is windows-surface's (W19, landed): the
        // drop-down carries the drag edge, Phase A's applies riding
        // the Mac rule (one swap per drag) until task 8's in-place
        // rule.
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            let drag_edge = Self::drag_edge_strip(cx, strip);
            if self.inputs.geometry.edge == Edge::Bottom {
                children.insert(0, drag_edge);
            } else {
                children.push(drag_edge);
            }
            // The drag capture (the 2026-11-16 grow-drag lesson): div
            // move/up listeners are hover-gated inside their hitbox
            children.push(Self::drag_capture(cx));
        }
        // The drawer's own frame (the slide's canvas rule, fifth
        // walk): the Kit's WindowBorder painted a 1 px frame at the
        // window bounds — static while the band slides — so the
        // drawer carries its frame itself, as an overlay pinned to
        // the column. Absolute and zero-layout on purpose: the pane's
        // cell metrics stay byte-identical to the frameless column,
        // and the same border color the Kit's frame rode
        // (`window_border` fell back to `border`). The column is what
        // translates, so the frame rides the slide in both paths.
        let column = div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .children(children)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .border_1()
                    .border_color(cx.theme().border),
            );
        // The rails' mount (panel-containers PC3, left-rail spec): both
        // gates off is this exact element; a gate on wraps the column
        // beside that rail at the rail's remembered width.
        let column = self.rail_column(column, cx);
        column.into_any_element()
    }
}
