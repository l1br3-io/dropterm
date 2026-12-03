// SPDX-License-Identifier: GPL-3.0-only

//! The pane background's pure half (pane-background spec): the fit
//! rectangle per mode, the three layer alphas that composite to
//! `lerp(scheme, image, d)` at the window opacity, the resolved
//! backdrop a pane carries, and the whole paint decision as data
//! ([`backdrop_plan`]) — the view's `pane_background` is its dumb
//! applier. The bake and the path-keyed cache join here (G4).
//! Nothing here imports `view.rs` types: the skin's three values —
//! the window alpha, the engine's colors, the backdrop — arrive as
//! arguments, the `terminal/images.rs` file rule.

use std::sync::Arc;

use alacritty_terminal::term::color::Colors;
use gpui::{Bounds, Hsla, Pixels, RenderImage, Size, point, px, size};

use super::grid::window_background;
use dropterm::core::config::BackgroundImageMode;

/// The config opacity (0-100) as the paint alpha — the one
/// hundredth-to-alpha conversion, shared by the bake and the paint
/// so a mid-session flip renders exactly what a fresh tab would
/// (plan amendment 4; `view.rs` uses this through G4's unification).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the paint half lands in G4; the pins below carry the math until then"
    )
)]
pub(crate) fn opacity_alpha(opacity: u8) -> f32 {
    f32::from(opacity.min(100)) / 100.
}

/// How the three layers' alphas compose: the scheme quad under the
/// whole pane, the scheme quad filling a `Contain` strip, and the
/// baked pixels' own alpha. Over-composited in paint order they
/// make the pane read exactly `lerp(scheme, image, d)` at the
/// window opacity — the desktop shows through `1 - o` in every
/// case, and `d = 0` is today's single quad.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the paint half lands in G4; the pins below carry the math until then"
    )
)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LayerAlphas {
    /// The scheme quad under the whole pane: `o (1 - d) / (1 - o d)`.
    scheme: f32,
    /// The scheme quad filling a `Contain` strip, so the strips look
    /// exactly like the background without an image:
    /// `(o - scheme) / (1 - scheme)`.
    bars: f32,
    /// The baked pixels' own alpha: `o d`.
    image: f32,
}

/// The three layer alphas for a window at `window_opacity` showing
/// its image at `image_opacity`. The `o d = 1` corner has no
/// algebraic scheme alpha (the denominator vanishes); the spec hides
/// the quad there, and the composite identity then fixes the strips
/// — defined values, never a NaN.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the paint half lands in G4; the pins below carry the math until then"
    )
)]
pub(crate) fn layer_alphas(window_opacity: f32, image_opacity: f32) -> LayerAlphas {
    let image = window_opacity * image_opacity;
    // The corner `o d = 1` has no algebraic scheme alpha (0/0); the
    // spec hides the quad there (alpha 0), and the strip identity
    // `scheme + bars (1 - scheme) = o` then fixes the strips at 1 —
    // a fully opaque pane, exactly what `o = 1` asks.
    let scheme = if image >= 1. {
        0.
    } else {
        window_opacity * (1. - image_opacity) / (1. - image)
    };
    // The strips' own denominator vanishes only where the scheme
    // quad is already fully opaque (`o = 1`, `d < 1`): there the
    // base quad is the whole story and the strips stay empty.
    let bars = {
        let base = 1. - scheme;
        if base <= 0. {
            0.
        } else {
            (window_opacity - scheme) / base
        }
    };
    LayerAlphas {
        scheme,
        bars,
        image,
    }
}

