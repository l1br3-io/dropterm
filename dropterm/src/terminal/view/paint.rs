// SPDX-License-Identifier: GPL-3.0-only

//! One frame's paint: the pane, its background and resize, the kept rows, the overlay menu.

use super::{
    App, Arc, Cell, Colors, FontWeight, GridGeometry, Mutex, PaneSkin, Pixels, SCROLLBAR_WIDTH,
    ScrollbarGeometry, StyledRun, Terminal, TextAlign, UnderlineStyle, WalkLog, fill, grid, point,
    px, scrollbar_thumb_color, selection, suggest,
};

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::Line;
use alacritty_terminal::term::TermMode;
use gpui_component::ActiveTheme as _;

/// One pane's paint: resize to the granted bounds, run the pin
/// funnel's settle close, drain the update flag, then walk the
/// visible grid through the projection and the shaper. One function
/// reads the whole frame together — the grid walk, the selection
/// overlay, and the evidence rows share the one lock and the one
/// geometry; splitting them re-derives the lock order per piece.
#[expect(
    clippy::too_many_lines,
    reason = "the frame reads one lock and one geometry end to end; the walk, the overlay, and the evidence rows are one pass"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "the frame's shared handles each stand alone at the call site; a param struct would bundle five unrelated Arcs"
)]
pub(super) fn paint_pane(
    terminal: &Arc<Mutex<Terminal>>,
    skin: &PaneSkin,
    walk_log: &Arc<Mutex<WalkLog>>,
    image_cache: &Arc<Mutex<super::super::images::ImageCache>>,
    viewport_origin: &Arc<Mutex<gpui::Point<Pixels>>>,
    kept_rows: &Arc<Mutex<KeptRows>>,
    menu_chrome: suggest::MenuChrome,
    scrollbar_expanded: bool,
    bounds: gpui::Bounds<Pixels>,
    window: &mut gpui::Window,
    cx: &mut App,
) {
    // The viewport's room inside the pane: the pane less its top
    // padding. Its origin is this frame's truth for the pointer
    // handlers, which convert window coordinates through it (GPUI's
    // mouse events carry window coordinates; the painted bounds are
    // the slide-aware layout, the slide's `top` included). A point
    // over the padding reads as a negative y, which the cell
    // arithmetic clamps to the first row.
    let viewport = viewport_bounds(bounds);
    *viewport_origin.lock().expect("pane origin") = viewport.origin;
    let mut terminal = terminal.lock().expect("engine lock");
    let reserved = if skin.scrollbar { SCROLLBAR_WIDTH } else { 0. };
    let granted = resize_to_bounds(&mut terminal, viewport, reserved);
    // The pin funnel's settle close (the fresh-start trace's shape):
    // this frame is where a laid-out surface's granted size lands —
    // the draw resized before any granted-size echo could arrive, and
    // `resize` no-ops on unchanged sizes, so waiting for a changed
    // resize here waits forever. The close at the grid already held
    // freezes the record and arms the fresh-prompt latch; the update
    // it owes runs in this frame's own drain, so the shell's first
    // prompt adopts and the overlays answer on a fresh tab. A
    // zero-width frame makes no request and settles nothing; a
    // settled record never re-snapshots.
    if granted && terminal.settle_spawn_grid_now() {
        terminal.needs_update = true;
    }

    // The wakeup's update, on the render path (the widget's rule).
    if terminal.needs_update {
        terminal.needs_update = false;
        let _ = terminal.update();
    }

    // The scrollbar's ratios, read before the term guard below, because the
    // engine's `scrollbar` takes the term lock itself and this frame's
    // guard would deadlock it. The resize above has already settled the
    // grid the ratios describe; the strip's absence makes this the paint's
    // `None` too.
    let scrollbar_ratios = if skin.scrollbar {
        terminal.scrollbar()
    } else {
        None
    };

    // The overlays are the live rich pane's: the fact and the menu's bundle
    // are read once per frame here, before the term guard below, because
    // the gates take that lock themselves. `native`, and a rich pane that
    // stands aside, paint neither the ghost nor the menu.
    let overlays_live = terminal.overlays_live();
    let menu = suggest::MenuPaint::capture(&terminal, menu_chrome);
    // The walk's menu evidence row: the menu's shape, once per
    // change.
    if let Some(menu) = menu.as_ref() {
        let mut log = walk_log.lock().expect("walk log");
        let shape = (menu.rows.len(), menu.selected);
        if log.menu != Some(shape) {
            println!(
                "dropterm: pane menu now {} rows (selected {}) — {:?}",
                menu.rows.len(),
                menu.selected,
                menu.rows
                    .iter()
                    .map(|row| row.label.clone())
                    .collect::<Vec<_>>()
            );
            log.menu = Some(shape);
        }
    }

    let term = terminal.term.lock();
    let grid = term.grid();
    let display_offset = grid.display_offset();
    let cols = grid.columns();
    let rows = grid.screen_lines();
    let cell = terminal.size();
    let font_size = px(terminal.with_buffer(|buffer| buffer.metrics().font_size));
    let geometry = GridGeometry {
        font_size,
        cell_width: px(cell.cell_width),
        cell_height: px(cell.cell_height),
    };

    // The walk's grid evidence row: the resting grid, once per change.
    {
        let mut log = walk_log.lock().expect("walk log");
        if log.grid != Some((cols, rows)) {
            println!(
                "dropterm: pane grid {cols}x{rows} at scroll offset {display_offset} \
                 (cell {:.2}x{:.2}, font {:.1}px)",
                cell.cell_width,
                cell.cell_height,
                geometry.font_size.as_f32()
            );
            log.grid = Some((cols, rows));
        }
    }

    // The caret: the terminal's own cursor mode, read after this
    // frame's update as ever, and always a block (the libcosmic
    // build's rule). It is the one caret on screen. Grid semantics
    // (pinned by the probe test in this module): `Line(0)` is the
    // screen's top, lines grow downward, and the cursor's line is a
    // screen row — so scrolled state `d` puts it at display row
    // `cursor.line + d`, on the display only while that lands inside
    // the rows.
    let cursor = grid.cursor.point;
    let shows_cursor = term.mode().contains(TermMode::SHOW_CURSOR);
    let cursor_row = usize::try_from(cursor.line.0).unwrap_or(0) + display_offset;
    let caret_row = shows_cursor.then_some(cursor_row);

    // The visible rows, read off `display_iter` — the same walk the
    // engine's own projection rides, top row first (hand-rolled
    // `Line` math into unheld history panics the grid's storage; the
    // iterator is the supported traversal) — into the kept rows: a
    // row that stands as it was shaped keeps its runs, and only what
    // moved is projected and shaped again this frame.
    let mut kept = kept_rows.lock().expect("kept rows lock");
    kept.sync(
        grid.display_iter(),
        rows,
        caret_row,
        cursor.column.0,
        RowKey {
            font: skin.font.clone(),
            font_size: f32::from(geometry.font_size).to_bits(),
            cell_width: f32::from(geometry.cell_width).to_bits(),
            colors: skin.colors,
        },
        |run| shape_run(run, &skin.font, &geometry, window.text_system()),
    );

    // The window background under every row, the padding above the
    // first included.
    pane_background(skin, bounds, window);

    // Inline images, seat collection (gpui-parity Task 2; the
    // libcosmic widget's two-pass rule): every covered cell carries
    // its normalized sub-rect of the shared image — the draw clips
    // to the cell, the clip the sub-rect. A beneath-layer id (an
    // unrecorded one — every iterm image — or kitty `z<0`) draws
    // under the glyph pass; an above-layer one (kitty `z>=0`)
    // collects for the pass after the glyphs, still below the
    // cursor and the ghost overlays. An evicted id draws blank
    // (OQ-3): the cell stands, the handle dying with the pixels
    // through the store's removal report.
    let mut beneath_images: Vec<(
        gpui::Bounds<Pixels>,
        gpui::Bounds<Pixels>,
        Arc<gpui::RenderImage>,
    )> = Vec::new();
    let mut above_images: Vec<(
        gpui::Bounds<Pixels>,
        gpui::Bounds<Pixels>,
        Arc<gpui::RenderImage>,
    )> = Vec::new();
    {
        let store = Arc::clone(&terminal.images);
        let mut store = store.lock().expect("image store");
        let mut cache = image_cache.lock().expect("image cache");
        cache.sync_removals(store.take_removed());
        for (row, kept_row) in kept.rows.iter().enumerate() {
            for (col, cell) in kept_row.cells.iter().enumerate() {
                let Some(sub) = cell.image() else {
                    continue;
                };
                let Some(handle) = cache.handle_for(sub.image, || store.get(sub.image).cloned())
                else {
                    continue;
                };
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "cell indices < 2^24, exact in f32"
                )]
                let (x, y) = (
                    viewport.origin.x + geometry.cell_width * col as f32,
                    viewport.origin.y + geometry.cell_height * row as f32,
                );
                let cell_bounds = gpui::Bounds {
                    origin: point(x, y),
                    size: gpui::size(geometry.cell_width, geometry.cell_height),
                };
                let seat = (
                    super::super::images::image_draw_bounds(cell_bounds, sub),
                    cell_bounds,
                    handle,
                );
                if store.layer_of(sub.image) < 0 {
                    beneath_images.push(seat);
                } else {
                    above_images.push(seat);
                }
                let mut log = walk_log.lock().expect("walk log");
                if !log.placed_images.contains(&sub.image) {
                    log.placed_images.push(sub.image);
                    println!(
                        "dropterm: pane image {} placed (first covered cell col {col} row {row}, {} layer)",
                        sub.image,
                        if store.layer_of(sub.image) < 0 {
                            "beneath"
                        } else {
                            "above"
                        }
                    );
                }
            }
        }
    }
    // The beneath pass: under the glyphs.
    for (image_bounds, cell_bounds, handle) in beneath_images {
        let _ = window.paint_image(
            cell_bounds,
            image_bounds,
            gpui::Corners::default(),
            handle,
            0,
            false,
        );
    }

    for (row, kept_row) in kept.rows.iter().enumerate() {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a viewport row index: far below 2^24, exact in f32"
        )]
        let row_origin_y = viewport.origin.y + geometry.cell_height * row as f32;
        let caret_col = (caret_row == Some(row)).then_some(cursor.column.0);
        // The caret's own quad: the block is the cell's rect in the
        // cell's resolved foreground, painted under the glyphs. The
        // projected run carries the same rect as its background
        // color, but that rect rides the shaper's glyph-boundary
        // flush — the one link in the caret chain no walk ever
        // banked (the hardware walks' "no cursor" against a paint
        // that traced green up to the run); the quad's geometry is
        // the cell's own, shaper-free, so the block no longer
        // depends on it. The run keeps the inverted glyph — the
        // cut-out when the cursor sits on a character.
        if let Some(col) = caret_col
            && let Some(cell) = kept_row.cells.get(col)
        {
            let block = grid::hsla(grid::resolve_color(&skin.colors, cell.fg));
            #[expect(
                clippy::cast_precision_loss,
                reason = "a grid column is far below 2^24: exact in f32"
            )]
            let origin = point(
                viewport.origin.x + geometry.cell_width * col as f32,
                row_origin_y,
            );
            window.paint_quad(fill(
                gpui::Bounds {
                    origin,
                    size: gpui::Size::new(geometry.cell_width, geometry.cell_height),
                },
                block,
            ));
        }
        // The walk's row-0 content evidence (the spike's own check-9
        // row): what the paint actually shaped, logged once per
        // change — the compositor's pixels and this row together
        // pin which side a defect lives on.
        if row < 4 {
            let text = &kept_row.text;
            let mut log = walk_log.lock().expect("walk log");
            let changed = log.rows.get(row).is_none_or(|seen| seen != text);
            if changed {
                log.rows.resize(row + 1, String::new());
                log.rows[row].clone_from(text);
                println!("dropterm: pane row{row} now {text:?}");
            }
        }
        paint_row(
            kept_row,
            &geometry,
            point(viewport.origin.x, row_origin_y),
            window,
            cx,
        );
    }
    let row_count = kept.len();
    drop(kept);

    // The above-layer pass (kitty z>=0): over the glyphs, under the
    // cursor, the ghost, and the menu that follow.
    for (image_bounds, cell_bounds, handle) in above_images {
        let _ = window.paint_image(
            cell_bounds,
            image_bounds,
            gpui::Corners::default(),
            handle,
            0,
            false,
        );
    }

    // The scrollbar thumb: the viewport's place in the scrollback, painted
    // in the strip the resize reserved, over the grid and under the
    // overlays that follow. Expanded while hovered or dragged, the pill at
    // rest; nothing while there is no scrollback to place. The strip is
    // the grid's height, from its origin: the pointer handlers resolve
    // the same geometry against the engine's requested size, so the
    // painted thumb is the band a press hits.
    if let Some(geometry) = ScrollbarGeometry::resolve(
        viewport.size.width.as_f32() - SCROLLBAR_WIDTH,
        viewport.size.height.as_f32(),
        scrollbar_ratios,
    ) {
        let thumb = geometry.thumb_rect(scrollbar_expanded);
        let radius = px(thumb.size.width.as_f32() / 2.);
        let rect = gpui::Bounds {
            origin: point(
                viewport.origin.x + thumb.origin.x,
                viewport.origin.y + thumb.origin.y,
            ),
            size: thumb.size,
        };
        window.paint_quad(
            fill(
                rect,
                scrollbar_thumb_color(&skin.colors, scrollbar_expanded),
            )
            .corner_radii(radius),
        );
    }

    // The ghost-text overlay: the showing's visible string as dim glyphs
    // starting one cell past the cursor, on the cursor's display row. An
    // overlay, never the grid and never the engine's own buffers, so
    // selection, scrollback, and copy see nothing. The engine's clip
    // already guaranteed the fit, and an empty visible (below the
    // three-column draw threshold) fills nothing while the showing still
    // accepts.
    #[expect(
        clippy::cast_precision_loss,
        reason = "cell indices < 2^24, exact in f32"
    )]
    let cursor_row_top = viewport.origin.y + geometry.cell_height * cursor_row as f32;
    if overlays_live
        && let Some(visible) = terminal.suggestion().map(str::to_string)
        && !visible.is_empty()
    {
        let tint = color_hsla(terminal.ghost_color());
        let shaped = shape_overlay_line(&visible, &skin.font, tint, geometry.font_size, window);
        #[expect(
            clippy::cast_precision_loss,
            reason = "a grid column is far below 2^24: exact in f32"
        )]
        let origin = point(
            viewport.origin.x + geometry.cell_width * (cursor.column.0 + 1) as f32,
            cursor_row_top,
        );
        let _ = shaped.paint(
            origin,
            geometry.cell_height,
            TextAlign::Left,
            None,
            window,
            cx,
        );
        let mut log = walk_log.lock().expect("walk log");
        if log.ghost.as_deref() != Some(visible.as_str()) {
            println!(
                "dropterm: pane ghost now {:?} ({} cells past the caret)",
                visible,
                visible.chars().count()
            );
            log.ghost = Some(visible);
        }
    } else {
        // The ghost's dismissal is evidence too: the dismissal rows
        // (another keystroke, a resize, a focus loss) name it.
        let mut log = walk_log.lock().expect("walk log");
        if log.ghost.take().is_some() {
            println!("dropterm: pane ghost cleared");
        }
    }

    // The selection overlay: the range projected onto row spans,
    // the pane foreground at quarter alpha (the repo's text-selection
    // convention). Absolute line L sits at display row L + offset.
    if let Some(range) = term.selection.as_ref().and_then(|s| s.to_range(&term)) {
        let fg = hsla_fg(&skin.colors);
        let mut overlay = gpui::hsla(fg.h, fg.s, fg.l, 0.25);
        for span in selection::spans(&range, cols) {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_possible_wrap,
                clippy::cast_sign_loss,
                reason = "a selected line's absolute index plus the offset is a display row: bounded by the grid's own sizes"
            )]
            let row = (span.line + display_offset as i32) as usize;
            if row >= row_count {
                continue;
            }
            overlay.a = 0.25;
            #[expect(
                clippy::cast_precision_loss,
                reason = "grid columns and rows are far below 2^24: exact in f32"
            )]
            let (x, y, w) = (
                geometry.cell_width * span.start as f32,
                geometry.cell_height * row as f32,
                geometry.cell_width * (span.end - span.start) as f32,
            );
            let origin = point(viewport.origin.x + x, viewport.origin.y + y);
            let size = gpui::Size::new(w, geometry.cell_height);
            window.paint_quad(fill(gpui::Bounds { origin, size }, overlay));
        }
    }

    // The walk's caret evidence row: the caret cell, once per move.
    if let Some(row) = caret_row {
        let cell_at = (cursor.column.0, row);
        let mut log = walk_log.lock().expect("walk log");
        if log.caret != Some(cell_at) {
            println!(
                "dropterm: caret at col {} row {} (block, cell quad)",
                cell_at.0, cell_at.1
            );
            log.caret = Some(cell_at);
        }
    }

    // The completion menu over the prompt row (suggest-overlay
    // spec): the panel and its rows are issued after the grid, so
    // they float above it with no layering ceremony. Its room is the
    // grid's: the padding stays bare.
    if let Some(menu) = menu.as_ref() {
        paint_menu(menu, skin, viewport, &geometry, cursor_row_top, window, cx);
    }
}

