// SPDX-License-Identifier: GPL-3.0-only

//! The font picker's enumeration seam (font-picker spec, moved here
//! by the gpui-chrome spec): the pure collector over `(family,
//! monospaced, draws text)` face facts — filter, dedupe,
//! case-insensitive sort — and the one fontdb scan that feeds it. All
//! fontdb knowledge lives here; the settings drawer consumes only the
//! resulting family list. The rule a family must pass, [`draws_text`],
//! also governs the pane's resolver, so the picker offers nothing the
//! pane would refuse.

/// Whether a font can serve as the terminal's typeface: it has a
/// glyph for every ASCII letter and digit.
///
/// The pane measures its cell as the terminal font's space advance
/// and snaps every glyph to that grid, so each glyph the font lacks
/// comes from a fallback family at another advance: the pitch turns
/// ragged and text drifts off the columns. A font with no letters
/// loses the whole grid. Emoji and symbol fonts pass fontdb's
/// `monospaced` flag (Noto Color Emoji sets `post.isFixedPitch`), so
/// that flag alone cannot keep them out. A missing punctuation mark
/// still rides the fallback one glyph at a time, which is why the
/// rule asks for letters and digits and no more.
///
/// # Examples
///
/// ```
/// use dropterm::core::font_list::draws_text;
///
/// // A text font answers for every letter and digit.
/// assert!(draws_text(|ch| ch.is_ascii_alphanumeric()));
/// // An emoji font's cmap carries the digits and not one letter.
/// assert!(!draws_text(|ch| ch.is_ascii_digit()));
/// ```
pub fn draws_text(has_glyph: impl FnMut(char) -> bool) -> bool {
    ('a'..='z').chain('A'..='Z').chain('0'..='9').all(has_glyph)
}

/// Collect the distinct family names from a font database's
/// `(family, monospaced, draws text)` face facts: a family lists when
/// a face is monospaced and draws text, it is listed once however
/// many faces (weights, styles) carry it, and the order is
/// case-insensitive with the raw name breaking ties — so a system's
/// list is stable and deterministic whatever the scan order.
pub fn collect_monospace_families(faces: &[(String, bool, bool)]) -> Vec<String> {
    let mut families: Vec<String> = faces
        .iter()
        .filter(|(_, monospaced, draws_text)| *monospaced && *draws_text)
        .map(|(family, _, _)| family.clone())
        .collect();
    families.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    families.dedup();
    families
}

/// The system's installed monospace families that draw text, read
/// once per Settings open: fontdb walks the system font dirs
/// (fontconfig included) and every face's `monospaced` flag and glyph
/// coverage feed [`collect_monospace_families`]. The read runs off
/// the UI thread, so an open never waits on it. An empty result stays
/// empty — the picker's synthetic leading row covers it, so a barren
/// scan still never offers an empty picker.
pub fn load_monospace_families() -> Vec<String> {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    // A face's first family is its English-US name — the name a
    // `Family::Name` lookup matches against.
    let faces: Vec<(String, bool, bool)> = database
        .faces()
        .filter_map(|face| {
            let (family, _) = face.families.first()?;
            let draws = face.monospaced && face_draws_text(&database, face.id);
            Some((family.clone(), face.monospaced, draws))
        })
        .collect();
    collect_monospace_families(&faces)
}

