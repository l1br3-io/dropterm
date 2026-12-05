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

impl LinkKind {
    /// The wire name the payload's `kind` key carries.
    pub fn wire_name(&self) -> &'static str {
        match self {
            Self::Tagged => "tagged",
            Self::Spotted => "spotted",
            Self::Path => "path",
        }
    }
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

impl LinkVia {
    /// The wire name the payload's `via` key carries.
    pub fn wire_name(&self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Menu => "menu",
            Self::Picker => "picker",
            Self::Outside => "outside",
        }
    }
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

impl LinkHit {
    /// What Lua sees for this link: the shared payload shape, the one
    /// builder both hooks send through. `via` rides the key only when
    /// given (the open payload; the hover payload leaves it out), and
    /// an absent `path`, `line` or `col` is an absent key, never a
    /// JSON null (link-hooks Task 2).
    pub fn payload(&self, tab: u32, via: Option<LinkVia>) -> serde_json::Value {
        let mut payload = serde_json::json!({
            "tab": tab,
            "url": self.url,
            "text": self.text,
            "kind": self.kind.wire_name(),
        });
        let object = payload
            .as_object_mut()
            .expect("the json! literal above builds an object");
        if let Some(path) = &self.path {
            object.insert(
                "path".to_owned(),
                serde_json::Value::String(path.display().to_string()),
            );
        }
        if let Some(line) = self.line {
            object.insert("line".to_owned(), serde_json::json!(line));
        }
        if let Some(col) = self.col {
            object.insert("col".to_owned(), serde_json::json!(col));
        }
        if let Some(via) = via {
            object.insert("via".to_owned(), serde_json::json!(via.wire_name()));
        }
        payload
    }
}

/// One link asked of the `link-open` chain: the hit and how it came
/// to be acted on. It is what `HostCommand::LinkOpen` carries
/// (link-hooks Task 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkAsk {
    pub hit: LinkHit,
    pub via: LinkVia,
}

impl LinkAsk {
    /// The open payload: the shared shape with the ask's own `via`.
    pub fn payload(&self, tab: u32) -> serde_json::Value {
        self.hit.payload(tab, Some(self.via))
    }
}

/// The payload for the pointer leaving the last link: the tab alone
/// (link-hooks Task 2).
pub fn leave_payload(tab: u32) -> serde_json::Value {
    serde_json::json!({ "tab": tab })
}

/// What the hover shows for a link. Every kind answers its address
/// today — the tooltip's job at this commit is to say what a click
/// will act on, never the label dressed up as one. path-links and
/// dropterm-scheme add their own wording later.
pub fn tooltip(hit: &LinkHit) -> String {
    hit.url.clone()
}

/// What the core rules do with a link (clickable-text spec, link-open):
/// the Rust floor under the plugin chain, the same four branches the
/// embedded `core-links` plugin answers with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultAction {
    /// The images panel's open path — the system's opener, detached —
    /// and the hide once it lands.
    Open(String),
    /// A palette row by id: the name the address carries, and the
    /// arguments (none until dropterm-scheme parses them).
    RunRow {
        name: String,
        args: Vec<(String, String)>,
    },
    /// One short line in the chips band.
    Verdict(String),
}

/// The verdict for a `dropterm://` address no branch knows: another
/// namespace whose owner never answers, or a malformed one.
pub const NO_PLUGIN_HANDLES_THIS_LINK: &str = "No plugin handles this link";

/// The verdict for a `file://` address naming another machine.
pub const THAT_FILE_IS_ON_ANOTHER_MACHINE: &str = "That file is on another machine";

/// The verdict when the system's opener refuses an address.
pub const NOTHING_OPENS_THIS_KIND: &str = "Nothing on this system opens this kind of link";

/// The host's own namespace: the address prefix that names a palette row.
const OWN_ACTION: &str = "dropterm://dropterm.";

/// The core rules, pure, a function of the address alone (whatever the
/// hit's kind): an action of the host's own namespace runs its palette
/// row, the name cut at `?`; any other `dropterm://` address — another
/// namespace, a malformed one — is refused, so the scheme never reaches
/// the system's opener from here; a `file://` address whose host is
/// neither empty nor `localhost` names another machine and is refused;
/// anything else opens as it stands.
pub fn default_rule(hit: &LinkHit) -> DefaultAction {
    let url = &hit.url;
    if let Some(rest) = url.strip_prefix(OWN_ACTION) {
        let name = rest.split('?').next().unwrap_or_default();
        return DefaultAction::RunRow {
            name: name.to_owned(),
            args: Vec::new(),
        };
    }
    if url.starts_with("dropterm://") {
        return DefaultAction::Verdict(NO_PLUGIN_HANDLES_THIS_LINK.to_owned());
    }
    if let Some(after_scheme) = url.strip_prefix("file://") {
        let host = after_scheme.split('/').next().unwrap_or_default();
        if !host.is_empty() && host != "localhost" {
            return DefaultAction::Verdict(THAT_FILE_IS_ON_ANOTHER_MACHINE.to_owned());
        }
    }
    DefaultAction::Open(url.clone())
}