/// A cosmic-text color as GPUI color (the ghost tint and the menu's
/// text seats — the engine hands scheme colors over in cosmic-text's
/// shape).
fn color_hsla(color: cosmic_text::Color) -> gpui::Hsla {
    gpui::rgb(u32::from(color.r()) << 16 | u32::from(color.g()) << 8 | u32::from(color.b())).into()
}

/// One text's natural shaped width in the pane's font.
fn shaped_width(
    text: &str,
    font: &gpui::Font,
    font_size: Pixels,
    window: &mut gpui::Window,
) -> f32 {
    shape_overlay_line(text, font, gpui::black(), font_size, window)
        .width
        .as_f32()
}

/// One overlay text line cut to its box: the engine's own truncation, which
/// keeps whole characters and appends the marker while the result fits the
/// width; the whole text when it already fits. `None` when even the marker
/// alone overflows the box, so a run never paints outside its box.
pub(super) fn shape_overlay_line_fitting(
    text: &str,
    font: &gpui::Font,
    color: gpui::Hsla,
    font_size: Pixels,
    max_width: Pixels,
    window: &mut gpui::Window,
) -> Option<gpui::ShapedLine> {
    let text_system = window.text_system();
    let run = gpui::TextRun {
        len: text.len(),
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let runs = [run];
    let mut wrapper = text_system.line_wrapper(font.clone(), font_size);
    let (text, runs) = wrapper.truncate_line(
        text.to_string().into(),
        max_width,
        "\u{2026}",
        &runs,
        gpui::TruncateFrom::End,
    );
    let shaped = text_system.shape_line(text, font_size, &runs, None);
    (shaped.width <= max_width).then_some(shaped)
}

/// Place one text run in the box the layout named: a right-aligned
/// run hugs the box's right edge, an overflowing run is cut with an
/// ellipsis, and an empty box, an empty text, or a box without the
/// room for the marker paints nothing.
fn place_run(
    text: &str,
    font: &gpui::Font,
    color: gpui::Hsla,
    run: &suggest::RunBox,
    font_size: Pixels,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    if text.is_empty() || run.width <= 0. {
        return;
    }
    let Some(shaped) =
        shape_overlay_line_fitting(text, font, color, font_size, px(run.width), window)
    else {
        return;
    };
    let align = if run.align_right {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    let _ = shaped.paint(
        point(px(run.x), px(run.y)),
        px(run.line_h),
        align,
        Some(px(run.width)),
        window,
        cx,
    );
}

/// A logical-pixel rectangle as GPUI bounds.
fn rect_of(rect: suggest::Rect) -> gpui::Bounds<Pixels> {
    gpui::Bounds {
        origin: point(px(rect.x), px(rect.y)),
        size: gpui::size(px(rect.w), px(rect.h)),
    }
}

/// The overlay menu's panel paint (suggest-overlay spec; the chrome
/// rich-input RI-7 built): the icon, the marked label (the typed
/// prefix semibold), the badge chip in its class color, the
/// description dim, the selection's tint, and the argument hint line
/// over the rows. [`suggest::layout_menu`] names every box; the paint
/// shapes each text for its width, hands the widths to the layout, and
/// places every run in its box. It holds no size of its own.
#[expect(
    clippy::too_many_lines,
    reason = "one panel painted in one pass — the measuring, the layout, and the rows' runs share the one geometry"
)]
fn paint_menu(
    menu: &suggest::MenuPaint,
    skin: &PaneSkin,
    bounds: gpui::Bounds<Pixels>,
    geometry: &GridGeometry,
    prompt_row_top: Pixels,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    let theme = cx.theme();
    let fg = theme.popover_foreground;
    let dim = gpui::hsla(fg.h, fg.s, fg.l, 0.55);
    let palette = TokenPalette::for_scheme(fg.l > 0.5);
    let cell_w = geometry.cell_width.as_f32();
    let cell_h = geometry.cell_height.as_f32();
    let font_px = geometry.font_size;
    let mut mark_font = skin.font.clone();
    mark_font.weight = FontWeight::SEMIBOLD;

    // The visible window, under the pane's row budget.
    let range = suggest::menu_visible_window(menu.scroll, menu.rows.len(), menu.visible_rows);
    if range.is_empty() {
        return;
    }
    let rows = &menu.rows[range.clone()];
    let selected = range
        .contains(&menu.selected)
        .then_some(menu.selected - range.start);

    // Every text shaped once for its natural width: the layout reads
    // the widths and names the boxes. The two fixed columns are the
    // widest glyph of the icon vocabulary and the widest word of the
    // badge vocabulary.
    let icon_column = suggest::BADGE_WORDS
        .iter()
        .map(|badge| {
            shaped_width(
                &suggest::icon_for(badge).to_string(),
                &skin.font,
                font_px,
                window,
            )
        })
        .fold(0., f32::max);
    let badge_column = suggest::BADGE_WORDS
        .iter()
        .map(|badge| shaped_width(badge, &skin.font, font_px, window))
        .fold(0., f32::max);
    let widths: Vec<suggest::MenuRowWidths> = rows
        .iter()
        .map(|row| {
            let marked_byte = row
                .label
                .char_indices()
                .nth(row.marked)
                .map_or(row.label.len(), |(byte, _)| byte);
            suggest::MenuRowWidths {
                marked: shaped_width(&row.label[..marked_byte], &mark_font, font_px, window),
                label: shaped_width(&row.label[marked_byte..], &skin.font, font_px, window),
                description: row
                    .description
                    .as_deref()
                    .map_or(0., |text| shaped_width(text, &skin.font, font_px, window)),
            }
        })
        .collect();
    let hint_widths = menu.hint.as_ref().map(|(name, description)| {
        (
            shaped_width(name, &mark_font, font_px, window),
            description
                .as_deref()
                .map(|text| shaped_width(text, &skin.font, font_px, window)),
        )
    });
    let layout = suggest::layout_menu(&suggest::MenuLayoutInput {
        cell_w,
        cell_h,
        chrome: menu.chrome,
        metrics: suggest::MenuMetrics {
            icon_column,
            badge_column,
        },
        rows,
        widths: &widths,
        hint: hint_widths,
        pane: suggest::Rect {
            x: bounds.origin.x.as_f32(),
            y: bounds.origin.y.as_f32(),
            w: bounds.size.width.as_f32(),
            h: bounds.size.height.as_f32(),
        },
        prompt_row_top: prompt_row_top.as_f32(),
        budget: menu.visible_rows,
        selected,
    });
    if layout.rows.is_empty() {
        return;
    }

    // The panel.
    let mut panel_quad = fill(rect_of(layout.panel), theme.popover);
    panel_quad.corner_radii = gpui::Corners::all(px(layout.corner_radius));
    panel_quad.border_widths = gpui::Edges::all(px(layout.border_width));
    panel_quad.border_color = theme.border;
    window.paint_quad(panel_quad);

    // The argument hint line over the rows: the command semibold,
    // its description dim.
    if let (Some((name, description)), Some((name_text, description_text))) =
        (layout.hint, menu.hint.as_ref())
    {
        place_run(name_text, &mark_font, fg, &name, font_px, window, cx);
        if let (Some(box_), Some(text)) = (description, description_text.as_deref()) {
            place_run(text, &skin.font, dim, &box_, font_px, window, cx);
        }
    }

    // The selected row's tint.
    if let Some(selection) = layout.selection {
        window.paint_quad(fill(rect_of(selection), gpui::hsla(fg.h, fg.s, fg.l, 0.12)));
    }

    // The rows: icon, the marked label, the badge, the description.
    let badge_color = |badge: &str| -> gpui::Hsla {
        match badge {
            "cmd" => palette.cmd,
            "flag" => palette.flag,
            "folder" | "file" => palette.string,
            "env" => palette.err,
            "hist" => dim,
            _ => fg,
        }
    };
    for (row, boxes) in rows.iter().zip(&layout.rows) {
        if let (Some(icon), Some(box_)) = (row.icon, boxes.icon) {
            place_run(
                &icon.to_string(),
                &skin.font,
                dim,
                &box_,
                font_px,
                window,
                cx,
            );
        }
        // The marked label: the typed prefix semibold, the rest
        // normal, split at the char mark.
        let marked_byte = row
            .label
            .char_indices()
            .nth(row.marked)
            .map_or(row.label.len(), |(byte, _)| byte);
        place_run(
            &row.label[..marked_byte],
            &mark_font,
            fg,
            &boxes.marked,
            font_px,
            window,
            cx,
        );
        if let Some(box_) = boxes.label {
            place_run(
                &row.label[marked_byte..],
                &skin.font,
                fg,
                &box_,
                font_px,
                window,
                cx,
            );
        }
        if let (Some(badge), Some(box_)) = (row.badge, boxes.badge) {
            place_run(
                badge,
                &skin.font,
                badge_color(badge),
                &box_,
                font_px,
                window,
                cx,
            );
        }
        if let (Some(description), Some(box_)) = (row.description.as_deref(), boxes.description) {
            place_run(description, &skin.font, dim, &box_, font_px, window, cx);
        }
    }
}

