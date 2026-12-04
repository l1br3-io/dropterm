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
use alacritty_terminal::vte::ansi::NamedColor;
use serde_json::{Map, Value};

/// `#RRGGBB` for a scheme slot, `None` when the scheme leaves it unset.
fn hex_of(colors: &Colors, nc: NamedColor) -> Option<String> {
    colors[nc].map(|rgb| format!("#{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b))
}

/// The readable ink over a `#RRGGBB` ground: whichever of the strip
/// pair's two constants contrasts more — the same flip
/// `tab_bar::readable_on` makes at paint, in this file's `#RRGGBB`
/// vocabulary. `None` when the scheme leaves the ground unset — the
/// key stays absent and inherits the Kit's default, the rule every
/// unsourced key follows.
fn readable_ink(colors: &Colors, ground: NamedColor) -> Option<String> {
    let hex = hex_of(colors, ground)?;
    let (Ok(r), Ok(g), Ok(b)) = (
        u8::from_str_radix(&hex[1..3], 16),
        u8::from_str_radix(&hex[3..5], 16),
        u8::from_str_radix(&hex[5..7], 16),
    ) else {
        return None;
    };
    let l = crate::tab_bar::relative_luminance(
        f32::from(r) / 255.,
        f32::from(g) / 255.,
        f32::from(b) / 255.,
    );
    let light_ratio = 0.975 / (l + 0.05);
    let dark_ratio = (l + 0.05) / 0.062;
    Some(if light_ratio >= dark_ratio {
        "#F5F5FF".to_owned()
    } else {
        "#1B1B22".to_owned()
    })
}

/// The DropTerm scheme → gpui-component `ThemeConfig` JSON value.
///
/// The mapping: terminal surfaces (`background`/`foreground`,
/// popover, sidebar, tab bar, list) ride the scheme's own Background/
/// Foreground; the status colors ride their ANSI slots (danger←Red,
/// success←Green, warning←Yellow, info←Cyan, with the Bright variants
/// as hover/active and Background as their text); primary and accent
/// ride Blue/BrightBlue; the dim set (borders, muted, scrollbar thumb,
/// secondary) rides BrightBlack. Absent scheme slots leave keys absent.
pub fn kit_theme_json(colors: &Colors, name: &str, dark: bool) -> Value {
    let mut c = Map::new();
    {
        let bg = hex_of(colors, NamedColor::Background);
        let fg = hex_of(colors, NamedColor::Foreground);
        let dim = hex_of(colors, NamedColor::BrightBlack);
        let blue = hex_of(colors, NamedColor::Blue);
        let bright_blue = hex_of(colors, NamedColor::BrightBlue);
        // The accent grounds' ink: picked by each ground's own
        // luminance, not the scheme background — a background near
        // its accent wore near-invisible Kit accent text. The two
        // constants are the strip pair's inks (`tab_bar::readable_on`
        // at paint); status grounds keep the background as their
        // text, as documented. An unset ground leaves its ink key
        // absent, like every unsourced key.
        let primary_ink = readable_ink(colors, NamedColor::Blue);
        let accent_ink = readable_ink(colors, NamedColor::BrightBlue);
        let on_status = bg.clone();

        let mut set = |map: &mut Map<String, Value>, key: &str, v: Option<String>| {
            if let Some(v) = v {
                map.insert(key.into(), Value::String(v));
            }
        };

        // Surfaces follow the terminal's own background/foreground.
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
            ("list.hover.background", dim.clone()),
        ] {
            set(&mut c, k, v);
        }

        // The dim set: borders, muted text, scrollbar, secondary chrome.
        for (k, v) in [
            ("muted.foreground", dim.clone()),
            ("border", dim.clone()),
            ("drag.border", dim.clone()),
            ("input.border", dim.clone()),
            ("sidebar.border", dim.clone()),
            ("scrollbar.thumb.background", dim.clone()),
            ("secondary.background", dim.clone()),
            ("secondary.foreground", fg.clone()),
            ("button.secondary.background", dim.clone()),
            ("button.secondary.foreground", fg.clone()),
            ("selection.background", dim.clone()),
            ("caret", fg.clone()),
        ] {
            set(&mut c, k, v);
        }

        // Accents: primary rides Blue, the accent/link family BrightBlue.
        for (k, v) in [
            ("primary.background", blue.clone()),
            ("primary.hover.background", bright_blue.clone()),
            ("primary.active.background", bright_blue.clone()),
            ("primary.foreground", primary_ink.clone()),
            ("accent.background", bright_blue.clone()),
            ("accent.foreground", accent_ink.clone()),
            ("link", bright_blue.clone()),
            ("link.hover", blue.clone()),
            ("link.active", blue.clone()),
        ] {
            set(&mut c, k, v);
        }

        // Status colors: each ANSI slot with its Bright variant as
        // hover/active and the terminal background as text.
        let status = [
            ("danger", NamedColor::Red, NamedColor::BrightRed),
            ("success", NamedColor::Green, NamedColor::BrightGreen),
            ("warning", NamedColor::Yellow, NamedColor::BrightYellow),
            ("info", NamedColor::Cyan, NamedColor::BrightCyan),
        ];
        for (base, plain, bright) in status {
            set(&mut c, &format!("{base}.background"), hex_of(colors, plain));
            set(
                &mut c,
                &format!("{base}.hover.background"),
                hex_of(colors, bright),
            );
            set(
                &mut c,
                &format!("{base}.active.background"),
                hex_of(colors, bright),
            );
            set(&mut c, &format!("{base}.foreground"), on_status.clone());
        }
    }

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
}