/// The verdict for a palette row id no row carries — `run`'s and the
/// core rules' `RunRow` end at the same seat.
pub fn no_action_named(name: &str) -> String {
    format!("There is no action named {name}")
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

    // --- the payloads (link-hooks Task 2) ---

    /// The keys a payload object carries, as a sorted set.
    fn keys_of(payload: &serde_json::Value) -> Vec<&str> {
        let mut keys: Vec<&str> = payload
            .as_object()
            .expect("a payload is a JSON object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn an_open_payload_carries_exactly_the_contract_keys() {
        // The shared shape, all eight keys, one value each: the ask's
        // `payload` is what Lua sees, and nothing else rides it.
        let ask = LinkAsk {
            hit: LinkHit {
                kind: LinkKind::Path,
                url: "/home/n/notes.txt".to_string(),
                text: "~/notes.txt:12".to_string(),
                path: Some(std::path::PathBuf::from("/home/n/notes.txt")),
                line: Some(12),
                col: Some(4),
            },
            via: LinkVia::Click,
        };
        let payload = ask.payload(7);
        assert_eq!(
            keys_of(&payload),
            ["col", "kind", "line", "path", "tab", "text", "url", "via"]
        );
        assert_eq!(payload["tab"], 7);
        assert_eq!(payload["url"], "/home/n/notes.txt");
        assert_eq!(payload["text"], "~/notes.txt:12");
        assert_eq!(payload["kind"], "path");
        assert_eq!(payload["path"], "/home/n/notes.txt");
        assert_eq!(payload["line"], 12);
        assert_eq!(payload["col"], 4);
        assert_eq!(payload["via"], "click");
    }

    #[test]
    fn a_hover_payload_leaves_out_via() {
        // Hover has one origin, so its payload carries no via key at
        // all — the spec's open question 1.
        let hit = tagged_hit("https://example.org", "click me");
        let payload = hit.payload(3, None);
        assert!(payload.get("via").is_none(), "{payload}");
        assert_eq!(keys_of(&payload), ["kind", "tab", "text", "url"]);
        assert_eq!(payload["tab"], 3);
        assert_eq!(payload["kind"], "tagged");
    }

    #[test]
    fn an_absent_path_or_position_is_an_absent_key_never_null() {
        // A tagged hit carries no path fields at all; a path hit whose
        // text named no position carries the file and neither number.
        // Absent is absent — Lua never sees a null.
        let tagged = tagged_hit("https://example.org", "click me");
        let payload = tagged.payload(1, Some(LinkVia::Menu));
        assert!(payload.get("path").is_none(), "{payload}");
        assert!(payload.get("line").is_none(), "{payload}");
        assert!(payload.get("col").is_none(), "{payload}");

        let bare_path = LinkHit {
            kind: LinkKind::Path,
            url: "/tmp/notes.txt".to_string(),
            text: "/tmp/notes.txt".to_string(),
            path: Some(std::path::PathBuf::from("/tmp/notes.txt")),
            line: None,
            col: None,
        };
        let payload = bare_path.payload(1, None);
        assert_eq!(payload["path"], "/tmp/notes.txt");
        assert!(payload.get("line").is_none(), "{payload}");
        assert!(payload.get("col").is_none(), "{payload}");
    }

    #[test]
    fn a_leave_payload_is_the_tab_alone() {
        // The pointer leaving the last link: one key, one value.
        let payload = leave_payload(9);
        assert_eq!(keys_of(&payload), ["tab"]);
        assert_eq!(payload["tab"], 9);
    }

    #[test]
    fn the_wire_names_are_the_contracts() {
        // The wire vocabulary every payload speaks: three kinds, four
        // vias. Renaming one of these is a contract change.
        assert_eq!(LinkKind::Tagged.wire_name(), "tagged");
        assert_eq!(LinkKind::Spotted.wire_name(), "spotted");
        assert_eq!(LinkKind::Path.wire_name(), "path");
        assert_eq!(LinkVia::Click.wire_name(), "click");
        assert_eq!(LinkVia::Menu.wire_name(), "menu");
        assert_eq!(LinkVia::Picker.wire_name(), "picker");
        assert_eq!(LinkVia::Outside.wire_name(), "outside");
    }
}

/// The core rules' pins (link-open Task 3), one module: the chunk's
/// `just test default_rule` reaches these and the parity pin in
/// `lua_host`, whose name carries the filter the same way.
#[cfg(test)]
mod default_rule {
    use super::*;

    fn hit(kind: LinkKind, url: &str) -> LinkHit {
        LinkHit {
            kind,
            url: url.to_string(),
            text: url.to_string(),
            path: None,
            line: None,
            col: None,
        }
    }

    #[test]
    fn a_dropterm_action_runs_its_palette_row() {
        // The name is the text after the host's own namespace, cut at
        // the arguments; none ride at this commit.
        for (url, name) in [
            ("dropterm://dropterm.quit", "quit"),
            ("dropterm://dropterm.tabs.move?index=2", "tabs.move"),
        ] {
            assert_eq!(
                default_rule(&hit(LinkKind::Tagged, url)),
                DefaultAction::RunRow {
                    name: name.to_owned(),
                    args: Vec::new(),
                },
                "{url}"
            );
        }
    }

    #[test]
    fn a_foreign_dropterm_namespace_is_refused_with_the_verdict() {
        for url in ["dropterm://other.greet", "dropterm://other.greet?x=1"] {
            assert_eq!(
                default_rule(&hit(LinkKind::Spotted, url)),
                DefaultAction::Verdict(NO_PLUGIN_HANDLES_THIS_LINK.to_owned()),
                "{url}"
            );
        }
    }

    #[test]
    fn a_malformed_dropterm_address_is_refused_with_the_verdict() {
        // No namespace, no dot after it, the own namespace with no
        // action: the scheme alone never reaches the system's opener.
        for url in ["dropterm://", "dropterm://quit", "dropterm://dropterm"] {
            assert_eq!(
                default_rule(&hit(LinkKind::Tagged, url)),
                DefaultAction::Verdict(NO_PLUGIN_HANDLES_THIS_LINK.to_owned()),
                "{url}"
            );
        }
    }

    #[test]
    fn a_file_address_on_another_machine_is_refused_with_the_verdict() {
        for url in [
            "file://bigbox/share/report.pdf",
            "file://otherhost/etc/passwd",
        ] {
            assert_eq!(
                default_rule(&hit(LinkKind::Spotted, url)),
                DefaultAction::Verdict(THAT_FILE_IS_ON_ANOTHER_MACHINE.to_owned()),
                "{url}"
            );
        }
    }

    #[test]
    fn a_local_file_address_opens() {
        // An empty host and `localhost` are this machine.
        for url in [
            "file:///home/me/notes.txt",
            "file://localhost/tmp/report.pdf",
        ] {
            assert_eq!(
                default_rule(&hit(LinkKind::Spotted, url)),
                DefaultAction::Open(url.to_owned()),
                "{url}"
            );
        }
    }

    #[test]
    fn a_web_address_opens() {
        for url in [
            "https://example.org/page",
            "http://example.org",
            "mailto:me@example.org",
        ] {
            assert_eq!(
                default_rule(&hit(LinkKind::Tagged, url)),
                DefaultAction::Open(url.to_owned()),
                "{url}"
            );
        }
    }

    #[test]
    fn a_path_opens_with_the_system_opener() {
        // Whatever the hit's kind and its other fields: a path's
        // address opens as it stands.
        let mut path = hit(LinkKind::Path, "/home/me/notes.txt");
        path.text = "notes.txt".to_owned();
        path.path = Some(std::path::PathBuf::from("/home/me/notes.txt"));
        path.line = Some(12);
        path.col = Some(4);
        assert_eq!(
            default_rule(&path),
            DefaultAction::Open("/home/me/notes.txt".to_owned())
        );
    }

    #[test]
    fn each_verdict_is_the_one_constant() {
        // The three texts the docs quote, each spelled once.
        assert_eq!(NO_PLUGIN_HANDLES_THIS_LINK, "No plugin handles this link");
        assert_eq!(
            THAT_FILE_IS_ON_ANOTHER_MACHINE,
            "That file is on another machine"
        );
        assert_eq!(
            NOTHING_OPENS_THIS_KIND,
            "Nothing on this system opens this kind of link"
        );
        // And the unknown row's verdict is a function of its name.
        assert_eq!(
            no_action_named("no-such-row"),
            "There is no action named no-such-row"
        );
        assert_eq!(no_action_named(""), "There is no action named ");
    }
}