/// The mock's token palette (rich-input RI-6; the menu's badge
/// colors, suggest-overlay spec): the light/dark pairs keyed on the
/// scheme's foreground luminance — command, flag, string, and the
/// error red.
struct TokenPalette {
    cmd: gpui::Hsla,
    flag: gpui::Hsla,
    string: gpui::Hsla,
    err: gpui::Hsla,
}

impl TokenPalette {
    fn for_scheme(light: bool) -> Self {
        Self {
            cmd: hex_hsla(if light { 0x174_7c2 } else { 0x82b_7ff }),
            flag: hex_hsla(if light { 0x966_60a } else { 0xffd_37e }),
            string: hex_hsla(if light { 0x177_245 } else { 0x93e_6a5 }),
            err: hex_hsla(if light { 0xc03_434 } else { 0xff8_080 }),
        }
    }
}

fn hex_hsla(hex: u32) -> gpui::Hsla {
    gpui::rgb(hex).into()
}

/// One overlay text line — the ghost's visible string or a menu row
/// — shaped once in the pane's font at its color, natural width (no
/// cell-grid forcing: the overlays are not the grid).
pub(super) fn shape_overlay_line(
    text: &str,
    font: &gpui::Font,
    color: gpui::Hsla,
    font_size: Pixels,
    window: &mut gpui::Window,
) -> gpui::ShapedLine {
    window.text_system().shape_line(
        text.into(),
        font_size,
        &[gpui::TextRun {
            len: text.len(),
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }],
        None,
    )
}

