// SPDX-License-Identifier: GPL-3.0-only

//! kit-pass C4 — the scheme → theme-JSON generator (a spike artifact,
//! a Phase 3 input). DropTerm's resolved scheme is an Alacritty
//! `Colors` (the type `theme_glue` produces); the Kit's theme entry is
//! a `ThemeConfig` (JSON-shaped, `#[non_exhaustive]` since v0.9.0 — so
//! the generator emits JSON, never struct literals). This module maps
//! the ~18 scheme colors onto the chrome-bearing token keys; every key
//! the scheme cannot source stays absent and inherits the Kit's
//! defaults — the generator invents no colors.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
use gpui::Styled as _;
use gpui_component::ActiveTheme as _;
use gpui_component::Colorize as _;
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use serde_json::{Map, Value};

const LIGHT_INK: Rgb = Rgb {
    r: 0xF5,
    g: 0xF5,
    b: 0xFF,
};
const DARK_INK: Rgb = Rgb {
    r: 0x1B,
    g: 0x1B,
    b: 0x22,
};

const SURFACE_REST_MIX: f32 = 0.12;
const SURFACE_HOVER_MIX: f32 = 0.19;
const SURFACE_ACTIVE_MIX: f32 = 0.26;
const SOLID_HOVER_MIX: f32 = 0.12;
const SOLID_ACTIVE_MIX: f32 = 0.22;
const HIGH_LUMINANCE_THRESHOLD: f32 = 0.70;
const LOW_LUMINANCE_THRESHOLD: f32 = 0.06;

fn format_rgb(rgb: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b)
}

/// `#RRGGBB` for a scheme slot, `None` when the scheme leaves it unset.
fn hex_of(colors: &Colors, nc: NamedColor) -> Option<String> {
    colors[nc].map(format_rgb)
}

