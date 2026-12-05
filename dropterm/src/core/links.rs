// SPDX-License-Identifier: GPL-3.0-only

//! The shared link types — the one vocabulary every link module
//! builds against (clickable-terminal-text spec). The engine answers
//! the hit test, the view tracks the hover, and the later modules
//! (hooks, open, rules, paths, the `dropterm://` scheme) all speak in
//! these names. This module admits no toolkit dependency, like the
//! rest of `core`.

/// What found the link. A tagged link is one the program itself
/// marked with OSC 8; a spotted one is a rule's guess over plain
/// text; a path is a file path confirmed to exist on this machine.
/// The kind decides the tooltip's wording later and the payload's
/// `path` fields now — only a `Path` hit carries them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// The program marked the cells with OSC 8; the address is what
    /// it said, label or not.
    Tagged,
    /// A spotting rule (today the built-in URL scan) matched the
    /// text; the address is the rule's answer.
    Spotted,
    /// A file path whose file exists on this machine. No producer
    /// yet — the type is born now so path-links only adds its pass.
    Path,
}

/// How the link came to be acted on. It rides the open payload only,
/// so a plugin can treat a click, a menu row, a picker entry, and a
/// link arriving from outside differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkVia {
    /// The user activated the link in the terminal.
    Click,
    /// The context menu's row sent it.
    Menu,
    /// The keyboard picker sent it.
    Picker,
    /// Another app or a web page handed it in.
    Outside,
}

/// The link under one grid point: the shared contract every module
/// reads. `url` is the address as it will be opened, `text` the
/// on-screen text. `path`, `line` and `col` are present for a `Path`
/// hit only; `None` on every other kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkHit {
    pub kind: LinkKind,
    pub url: String,
    pub text: String,
    pub path: Option<std::path::PathBuf>,
    pub line: Option<u32>,
    pub col: Option<u32>,
}

/// What the hover shows for a link. Every kind answers its address
/// today — the tooltip's job at this commit is to say what a click
/// will act on, never the label dressed up as one. path-links and
/// dropterm-scheme add their own wording later.
pub fn tooltip(hit: &LinkHit) -> String {
    hit.url.clone()
}

/// One spotted link the engine's scan found: the on-screen range it
/// covers and the address the link opens. Today the address is the
/// range's own text (the built-in URL scan's rule); link-rules fills
/// address templates that make the two differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkMatch {
    pub range: alacritty_terminal::term::search::Match,
    pub address: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tagged_hit(url: &str, text: &str) -> LinkHit {
        LinkHit {
            kind: LinkKind::Tagged,
            url: url.to_string(),
            text: text.to_string(),
            path: None,
            line: None,
            col: None,
        }
    }

    fn spotted_hit(url: &str) -> LinkHit {
        LinkHit {
            kind: LinkKind::Spotted,
            url: url.to_string(),
            text: url.to_string(),
            path: None,
            line: None,
            col: None,
        }
    }

    #[test]
    fn the_tooltip_shows_a_tagged_links_address_not_its_label() {
        let hit = tagged_hit("https://example.org", "click me");
        assert_eq!(tooltip(&hit), "https://example.org");
    }

    #[test]
    fn the_tooltip_shows_a_spotted_links_address() {
        let hit = spotted_hit("https://example.com/a?b=1");
        assert_eq!(tooltip(&hit), "https://example.com/a?b=1");
    }

    #[test]
    fn two_hits_built_the_same_way_compare_equal() {
        assert_eq!(
            tagged_hit("https://example.org", "click me"),
            tagged_hit("https://example.org", "click me")
        );
    }

    #[test]
    fn a_hit_that_differs_in_one_field_does_not_compare_equal() {
        let a = tagged_hit("https://example.org", "click me");
        let mut b = tagged_hit("https://example.org", "click me");
        b.kind = LinkKind::Spotted;
        assert_ne!(a, b);
        let mut c = tagged_hit("https://example.org", "click me");
        c.line = Some(3);
        assert_ne!(a, c);
    }

    #[test]
    fn a_path_kind_exists_and_builds_though_nothing_produces_it_yet() {
        let hit = LinkHit {
            kind: LinkKind::Path,
            url: "/tmp/notes.txt".to_string(),
            text: "/tmp/notes.txt".to_string(),
            path: Some(std::path::PathBuf::from("/tmp/notes.txt")),
            line: Some(12),
            col: Some(4),
        };
        assert_eq!(hit.kind, LinkKind::Path);
        assert_eq!(hit.line, Some(12));
    }
}