/// The pane's own background under a paint: the plan's layers —
/// the scheme quad, the `Contain` strips, the image (the pane is
/// the clip) — and with no backdrop the plan is the single scheme
/// quad at the window opacity, exactly the paint before a backdrop
/// landed. The decision is the pure [`super::super::backdrop`]; this is
/// its dumb applier.
fn pane_background(skin: &PaneSkin, bounds: gpui::Bounds<Pixels>, window: &mut gpui::Window) {
    let plan = super::super::backdrop::backdrop_plan(
        skin.opacity_alpha,
        &skin.colors,
        skin.backdrop.as_ref(),
        bounds,
    );
    if let Some(scheme) = plan.scheme {
        window.paint_quad(fill(bounds, scheme));
    }
    if !plan.strips.is_empty() {
        let mut strip_color = grid::window_background(&skin.colors);
        strip_color.a = plan.strips_alpha;
        for strip in &plan.strips {
            window.paint_quad(fill(*strip, strip_color));
        }
    }
    if let (Some(image_bounds), Some(shown)) = (plan.image, skin.backdrop.as_ref()) {
        // The paint itself has no headless pin: `backdrop_plan` is
        // its proof, and the task says so.
        let _ = window.paint_image(
            bounds,
            image_bounds,
            gpui::Corners::default(),
            Arc::clone(&shown.image),
            0,
            false,
        );
    }
}