/// Where the image lands inside the pane under `mode`. `Cover`
/// scales to the larger ratio and centers, the overflow cropping at
/// the pane's clip (`paint_image`'s `bounds` is the clip);
/// `Contain` scales to the smaller and centers, the strips beside it
/// painting the scheme background; `Stretch` is the pane itself. A
/// zero extent on either side yields an empty rect; every result
/// stays finite. Pure.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the paint half lands in G4; the pins below carry the math until then"
    )
)]
pub(crate) fn fit_rect(
    image: Size<f32>,
    pane: Bounds<Pixels>,
    mode: BackgroundImageMode,
) -> Bounds<Pixels> {
    let pane_width = f32::from(pane.size.width);
    let pane_height = f32::from(pane.size.height);
    if image.width <= 0. || image.height <= 0. || pane_width <= 0. || pane_height <= 0. {
        return Bounds {
            origin: point(
                pane.origin.x + pane.size.width / 2.,
                pane.origin.y + pane.size.height / 2.,
            ),
            size: size(px(0.), px(0.)),
        };
    }
    // `Stretch` short-circuits: the fitted rect is the pane itself.
    let fitted = match mode {
        BackgroundImageMode::Stretch => return pane,
        BackgroundImageMode::Cover => {
            let scale = f32::max(pane_width / image.width, pane_height / image.height);
            size(image.width * scale, image.height * scale)
        }
        BackgroundImageMode::Contain => {
            let scale = f32::min(pane_width / image.width, pane_height / image.height);
            size(image.width * scale, image.height * scale)
        }
    };
    Bounds {
        origin: point(
            pane.origin.x + px((pane_width - fitted.width) / 2.),
            pane.origin.y + px((pane_height - fitted.height) / 2.),
        ),
        size: size(px(fitted.width), px(fitted.height)),
    }
}

/// The strips flanking the fitted rect along one axis: the head
/// gutter before it and the tail gutter after it, each spanning the
/// full cross axis. Empty when the fitted rect fills the span.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the paint half lands in G4; the pins below carry the math until then"
    )
)]
fn flanks(
    span_origin: Pixels,
    span_length: Pixels,
    fitted_origin: Pixels,
    fitted_length: Pixels,
    cross_origin: Pixels,
    cross_length: Pixels,
) -> Vec<Bounds<Pixels>> {
    let head = fitted_origin - span_origin;
    let tail = span_length - head - fitted_length;
    let mut out = Vec::new();
    if head > Pixels::ZERO {
        out.push(Bounds {
            origin: point(span_origin, cross_origin),
            size: size(head, cross_length),
        });
    }
    if tail > Pixels::ZERO {
        out.push(Bounds {
            origin: point(fitted_origin + fitted_length, cross_origin),
            size: size(tail, cross_length),
        });
    }
    out
}

/// A pane's resolved backdrop: the baked render image, its pixel
/// size, the fit, and the image opacity the bake carries. Built by
/// `resolve` (G4) — the fields are post-resolve data, the pair
/// `(resolve`'s window opacity, `show)` naming the bake the pixels
/// carry.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the paint half lands in G4; the pins below carry the math until then"
    )
)]
pub(crate) struct Backdrop {
    /// The baked pixels (their alpha already carries `o d`). Read by
    /// the paint (G4); the plan fits from the pixel size alone.
    #[cfg_attr(
        test,
        expect(
            dead_code,
            reason = "only the paint reads the pixels; until G4 nothing does"
        )
    )]
    pub(crate) image: Arc<RenderImage>,
    /// The decoded pixel width (`<= 8192`, exact in f32).
    pub(crate) width: u32,
    /// The decoded pixel height (`<= 8192`, exact in f32).
    pub(crate) height: u32,
    /// The fit the pane paints this image with.
    pub(crate) mode: BackgroundImageMode,
    /// The image opacity the bake carries, 0-100 (clamped at
    /// resolve, the `clamp_opacity` band).
    pub(crate) show: u8,
}

/// The paint's whole decision, as data — the scheme quad, the
/// `Contain` strips, and the image rect, in paint order. The view's
/// `pane_background` walks the three layers and nothing else; a plan
/// with no image is today's single quad at the window opacity.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the paint half lands in G4; the pins below carry the math until then"
    )
)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BackdropPlan {
    /// The scheme quad under the whole pane, at the `scheme` layer
    /// alpha.
    pub(crate) scheme: Option<Hsla>,
    /// The `Contain` letterbox strips, flanking the fitted rect,
    /// each painted at [`BackdropPlan::strips_alpha`].
    pub(crate) strips: Vec<Bounds<Pixels>>,
    /// The strips' alpha (the `bars` layer alpha).
    pub(crate) strips_alpha: f32,
    /// Where the image paints (`paint_image`'s `image_bounds`; the
    /// pane itself is the clip).
    pub(crate) image: Option<Bounds<Pixels>>,
}

