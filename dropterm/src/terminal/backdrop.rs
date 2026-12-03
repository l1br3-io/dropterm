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

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use alacritty_terminal::term::color::Colors;
use gpui::{Bounds, Hsla, Pixels, RenderImage, Size, point, px, size};

use super::grid::window_background;
use dropterm::core::config::BackgroundImageMode;
use dropterm::core::settings::clamp_opacity;
use dropterm::core::terminal::decode_image;

/// The config opacity (0-100) as the paint alpha — the one
/// hundredth-to-alpha conversion, shared by the bake and the paint
/// so a mid-session flip renders exactly what a fresh tab would
/// (plan amendment 4; `view.rs` uses this through G4's unification).
pub(crate) fn opacity_alpha(opacity: u8) -> f32 {
    f32::from(opacity.min(100)) / 100.
}

/// How the three layers' alphas compose: the scheme quad under the
/// whole pane, the scheme quad filling a `Contain` strip, and the
/// baked pixels' own alpha. Over-composited in paint order they
/// make the pane read exactly `lerp(scheme, image, d)` at the
/// window opacity — the desktop shows through `1 - o` in every
/// case, and `d = 0` is today's single quad.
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
/// `resolve` (G5) — the fields are post-resolve data, the pair
/// `(resolve`'s window opacity, `show)` naming the bake the pixels
/// carry.
#[derive(Clone)]
pub(crate) struct Backdrop {
    /// The baked pixels (their alpha already carries `o d`).
    /// The paint clips with the pane and places through the plan;
    /// the plan fits from the pixel size alone.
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

/// A leading `~` expands against `home` (the spec's path rule: a
/// leading `~` only — no `$VAR`, no `~user`), a bare `~` is the
/// home itself, and every other path — `~user`, a plain path —
/// lands untouched, as does any path when no home is known. The
/// file keeps what the user typed; the expansion happens at resolve.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the resolve door lands in G5; the pins below carry the rule until then"
    )
)]
pub(crate) fn expand_home(path: &Path, home: Option<&Path>) -> PathBuf {
    let Some(home) = home else {
        return path.to_path_buf();
    };
    // A `~` spell is text-shaped (`~user` must not join), so the
    // leading check runs on the string, not the components.
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    if text == "~" {
        return home.to_path_buf();
    }
    match text.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => path.to_path_buf(),
    }
}

/// Read and decode one image file through [`decode_image`]'s own
/// guard (the ceilings never move): a missing or undecodable file is
/// `None`, a decodable one is its RGBA pixels.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the resolve door lands in G5; the pins below carry the rule until then"
    )
)]
fn load(path: &Path) -> Option<image::RgbaImage> {
    let bytes = std::fs::read(path).ok()?;
    decode_image(&bytes)
}

/// The bake: one pure pass over the decoded pixels multiplying each
/// alpha by `alpha` — `paint_image` takes no alpha, so the pixels
/// carry it (`gpui-pre`'s `Window::paint_image`). The source stands
/// untouched so the next pair bakes from the original.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the resolve door lands in G5; the pins below carry the rule until then"
    )
)]
fn baked_pixels(source: &image::RgbaImage, alpha: f32) -> image::RgbaImage {
    let mut baked = source.clone();
    for pixel in baked.pixels_mut() {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the product is clamped to [0, 255] first, so the narrowing cast is lossless"
        )]
        let alpha_byte = (f32::from(pixel.0[3]) * alpha).round().clamp(0., 255.) as u8;
        pixel.0[3] = alpha_byte;
    }
    baked
}

/// The path-keyed backdrop cache (plan amendment 2): one decode
/// verdict per path — a failure included, so a dead or undecodable
/// path stays flat until the path changes or a restart — and one
/// bake per clamped `(o, d)` pair of the current source. Tested per
/// instance; the process-wide [`CACHE`] is a two-line accessor.
#[derive(Default)]
pub(crate) struct BackdropCache {
    /// The paths whose decode failed, kept so the verdict stands
    /// until the path changes (the same spelling never re-reads).
    failures: HashSet<PathBuf>,
    /// The current path's decoded pixels — the bake's source. One
    /// source held at a time: switching paths drops the previous
    /// source and its bakes with it.
    source: Option<(PathBuf, image::RgbaImage)>,
    /// The current source's bakes, keyed by the clamped `(o, d)` u8
    /// pair — an exact integer key.
    bakes: HashMap<(u8, u8), Arc<RenderImage>>,
}