/// The scheme's foreground as GPUI color (the selection overlay's
/// tint).
fn hsla_fg(colors: &Colors) -> gpui::Hsla {
    let fg = grid::resolve_color(
        colors,
        alacritty_terminal::vte::ansi::Color::Named(
            alacritty_terminal::vte::ansi::NamedColor::Foreground,
        ),
    );
    gpui::rgb(u32::from(fg.r) << 16 | u32::from(fg.g) << 8 | u32::from(fg.b)).into()
}

/// Resize the engine to the pane's granted bounds — this frame
/// already renders the new grid (SIGWINCH rides the notifier), and
/// the transition logs the walk's resize evidence row. The decision
/// is the pure `resize_px` (the testable seam); this wrapper reads
/// the engine's own cell metrics and applies the request. `true` is
/// a real request — the frame the granted size landed on; `false` is
/// the zero-width pre-configure frame, which touches nothing.
fn resize_to_bounds(
    terminal: &mut Terminal,
    bounds: gpui::Bounds<Pixels>,
    reserved_width: f32,
) -> bool {
    let size = terminal.size();
    let Some(px_size) = resize_px(bounds, size.cell_width, size.cell_height, reserved_width) else {
        return false;
    };
    if (size.width, size.height) != px_size {
        terminal.resize(px_size.0, px_size.1);
        #[expect(
            clippy::cast_precision_loss,
            reason = "surface px clamped above one cell and far below 2^24: exact in f32"
        )]
        let (w, h) = (px_size.0 as f32, px_size.1 as f32);
        let grid = grid::grid_of(w, h, size.cell_width, size.cell_height);
        println!("dropterm: pane resize {px_size:?} -> grid {grid:?} (Term::resize + SIGWINCH)");
    }
    true
}