/// The paint decision for one pane frame: a resolved backdrop
/// composited at the window opacity over the scheme colors, or —
/// with no backdrop, or at `d = 0` — exactly today's single quad.
/// Pure; the decode and the bake never run here.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the paint half lands in G4; the pins below carry the math until then"
    )
)]
pub(crate) fn backdrop_plan(
    window_alpha: f32,
    colors: &Colors,
    backdrop: Option<&Backdrop>,
    bounds: Bounds<Pixels>,
) -> BackdropPlan {
    let mut scheme = window_background(colors);
    let Some(backdrop) = backdrop else {
        scheme.a = window_alpha;
        return BackdropPlan {
            scheme: Some(scheme),
            strips: Vec::new(),
            strips_alpha: 0.,
            image: None,
        };
    };
    let alphas = layer_alphas(window_alpha, opacity_alpha(backdrop.show));
    scheme.a = alphas.scheme;
    #[expect(
        clippy::cast_precision_loss,
        reason = "a decoded side is capped at 8192 px, far below 2^24: exact in f32"
    )]
    let image_size = size(backdrop.width as f32, backdrop.height as f32);
    let fitted = fit_rect(image_size, bounds, backdrop.mode);
    // A zero-alpha layer paints nothing and is dropped, so a `d = 0`
    // backdrop plans exactly what no backdrop plans (the idle-quad
    // rule) and no frame uploads an invisible image.
    let mut strips = Vec::new();
    if alphas.bars > 0. {
        strips.extend(flanks(
            bounds.origin.x,
            bounds.size.width,
            fitted.origin.x,
            fitted.size.width,
            bounds.origin.y,
            bounds.size.height,
        ));
        strips.extend(flanks(
            bounds.origin.y,
            bounds.size.height,
            fitted.origin.y,
            fitted.size.height,
            bounds.origin.x,
            bounds.size.width,
        ));
    }
    let image = (alphas.image > 0.).then_some(fitted);
    BackdropPlan {
        scheme: Some(scheme),
        strips,
        strips_alpha: alphas.bars,
        image,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::vte::ansi::{NamedColor, Rgb};

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(w), px(h)),
        }
    }

    fn assert_rect_eq(actual: Bounds<Pixels>, x: f32, y: f32, w: f32, h: f32) {
        assert_eq!(f32::from(actual.origin.x), x, "origin x");
        assert_eq!(f32::from(actual.origin.y), y, "origin y");
        assert_eq!(f32::from(actual.size.width), w, "size width");
        assert_eq!(f32::from(actual.size.height), h, "size height");
    }

    /// A one-pixel backdrop: the pixel size the plan fits with, the
    /// mode and `show` the alphas ride. The `Arc` itself is G4's
    /// paint business — the plan never reads it.
    fn backdrop_at(mode: BackgroundImageMode, show: u8) -> Backdrop {
        Backdrop {
            image: Arc::new(RenderImage::new([image::Frame::new(
                image::RgbaImage::new(1, 1),
            )])),
            width: 50,
            height: 100,
            mode,
            show,
        }
    }

    fn test_colors() -> Colors {
        let mut colors = Colors::default();
        colors[NamedColor::Background] = Some(Rgb {
            r: 0x1a,
            g: 0x1b,
            b: 0x26,
        });
        colors
    }

    fn scheme_at(alpha: f32) -> Hsla {
        let mut scheme = crate::terminal::grid::hsla(Rgb {
            r: 0x1a,
            g: 0x1b,
            b: 0x26,
        });
        scheme.a = alpha;
        scheme
    }

    #[test]
    fn layer_alphas_matches_the_spec_s_table() {
        // The five rows (pane-background spec). The `o d = 1` corner
        // has no algebraic scheme alpha; the spec hides the quad
        // there, and the strip identity then fixes bars at 1 — the
        // printed 0 in the spec's table contradicts its own identity
        // over all hundredth pairs and the desktop-shows-through-
        // `1 - o` invariant, so the identity governs (the doubt is
        // on the run's list).
        let rows = [
            // (o, d, scheme, bars, image)
            (0.5, 0.0, 0.5, 0.0, 0.0),
            (1.0, 0.0, 1.0, 0.0, 0.0),
            (1.0, 1.0, 0.0, 1.0, 1.0),
            (0.5, 1.0, 0.0, 0.5, 0.5),
            (1.0, 0.5, 1.0, 0.0, 0.5),
            (0.5, 0.5, 1.0 / 3.0, 0.25, 0.25),
        ];
        for (o, d, scheme, bars, image) in rows {
            let alphas = layer_alphas(o, d);
            assert_eq!(alphas.scheme, scheme, "scheme at ({o}, {d})");
            assert_eq!(alphas.bars, bars, "bars at ({o}, {d})");
            assert_eq!(alphas.image, image, "image at ({o}, {d})");
        }
    }

    #[test]
    fn the_composite_identities_hold_over_every_hundredth_pair() {
        // The image region composites to the window opacity through
        // scheme-then-image over-compositing, a strip through
        // scheme-then-bars: `scheme + image (1 - scheme) == o` and
        // `scheme + bars (1 - scheme) == o` over all 101 x 101
        // hundredth pairs. The algebra cancels exactly; 1e-5 is the
        // f32 round-trip slack. Every alpha stays finite at every
        // pair — the `o d = 1` corner included.
        for hundredth_o in 0..=100_u8 {
            let o = f32::from(hundredth_o) / 100.;
            for hundredth_d in 0..=100_u8 {
                let d = f32::from(hundredth_d) / 100.;
                let alphas = layer_alphas(o, d);
                let image_region = alphas.scheme + alphas.image * (1. - alphas.scheme);
                let strip = alphas.scheme + alphas.bars * (1. - alphas.scheme);
                assert!(
                    (image_region - o).abs() < 1e-5,
                    "image identity at ({o}, {d}): {image_region}"
                );
                assert!(
                    (strip - o).abs() < 1e-5,
                    "strip identity at ({o}, {d}): {strip}"
                );
                assert!(
                    alphas.scheme.is_finite()
                        && alphas.bars.is_finite()
                        && alphas.image.is_finite(),
                    "finite at ({o}, {d})"
                );
            }
        }
    }

    #[test]
    fn cover_fills_the_pane_and_crops_the_farther_axis_centered() {
        // A 50x100 image into a 100x50 pane: the width ratio (2) is
        // the larger scale, so the fitted rect spans the pane's
        // width and overflows its height, centered — the paint's
        // clip crops the overflow.
        let image = size(50., 100.);
        let pane = rect(0., 0., 100., 50.);
        assert_rect_eq(
            fit_rect(image, pane, BackgroundImageMode::Cover),
            0.,
            -75.,
            100.,
            200.,
        );
    }

    #[test]
    fn contain_fits_whole_and_centers_leaving_the_other_axis() {
        // The same image the other fit: the height ratio (0.5) is
        // the smaller scale, so the fitted rect fits the pane's
        // height whole and centers on the width — the strips live on
        // the other axis.
        let image = size(50., 100.);
        let pane = rect(0., 0., 100., 50.);
        assert_rect_eq(
            fit_rect(image, pane, BackgroundImageMode::Contain),
            37.5,
            0.,
            25.,
            50.,
        );
    }

    #[test]
    fn stretch_is_the_pane_itself() {
        let image = size(50., 100.);
        let pane = rect(8., -4., 100., 50.);
        assert_eq!(fit_rect(image, pane, BackgroundImageMode::Stretch), pane);
    }

    #[test]
    fn a_zero_extent_yields_an_empty_rect() {
        let pane = rect(0., 0., 100., 50.);
        for mode in [
            BackgroundImageMode::Cover,
            BackgroundImageMode::Contain,
            BackgroundImageMode::Stretch,
        ] {
            let empty = fit_rect(size(0., 100.), pane, mode);
            assert_eq!(f32::from(empty.size.width), 0., "{mode:?} width");
            assert_eq!(f32::from(empty.size.height), 0., "{mode:?} height");
            let empty = fit_rect(size(50., 100.), rect(0., 0., 0., 50.), mode);
            assert_eq!(f32::from(empty.size.width), 0., "{mode:?} pane width");
            assert_eq!(f32::from(empty.size.height), 0., "{mode:?} pane height");
        }
    }

    #[test]
    fn sub_pixel_sizes_stay_finite() {
        let pane = rect(0.25, 0.75, 10.5, 7.2);
        for mode in [
            BackgroundImageMode::Cover,
            BackgroundImageMode::Contain,
            BackgroundImageMode::Stretch,
        ] {
            let fitted = fit_rect(size(0.5, 0.3), pane, mode);
            assert!(f32::from(fitted.origin.x).is_finite(), "{mode:?}");
            assert!(f32::from(fitted.origin.y).is_finite(), "{mode:?}");
            assert!(f32::from(fitted.size.width).is_finite(), "{mode:?}");
            assert!(f32::from(fitted.size.height).is_finite(), "{mode:?}");
        }
    }

    #[test]
    fn no_backdrop_is_the_single_quad_at_the_window_opacity() {
        let colors = test_colors();
        let plan = backdrop_plan(0.5, &colors, None, rect(0., 0., 100., 50.));
        assert_eq!(plan.scheme, Some(scheme_at(0.5)));
        assert!(plan.strips.is_empty(), "no backdrop, no strips");
        assert_eq!(plan.strips_alpha, 0.);
        assert_eq!(plan.image, None);
    }

    #[test]
    fn d_zero_is_that_same_single_quad() {
        // A backdrop whose image opacity is 0 plans exactly what no
        // backdrop plans: the alphas degenerate to `(o, 0, 0)`, the
        // zero-alpha layers drop, and the quad is today's paint.
        let colors = test_colors();
        let pane = rect(0., 0., 100., 50.);
        let muted = backdrop_at(BackgroundImageMode::Contain, 0);
        assert_eq!(
            backdrop_plan(0.5, &colors, Some(&muted), pane),
            backdrop_plan(0.5, &colors, None, pane),
        );
    }

    #[test]
    fn a_contain_plan_s_strips_complement_the_fitted_rect_exactly() {
        // A 50x100 image Contain into a 100x50 pane at full image
        // opacity: the fitted 25x50 rect centers, two full-height
        // strips flank it — together exactly the pane minus the
        // fitted rect, at the `bars` alpha, with the image layer
        // carrying the fitted rect for the paint's clip.
        let colors = test_colors();
        let pane = rect(0., 0., 100., 50.);
        let backdrop = backdrop_at(BackgroundImageMode::Contain, 100);
        let plan = backdrop_plan(0.5, &colors, Some(&backdrop), pane);
        let fitted = fit_rect(size(50., 100.), pane, BackgroundImageMode::Contain);
        assert_eq!(plan.image, Some(fitted));
        assert_eq!(f32::from(fitted.size.width), 25., "the fitted rect");
        assert_eq!(plan.strips.len(), 2, "one strip per flanking side");
        let strip_area: f32 = plan
            .strips
            .iter()
            .map(|s| f32::from(s.size.width) * f32::from(s.size.height))
            .sum();
        let complement = 100. * 50. - 25. * 50.;
        assert!(
            (strip_area - complement).abs() < 1e-4,
            "strips total {strip_area}, the complement is {complement}"
        );
        let fitted_left = f32::from(fitted.origin.x);
        let fitted_right = fitted_left + f32::from(fitted.size.width);
        for strip in &plan.strips {
            assert_eq!(f32::from(strip.size.height), 50., "full-height flanks");
            let strip_left = f32::from(strip.origin.x);
            let strip_right = strip_left + f32::from(strip.size.width);
            assert!(
                strip_right <= fitted_left || strip_left >= fitted_right,
                "strip [{strip_left}, {strip_right}] clear of [{fitted_left}, {fitted_right}]"
            );
        }
        assert_eq!(plan.strips_alpha, 0.5, "the bars alpha at (0.5, 1)");
    }

    #[test]
    fn the_plan_lists_scheme_strips_image_in_that_order() {
        // The paint order is the struct's own shape: the scheme quad
        // first, the strips between, the image last — a Contain plan
        // at a mid opacity carries all three layers.
        let colors = test_colors();
        let pane = rect(0., 0., 100., 50.);
        let backdrop = backdrop_at(BackgroundImageMode::Contain, 40);
        let plan = backdrop_plan(0.75, &colors, Some(&backdrop), pane);
        assert_eq!(plan.scheme, Some(scheme_at(layer_alphas(0.75, 0.4).scheme)));
        assert!(!plan.strips.is_empty(), "the strips layer sits between");
        assert!(plan.image.is_some(), "the image layer paints last");
    }
}