impl BackdropCache {
    /// Resolve one path: decode once per path (a failure logging one
    /// `dropterm:` line and staying cached), bake once per clamped
    /// `(o, d)` pair, and answer the backdrop the pane carries —
    /// `None` is the flat background. `path` is the expanded path
    /// ([`expand_home`]'s output): the cache keys by where the file
    /// actually is.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the resolve door lands in G5; the pins below carry the rule until then"
        )
    )]
    pub(crate) fn backdrop_for(
        &mut self,
        path: &Path,
        mode: BackgroundImageMode,
        image_opacity: u8,
        window_opacity: u8,
    ) -> Option<Backdrop> {
        // The band clamps at use (the `opacity` rule): the clamped
        // pair is the bake's key, never the raw values.
        let o = clamp_opacity(window_opacity);
        let d = clamp_opacity(image_opacity);
        if self.failures.contains(path) {
            return None;
        }
        let holds_path = self.source.as_ref().is_some_and(|(held, _)| held == path);
        if !holds_path {
            if let Some(pixels) = load(path) {
                self.source = Some((path.to_path_buf(), pixels));
                self.bakes.clear();
            } else {
                self.failures.insert(path.to_path_buf());
                println!(
                    "dropterm: background image unreadable, staying flat until the path changes: {}",
                    path.display()
                );
                return None;
            }
        }
        let (_, pixels) = self.source.as_ref()?;
        let image = if let Some(baked) = self.bakes.get(&(o, d)) {
            Arc::clone(baked)
        } else {
            // The bake alpha is the same expression the paint reads
            // back (plan amendment 4): `opacity_alpha(o) * opacity_alpha(d)`.
            let alpha = opacity_alpha(o) * opacity_alpha(d);
            let baked = Arc::new(RenderImage::new([image::Frame::new(baked_pixels(
                pixels, alpha,
            ))]));
            self.bakes.insert((o, d), Arc::clone(&baked));
            baked
        };
        Some(Backdrop {
            image,
            width: pixels.width(),
            height: pixels.height(),
            mode,
            show: d,
        })
    }
}

/// The process-wide cache (plan amendment 2): `boot_pane` is a free
/// function with no Shell in scope, so the cache must be reachable
/// from boot and from the tick without a signature change — the
/// `terminal/clipboard.rs` static's shape. Tests exercise
/// [`BackdropCache`] per instance; nothing asserts this one empty.
#[expect(
    dead_code,
    reason = "the boot and tick land in G5; nothing asserts this one empty"
)]
static CACHE: LazyLock<Mutex<BackdropCache>> =
    LazyLock::new(|| Mutex::new(BackdropCache::default()));