/// The room the pane keeps above its first row, in px. The rows
/// start this far under the pane's top edge; the pane's background
/// covers it.
const GRID_PAD_TOP: f32 = 4.0;

/// The viewport's bounds inside the pane's granted bounds: the pane
/// less [`GRID_PAD_TOP`] at its top. The frame's resize request and
/// every grid-space paint (rows, caret, images, overlays, the
/// scrollbar) read these bounds, and so does the origin the pointer
/// handlers convert through; the background alone keeps the pane's
/// own. A pane shorter than the padding reads as an empty viewport.
pub(super) fn viewport_bounds(pane: gpui::Bounds<Pixels>) -> gpui::Bounds<Pixels> {
    let pad = px(GRID_PAD_TOP);
    gpui::Bounds {
        origin: point(pane.origin.x, pane.origin.y + pad),
        size: gpui::size(pane.size.width, (pane.size.height - pad).max(px(0.))),
    }
}

/// The frame's px request: `None` when the frame must not touch the
/// engine. The pixel request is clamped to the engine's own one-cell
/// floor *before* the comparison, so a sub-cell window converges
/// (the engine's internal clamp would otherwise store one-cell
/// dimensions against a sub-cell request every frame — the first
/// walk's oscillation). A zero-width grant is never a request: a
/// freshly opened window (the surface, the keyboard-hold swap) maps
/// its first frame before the compositor's configure lands — width
/// 0, the height carried over — and resizing then drives the shell
/// through a one-column grid (SIGWINCH); bash repaints its prompt
/// wrapped, the fragments survive the configure frame's resize-back,
/// and every hide/show toggle piles another layer onto the grid (the
/// toggle corruption walk). The configure frame carries the real
/// width and resizes once.
pub(super) fn resize_px(
    bounds: gpui::Bounds<Pixels>,
    cell_width: f32,
    cell_height: f32,
    reserved_width: f32,
) -> Option<(u32, u32)> {
    // The scrollbar strip is the reservation: the request's width minus
    // what the pane keeps for the strip, floored at zero. The one-cell
    // clamp below still holds the smallest pane, and a zero remainder is
    // never a request.
    let width = (bounds.size.width.as_f32() - reserved_width).max(0.);
    if width <= 0. {
        return None;
    }
    let height = bounds.size.height.as_f32().max(0.);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cell and surface px are positive and far below u32::MAX; ceil keeps a partial cell whole"
    )]
    let px_size = (
        width.max(cell_width.ceil()).round() as u32,
        height.max(cell_height.ceil()).round() as u32,
    );
    Some(px_size)
}