fn rgb_luminance(rgb: Rgb) -> f32 {
    crate::tab_bar::relative_luminance(
        f32::from(rgb.r) / 255.,
        f32::from(rgb.g) / 255.,
        f32::from(rgb.b) / 255.,
    )
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "t is in [0.0, 1.0] and inputs are u8, so the clamped channel stays in [0, 255]"
)]
fn mix_rgb(base: Rgb, toward: Rgb, t: f32) -> Rgb {
    let blend = |a: u8, b: u8| -> u8 {
        (f32::from(a) * (1.0 - t) + f32::from(b) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgb {
        r: blend(base.r, toward.r),
        g: blend(base.g, toward.g),
        b: blend(base.b, toward.b),
    }
}

fn readable_ink_rgb(ground: Rgb) -> Rgb {
    let l = rgb_luminance(ground);
    let light_ratio = 0.975 / (l + 0.05);
    let dark_ratio = (l + 0.05) / 0.062;
    if light_ratio >= dark_ratio {
        LIGHT_INK
    } else {
        DARK_INK
    }
}

fn hsla_from_rgb(rgb: Rgb) -> gpui::Hsla {
    gpui::Rgba {
        r: f32::from(rgb.r) / 255.,
        g: f32::from(rgb.g) / 255.,
        b: f32::from(rgb.b) / 255.,
        a: 1.0,
    }
    .into()
}

/// Picks the mixing target for solid-button hover/active steps: away from `ink`
/// on mid-tone fills so contrast increases, and toward `ink` on near-white or
/// near-black fills where pushing further out would produce no visible step.
fn solid_step_direction(ground_lum: f32, ink_lum: f32) -> SolidStepTarget {
    if ground_lum > HIGH_LUMINANCE_THRESHOLD || ground_lum < LOW_LUMINANCE_THRESHOLD {
        SolidStepTarget::Ink
    } else if ink_lum > ground_lum {
        SolidStepTarget::Dark
    } else {
        SolidStepTarget::Light
    }
}

enum SolidStepTarget {
    Ink,
    Dark,
    Light,
}

fn solid_button_states_rgb(ground: Rgb, ink: Rgb) -> (String, String) {
    let target = match solid_step_direction(rgb_luminance(ground), rgb_luminance(ink)) {
        SolidStepTarget::Ink => ink,
        SolidStepTarget::Dark => DARK_INK,
        SolidStepTarget::Light => LIGHT_INK,
    };
    (
        format_rgb(mix_rgb(ground, target, SOLID_HOVER_MIX)),
        format_rgb(mix_rgb(ground, target, SOLID_ACTIVE_MIX)),
    )
}

/// Computes opaque hover and active fills for a solid custom button over `ground`
/// and `ink`, keeping contrast high on every theme.
pub(crate) fn solid_button_states(ground: gpui::Hsla, ink: gpui::Hsla) -> (gpui::Hsla, gpui::Hsla) {
    let g = ground.to_rgb();
    let i = ink.to_rgb();
    let ground_lum = crate::tab_bar::relative_luminance(g.r, g.g, g.b);
    let ink_lum = crate::tab_bar::relative_luminance(i.r, i.g, i.b);
    let target = match solid_step_direction(ground_lum, ink_lum) {
        SolidStepTarget::Ink => ink,
        SolidStepTarget::Dark => hsla_from_rgb(DARK_INK),
        SolidStepTarget::Light => hsla_from_rgb(LIGHT_INK),
    };
    (
        ground.mix_oklab(target, 1.0 - SOLID_HOVER_MIX),
        ground.mix_oklab(target, 1.0 - SOLID_ACTIVE_MIX),
    )
}

/// Styles `button` as a solid filled custom button.
///
/// `gpui-component`'s `ButtonVariant::Custom` multiplies `color` to 20% opacity at
/// rest, which breaks contrast against an ink picked for the solid ground. Setting
/// `.bg(ground)` overrides only the base rest fill while keeping the variant's
/// hover and active styles intact.
pub(crate) fn solid_custom_button(
    button: Button,
    ground: gpui::Hsla,
    foreground: gpui::Hsla,
    cx: &gpui::App,
) -> Button {
    let (hover, active) = solid_button_states(ground, foreground);
    let variant = ButtonCustomVariant::new(cx)
        .color(ground)
        .foreground(foreground)
        .hover(hover)
        .active(active);
    button.custom(variant).bg(ground)
}

/// Returns a transparent icon-button variant whose hover and active states use
/// the theme's secondary surfaces instead of `ButtonVariant::Ghost`.
///
/// `gpui-component`'s built-in `Ghost` variant paints `accent.opacity(0.5)` on
/// dark themes with `accent_foreground`, which drops dark-on-dark icon contrast
/// below readable levels.
pub(crate) fn ghost_button_variant(cx: &gpui::App) -> ButtonCustomVariant {
    let theme = cx.theme();
    ButtonCustomVariant::new(cx)
        .foreground(theme.foreground)
        .hover(theme.secondary_hover)
        .active(theme.secondary_active)
}

fn set_opt(map: &mut Map<String, Value>, key: &str, value: Option<String>) {
    if let Some(value) = value {
        map.insert(key.into(), Value::String(value));
    }
}

fn insert_neutral_button_tokens(
    c: &mut Map<String, Value>,
    bg_rgb: Option<Rgb>,
    fg_rgb: Option<Rgb>,
    fg: Option<&str>,
) {
    let rest = bg_rgb
        .zip(fg_rgb)
        .map(|(b, f)| format_rgb(mix_rgb(b, f, SURFACE_REST_MIX)));
    let hover = bg_rgb
        .zip(fg_rgb)
        .map(|(b, f)| format_rgb(mix_rgb(b, f, SURFACE_HOVER_MIX)));
    let active = bg_rgb
        .zip(fg_rgb)
        .map(|(b, f)| format_rgb(mix_rgb(b, f, SURFACE_ACTIVE_MIX)));
    let fg_owned = fg.map(str::to_owned);
    for (k, v) in [
        ("list.hover.background", hover.clone()),
        ("secondary.background", rest.clone()),
        ("secondary.hover.background", hover.clone()),
        ("secondary.active.background", active.clone()),
        ("secondary.foreground", fg_owned.clone()),
        ("button.secondary.background", rest.clone()),
        ("button.secondary.hover.background", hover.clone()),
        ("button.secondary.active.background", active.clone()),
        ("button.secondary.foreground", fg_owned.clone()),
        ("button.background", rest),
        ("button.hover.background", hover),
        ("button.active.background", active),
        ("button.foreground", fg_owned),
    ] {
        set_opt(c, k, v);
    }
}

fn insert_status_tokens(c: &mut Map<String, Value>, colors: &Colors, on_status: Option<&str>) {
    // Status tokens keep their ANSI slots and scheme-background text; status
    // buttons paint opaque fills with max-contrast ink so gpui-component does
    // not fall back to a low-contrast translucent tint.
    let status = [
        ("danger", NamedColor::Red, NamedColor::BrightRed),
        ("success", NamedColor::Green, NamedColor::BrightGreen),
        ("warning", NamedColor::Yellow, NamedColor::BrightYellow),
        ("info", NamedColor::Cyan, NamedColor::BrightCyan),
    ];
    for (base, plain, bright) in status {
        let plain_rgb = colors[plain];
        let plain_hex = plain_rgb.map(format_rgb);
        set_opt(c, &format!("{base}.background"), plain_hex.clone());
        set_opt(
            c,
            &format!("{base}.hover.background"),
            hex_of(colors, bright),
        );
        set_opt(
            c,
            &format!("{base}.active.background"),
            hex_of(colors, bright),
        );
        set_opt(
            c,
            &format!("{base}.foreground"),
            on_status.map(str::to_owned),
        );

        if let Some(rgb) = plain_rgb {
            let ink = readable_ink_rgb(rgb);
            let (hover, active) = solid_button_states_rgb(rgb, ink);
            set_opt(c, &format!("button.{base}.background"), plain_hex);
            set_opt(c, &format!("button.{base}.hover.background"), Some(hover));
            set_opt(c, &format!("button.{base}.active.background"), Some(active));
            set_opt(
                c,
                &format!("button.{base}.foreground"),
                Some(format_rgb(ink)),
            );
        }
    }
}

/// The DropTerm scheme → gpui-component `ThemeConfig` JSON value.
///
/// Terminal surfaces (`background`/`foreground`, popover, sidebar, tab bar, list)
/// ride the scheme's own Background/Foreground. Secondary and default button
/// surfaces blend Background toward Foreground so every light and dark theme
/// keeps a subtle, readable elevation instead of inheriting ANSI `BrightBlack`.
/// Primary and status buttons paint opaque fills with max-contrast ink and
/// derived hover/active steps. Absent scheme slots leave keys absent.
pub fn kit_theme_json(colors: &Colors, name: &str, dark: bool) -> Value {
    let mut c = Map::new();
    let bg_rgb = colors[NamedColor::Background];
    let fg_rgb = colors[NamedColor::Foreground];
    let blue_rgb = colors[NamedColor::Blue];
    let bright_blue_rgb = colors[NamedColor::BrightBlue];

    let bg = bg_rgb.map(format_rgb);
    let fg = fg_rgb.map(format_rgb);
    let dim = hex_of(colors, NamedColor::BrightBlack);
    let blue = blue_rgb.map(format_rgb);
    let bright_blue = bright_blue_rgb.map(format_rgb);

    let primary_ink_rgb = blue_rgb.map(readable_ink_rgb);
    let primary_ink = primary_ink_rgb.map(format_rgb);
    let primary_states = blue_rgb
        .zip(primary_ink_rgb)
        .map(|(b, ink)| solid_button_states_rgb(b, ink));
    let accent_ink = bright_blue_rgb.map(|rgb| format_rgb(readable_ink_rgb(rgb)));

    for (k, v) in [
        ("background", bg.clone()),
        ("foreground", fg.clone()),
        ("popover.background", bg.clone()),
        ("popover.foreground", fg.clone()),
        ("sidebar.background", bg.clone()),
        ("sidebar.foreground", fg.clone()),
        ("tab_bar.background", bg.clone()),
        ("tab.background", bg.clone()),
        ("tab.foreground", fg.clone()),
        ("tab.active.background", bright_blue.clone()),
        ("tab.active.foreground", accent_ink.clone()),
        ("list.background", bg.clone()),
        ("muted.foreground", dim.clone()),
        ("border", dim.clone()),
        ("drag.border", dim.clone()),
        ("input.border", dim.clone()),
        ("sidebar.border", dim.clone()),
        ("scrollbar.thumb.background", dim.clone()),
        ("selection.background", dim),
        ("caret", fg.clone()),
        ("primary.background", blue.clone()),
        (
            "primary.hover.background",
            primary_states.as_ref().map(|(h, _)| h.clone()),
        ),
        (
            "primary.active.background",
            primary_states.as_ref().map(|(_, a)| a.clone()),
        ),
        ("primary.foreground", primary_ink),
        ("accent.background", bright_blue.clone()),
        ("accent.foreground", accent_ink),
        ("link", bright_blue),
        ("link.hover", blue.clone()),
        ("link.active", blue),
    ] {
        set_opt(&mut c, k, v);
    }

    insert_neutral_button_tokens(&mut c, bg_rgb, fg_rgb, fg.as_deref());
    insert_status_tokens(&mut c, colors, bg.as_deref());

    Value::Object(Map::from_iter([
        ("name".into(), Value::String(name.into())),
        (
            "mode".into(),
            Value::String(if dark { "dark" } else { "light" }.into()),
        ),
        ("colors".into(), Value::Object(c)),
    ]))
}

/// A scheme for tests and the `theme` variant: distinctive values so
/// applied-state evidence (logs, screenshots) is unambiguous.
pub fn dropterm_dark() -> Colors {
    let mut c = Colors::default();
    let mut set = |c: &mut Colors, nc: NamedColor, (r, g, b): (u8, u8, u8)| {
        c[nc] = Some(alacritty_terminal::vte::ansi::Rgb { r, g, b });
    };
    set(&mut c, NamedColor::Background, (0x1A, 0x1B, 0x26));
    set(&mut c, NamedColor::Foreground, (0xC0, 0xC5, 0xCE));
    set(&mut c, NamedColor::Black, (0x16, 0x18, 0x22));
    set(&mut c, NamedColor::Red, (0xF7, 0x76, 0x8C));
    set(&mut c, NamedColor::Green, (0x9E, 0xCE, 0x6A));
    set(&mut c, NamedColor::Yellow, (0xE0, 0xAF, 0x68));
    set(&mut c, NamedColor::Blue, (0x7A, 0xA2, 0xF7));
    set(&mut c, NamedColor::Magenta, (0xBB, 0x9A, 0xF7));
    set(&mut c, NamedColor::Cyan, (0x7D, 0xCF, 0xAF));
    set(&mut c, NamedColor::White, (0xA9, 0xB1, 0xD6));
    set(&mut c, NamedColor::BrightBlack, (0x41, 0x47, 0x5C));
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn colors_of(v: &Value) -> &serde_json::Map<String, Value> {
        v["colors"].as_object().expect("colors object")
    }

    #[test]
    fn core_mapping_carries_the_scheme_into_the_token_keys() {
        let v = kit_theme_json(&dropterm_dark(), "dropterm-dark", true);
        let c = colors_of(&v);
        assert_eq!(c["background"], json!("#1A1B26"));
        assert_eq!(c["foreground"], json!("#C0C5CE"));
        // primary rides the scheme's Blue, its text picked by the
        // Blue's own luminance (the readable-on flip)
        assert_eq!(c["primary.background"], json!("#7AA2F7"));
        assert_eq!(c["primary.foreground"], json!("#1B1B22"));
        // BrightBlue is unset in this fixture: the accent-ground keys
        // stay absent — the scheme cannot source them, and
        // accent.background is absent with them.
        assert!(c.get("accent.foreground").is_none());
        assert!(c.get("tab.active.foreground").is_none());
        // the status colors ride their ANSI slots
        assert_eq!(c["danger.background"], json!("#F7768C"));
        assert_eq!(c["success.background"], json!("#9ECE6A"));
        assert_eq!(c["warning.background"], json!("#E0AF68"));
        assert_eq!(c["info.background"], json!("#7DCFAF"));
        // chrome surfaces follow the terminal's own background
        assert_eq!(c["popover.background"], json!("#1A1B26"));
        assert_eq!(c["popover.foreground"], json!("#C0C5CE"));
        assert_eq!(c["sidebar.background"], json!("#1A1B26"));
        // the dim/border set rides BrightBlack
        assert_eq!(c["muted.foreground"], json!("#41475C"));
        assert_eq!(c["border"], json!("#41475C"));
    }

    #[test]
    fn the_github_pair_generates_the_anchor_accent_blues() {
        // theme-defaults spec criterion 3: the chrome accent lands
        // on GitHub blue — light `#0969DA`, dark `#2F81F7` — through
        // the existing scheme→accent mapping (accent/link ride
        // BrightBlue, primary rides Blue), with no new setting. The
        // entries pin BrightBlue to the anchor so the accent is
        // exact; dark's primary keeps the port's terminal blue.
        let dark =
            dropterm::core::theme_source::by_name(dropterm::core::theme_source::GITHUB_THEME_DARK)
                .expect("registry entry");
        let v = kit_theme_json(&dark, "github-dark", true);
        let c = colors_of(&v);
        assert_eq!(c["accent.background"], json!("#2F81F7"));
        assert_eq!(c["link"], json!("#2F81F7"));
        assert_eq!(c["primary.background"], json!("#58A6FF"));
        assert_eq!(c["background"], json!("#0D1117"));

        let light =
            dropterm::core::theme_source::by_name(dropterm::core::theme_source::GITHUB_THEME_LIGHT)
                .expect("registry entry");
        let v = kit_theme_json(&light, "github-light", false);
        let c = colors_of(&v);
        assert_eq!(c["accent.background"], json!("#0969DA"));
        assert_eq!(c["link"], json!("#0969DA"));
        assert_eq!(c["primary.background"], json!("#0969DA"));
        assert_eq!(c["background"], json!("#FFFFFF"));
    }

    /// The accent-ground text is picked by the ground's own luminance
    /// (whichever ink contrasts more), not by the scheme's background
    /// — a scheme whose background sits near its accent used to wear
    /// near-invisible Kit accent text.
    #[test]
    fn accent_ground_text_is_picked_by_the_accent_luminance() {
        // GitHub Dark's BrightBlue #2F81F7 (a mid blue): the dark ink
        // (4.5:1) beats the light one (3.5:1).
        let dark =
            dropterm::core::theme_source::by_name(dropterm::core::theme_source::GITHUB_THEME_DARK)
                .expect("registry entry");
        let v = kit_theme_json(&dark, "github-dark", true);
        let c = colors_of(&v);
        assert_eq!(c["accent.foreground"], json!("#1B1B22"));
        assert_eq!(c["tab.active.foreground"], json!("#1B1B22"));
        // primary's own ground is Blue (#58A6FF): the dark ink there too.
        assert_eq!(c["primary.foreground"], json!("#1B1B22"));
        // GitHub Light's #0969DA (a darker blue): the light ink
        // (4.8:1) beats the dark one (3.3:1).
        let light =
            dropterm::core::theme_source::by_name(dropterm::core::theme_source::GITHUB_THEME_LIGHT)
                .expect("registry entry");
        let v = kit_theme_json(&light, "github-light", false);
        let c = colors_of(&v);
        assert_eq!(c["accent.foreground"], json!("#F5F5FF"));
        // The status grounds keep the scheme's own background as
        // their text — their luminance story is their own, not the
        // accent's.
        assert_eq!(c["danger.foreground"], c["background"]);
        assert_eq!(c["success.foreground"], c["background"]);
    }

    #[test]
    fn name_and_mode_pass_through() {
        let v = kit_theme_json(&dropterm_dark(), "dropterm-dark", true);
        assert_eq!(v["name"], json!("dropterm-dark"));
        assert_eq!(v["mode"], json!("dark"));
        let v = kit_theme_json(&dropterm_dark(), "dropterm-light", false);
        assert_eq!(v["mode"], json!("light"));
    }

    #[test]
    fn unset_scheme_slots_leave_keys_absent() {
        let empty = Colors::default();
        let v = kit_theme_json(&empty, "empty", true);
        assert!(
            colors_of(&v).is_empty(),
            "the generator must not invent colors: {v}"
        );
    }

    #[test]
    fn output_parses_as_a_kit_theme_config() {
        let v = kit_theme_json(&dropterm_dark(), "dropterm-dark", true);
        let config: gpui_component::ThemeConfig =
            serde_json::from_value(v).expect("valid ThemeConfig");
        assert_eq!(config.name.as_ref(), "dropterm-dark");
        assert_eq!(
            config.colors.background.as_deref(),
            Some("#1A1B26"),
            "the generated background must survive the parse"
        );
    }

    fn hsla_luminance(color: gpui::Hsla) -> f32 {
        let rgb = color.to_rgb();
        crate::tab_bar::relative_luminance(rgb.r, rgb.g, rgb.b)
    }

    fn contrast_ratio(a: gpui::Hsla, b: gpui::Hsla) -> f32 {
        let la = hsla_luminance(a);
        let lb = hsla_luminance(b);
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    fn applied_theme(name: &str) -> gpui_component::Theme {
        let colors = dropterm::core::theme_source::by_name(name).expect("shipped scheme resolves");
        let bg = colors[NamedColor::Background].expect("shipped scheme has background");
        let dark = crate::tab_bar::relative_luminance(
            f32::from(bg.r) / 255.,
            f32::from(bg.g) / 255.,
            f32::from(bg.b) / 255.,
        ) < 0.5;
        let json = kit_theme_json(&colors, name, dark);
        let config: gpui_component::ThemeConfig =
            serde_json::from_value(json).expect("generated theme parses");
        let mut theme = gpui_component::Theme::default();
        theme.apply_config(&std::rc::Rc::new(config));
        theme
    }

    #[test]
    fn every_shipped_scheme_gives_secondary_and_default_buttons_consistent_surfaces() {
        for name in dropterm::core::theme_source::scheme_names() {
            let theme = applied_theme(name);
            let bg_lum = hsla_luminance(theme.background);
            for (label, rest, hover, active, fg) in [
                (
                    "secondary",
                    theme.button_secondary,
                    theme.button_secondary_hover,
                    theme.button_secondary_active,
                    theme.button_secondary_foreground,
                ),
                (
                    "default",
                    theme.button,
                    theme.button_hover,
                    theme.button_active,
                    theme.button_foreground,
                ),
            ] {
                assert!(
                    (rest.a - 1.0).abs() < 1e-4
                        && (hover.a - 1.0).abs() < 1e-4
                        && (active.a - 1.0).abs() < 1e-4,
                    "{name} {label}: button surfaces must be opaque"
                );
                assert_ne!(rest, hover, "{name} {label}: hover must differ from rest");
                assert_ne!(
                    hover, active,
                    "{name} {label}: active must differ from hover"
                );
                assert!(
                    contrast_ratio(rest, theme.background) >= 1.15,
                    "{name} {label}: rest surface must separate from background (got {:.2})",
                    contrast_ratio(rest, theme.background)
                );
                let rest_lum = hsla_luminance(rest);
                assert_eq!(
                    rest_lum < 0.5,
                    bg_lum < 0.5,
                    "{name} {label}: surface must stay on the same side of dark/light as background (bg_lum={bg_lum:.2}, rest_lum={rest_lum:.2})"
                );
                assert!(
                    contrast_ratio(rest, fg) >= 3.8,
                    "{name} {label}: rest foreground contrast too low ({:.2})",
                    contrast_ratio(rest, fg)
                );
                assert!(
                    contrast_ratio(hover, fg) >= 3.4,
                    "{name} {label}: hover foreground contrast too low ({:.2})",
                    contrast_ratio(hover, fg)
                );
                assert!(
                    contrast_ratio(active, fg) >= 3.1,
                    "{name} {label}: active foreground contrast too low ({:.2})",
                    contrast_ratio(active, fg)
                );
            }
        }
    }

    #[test]
    fn every_shipped_scheme_gives_primary_and_status_buttons_solid_readable_states() {
        for name in dropterm::core::theme_source::scheme_names() {
            let theme = applied_theme(name);
            for (label, rest, hover, active, fg) in [
                (
                    "primary",
                    theme.button_primary,
                    theme.button_primary_hover,
                    theme.button_primary_active,
                    theme.button_primary_foreground,
                ),
                (
                    "danger",
                    theme.button_danger,
                    theme.button_danger_hover,
                    theme.button_danger_active,
                    theme.button_danger_foreground,
                ),
                (
                    "success",
                    theme.button_success,
                    theme.button_success_hover,
                    theme.button_success_active,
                    theme.button_success_foreground,
                ),
                (
                    "warning",
                    theme.button_warning,
                    theme.button_warning_hover,
                    theme.button_warning_active,
                    theme.button_warning_foreground,
                ),
                (
                    "info",
                    theme.button_info,
                    theme.button_info_hover,
                    theme.button_info_active,
                    theme.button_info_foreground,
                ),
            ] {
                assert!(
                    (rest.a - 1.0).abs() < 1e-4
                        && (hover.a - 1.0).abs() < 1e-4
                        && (active.a - 1.0).abs() < 1e-4,
                    "{name} {label}: solid buttons must be opaque across rest/hover/active (alphas: {}, {}, {})",
                    rest.a,
                    hover.a,
                    active.a
                );
                assert_ne!(rest, hover, "{name} {label}: hover must differ from rest");
                assert_ne!(
                    hover, active,
                    "{name} {label}: active must differ from hover"
                );
                assert!(
                    contrast_ratio(rest, fg) >= 4.0,
                    "{name} {label}: rest contrast too low ({:.2})",
                    contrast_ratio(rest, fg)
                );
                assert!(
                    contrast_ratio(hover, fg) >= 4.5,
                    "{name} {label}: hover contrast too low ({:.2})",
                    contrast_ratio(hover, fg)
                );
                assert!(
                    contrast_ratio(active, fg) >= 4.5,
                    "{name} {label}: active contrast too low ({:.2})",
                    contrast_ratio(active, fg)
                );
            }
        }
    }

    #[test]
    fn solid_button_states_stay_distinct_and_readable_on_extreme_grounds() {
        for ground in [
            Rgb {
                r: 0xFF,
                g: 0xFF,
                b: 0xFF,
            },
            Rgb {
                r: 0x00,
                g: 0x00,
                b: 0x00,
            },
            Rgb {
                r: 0x2F,
                g: 0x81,
                b: 0xF7,
            },
            Rgb {
                r: 0x09,
                g: 0x69,
                b: 0xDA,
            },
        ] {
            let ground_hsla = hsla_from_rgb(ground);
            let ink_hsla = hsla_from_rgb(readable_ink_rgb(ground));
            let (hover, active) = solid_button_states(ground_hsla, ink_hsla);
            assert_ne!(hover, ground_hsla, "hover must step away from {ground:?}");
            assert_ne!(
                active, hover,
                "active must step away from hover on {ground:?}"
            );
            assert!(
                (hover.a - 1.0).abs() < 1e-4 && (active.a - 1.0).abs() < 1e-4,
                "hover and active must stay opaque on {ground:?}"
            );
            assert!(
                contrast_ratio(hover, ink_hsla) >= 4.5,
                "hover contrast too low on {ground:?}: {:.2}",
                contrast_ratio(hover, ink_hsla)
            );
            assert!(
                contrast_ratio(active, ink_hsla) >= 4.5,
                "active contrast too low on {ground:?}: {:.2}",
                contrast_ratio(active, ink_hsla)
            );
        }
    }
}