/// The one door over the process-wide cache (boot and tick resolve
/// through it, G5): expand the path's leading `~` against the user's
/// home, then resolve under the lock — decode once per path, bake
/// once per clamped `(o, d)` pair.
#[expect(
    dead_code,
    reason = "the boot and tick land in G5; they resolve through this one door"
)]
pub(crate) fn resolve(
    path: &Path,
    mode: BackgroundImageMode,
    image_opacity: u8,
    window_opacity: u8,
) -> Option<Backdrop> {
    let expanded = expand_home(path, dirs::home_dir().as_deref());
    let mut cache = CACHE.lock().expect("backdrop cache lock");
    cache.backdrop_for(&expanded, mode, image_opacity, window_opacity)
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

    #[test]
    fn expand_home_joins_a_leading_tilde_and_leaves_the_rest() {
        // The path rule (pane-background): a leading `~/` joins the
        // home, a bare `~` is the home, and `~user`, a plain path,
        // and any path with no home known land untouched — the file
        // keeps what the user typed.
        let home = Path::new("/home/u");
        let rows: [(&Path, Option<&Path>, &Path); 5] = [
            (
                Path::new("~/Pictures/wall.jpg"),
                Some(home),
                Path::new("/home/u/Pictures/wall.jpg"),
            ),
            (Path::new("~"), Some(home), Path::new("/home/u")),
            (
                Path::new("~user/wall.jpg"),
                Some(home),
                Path::new("~user/wall.jpg"),
            ),
            (
                Path::new("/opt/wall.jpg"),
                Some(home),
                Path::new("/opt/wall.jpg"),
            ),
            (Path::new("~/wall.jpg"), None, Path::new("~/wall.jpg")),
        ];
        for (path, home, expected) in rows {
            assert_eq!(expand_home(path, home), expected, "{path:?}");
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dropterm-backdrop-test-{tag}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create the scratch dir");
        dir
    }

    /// A one-pixel PNG's bytes, encoded in-process — hermetic, no
    /// magic-byte fixture on disk.
    fn one_pixel_png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgba8(1, 1)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .expect("encode the one-pixel PNG");
        bytes
    }

    #[test]
    fn load_serves_a_decodable_file_and_drops_missing_and_text() {
        // Through `decode_image`'s own guard, unchanged: a missing
        // file is `None`, a one-pixel PNG is its pixels, a text file
        // fails format detection and is `None`.
        let dir = temp_dir("load");
        let png = dir.join("wall.png");
        std::fs::write(&png, one_pixel_png()).expect("write the PNG");
        let missing = dir.join("missing.png");
        let text = dir.join("notes.txt");
        std::fs::write(&text, "not an image at all").expect("write the text file");

        assert_eq!(load(&missing), None);
        assert!(load(&png).is_some(), "the one-pixel PNG decodes");
        assert_eq!(load(&text), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn baked_pixels_multiply_the_alpha_into_the_pixels() {
        // The bake is the pure alpha multiply: a 255 alpha at 0.2
        // lands 51, a zero alpha stays zero, the color channels are
        // untouched, and the source stands unchanged for the next
        // pair.
        let mut source = image::RgbaImage::new(1, 1);
        source.get_pixel_mut(0, 0).0 = [0x12, 0x34, 0x56, 255];
        let baked = baked_pixels(&source, 0.2);
        assert_eq!(baked.get_pixel(0, 0).0, [0x12, 0x34, 0x56, 51]);
        assert_eq!(source.get_pixel(0, 0).0, [0x12, 0x34, 0x56, 255]);
        let mut transparent = image::RgbaImage::new(1, 1);
        transparent.get_pixel_mut(0, 0).0 = [10, 20, 30, 0];
        let baked = baked_pixels(&transparent, 0.5);
        assert_eq!(baked.get_pixel(0, 0).0, [10, 20, 30, 0]);
    }

    #[test]
    fn a_failed_path_stays_flat_after_the_file_appears_until_the_path_changes() {
        // One decode verdict per path, failures included (plan
        // amendment 3): the dead path resolves `None`, and it keeps
        // answering `None` after the file appears — until the pane
        // points somewhere else, which decodes fresh.
        let dir = temp_dir("failed-path");
        let dead = dir.join("dead.png");
        let mut cache = BackdropCache::default();
        assert!(
            cache
                .backdrop_for(&dead, BackgroundImageMode::Cover, 100, 100)
                .is_none(),
            "the missing file is flat"
        );
        std::fs::write(&dead, one_pixel_png()).expect("the file appears");
        assert!(
            cache
                .backdrop_for(&dead, BackgroundImageMode::Cover, 100, 100)
                .is_none(),
            "the cached verdict stands until the path changes"
        );
        let other = dir.join("alive.png");
        std::fs::write(&other, one_pixel_png()).expect("write the second file");
        let resolved = cache.backdrop_for(&other, BackgroundImageMode::Cover, 100, 100);
        assert!(resolved.is_some(), "a changed path decodes fresh");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_same_pair_answers_the_same_arc_and_a_different_pair_a_different_one() {
        // The bake is keyed by the clamped `(o, d)` pair: the same
        // pair serves the cached `Arc` (no re-bake), a different pair
        // bakes its own. The out-of-band `d` clamps into the band —
        // the clamped pair, not the raw one, decides.
        let dir = temp_dir("pair-key");
        let png = dir.join("wall.png");
        std::fs::write(&png, one_pixel_png()).expect("write the PNG");
        let mut cache = BackdropCache::default();
        let first = cache
            .backdrop_for(&png, BackgroundImageMode::Cover, 100, 100)
            .expect("the decodable path resolves");
        let again = cache
            .backdrop_for(&png, BackgroundImageMode::Cover, 100, 100)
            .expect("the cached source resolves");
        assert!(Arc::ptr_eq(&first.image, &again.image), "one bake per pair");
        let quieter = cache
            .backdrop_for(&png, BackgroundImageMode::Cover, 40, 100)
            .expect("the second pair resolves");
        assert!(
            !Arc::ptr_eq(&first.image, &quieter.image),
            "a different pair is a different bake"
        );
        let clamped = cache
            .backdrop_for(&png, BackgroundImageMode::Cover, 250, 100)
            .expect("the clamped pair resolves");
        assert_eq!(clamped.show, 100, "the raw opacity clamps at use");
        assert!(
            Arc::ptr_eq(&again.image, &clamped.image),
            "the clamped pair is the (100, 100) bake"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