/// Shape one projected run onto its own cells. The snap GPUI applies
/// to a forced line steps glyphs by the FORCE WIDTH itself —
/// `forced_x = glyph_index * force_width`, the snap's own "cell
/// counter" — so the force passed here is the CELL width, never the
/// run's total span: a span-force displaces every glyph past the
/// run's half to multiples of the whole span (the overlapping-text
/// regression's mechanism). Under the per-cell force a run's glyph
/// *i* lands at `i * cell_width` from the run's origin, so the run's
/// cells and its glyphs agree.
pub(super) fn shape_run(
    run: &StyledRun,
    font: &gpui::Font,
    geometry: &GridGeometry,
    text_system: &gpui::WindowTextSystem,
) -> gpui::ShapedLine {
    let mut run_font = font.clone();
    if run.bold {
        run_font.weight = FontWeight::BOLD;
    }
    if run.italic {
        run_font.style = gpui::FontStyle::Italic;
    }
    let underline = run.underline.then(|| UnderlineStyle {
        color: Some(run.fg),
        thickness: px(1.),
        wavy: false,
    });
    let strikethrough = run.strikethrough.then(|| gpui::StrikethroughStyle {
        color: Some(run.fg),
        thickness: px(1.),
    });
    let text_runs = [gpui::TextRun {
        len: run.text.len(),
        font: run_font,
        color: run.fg,
        background_color: run.bg,
        underline,
        strikethrough,
    }];
    text_system.shape_line(
        run.text.as_str().into(),
        geometry.font_size,
        &text_runs,
        Some(geometry.cell_width),
    )
}

// -- kept rows ---------------------------------------------------------------
//
// A frame used to project and shape every visible row again. GPUI's
// line cache keeps only what the last two frames shaped, so a tab's
// rows re-shaped whole at every switch back to it, and a frame that
// moved one row still paid for the rest. The pane now keeps each
// display row's shaped runs for as long as the row's cells, the caret,
// and the shaping inputs stand: a frame syncs the kept rows against
// the grid and shapes only what moved.

/// What a kept row was shaped under: the font, its size, the cell
/// width its runs are forced to, and the scheme the projection
/// resolved colors through. A change in any re-shapes every row.
#[derive(Clone)]
pub(super) struct RowKey {
    pub(super) font: gpui::Font,
    pub(super) font_size: u32,
    pub(super) cell_width: u32,
    pub(super) colors: Colors,
}

impl RowKey {
    /// Whether the two keys shape a row the same way (`Colors` has no
    /// equality of its own: its entries compare by index).
    fn matches(&self, other: &Self) -> bool {
        self.font == other.font
            && self.font_size == other.font_size
            && self.cell_width == other.cell_width
            && (0..alacritty_terminal::term::color::COUNT)
                .all(|index| self.colors[index] == other.colors[index])
    }
}

/// One shaped run of a kept row, ready to paint: the cell it starts
/// at and the cells it spans, its shaped line (`None` for a spacer
/// run, which owns its cell and no glyphs), and the background the
/// paint fills behind it.
pub(super) struct KeptRun {
    pub(super) start_col: usize,
    cell_len: usize,
    shaped: Option<gpui::ShapedLine>,
    bg: Option<gpui::Hsla>,
}

/// One display row as its last shaping left it.
pub(super) struct KeptRow {
    /// The row's cells at the shaping: a row that still compares equal
    /// is still what these runs paint.
    pub(super) cells: Vec<Cell>,
    /// The caret's column in this row when it was shaped (`None`: the
    /// caret stood elsewhere) — the caret splits and inverts its own
    /// cell.
    pub(super) caret: Option<usize>,
    pub(super) runs: Vec<KeptRun>,
    /// The joined run text — the walk log's evidence row.
    pub(super) text: String,
}

impl KeptRow {
    fn empty() -> Self {
        Self {
            cells: Vec::new(),
            caret: None,
            runs: Vec::new(),
            text: String::new(),
        }
    }
}