/// Whether the face has a glyph for every ASCII letter and digit
/// ([`draws_text`]), read off its cmap. Glyph 0 is the notdef glyph,
/// so a cmap entry that points there is no glyph, which is also how
/// GPUI's shaper reads it. A face whose bytes no longer parse draws
/// nothing.
fn face_draws_text(database: &fontdb::Database, id: fontdb::ID) -> bool {
    database
        .with_face_data(id, |data, index| {
            ttf_parser::Face::parse(data, index).is_ok_and(|face| {
                draws_text(|ch| face.glyph_index(ch).is_some_and(|glyph| glyph.0 != 0))
            })
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- the terminal-font rule ---

    #[test]
    fn a_font_with_every_letter_and_digit_draws_text() {
        assert!(draws_text(|ch| ch.is_ascii_alphanumeric()));
    }

    #[test]
    fn a_font_missing_one_letter_does_not_draw_text() {
        // One absent glyph is enough: every occurrence of that letter
        // would come from a fallback family at another advance.
        assert!(!draws_text(|ch| ch != 'q'));
    }

    #[test]
    fn a_font_with_the_digits_and_no_letters_does_not_draw_text() {
        // Noto Color Emoji's cmap: the ten digits, and not one letter.
        assert!(!draws_text(|ch| ch.is_ascii_digit()));
    }

    #[test]
    fn the_bundled_face_draws_text() {
        // The real parse over the embedded face, so the scan's cmap
        // read is proven on bytes the test carries, not on a
        // system's fonts.
        let mut database = fontdb::Database::new();
        database
            .load_font_data(include_bytes!("../../../res/fonts/NotoSansMono-Regular.ttf").to_vec());
        let id = database.faces().next().expect("the bundled face loads").id;
        assert!(face_draws_text(&database, id));
    }

    // --- the enumeration seam's pure collector (font-picker T1) ---

    #[test]
    fn proportional_families_drop_and_monospaced_families_keep() {
        // The `monospaced` flag filters: a family whose every face is
        // proportional never lists, a family with a monospaced face
        // that draws text does.
        assert_eq!(
            collect_monospace_families(&[
                ("Noto Sans Mono".to_string(), true, true),
                ("Noto Sans".to_string(), false, true),
                ("DejaVu Sans Mono".to_string(), true, true),
            ]),
            vec!["DejaVu Sans Mono".to_string(), "Noto Sans Mono".to_string()]
        );
        assert_eq!(
            collect_monospace_families(&[("Cantarell".to_string(), false, true)]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_family_dedupes_across_its_faces() {
        // Weights and styles are separate faces carrying one family
        // name; the picker lists the family once.
        assert_eq!(
            collect_monospace_families(&[
                ("JetBrainsMono Nerd Font Mono".to_string(), true, true),
                ("JetBrainsMono Nerd Font Mono".to_string(), true, true),
                ("JetBrainsMono Nerd Font Mono".to_string(), true, true),
            ]),
            vec!["JetBrainsMono Nerd Font Mono".to_string()]
        );
    }

    #[test]
    fn ordering_is_case_insensitive_with_the_raw_name_breaking_ties() {
        // Case-insensitive overall order (a `z` family sorts under Z,
        // not after it), and two families equal apart from case keep
        // both — `Family::Name` matches exactly, so they are different
        // families — ordered deterministically by their raw names
        // (byte order: the uppercase variant leads).
        assert_eq!(
            collect_monospace_families(&[
                ("adwaita mono".to_string(), true, true),
                ("Ubuntu Mono".to_string(), true, true),
                ("Adwaita Mono".to_string(), true, true),
                ("Zed Mono".to_string(), true, true),
            ]),
            vec![
                "Adwaita Mono".to_string(),
                "adwaita mono".to_string(),
                "Ubuntu Mono".to_string(),
                "Zed Mono".to_string(),
            ]
        );
    }

    #[test]
    fn a_monospaced_family_with_no_letters_drops() {
        // Noto Color Emoji (the digits only) and PowerlineSymbols
        // (neither) both carry fontdb's monospaced flag, so the flag
        // alone lists them; as the terminal font each hands every
        // letter to a fallback family and the grid squeezes.
        assert_eq!(
            collect_monospace_families(&[
                ("Noto Color Emoji".to_string(), true, false),
                ("Noto Sans Mono".to_string(), true, true),
                ("PowerlineSymbols".to_string(), true, false),
            ]),
            vec!["Noto Sans Mono".to_string()]
        );
    }
}