/// The pane's visible rows, kept across frames behind the paint's lock.
#[derive(Default)]
pub(crate) struct KeptRows {
    key: Option<RowKey>,
    pub(super) rows: Vec<KeptRow>,
    /// A row's cells on their way to its settling (reused across frames).
    scratch: Vec<Cell>,
    /// Rows re-shaped since the pane's construction: the headless pins'
    /// count of the shaping a frame did.
    reshaped: u64,
}

impl KeptRows {
    /// The rows re-shaped since construction.
    pub(crate) fn reshaped(&self) -> u64 {
        self.reshaped
    }

    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    /// Brings the kept rows up to the grid's display, `display` walking
    /// it top row first: a row whose cells and caret compare equal to
    /// what it was shaped under keeps its runs, and any other row —
    /// and every row, once the key moves — is projected and shaped
    /// again through `shape`.
    pub(super) fn sync<'a>(
        &mut self,
        display: impl Iterator<Item = alacritty_terminal::grid::Indexed<&'a Cell>>,
        rows: usize,
        caret_row: Option<usize>,
        caret_col: usize,
        key: RowKey,
        mut shape: impl FnMut(&StyledRun) -> gpui::ShapedLine,
    ) {
        if self.key.as_ref().is_none_or(|kept| !kept.matches(&key)) {
            self.rows.clear();
        }
        self.key = Some(key);
        self.rows.resize_with(rows, KeptRow::empty);
        let mut line: Option<Line> = None;
        let mut row = 0usize;
        self.scratch.clear();
        for indexed in display {
            if line != Some(indexed.point.line) {
                if line.is_some() {
                    self.settle(row, caret_row, caret_col, &mut shape);
                    row += 1;
                }
                line = Some(indexed.point.line);
                self.scratch.clear();
            }
            self.scratch.push(indexed.cell.clone());
        }
        if line.is_some() {
            self.settle(row, caret_row, caret_col, &mut shape);
        }
    }

    /// Settles row `row` against its gathered cells: a standing row keeps
    /// its runs, a moved one takes them and is shaped again.
    fn settle(
        &mut self,
        row: usize,
        caret_row: Option<usize>,
        caret_col: usize,
        shape: &mut impl FnMut(&StyledRun) -> gpui::ShapedLine,
    ) {
        let caret = (caret_row == Some(row)).then_some(caret_col);
        let Some(colors) = self.key.as_ref().map(|key| &key.colors) else {
            return;
        };
        let Some(kept) = self.rows.get_mut(row) else {
            return;
        };
        if kept.caret == caret && kept.cells.as_slice() == self.scratch.as_slice() {
            return;
        }
        // The row moved: its gathered cells become the kept row's, and
        // the projection and the shaper run for it once.
        let cells = std::mem::take(&mut self.scratch);
        self.scratch = Vec::with_capacity(cells.len());
        let runs = grid::project_row(&cells, colors, caret);
        let mut text = String::new();
        let runs = runs
            .iter()
            .map(|run| {
                let shaped = (!run.text.is_empty()).then(|| shape(run));
                text.push_str(&run.text);
                KeptRun {
                    start_col: run.start_col,
                    cell_len: run.cell_len,
                    shaped,
                    bg: run.bg,
                }
            })
            .collect();
        *kept = KeptRow {
            cells,
            caret,
            runs,
            text,
        };
        self.reshaped += 1;
    }
}

/// Paint one kept row: each run shaped alone onto its own cells and
/// placed at its start column — every glyph sits on its grid columns
/// whatever the wide chars before it did (the old whole-row shape
/// stacked the shaper's natural advances, so a fallback-font emoji that
/// does not advance exactly two cells pushed every glyph after it left
/// — select-accuracy S2's defect). All run backgrounds land before any
/// glyphs, so a spacer run's cell rect — the wide glyph's tail cell, at
/// its own column — never covers the glyph it overlaps.
fn paint_row(
    row: &KeptRow,
    geometry: &GridGeometry,
    origin: gpui::Point<Pixels>,
    window: &mut gpui::Window,
    cx: &mut App,
) {
    let run_origin = |run: &KeptRun| {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a grid's column count is far below 2^24: exact in f32"
        )]
        let x = origin.x + geometry.cell_width * run.start_col as f32;
        point(x, origin.y)
    };
    for run in &row.runs {
        match (&run.shaped, run.bg) {
            // A spacer run owns its cell but no glyphs: its rect paints
            // straight (the shaper has nothing to place), and the run's
            // empty text keeps the joined row text — the walk-log's
            // evidence — byte-identical.
            (None, Some(bg)) => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a run's cell count is far below 2^24: exact in f32"
                )]
                let width = geometry.cell_width * run.cell_len as f32;
                window.paint_quad(fill(
                    gpui::Bounds {
                        origin: run_origin(run),
                        size: gpui::Size::new(width, geometry.cell_height),
                    },
                    bg,
                ));
            }
            // The background pass under this run's own glyphs.
            // `ShapedLine::paint` draws glyphs, underlines and strikes
            // only — a run's `background_color` reaches pixels solely
            // through this pass, without which an INVERSE span (bash's
            // bracketed-paste preview among them) paints its glyphs in
            // the swapped foreground over the pane background: text
            // present, the line reading blank until the program redraws
            // it plain. Runs without a background skip the pass and pay
            // nothing.
            (Some(shaped), Some(_)) => {
                let _ = shaped.paint_background(
                    run_origin(run),
                    geometry.cell_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            _ => {}
        }
    }
    for run in &row.runs {
        if let Some(shaped) = &run.shaped {
            let _ = shaped.paint(
                run_origin(run),
                geometry.cell_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }
}
