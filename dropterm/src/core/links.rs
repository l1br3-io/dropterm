// SPDX-License-Identifier: GPL-3.0-only

//! The shared link types — the one vocabulary every link module
//! builds against (clickable-terminal-text spec). The engine answers
//! the hit test, the view tracks the hover, and the later modules
//! (hooks, open, rules, paths, the `dropterm://` scheme) all speak in
//! these names. This module admits no toolkit dependency, like the
//! rest of `core`.

use std::ops::Range;
use std::path::{Path, PathBuf};

use alacritty_terminal::term::search::RegexSearch;

use crate::core::config::LinkRule;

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

/// The start of a `dropterm.` link's tooltip; the action's decoded
/// name follows it.
const ACTION_TOOLTIP: &str = "DropTerm action: ";

/// What the hover shows for a link: its address, the better to say what
/// a click will act on, never the label dressed up as one. A path
/// answers the resolved path, with its position when the text carried
/// one (path-links spec, criterion 8). A `dropterm.` link names the
/// action the parser reads in it, by its decoded name, and when the
/// link carries a query the full address as written follows on a
/// second line (dropterm-scheme). Any other `dropterm://` address,
/// another namespace or a malformed one, stands as written, as every
/// other link's does.
pub fn tooltip(hit: &LinkHit) -> String {
    match hit.kind {
        LinkKind::Path => match (hit.line, hit.col) {
            (Some(line), Some(col)) => format!("{}:{line}:{col}", hit.url),
            (Some(line), None) => format!("{}:{line}", hit.url),
            _ => hit.url.clone(),
        },
        LinkKind::Tagged | LinkKind::Spotted => match parse_action(&hit.url) {
            Ok(ActionLink::Dropterm { name, args }) if args.is_empty() => {
                format!("{ACTION_TOOLTIP}{name}")
            }
            Ok(ActionLink::Dropterm { name, .. }) => {
                format!("{ACTION_TOOLTIP}{name}\n{}", hit.url)
            }
            _ => hit.url.clone(),
        },
    }
}

/// What the core rules do with a link (clickable-text spec, link-open):
/// the Rust floor under the plugin chain, the same four branches the
/// embedded `core-links` plugin answers with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultAction {
    /// The images panel's open path — the system's opener, detached —
    /// and the hide once it lands.
    Open(String),
    /// A palette row by id: the name the `dropterm://` address
    /// carries and the query's arguments, both decoded
    /// (dropterm-scheme).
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

/// The verdict for a `dropterm://` link run that carries arguments
/// against a palette row that takes none: a script row that did not
/// opt in (`link_args`), or a row of any other kind (dropterm-scheme).
pub const THIS_ACTION_TAKES_NO_ARGUMENTS: &str = "This action takes no arguments";

/// The start of the verdict for a palette row id no row carries, the
/// decoded name after it: `run_palette_row`'s and the core rules'
/// `RunRow` end at the same seat.
pub const NO_ACTION_NAMED: &str = "There is no action named ";

/// The file scheme, the one other address the floor reads past: its
/// host says whether the file stands on this machine.
const FILE_SCHEME: &str = "file://";

/// Whether `url` carries `scheme`, the scheme's own letters in any
/// ASCII case: a scheme reads the same to the desktop in any case, so
/// the two the floor decides by are matched that way. Nothing past the
/// scheme changes by it: the grammar stays lowercase only
/// ([`parse_action`] reads its prefix byte for byte).
fn has_scheme(url: &str, scheme: &str) -> bool {
    url.get(..scheme.len())
        .is_some_and(|head| head.as_bytes().eq_ignore_ascii_case(scheme.as_bytes()))
}

/// The core rules, pure, a function of the address alone (whatever the
/// hit's kind): an action of the host's own namespace runs its palette
/// row, taken apart by [`parse_action`], the decoded name and the
/// query's arguments riding the run; any other `dropterm://` address -
/// another namespace, a malformed one, a query past the caps, the
/// scheme written in another case - is refused, so the scheme never
/// reaches the system's opener from here; a `file://` address, its
/// scheme in any case, whose host is neither empty nor `localhost`
/// names another machine and is refused; anything else opens as it
/// stands.
pub fn default_rule(hit: &LinkHit) -> DefaultAction {
    let url = &hit.url;
    if has_scheme(url, ACTION_PREFIX) {
        // The parser reads its prefix in lowercase alone, so an
        // address in another case is malformed on its road: the
        // verdict, never an open.
        return match parse_action(url) {
            Ok(ActionLink::Dropterm { name, args }) => DefaultAction::RunRow { name, args },
            _ => DefaultAction::Verdict(NO_PLUGIN_HANDLES_THIS_LINK.to_owned()),
        };
    }
    if has_scheme(url, FILE_SCHEME) {
        let after_scheme = &url[FILE_SCHEME.len()..];
        let host = after_scheme.split('/').next().unwrap_or_default();
        if !host.is_empty() && host != "localhost" {
            return DefaultAction::Verdict(THAT_FILE_IS_ON_ANOTHER_MACHINE.to_owned());
        }
    }
    DefaultAction::Open(url.clone())
}

/// The verdict for a palette row id no row carries: the one constant
/// and the name.
pub fn no_action_named(name: &str) -> String {
    format!("{NO_ACTION_NAMED}{name}")
}

/// One spotted link the engine's scan found: the on-screen range it
/// covers and the address the link opens. The built-in pattern's match
/// opens its own text; a configured rule's match opens its template
/// filled from the match's groups (link-rules spec), so the two differ
/// there, and the on-screen text is read from the range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkMatch {
    pub range: alacritty_terminal::term::search::Match,
    pub address: String,
}

/// One link rule compiled for the engine's scan (link-rules spec): the
/// rule's name and template as the config wrote them, and one pattern
/// compiled twice, because the two compilers answer different
/// questions. The grid scanner (`RegexSearch`, the carried alacritty's,
/// the built-in pattern's own machinery) walks the cells and answers
/// spans only; the capture matcher runs on a span's text and answers
/// the groups the template fills.
#[derive(Clone, Debug)]
pub struct CompiledRule {
    /// The rule's name, as the config wrote it.
    pub name: String,
    /// The rule's address template, as the config wrote it.
    pub template: String,
    /// The pattern walking the grid's cells.
    scanner: RegexSearch,
    /// The pattern run on one matched text.
    captures: regex::Regex,
}

impl CompiledRule {
    /// Compile one rule, or return the warn line that says why it is
    /// skipped. A rule with no name is named by its pattern in that
    /// line.
    fn compile(rule: &LinkRule) -> Result<Self, String> {
        let named = if rule.name.is_empty() {
            &rule.pattern
        } else {
            &rule.name
        };
        let skip = |why: String| format!("link rule '{named}' is skipped: {why}");
        if rule.name.is_empty() {
            return Err(skip("its name is empty".to_owned()));
        }
        if rule.pattern.is_empty() {
            return Err(skip("its pattern is empty".to_owned()));
        }
        if rule.template.is_empty() {
            return Err(skip("its template is empty".to_owned()));
        }
        // Both compilers read case as `RegexSearch::new` does: a
        // pattern with no uppercase letter matches without regard to
        // it, so a span the scanner finds always matches for the
        // captures too.
        let case_insensitive = !rule.pattern.chars().any(char::is_uppercase);
        let captures = regex::RegexBuilder::new(&rule.pattern)
            .case_insensitive(case_insensitive)
            .build()
            .map_err(|err| {
                skip(format!(
                    "its pattern does not compile: {}",
                    last_line(&err.to_string())
                ))
            })?;
        let scanner = RegexSearch::new(&rule.pattern).map_err(|err| {
            skip(format!(
                "its pattern does not compile: {}",
                last_line(&err.to_string())
            ))
        })?;
        Ok(Self {
            name: rule.name.clone(),
            template: rule.template.clone(),
            scanner,
            captures,
        })
    }

    /// The grid scanner: what walks the cells for the rule's pattern.
    pub fn scanner(&mut self) -> &mut RegexSearch {
        &mut self.scanner
    }

    /// The address a matched text links to: the template, filled from
    /// the text's match. `None` when the capture matcher finds no match
    /// in the text, the two compilers having disagreed; the caller then
    /// drops the span.
    pub fn address(&self, text: &str) -> Option<String> {
        let captures = self.captures.captures(text)?;
        Some(fill_template(&self.template, &captures))
    }
}

/// Compile the config's rules (link-rules spec): the ones that compile,
/// in config order, and one warn line for each that does not. Pure:
/// the caller logs the lines and keeps the rules, and a config with
/// three bad rules still loads the fourth.
pub fn compile_rules(rules: &[LinkRule]) -> (Vec<CompiledRule>, Vec<String>) {
    let mut compiled = Vec::with_capacity(rules.len());
    let mut warnings = Vec::new();
    for rule in rules {
        match CompiledRule::compile(rule) {
            Ok(rule) => compiled.push(rule),
            Err(line) => warnings.push(line),
        }
    }
    (compiled, warnings)
}

/// Order one scan's entries so that the first-containing lookup answers
/// the winner wherever two overlap (link-rules spec, criterion 4): the
/// longer match stands ahead of the shorter one it meets, and at equal
/// length the built-in pattern's entry ahead of a rule's, a rule's
/// ahead of a later rule's. `0` is the built-in pattern's group and `1`
/// on the rules', in config order; a match the grid folded across rows
/// is measured in the grid's `columns`. With no rule's entry the list
/// is returned as it came: the built-in scan's own entries never
/// overlap one another, so there is nothing to choose.
pub fn resolve_overlaps(entries: Vec<(usize, LinkMatch)>, columns: usize) -> Vec<LinkMatch> {
    if entries.iter().all(|(group, _)| *group == 0) {
        return entries.into_iter().map(|(_, entry)| entry).collect();
    }
    let mut ranked: Vec<_> = entries
        .into_iter()
        .map(|(group, entry)| (range_cells(&entry.range, columns), group, entry))
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    ranked.into_iter().map(|(_, _, entry)| entry).collect()
}

/// How many cells a match covers: its column span on one row, and
/// across rows the whole rows between, the rest of its first and the
/// start of its last.
fn range_cells(range: &alacritty_terminal::term::search::Match, columns: usize) -> usize {
    let start = range.start();
    let end = range.end();
    #[expect(
        clippy::cast_sign_loss,
        reason = "a match's lines are counted from its own first, so the difference never goes below zero"
    )]
    let rows_between = (end.line.0 - start.line.0) as usize;
    rows_between * columns + end.column.0 - start.column.0 + 1
}

/// An engine's complaint as one line: its last line, which carries the
/// reason, the lines above it showing the pattern with a caret under
/// the offending character. The `error: ` the syntax reasons wear is
/// dropped, since the line already says "does not compile".
fn last_line(message: &str) -> String {
    let trimmed = message.trim();
    trimmed
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or(trimmed)
        .trim_start_matches("error: ")
        .to_owned()
}

/// Fill one template from one match: `$0` is the whole match, `$1` to
/// `$9` its capture groups (one that took no part, or that the pattern
/// never had, is the empty string), `$$` a literal `$`, and `$10` group
/// 1 followed by a `0`. A `$` before neither a digit nor another `$`
/// is the character it is, at the template's end included.
fn fill_template(template: &str, captures: &regex::Captures<'_>) -> String {
    let mut filled = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(dollar) = rest.find('$') {
        filled.push_str(&rest[..dollar]);
        rest = &rest[dollar + '$'.len_utf8()..];
        match rest.chars().next() {
            Some('$') => {
                filled.push('$');
                rest = &rest['$'.len_utf8()..];
            }
            Some(digit @ '0'..='9') => {
                let group = digit
                    .to_digit(10)
                    .expect("a character between '0' and '9' is a decimal digit");
                filled.push_str(captures.get(group as usize).map_or("", |m| m.as_str()));
                rest = &rest[digit.len_utf8()..];
            }
            _ => {
                filled.push('$');
            }
        }
    }
    filled.push_str(rest);
    filled
}

// --- file paths (path-links spec) ---

/// One run of a row's text shaped like a file path (path-links spec,
/// criterion 1): the path as written, the sentence's punctuation off,
/// and the position the text carried after it. Whether the file exists
/// is not asked here; that is the engine's worker's question, asked off
/// the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathCandidate {
    /// The path as written on screen.
    pub path: String,
    /// The line the text carried after the path, when it carried one.
    pub line: Option<u32>,
    /// The column the text carried after the line, when it carried one.
    pub col: Option<u32>,
    /// Where in the row's text the link stands, in bytes: the path and
    /// its position, never the punctuation after them.
    pub span: Range<usize>,
}

/// The URL schemes the built-in scan knows: the thirteen words its
/// pattern opens a link with (`url_regex_search`, the engine's). A run
/// that opens with one of them and a colon is the scan's, never a path
/// candidate's.
const URL_SCHEMES: [&str; 13] = [
    "ipfs", "ipns", "magnet", "mailto", "gemini", "gopher", "https", "http", "news", "file", "git",
    "ssh", "ftp",
];

/// The punctuation a sentence puts after a path, which is no part of it.
const TRAILING_PUNCTUATION: [char; 4] = [':', '.', ',', ';'];

impl PathCandidate {
    /// The link a candidate becomes once the engine's worker confirmed
    /// the file where it stands (criterion 5): the kind `Path`, `url`
    /// and `path` the absolute path, the text as it stood on screen, and
    /// the position when the text carried one.
    pub fn to_hit(&self, resolved: &Path, text: &str) -> LinkHit {
        LinkHit {
            kind: LinkKind::Path,
            url: resolved.display().to_string(),
            text: text.to_owned(),
            path: Some(resolved.to_path_buf()),
            line: self.line,
            col: self.col,
        }
    }
}

/// Every path candidate in one row's text (path-links spec, criterion
/// 1): each run of non-blank characters that carries a slash, a run
/// being ended by whitespace, by `<`, `>`, `"`, a backtick or a control
/// character. The sentence's trailing `:`, `.`, `,` and `;` stay off, a
/// `:` followed by digits being the position instead; a run carrying
/// `://`, or opening with a URL scheme and a colon, is no candidate; and
/// a run without a slash is none either. Whether anything exists is not
/// asked here.
pub fn path_candidates(row: &str) -> Vec<PathCandidate> {
    let mut candidates = Vec::new();
    let mut run_start = 0;
    for (at, c) in row.char_indices() {
        if c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '`') {
            if let Some(candidate) = candidate_in(&row[run_start..at], run_start) {
                candidates.push(candidate);
            }
            run_start = at + c.len_utf8();
        }
    }
    if let Some(candidate) = candidate_in(&row[run_start..], run_start) {
        candidates.push(candidate);
    }
    candidates
}

/// The candidate one run holds, `at` bytes into the row: `None` for the
/// built-in scan's token, for a run without a slash, and for one the
/// punctuation leaves empty.
fn candidate_in(run: &str, at: usize) -> Option<PathCandidate> {
    if is_url_token(run) {
        return None;
    }
    let token = run.trim_end_matches(TRAILING_PUNCTUATION);
    let (path, line, col) = split_position(token);
    if !path.contains('/') {
        return None;
    }
    // The link covers the path, and the position when there is one:
    // never the punctuation after them.
    let covered = if line.is_some() {
        token.len()
    } else {
        path.len()
    };
    Some(PathCandidate {
        path: path.to_owned(),
        line,
        col,
        span: at..at + covered,
    })
}

/// Whether a run is the built-in scan's token (criterion 6): it carries
/// `://`, or opens with a URL scheme and a colon.
fn is_url_token(run: &str) -> bool {
    run.contains("://")
        || URL_SCHEMES.iter().any(|scheme| {
            run.strip_prefix(scheme)
                .is_some_and(|rest| rest.starts_with(':'))
        })
}

/// The position suffix of a path token, and the token without it:
/// `src/main.rs:42:7` is the path and both numbers, `10:30` is no
/// suffix at all, and a lone trailing `:` belongs to the sentence.
///
/// The suffix opens at the first colon after the token's last slash:
/// the digits after it are the line, the digits after a second colon the
/// column. A colon followed by anything else is dropped with whatever
/// follows it, since `a/b:12x` names the path `a/b`. A token with no
/// slash is no path token, and comes back whole.
pub fn split_position(token: &str) -> (&str, Option<u32>, Option<u32>) {
    let Some(slash) = token.rfind('/') else {
        return (token, None, None);
    };
    let Some(colon) = token[slash + 1..].find(':') else {
        return (token, None, None);
    };
    let (path, after) = token.split_at(slash + 1 + colon);
    let after = &after[1..];
    let position = match after.split_once(':') {
        Some((line, col)) => match (line.parse::<u32>(), col.parse::<u32>()) {
            (Ok(line), Ok(col)) => Some((Some(line), Some(col))),
            _ => None,
        },
        None => after.parse::<u32>().ok().map(|line| (Some(line), None)),
    };
    let (line, col) = position.unwrap_or((None, None));
    (path, line, col)
}

/// Where a candidate's path stands on this machine (path-links spec,
/// criterion 2): `~/` from the home, an absolute path as written, and
/// `./`, `../` or a bare name joined onto the tab's folder. The join is
/// lexical: a `..` is left for the disk to answer. `None` when the
/// form's base is missing, `~/` with no home and a relative path with no
/// folder. Nothing is read from disk here.
pub fn resolve(path: &str, home: Option<&str>, folder: Option<&Path>) -> Option<PathBuf> {
    let path = if let Some(rest) = path.strip_prefix("~/") {
        let home = home?.trim_end_matches('/');
        PathBuf::from(format!("{home}/{rest}"))
    } else {
        Path::new(path.strip_prefix("./").unwrap_or(path)).to_path_buf()
    };
    if path.is_absolute() {
        Some(path)
    } else {
        folder.map(|folder| folder.join(path))
    }
}

// --- DropTerm's own link scheme (dropterm-scheme spec) ---

/// The prefix of `DropTerm`'s own link scheme, matched lowercase only.
/// The launch reads it too, to tell the links another program sent
/// from the other words beside them. The floor reads the scheme's own
/// letters in any case ([`has_scheme`]), so an address written in
/// another case is refused, never opened.
pub const ACTION_PREFIX: &str = "dropterm://";

/// The one namespace `DropTerm` looks inside: its own.
const OWN_NAMESPACE: &str = "dropterm";

/// A `dropterm://` link taken apart (dropterm-scheme spec, criterion 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionLink {
    /// The `dropterm` namespace, the one `DropTerm` looks inside: a
    /// palette row's name and an optional query's arguments.
    Dropterm {
        /// The palette row's id, decoded.
        name: String,
        /// The query's keys and values, decoded, in the link's order. A
        /// key that comes again keeps its seat and takes the later value.
        args: Vec<(String, String)>,
    },
    /// Any other namespace, a plugin's or an outside tool's, which
    /// `DropTerm` reads no further than its name.
    Foreign {
        /// The namespace: the slug before the first dot.
        namespace: String,
        /// The rest, as written.
        rest: String,
    },
}

/// Why a `dropterm://` address is not a link `DropTerm` will act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionError {
    /// Not `dropterm://<slug>.<rest>`, a name that decodes to nothing,
    /// or a query that is not `key=value` pairs.
    Malformed,
    /// A percent escape that is not two hex digits, or a decode that
    /// is not UTF-8 whole.
    BadEscape,
    /// A query past the caps.
    OverCap,
}

/// The most arguments a link may carry (default 21).
pub const MAX_LINK_ARGS: usize = 16;

/// The most bytes one argument's decoded value may hold (default 21).
pub const MAX_LINK_ARG_BYTES: usize = 256;

/// Take `dropterm://<namespace>.<rest>` apart. The namespace ends at the
/// first dot, so it never holds one and the rest may hold any
/// number. Only the `dropterm` namespace is looked inside: its rest
/// is a palette row id and an optional query.
pub fn parse_action(url: &str) -> Result<ActionLink, ActionError> {
    let after = url
        .strip_prefix(ACTION_PREFIX)
        .ok_or(ActionError::Malformed)?;
    let (namespace, rest) = after.split_once('.').ok_or(ActionError::Malformed)?;
    if namespace.is_empty() || !is_slug(namespace) || rest.is_empty() {
        return Err(ActionError::Malformed);
    }
    if namespace != OWN_NAMESPACE {
        return Ok(ActionLink::Foreign {
            namespace: namespace.to_owned(),
            rest: rest.to_owned(),
        });
    }
    let (name, query) = rest
        .split_once('?')
        .map_or((rest, None), |(name, query)| (name, Some(query)));
    let name = percent_decode(name)?;
    if name.is_empty() {
        return Err(ActionError::Malformed);
    }
    Ok(ActionLink::Dropterm {
        name,
        args: query.map(parse_query).transpose()?.unwrap_or_default(),
    })
}

/// Whether a namespace is a slug: lowercase ASCII letters, digits and
/// hyphens, at least one of them. The config's `outside_link_namespaces`
/// entries are held to the same rule at load.
pub(crate) fn is_slug(namespace: &str) -> bool {
    !namespace.is_empty()
        && namespace
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// The query of a `dropterm.` link, `key=value&key2=value2`, into the
/// row's arguments: each side decoded, a `+` a plus. A part without an
/// `=` and an empty key are malformed (a `?` with nothing after it is
/// such a part); a query past the caps is over them; a key that comes
/// again keeps its seat and takes the later value.
fn parse_query(query: &str) -> Result<Vec<(String, String)>, ActionError> {
    let mut args: Vec<(String, String)> = Vec::new();
    for part in query.split('&') {
        let (key, value) = part.split_once('=').ok_or(ActionError::Malformed)?;
        let key = percent_decode(key)?;
        if key.is_empty() {
            return Err(ActionError::Malformed);
        }
        let value = percent_decode(value)?;
        if value.len() > MAX_LINK_ARG_BYTES {
            return Err(ActionError::OverCap);
        }
        if let Some(seat) = args.iter_mut().find(|(seen, _)| *seen == key) {
            seat.1 = value;
            continue;
        }
        if args.len() >= MAX_LINK_ARGS {
            return Err(ActionError::OverCap);
        }
        args.push((key, value));
    }
    Ok(args)
}

/// Percent-decode a link's part (`Solarized%20(dark)` becomes `Solarized
/// (dark)`): an escape is exactly two hex digits, a decode that is not
/// UTF-8 rejects whole, and `+` is a plus, never a space (default 21).
fn percent_decode(input: &str) -> Result<String, ActionError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'%' {
            out.push(bytes[at]);
            at += 1;
            continue;
        }
        let Some(hex) = input.get(at + 1..at + 3) else {
            return Err(ActionError::BadEscape);
        };
        // Both digits are checked first: `from_str_radix` would take a
        // leading `+` for a sign.
        if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ActionError::BadEscape);
        }
        out.push(u8::from_str_radix(hex, 16).map_err(|_| ActionError::BadEscape)?);
        at += 3;
    }
    String::from_utf8(out).map_err(|_| ActionError::BadEscape)
}

// --- An address on one printed line ---

/// The most characters of an address one printed line carries
/// ([`printable`]): a line names the link, it does not copy it.
pub const PRINTED_LINK_CHARS: usize = 256;

/// An address as one printed line carries it. Every `dropterm:` line
/// that names a link, dropped, refused or outside, quotes it through
/// here: the address comes off the screen or off another program's
/// command line, so a control character in it is escaped (a newline
/// would forge a line of the app's own, an escape would reach the
/// terminal the app was launched from), and it is cut at
/// [`PRINTED_LINK_CHARS`] characters, the cut marked. An address with
/// neither is given back as it stands.
pub fn printable(url: &str) -> String {
    let mut out = String::with_capacity(url.len().min(PRINTED_LINK_CHARS * 4));
    let mut chars = url.chars();
    for c in chars.by_ref().take(PRINTED_LINK_CHARS) {
        if c.is_control() {
            out.extend(c.escape_debug());
        } else {
            out.push(c);
        }
    }
    if chars.next().is_some() {
        out.push_str("...");
    }
    out
}

// --- The outside gate (scheme-registration spec) ---

/// The verdict for a link another program sent whose namespace is not
/// on the user's list (scheme-registration spec): the one sentence,
/// with the namespace's slot in its middle, which
/// [`outside_link_not_allowed`] fills.
pub const OUTSIDE_LINK_NOT_ALLOWED: &str = "Outside links from '<namespace>' are not allowed";

/// The verdict for an outside link the gate refused: the one constant
/// with the namespace in its slot. The replacement is not read again,
/// so a namespace carrying the slot's own words is filled once.
pub fn outside_link_not_allowed(namespace: &str) -> String {
    OUTSIDE_LINK_NOT_ALLOWED.replace("<namespace>", namespace)
}

/// Decide one link that came from another program. Outside the
/// terminal there is no Ctrl+click and no hover, so the list stands
/// in for them: a namespace the user did not name does not run
/// (scheme-registration spec, criterion 4). The address is taken
/// apart by [`parse_action`] alone, and the namespace read there is
/// the one looked up; `dropterm` is on the list or off it like any
/// other, so palette actions pass from outside only when the user
/// listed it. An accepted link is the hit the chain opens: the
/// address as sent in both its fields, the tagged kind (the source
/// gave the address whole, as an OSC 8 mark does, and `via` says it
/// came from outside) and no path fields. A refused link is the one
/// verdict, naming the namespace; an address the parser refuses gets
/// the same verdict and is never a hit. Pure: no config, no shell,
/// no I/O, so the two doors share it.
pub fn outside_link(url: &str, allowed: &[String]) -> Result<LinkHit, String> {
    let parsed = parse_action(url);
    let namespace = match &parsed {
        Ok(ActionLink::Dropterm { .. }) => OWN_NAMESPACE,
        Ok(ActionLink::Foreign { namespace, .. }) => namespace.as_str(),
        Err(_) => {
            return Err(outside_link_not_allowed(&printable(refused_namespace(url))));
        }
    };
    if !allowed.iter().any(|listed| listed == namespace) {
        return Err(outside_link_not_allowed(namespace));
    }
    Ok(LinkHit {
        kind: LinkKind::Tagged,
        url: url.to_owned(),
        text: url.to_owned(),
        path: None,
        line: None,
        col: None,
    })
}

/// The verdict's slot for an address the parser refused: the slug that
/// leads the address, when a dot ends it, and the whole address as
/// written when it does not (one that has no dot, whose leading name
/// is no slug, or that is no `dropterm://` address at all). The
/// refusal's road alone: nothing is decided here, the parser has
/// already refused, and the verdict is given the address as one
/// printed line carries it ([`printable`]).
fn refused_namespace(url: &str) -> &str {
    let Some((lead, _)) = url
        .strip_prefix(ACTION_PREFIX)
        .and_then(|after| after.split_once('.'))
    else {
        return url;
    };
    if is_slug(lead) { lead } else { url }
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
/// `just test default_rule` reaches these and the parity pins in
/// `lua_host`, whose module names carry the filter the same way.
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
        // The name is the text after the host's own namespace; the
        // query's one pair rides along beside it.
        for (url, name, args) in [
            ("dropterm://dropterm.quit", "quit", vec![]),
            (
                "dropterm://dropterm.tabs.move?index=2",
                "tabs.move",
                vec![("index", "2")],
            ),
        ] {
            assert_eq!(
                default_rule(&hit(LinkKind::Tagged, url)),
                DefaultAction::RunRow {
                    name: name.to_owned(),
                    args: args
                        .into_iter()
                        .map(|(key, value)| (key.to_owned(), value.to_owned()))
                        .collect(),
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
    fn default_rule_runs_a_dropterm_action_through_the_parser() {
        // The name and the query both decode, and the query's pairs
        // ride the row run in the link's order. The hit's kind and
        // the row's own kind are nothing to the rule: a registry row
        // handed a query is still the run action, the row runner's
        // refusal being Task 5's.
        let cases = [
            ("dropterm://dropterm.quit", "quit", vec![]),
            (
                "dropterm://dropterm.toggle_tab_strip",
                "toggle_tab_strip",
                vec![],
            ),
            (
                "dropterm://dropterm.Solarized%20(dark)?colour=blue&zone=eu",
                "Solarized (dark)",
                vec![("colour", "blue"), ("zone", "eu")],
            ),
            (
                "dropterm://dropterm.toggle_status_bar?env=prod",
                "toggle_status_bar",
                vec![("env", "prod")],
            ),
        ];
        for (url, name, args) in cases {
            let args: Vec<(String, String)> = args
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
            assert_eq!(
                default_rule(&hit(LinkKind::Tagged, url)),
                DefaultAction::RunRow {
                    name: name.to_owned(),
                    args
                },
                "{url}"
            );
        }
    }

    #[test]
    fn default_rule_refuses_a_foreign_namespace_with_the_verdict() {
        // Looking inside no namespace but `dropterm`: a foreign rest
        // is never taken apart, whatever it holds.
        for url in [
            "dropterm://agent.review",
            "dropterm://agent.review?env=prod",
            "dropterm://agent.diff/a/b",
            "dropterm://agent.diff/a/b?x=%zz&",
            "dropterm://plugin-x.run",
        ] {
            assert_eq!(
                default_rule(&hit(LinkKind::Spotted, url)),
                DefaultAction::Verdict(NO_PLUGIN_HANDLES_THIS_LINK.to_owned()),
                "{url}"
            );
        }
    }

    #[test]
    fn a_malformed_dropterm_address_is_refused_not_handed_to_the_desktop() {
        // Each shape `parse_action` refuses: no dot, an empty
        // namespace, a namespace outside the slug set, an empty name,
        // a part with no `=`, a broken escape, a decode that is not
        // UTF-8, and a query past either cap.
        let seats = (1..=17)
            .map(|seat| format!("k{seat}=v"))
            .collect::<Vec<_>>()
            .join("&");
        let over_cap = [
            format!("dropterm://dropterm.deploy?{seats}"),
            format!("dropterm://dropterm.deploy?k={}", "v".repeat(257)),
        ];
        let mut urls = vec![
            "dropterm://x".to_owned(),
            "dropterm://".to_owned(),
            "dropterm://.run".to_owned(),
            "dropterm://Dropterm.run".to_owned(),
            "dropterm://dropterm.".to_owned(),
            "dropterm://dropterm.run?x".to_owned(),
            "dropterm://dropterm.run?x=%zz".to_owned(),
            "dropterm://dropterm.run?x=%ff".to_owned(),
            "dropterm://dropterm.run?a=1&".to_owned(),
            "dropterm://dropterm.run?=1".to_owned(),
            "dropterm://dropterm.run?a=%2".to_owned(),
        ];
        urls.extend(over_cap);
        for url in urls {
            let answer = default_rule(&hit(LinkKind::Tagged, &url));
            assert_eq!(
                answer,
                DefaultAction::Verdict(NO_PLUGIN_HANDLES_THIS_LINK.to_owned()),
                "{url}: refused, never the opener"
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
    fn a_dropterm_address_in_another_case_is_refused_never_opened() {
        // A scheme reads the same to the desktop in any case, and the
        // grammar here is lowercase only: the address is the scheme's
        // and nobody's to open, so it takes the verdict, like one the
        // parser refuses.
        for url in [
            "DROPTERM://dropterm.quit",
            "DropTerm://dropterm.quit",
            "DROPTERM://other.greet",
            "DROPTERM://",
        ] {
            assert_eq!(
                default_rule(&hit(LinkKind::Tagged, url)),
                DefaultAction::Verdict(NO_PLUGIN_HANDLES_THIS_LINK.to_owned()),
                "{url}: refused, never the opener"
            );
        }
    }

    #[test]
    fn a_file_address_in_another_case_reads_its_host() {
        // The host decides for the file scheme in any case, as in
        // lowercase: another machine is refused, this one opens.
        for url in [
            "FILE://otherhost/etc/passwd",
            "File://bigbox/share/report.pdf",
        ] {
            assert_eq!(
                default_rule(&hit(LinkKind::Spotted, url)),
                DefaultAction::Verdict(THAT_FILE_IS_ON_ANOTHER_MACHINE.to_owned()),
                "{url}"
            );
        }
        assert_eq!(
            default_rule(&hit(LinkKind::Spotted, "FILE:///home/me/notes.txt")),
            DefaultAction::Open("FILE:///home/me/notes.txt".to_owned())
        );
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
        // The texts the docs quote, each spelled once.
        assert_eq!(NO_PLUGIN_HANDLES_THIS_LINK, "No plugin handles this link");
        assert_eq!(
            THAT_FILE_IS_ON_ANOTHER_MACHINE,
            "That file is on another machine"
        );
        assert_eq!(
            NOTHING_OPENS_THIS_KIND,
            "Nothing on this system opens this kind of link"
        );
        assert_eq!(
            THIS_ACTION_TAKES_NO_ARGUMENTS,
            "This action takes no arguments"
        );
        assert_eq!(NO_ACTION_NAMED, "There is no action named ");
        // And the unknown row's verdict is a function of its name.
        assert_eq!(
            no_action_named("no-such-row"),
            "There is no action named no-such-row"
        );
        assert_eq!(no_action_named(""), "There is no action named ");
    }
}

/// The compiled rules' pins (link-rules Task 2), one module: the
/// chunk's `just test the_template_fills`, `just test a_double_dollar`
/// and `just test costs_one_warn_line` reach these by their names.
#[cfg(test)]
mod compiled_rules {
    use super::*;

    fn rule(name: &str, pattern: &str, template: &str) -> LinkRule {
        LinkRule {
            name: name.to_owned(),
            pattern: pattern.to_owned(),
            template: template.to_owned(),
        }
    }

    /// The one rule the list compiles to, having checked it is the
    /// only one and that nothing was warned about.
    fn one(rules: &[LinkRule]) -> CompiledRule {
        let (compiled, warnings) = compile_rules(rules);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(compiled.len(), 1);
        compiled.into_iter().next().unwrap()
    }

    #[test]
    fn no_rules_compile_to_no_rules_and_no_lines() {
        let (compiled, warnings) = compile_rules(&[]);
        assert!(compiled.is_empty());
        assert!(warnings.is_empty());
    }

    // --- the fill ---

    #[test]
    fn the_template_fills_the_whole_match_for_zero() {
        // `$0` is the whole matched text, wherever it stands in the
        // template, and as many times as it is written.
        let link = one(&[rule(
            "todo",
            r"TODO-[A-Z]+-[0-9]+",
            "https://todo.example/$0",
        )]);
        assert_eq!(
            link.address("TODO-API-7").as_deref(),
            Some("https://todo.example/TODO-API-7")
        );
        let twice = one(&[rule("both", r"[a-z]+", "$0/$0")]);
        assert_eq!(twice.address("abc").as_deref(), Some("abc/abc"));
    }

    #[test]
    fn the_template_fills_a_capture_group_and_reads_an_unmatched_group_as_empty() {
        // The spec's two rules on the spec's own examples.
        let issue = one(&[rule(
            "issue",
            r"#(\d+)",
            "https://github.com/l1br3-io/dropterm/issues/$1",
        )]);
        assert_eq!(
            issue.address("#123").as_deref(),
            Some("https://github.com/l1br3-io/dropterm/issues/123")
        );
        let ticket = one(&[rule(
            "deploy-ticket",
            "DEP-([0-9]+)",
            "dropterm://agent.ticket?id=$1",
        )]);
        assert_eq!(
            ticket.address("DEP-45").as_deref(),
            Some("dropterm://agent.ticket?id=45")
        );

        // A group that did not take part is the empty string, and so is
        // a group the pattern never had.
        let optional = one(&[rule("rev", r"v([0-9]+)(?:\.([0-9]+))?", "v$1.$2")]);
        assert_eq!(optional.address("v1.2").as_deref(), Some("v1.2"));
        assert_eq!(optional.address("v1").as_deref(), Some("v1."));
        let bare = one(&[rule("bare", r"[a-z]+", "$1|$9")]);
        assert_eq!(bare.address("abc").as_deref(), Some("|"));
    }

    #[test]
    fn a_double_dollar_writes_a_literal_dollar_and_ten_reads_as_group_one_then_zero() {
        // Nine groups is the cap, so the digit after `$1` is the
        // character `0`.
        let shell = one(&[rule("shell", r"([A-Z_]+)=([0-9]+)", "$$ $1 = $2 ; $10")]);
        assert_eq!(
            shell.address("PORT=80").as_deref(),
            Some("$ PORT = 80 ; PORT0")
        );
    }

    #[test]
    fn a_dollar_before_neither_a_digit_nor_a_dollar_stays_a_dollar() {
        // A lone `$` is the character the user typed: before a letter,
        // a brace, a space, and at the template's end.
        let price = one(&[rule("price", r"[0-9]+", "$$ $a ${x} $ $")]);
        assert_eq!(price.address("5").as_deref(), Some("$ $a ${x} $ $"));
    }

    #[test]
    fn a_text_the_matcher_does_not_match_has_no_address() {
        // The scan decides where a link is; should the text it hands
        // over not match the pattern after all, there is nothing to
        // fill, and the caller drops the span.
        let issue = one(&[rule(
            "issue",
            r"#(\d+)",
            "https://github.com/l1br3-io/dropterm/issues/$1",
        )]);
        assert_eq!(issue.address("no issue here"), None);
    }

    #[test]
    fn the_capture_matcher_shares_the_grid_scanners_case_rule() {
        // The grid scanner matches a pattern that has no uppercase
        // letter without regard to case, the carried alacritty's own
        // rule. The capture matcher is built with the same rule, so a
        // span the scan finds always fills.
        let lower = one(&[rule("ticket", r"ticket-([0-9]+)", "https://t.example/$1")]);
        assert_eq!(
            lower.address("TICKET-9").as_deref(),
            Some("https://t.example/9")
        );
        // One uppercase letter anywhere in the pattern makes both halves
        // case-sensitive.
        let upper = one(&[rule("ticket", r"Ticket-([0-9]+)", "https://t.example/$1")]);
        assert_eq!(upper.address("ticket-9"), None);
    }

    // --- the compile ---

    #[test]
    fn an_empty_field_costs_one_warn_line_naming_the_rule() {
        // One line per skipped rule, naming it by its name, or by its
        // pattern when the name is the empty field.
        for (bad, line) in [
            (
                rule("", r"#(\d+)", "https://e.example/$1"),
                r"link rule '#(\d+)' is skipped: its name is empty",
            ),
            (
                rule("issue", "", "https://e.example/$1"),
                "link rule 'issue' is skipped: its pattern is empty",
            ),
            (
                rule("issue", r"#(\d+)", ""),
                "link rule 'issue' is skipped: its template is empty",
            ),
        ] {
            let (compiled, warnings) = compile_rules(std::slice::from_ref(&bad));
            assert!(compiled.is_empty(), "{line}");
            assert_eq!(warnings, [line.to_owned()], "{line}");
        }
    }

    #[test]
    fn a_rejected_pattern_costs_one_warn_line_and_the_good_rule_beside_it_compiles() {
        // Walk row 3's rule: the pattern `#(`. The line names the rule
        // and quotes the engine's own reason, on one line.
        let (compiled, warnings) = compile_rules(&[
            rule(
                "issue",
                r"#(\d+)",
                "https://github.com/l1br3-io/dropterm/issues/$1",
            ),
            rule("broken", "#(", "https://e.example/$0"),
            rule(
                "deploy-ticket",
                "DEP-([0-9]+)",
                "dropterm://agent.ticket?id=$1",
            ),
        ]);
        assert_eq!(
            warnings,
            [
                "link rule 'broken' is skipped: its pattern does not compile: unclosed group"
                    .to_owned()
            ]
        );
        let names: Vec<&str> = compiled.iter().map(|rule| rule.name.as_str()).collect();
        assert_eq!(names, ["issue", "deploy-ticket"]);
        // Each is the rule it was written as.
        assert_eq!(
            compiled[0].address("#123").as_deref(),
            Some("https://github.com/l1br3-io/dropterm/issues/123")
        );
        assert_eq!(
            compiled[1].address("DEP-45").as_deref(),
            Some("dropterm://agent.ticket?id=45")
        );
    }

    #[test]
    fn a_pattern_only_the_grid_scanner_rejects_costs_the_one_warn_line() {
        // The grid scanner's DFAs cap the compiled pattern lower than
        // `Regex` does, so a pattern `Regex::new` takes can still be one
        // the scan cannot run: the second check is not redundant.
        let pattern = "[0-9A-Za-z]{40000}";
        assert!(
            regex::Regex::new(pattern).is_ok(),
            "the premise: Regex takes this pattern"
        );
        assert!(
            RegexSearch::new(pattern).is_err(),
            "the premise: the grid scanner does not"
        );
        let (compiled, warnings) = compile_rules(&[rule("huge", pattern, "$0")]);
        assert!(compiled.is_empty());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with("link rule 'huge' is skipped: its pattern does not compile: "),
            "{warnings:?}"
        );
    }

    #[test]
    fn a_unicode_word_boundary_is_skipped_with_the_scanners_own_reason() {
        // The grid scanner's DFAs cannot match a Unicode word boundary,
        // though `Regex` can: `\b` is one more pattern only the second
        // check catches, and the docs tell the rule's writer so.
        let (compiled, warnings) = compile_rules(&[rule("todo", r"\bTODO\b", "$0")]);
        assert!(compiled.is_empty());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with(
                "link rule 'todo' is skipped: its pattern does not compile: unsupported regex feature"
            ),
            "{warnings:?}"
        );
        assert!(!warnings[0].contains('\n'), "{warnings:?}");

        // The ASCII word boundary is the one both compilers take.
        let ascii = one(&[rule("todo", r"(?-u:\b)TODO(?-u:\b)", "$0")]);
        assert_eq!(ascii.address("TODO").as_deref(), Some("TODO"));
    }
}

#[cfg(test)]
mod overlapping {
    use super::*;
    use alacritty_terminal::index::{Column, Line, Point};

    /// One entry over row `line`, columns `start` to `end`, its
    /// address naming it so an order can be read back.
    fn entry(name: &str, line: i32, start: usize, end: usize) -> LinkMatch {
        LinkMatch {
            range: Point::new(Line(line), Column(start))..=Point::new(Line(line), Column(end)),
            address: name.to_owned(),
        }
    }

    /// The entries' addresses, in order.
    fn names(entries: &[LinkMatch]) -> Vec<&str> {
        entries.iter().map(|entry| entry.address.as_str()).collect()
    }

    #[test]
    fn a_longer_match_wins_over_a_shorter_one_it_contains() {
        // A rule's long match with the built-in's shorter one inside it,
        // and the other way round: whichever order the two arrive in,
        // the longer stands first.
        let long = entry("long", 0, 0, 39);
        let short = entry("short", 0, 8, 19);
        for entries in [
            vec![(0, short.clone()), (1, long.clone())],
            vec![(1, long), (0, short)],
        ] {
            assert_eq!(names(&resolve_overlaps(entries, 80)), ["long", "short"]);
        }

        // Partly overlapping entries rank the same way: twenty cells
        // from column 0 and twenty-four from column 12.
        let left = entry("left", 0, 0, 19);
        let right = entry("right", 0, 12, 35);
        let chosen = resolve_overlaps(vec![(0, left.clone()), (1, right.clone())], 80);
        assert_eq!(names(&chosen), ["right", "left"]);
    }

    #[test]
    fn at_equal_length_the_built_in_pattern_wins_over_a_rule() {
        // The same span from the built-in pattern and from a rule: the
        // built-in's stands first, whichever order the two arrive in.
        let builtin = entry("built-in", 0, 4, 27);
        let rule = entry("rule", 0, 4, 27);
        for entries in [
            vec![(0, builtin.clone()), (1, rule.clone())],
            vec![(1, rule), (0, builtin)],
        ] {
            assert_eq!(names(&resolve_overlaps(entries, 80)), ["built-in", "rule"]);
        }
    }

    #[test]
    fn at_equal_length_rules_win_in_config_order() {
        // The same span from the first rule and the third: the first
        // stands first, whichever order the two arrive in.
        let first = entry("first", 0, 2, 9);
        let third = entry("third", 0, 2, 9);
        for entries in [
            vec![(1, first.clone()), (3, third.clone())],
            vec![(3, third), (1, first)],
        ] {
            assert_eq!(names(&resolve_overlaps(entries, 80)), ["first", "third"]);
        }
    }

    #[test]
    fn with_no_rule_entries_the_list_passes_through_untouched() {
        // The built-in scan's entries never overlap one another, and the
        // chooser leaves their order exactly as the scan produced it, a
        // long entry standing after a short one included.
        let entries = vec![(0, entry("short", 0, 0, 3)), (0, entry("long", 1, 0, 39))];
        assert_eq!(names(&resolve_overlaps(entries, 80)), ["short", "long"]);
        assert!(resolve_overlaps(Vec::new(), 80).is_empty());
    }

    #[test]
    fn a_match_across_rows_is_measured_in_cells() {
        // A match the grid folded over two rows of ten columns covers
        // twelve cells (four on the first row, eight on the next) and
        // outranks the ten-cell match it meets on the second row.
        let wrapped = LinkMatch {
            range: Point::new(Line(0), Column(6))..=Point::new(Line(1), Column(7)),
            address: "wrapped".to_owned(),
        };
        let single = entry("single", 1, 0, 9);
        let chosen = resolve_overlaps(vec![(0, single), (1, wrapped)], 10);
        assert_eq!(names(&chosen), ["wrapped", "single"]);
    }
}

#[cfg(test)]
mod paths {
    use super::*;

    use std::path::{Path, PathBuf};

    /// The candidates' paths, in the order the row carries them.
    fn paths_of(candidates: &[PathCandidate]) -> Vec<&str> {
        candidates
            .iter()
            .map(|candidate| candidate.path.as_str())
            .collect()
    }

    /// The one candidate a row yields, with the row's bytes it covers.
    fn one(row: &str) -> (PathCandidate, &str) {
        let mut candidates = path_candidates(row);
        let candidate = match candidates.len() {
            1 => candidates.pop().expect("one candidate was just counted"),
            found => panic!("{row:?} yields {found} candidates, one expected"),
        };
        let covered = &row[candidate.span.clone()];
        (candidate, covered)
    }

    /// The link the row's one candidate becomes once its file is
    /// confirmed where it stands under the project folder.
    fn hit_of(row: &str) -> LinkHit {
        let (candidate, covered) = one(row);
        candidate.to_hit(Path::new("/home/me/proj/src/main.rs"), covered)
    }

    // --- the token (path-links Task 1, criterion 1) ---

    #[test]
    fn the_token_grammar_reads_ls_output_and_relative_forms() {
        // An `ls -la` listing names its entries bare, and a bare name
        // carries no slash; neither do the permissions or the dates.
        // The rows yield nothing until a row carries a path.
        let listing = "-rw-r--r--  1 me me 2200 Dec  7 09:56 Cargo.toml\r\n\
                       drwxr-xr-x 24 me me 4096 Dec  7 09:56 src\r\n\
                       -rw-r--r--  1 me me  312 Dec  7 09:56 TODO";
        assert!(path_candidates(listing).is_empty());

        // `ls -F` marks a folder with a slash: each is a candidate, as
        // written, the slash kept.
        let classified = path_candidates("src/  docs/  Cargo.toml  TODO");
        assert_eq!(paths_of(&classified), ["src/", "docs/"]);

        // The forms a shell prints: from the folder, from its parent,
        // from home, absolute, and a bare `and/or`, a candidate by its
        // shape alone, since whether anything exists is not asked here.
        let forms = path_candidates("cd ./a/b && cp ../c ~/d /etc/hosts and/or");
        assert_eq!(
            paths_of(&forms),
            ["./a/b", "../c", "~/d", "/etc/hosts", "and/or"]
        );
        // A candidate knows where it stands: `./a/b` is the row's
        // bytes 3 to 8.
        assert_eq!(forms[0].span, 3..8);
    }

    #[test]
    fn the_terminators_end_a_run_like_whitespace() {
        // A path in angle brackets, the way a compiler or a rewrite
        // prints it.
        let found = path_candidates("see <src/main.rs> for");
        assert_eq!(paths_of(&found), ["src/main.rs"]);
        assert_eq!(found[0].span, 5..16);
        // A quote and a backtick end the run.
        assert_eq!(paths_of(&path_candidates("\"a/b`c/d")), ["a/b", "c/d"]);
        // A control character does too.
        assert_eq!(paths_of(&path_candidates("a/b\u{7}c/d")), ["a/b", "c/d"]);
    }

    #[test]
    fn a_token_with_a_space_is_no_candidate() {
        // A space splits the run: `a path/b` yields `path/b` alone,
        // never a token spanning the space.
        let found = path_candidates("a path/b");
        assert_eq!(paths_of(&found), ["path/b"]);
        assert_eq!(found[0].span, 2..8);
        // A path with a space in it is two runs, its second half alone
        // the candidate.
        assert_eq!(
            paths_of(&path_candidates("\"my docs/x.txt\"")),
            ["docs/x.txt"]
        );
        // A tab splits the run the same way.
        assert_eq!(paths_of(&path_candidates("a\tb/c")), ["b/c"]);
    }

    #[test]
    fn a_url_is_no_candidate_at_the_grammar() {
        // A token carrying `://`, and one opening with a scheme word
        // and a colon: the built-in scan's links, never paths.
        for url in [
            "https://a/b",
            "http://a/b.",
            "mailto:x/y@z",
            "file:/etc/hosts",
            "ssh:user@host/x",
            "news:a/b",
            "git://host/x",
            "ftp://host/x",
            "magnet:?xt=urn:btih:x/y",
            "gopher://host/x",
            "gemini://host/x",
            "ipfs://host/x",
            "ipns://host/x",
        ] {
            assert!(path_candidates(url).is_empty(), "{url}: no candidate");
        }
        // A path that merely starts like a scheme word is a candidate.
        assert_eq!(
            paths_of(&path_candidates("file/x git/config news/ today")),
            ["file/x", "git/config", "news/"]
        );
    }

    // --- the position suffix (criterion 1) ---

    #[test]
    fn trailing_punctuation_stays_out_except_a_position_suffix() {
        struct Case(
            &'static str,
            &'static str,
            Option<u32>,
            Option<u32>,
            &'static str,
        );
        let cases = [
            // The sentence's punctuation comes off.
            Case("a/b,", "a/b", None, None, "a/b"),
            Case("a/b.", "a/b", None, None, "a/b"),
            Case("a/b:", "a/b", None, None, "a/b"),
            Case("a/b;", "a/b", None, None, "a/b"),
            Case("a/b.:", "a/b", None, None, "a/b"),
            // A colon followed by digits is the position, and stays.
            Case("a/b:12", "a/b", Some(12), None, "a/b:12"),
            Case("a/b:12:7", "a/b", Some(12), Some(7), "a/b:12:7"),
            // Punctuation after the position comes off; the position
            // stays.
            Case("a/b:12,", "a/b", Some(12), None, "a/b:12"),
            Case("a/b:12.", "a/b", Some(12), None, "a/b:12"),
            Case("a/b:12:7:", "a/b", Some(12), Some(7), "a/b:12:7"),
            // A colon followed by more than a position is dropped with
            // whatever follows it.
            Case("a/b:x", "a/b", None, None, "a/b"),
            Case("a/b:12x", "a/b", None, None, "a/b"),
            Case("a/b:12:7x", "a/b", None, None, "a/b"),
            // A number past what a line can be is no position.
            Case("a/b:99999999999", "a/b", None, None, "a/b"),
        ];
        for Case(row, path, line, col, covered) in cases {
            let (candidate, text) = one(row);
            assert_eq!(candidate.path, path, "{row}: the path");
            assert_eq!(
                (candidate.line, candidate.col),
                (line, col),
                "{row}: the position"
            );
            assert_eq!(text, covered, "{row}: the bytes the link covers");
        }
    }

    #[test]
    fn split_position_reads_line_and_col_and_leaves_10_30_alone() {
        assert_eq!(split_position("a/b:12"), ("a/b", Some(12), None));
        assert_eq!(split_position("a/b:12:7"), ("a/b", Some(12), Some(7)));
        assert_eq!(
            split_position("src/main.rs:42:7"),
            ("src/main.rs", Some(42), Some(7))
        );
        // A clock is no suffix at all: a token with no slash is no path
        // token, and the whole of it comes back. No candidate either.
        assert_eq!(split_position("10:30"), ("10:30", None, None));
        assert!(
            path_candidates("10:30").is_empty(),
            "no slash, no candidate"
        );
        // A lone trailing colon belongs to the sentence.
        assert_eq!(split_position("a/b:"), ("a/b", None, None));
    }

    // --- where a candidate stands (criterion 2) ---

    #[test]
    fn resolve_answers_each_form_from_home_and_folder() {
        let home = Some("/home/me");
        let folder = Some(Path::new("/home/me/proj"));
        for (written, stands) in [
            ("~/d", "/home/me/d"),
            ("/etc/hosts", "/etc/hosts"),
            ("./a/b", "/home/me/proj/a/b"),
            ("../c", "/home/me/proj/../c"),
            ("a/b", "/home/me/proj/a/b"),
            // The position is not part of the path.
            ("src/main.rs:42", "/home/me/proj/src/main.rs"),
        ] {
            let (candidate, _) = one(written);
            assert_eq!(
                resolve(&candidate.path, home, folder),
                Some(PathBuf::from(stands)),
                "{written}: where it stands"
            );
        }
        // A home written with its own slash keeps one separator.
        assert_eq!(
            resolve("~/d", Some("/home/me/"), folder),
            Some(PathBuf::from("/home/me/d"))
        );
        // A missing base is no answer: `~/` with no home, a relative
        // path with no folder.
        assert_eq!(resolve("~/d", None, folder), None);
        assert_eq!(resolve("a/b", home, None), None);
        // An absolute path stands with no base at all.
        assert_eq!(
            resolve("/etc/hosts", None, None),
            Some(PathBuf::from("/etc/hosts"))
        );
    }

    // --- the hit (criterion 5) and the tooltip (criterion 8) ---

    #[test]
    fn the_path_tooltip_shows_the_resolved_path_with_its_position() {
        assert_eq!(
            tooltip(&hit_of("src/main.rs:42")),
            "/home/me/proj/src/main.rs:42"
        );
        assert_eq!(
            tooltip(&hit_of("src/main.rs:42:7")),
            "/home/me/proj/src/main.rs:42:7"
        );
        // With no position, the resolved path alone.
        assert_eq!(tooltip(&hit_of("src/main.rs")), "/home/me/proj/src/main.rs");
    }

    #[test]
    fn a_path_hit_carries_path_line_and_col_and_others_do_not() {
        // The payload pin's Rust half: `url` is the absolute path and
        // `path` the same, the text as written, and the position present
        // exactly when the text carried it.
        let both = hit_of("src/main.rs:42:7");
        assert_eq!(both.kind, LinkKind::Path);
        let stands = "/home/me/proj/src/main.rs";
        assert_eq!(both.url, stands);
        assert_eq!(both.text, "src/main.rs:42:7");
        assert_eq!(both.path, Some(PathBuf::from(stands)));
        assert_eq!((both.line, both.col), (Some(42), Some(7)));
        let line_only = hit_of("src/main.rs:42");
        assert_eq!((line_only.line, line_only.col), (Some(42), None));
        let bare = hit_of("src/main.rs");
        assert_eq!(bare.path, Some(PathBuf::from(stands)));
        assert_eq!((bare.line, bare.col), (None, None));

        // What Lua sees follows: the three keys ride the path hit alone,
        // each only when it has a value.
        let keys = |hit: &LinkHit| -> Vec<String> {
            let mut keys: Vec<String> = hit
                .payload(1, None)
                .as_object()
                .expect("a payload is a JSON object")
                .keys()
                .cloned()
                .collect();
            keys.sort_unstable();
            keys
        };
        let all = ["col", "kind", "line", "path", "tab", "text", "url"].map(str::to_owned);
        assert_eq!(keys(&both), all);
        assert_eq!(
            keys(&line_only),
            ["kind", "line", "path", "tab", "text", "url"].map(str::to_owned)
        );
        assert_eq!(
            keys(&bare),
            ["kind", "path", "tab", "text", "url"].map(str::to_owned)
        );
        // A tagged and a spotted hit carry all three as None.
        for kind in [LinkKind::Tagged, LinkKind::Spotted] {
            let other = LinkHit {
                kind,
                url: "https://example.org".to_owned(),
                text: "click me".to_owned(),
                path: None,
                line: None,
                col: None,
            };
            assert_eq!((&other.path, other.line, other.col), (&None, None, None));
            assert_eq!(
                keys(&other),
                ["kind", "tab", "text", "url"].map(str::to_owned)
            );
        }
    }
}

#[cfg(test)]
mod parse_action {
    use super::{ActionError, ActionLink, MAX_LINK_ARG_BYTES, MAX_LINK_ARGS, parse_action};

    /// What a `dropterm.` link parses to: its name and its arguments.
    fn dropterm(url: &str) -> (String, Vec<(String, String)>) {
        match parse_action(url) {
            Ok(ActionLink::Dropterm { name, args }) => (name, args),
            other => panic!("{url} did not parse as a DropTerm action: {other:?}"),
        }
    }

    fn pairs(args: &[(&str, &str)]) -> Vec<(String, String)> {
        args.iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn the_six_spec_examples_parse_to_their_namespace_name_and_args() {
        assert_eq!(
            parse_action("dropterm://dropterm.toggle_status_bar"),
            Ok(ActionLink::Dropterm {
                name: "toggle_status_bar".to_owned(),
                args: Vec::new(),
            })
        );
        assert_eq!(
            dropterm("dropterm://dropterm.script/greet"),
            ("script/greet".to_owned(), Vec::new())
        );
        assert_eq!(
            dropterm("dropterm://dropterm.script/deploy?env=prod&dry=true"),
            (
                "script/deploy".to_owned(),
                pairs(&[("env", "prod"), ("dry", "true")])
            )
        );
        assert_eq!(
            dropterm("dropterm://dropterm.scheme:Solarized%20(dark)"),
            ("scheme:Solarized (dark)".to_owned(), Vec::new())
        );
        assert_eq!(
            parse_action("dropterm://agent.review?file=src/main.rs"),
            Ok(ActionLink::Foreign {
                namespace: "agent".to_owned(),
                rest: "review?file=src/main.rs".to_owned(),
            })
        );
        assert_eq!(
            parse_action("dropterm://agent.diff/a/b"),
            Ok(ActionLink::Foreign {
                namespace: "agent".to_owned(),
                rest: "diff/a/b".to_owned(),
            })
        );
    }

    #[test]
    fn the_split_lands_at_the_first_dot_and_the_rest_keeps_its_dots() {
        assert_eq!(
            parse_action("dropterm://agent.open.file.txt"),
            Ok(ActionLink::Foreign {
                namespace: "agent".to_owned(),
                rest: "open.file.txt".to_owned(),
            })
        );
        // Inside DropTerm's own namespace a later dot is the name's.
        assert_eq!(
            dropterm("dropterm://dropterm.a.b"),
            ("a.b".to_owned(), Vec::new())
        );
    }

    #[test]
    fn a_percent_escaped_space_and_a_non_ascii_name_decode_in_the_name_and_the_query() {
        assert_eq!(
            dropterm("dropterm://dropterm.scheme:Dark%20Blue"),
            ("scheme:Dark Blue".to_owned(), Vec::new())
        );
        assert_eq!(
            dropterm("dropterm://dropterm.scheme:Caf%C3%A9"),
            ("scheme:Café".to_owned(), Vec::new())
        );
        assert_eq!(
            dropterm("dropterm://dropterm.script/greet?word=a%C3%B1o&city=S%C3%A3o%20Paulo"),
            (
                "script/greet".to_owned(),
                pairs(&[("word", "año"), ("city", "São Paulo")])
            )
        );
        // A key decodes too.
        assert_eq!(
            dropterm("dropterm://dropterm.script/greet?my%20key=a"),
            ("script/greet".to_owned(), pairs(&[("my key", "a")]))
        );
        // `+` is a plus, never a space.
        assert_eq!(
            dropterm("dropterm://dropterm.script/greet?sum=1+1"),
            ("script/greet".to_owned(), pairs(&[("sum", "1+1")]))
        );
    }

    #[test]
    fn a_seventeenth_key_and_a_257_byte_value_are_over_the_cap() {
        // The caps' edge: sixteen keys, and a 256-byte value, are carried.
        let sixteen = (0..MAX_LINK_ARGS)
            .map(|at| format!("k{at}=v"))
            .collect::<Vec<_>>()
            .join("&");
        let (name, args) = dropterm(&format!("dropterm://dropterm.script/run?{sixteen}"));
        assert_eq!((name.as_str(), args.len()), ("script/run", MAX_LINK_ARGS));
        let full = "x".repeat(MAX_LINK_ARG_BYTES);
        assert_eq!(
            dropterm(&format!("dropterm://dropterm.script/run?v={full}")),
            (
                "script/run".to_owned(),
                vec![("v".to_owned(), full.clone())]
            )
        );

        // One more key.
        let seventeen = (0..=MAX_LINK_ARGS)
            .map(|at| format!("k{at}=v"))
            .collect::<Vec<_>>()
            .join("&");
        assert_eq!(
            parse_action(&format!("dropterm://dropterm.script/run?{seventeen}")),
            Err(ActionError::OverCap)
        );
        // One more byte.
        assert_eq!(
            parse_action(&format!("dropterm://dropterm.script/run?v={full}x")),
            Err(ActionError::OverCap)
        );
        // The cap measures the decoded bytes: 128 escapes of two bytes
        // each are 256, and one more is over.
        assert_eq!(
            parse_action(&format!(
                "dropterm://dropterm.script/run?v={}",
                "%C3%A9".repeat(MAX_LINK_ARG_BYTES / 2)
            )),
            Ok(ActionLink::Dropterm {
                name: "script/run".to_owned(),
                args: vec![("v".to_owned(), "é".repeat(MAX_LINK_ARG_BYTES / 2))],
            })
        );
        assert_eq!(
            parse_action(&format!(
                "dropterm://dropterm.script/run?v={}",
                "%C3%A9".repeat(MAX_LINK_ARG_BYTES / 2 + 1)
            )),
            Err(ActionError::OverCap)
        );
    }

    #[test]
    fn each_malformed_shape_is_an_action_error() {
        for url in [
            "dropterm://x",                        // no dot
            "dropterm://x.",                       // an empty rest
            "dropterm://.x",                       // an empty namespace
            "dropterm://dropterm.",                // and both in one
            "dropterm://Agent.review",             // an uppercase namespace
            "dropterm://ag_ent.review",            // a character outside the slug set
            "dropterm://agént.review",             // and one outside ASCII
            "dropterm://dropterm.?env=prod",       // an empty name
            "dropterm://dropterm.script/run?flag", // a part with no `=`
            "dropterm://dropterm.script/run?=v",   // an empty key
            "dropterm://dropterm.script/run?",     // an empty query
            "https://example.com",                 // another scheme
            "dropterm://",                         // nothing
            "dropterm://dropterm",                 // no dot, the prefix alone with a word
        ] {
            assert_eq!(
                parse_action(url),
                Err(ActionError::Malformed),
                "{url}: a malformed link"
            );
        }
    }

    #[test]
    fn an_uppercase_scheme_is_not_a_dropterm_link() {
        // The prefix matches lowercase only, a tagged link's address
        // included.
        assert_eq!(
            parse_action("DROPTERM://dropterm.x"),
            Err(ActionError::Malformed)
        );
        assert_eq!(
            parse_action("Dropterm://dropterm.x"),
            Err(ActionError::Malformed)
        );
    }

    #[test]
    fn a_broken_escape_or_a_decode_that_is_not_utf8_is_a_bad_escape() {
        for url in [
            "dropterm://dropterm.%zz",
            "dropterm://dropterm.%c3%28",
            "dropterm://dropterm.script/run?v=%2",
            "dropterm://dropterm.script/run?k%zz=v",
        ] {
            assert_eq!(
                parse_action(url),
                Err(ActionError::BadEscape),
                "{url}: a broken escape"
            );
        }
    }

    #[test]
    fn a_key_that_comes_again_keeps_its_seat_and_takes_the_later_value() {
        assert_eq!(
            dropterm("dropterm://dropterm.script/deploy?env=dev&dry=true&env=prod"),
            (
                "script/deploy".to_owned(),
                pairs(&[("env", "prod"), ("dry", "true")])
            )
        );
        // Seats are counted, not occurrences: one key written seventeen
        // times is one seat.
        let again = vec!["k=v"; MAX_LINK_ARGS + 1].join("&");
        assert_eq!(
            dropterm(&format!("dropterm://dropterm.script/run?{again}")),
            ("script/run".to_owned(), pairs(&[("k", "v")]))
        );
    }

    #[test]
    fn an_empty_value_is_carried_as_an_empty_string() {
        assert_eq!(
            dropterm("dropterm://dropterm.script/deploy?dry="),
            ("script/deploy".to_owned(), pairs(&[("dry", "")]))
        );
    }
}

/// The hover's tooltip pins for the scheme (dropterm-scheme Task 7),
/// alone in a module so the chunk's `just test tooltip` reaches them
/// beside the spine's two in `tests`: a `dropterm.` link names the
/// action a click runs, and the address stands for everything else.
#[cfg(test)]
mod tooltip {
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
    fn a_dropterm_action_s_tooltip_names_the_action() {
        // A registry row, a dotted one and a script row, by the name
        // the address carries; no query, so no second line.
        for url in [
            "dropterm://dropterm.quit",
            "dropterm://dropterm.toggle_tab_strip",
            "dropterm://dropterm.script/deploy",
        ] {
            let expected = format!(
                "DropTerm action: {}",
                url.strip_prefix("dropterm://dropterm.").unwrap()
            );
            assert_eq!(tooltip(&hit(LinkKind::Tagged, url)), expected, "{url}");
        }
        // A spotted link, the built-in pattern's, reads the same.
        assert_eq!(
            tooltip(&hit(LinkKind::Spotted, "dropterm://dropterm.quit")),
            "DropTerm action: quit"
        );
        // The address is read, never the label a tagged link shows.
        let mut labelled = hit(LinkKind::Tagged, "dropterm://dropterm.quit");
        labelled.text = "quit now".to_owned();
        assert_eq!(tooltip(&labelled), "DropTerm action: quit");
    }

    #[test]
    fn a_query_adds_the_full_address_on_a_second_line() {
        assert_eq!(
            tooltip(&hit(
                LinkKind::Tagged,
                "dropterm://dropterm.script/deploy?env=prod"
            )),
            "DropTerm action: script/deploy\ndropterm://dropterm.script/deploy?env=prod"
        );
        // As written: the name decoded on the first line, escapes and
        // all on the second.
        assert_eq!(
            tooltip(&hit(
                LinkKind::Spotted,
                "dropterm://dropterm.Solarized%20(dark)?colour=blue"
            )),
            "DropTerm action: Solarized (dark)\ndropterm://dropterm.Solarized%20(dark)?colour=blue"
        );
    }

    #[test]
    fn a_percent_encoded_name_shows_decoded_in_the_tooltip() {
        assert_eq!(
            tooltip(&hit(
                LinkKind::Tagged,
                "dropterm://dropterm.Solarized%20(dark)"
            )),
            "DropTerm action: Solarized (dark)"
        );
    }

    #[test]
    fn another_namespace_s_tooltip_is_the_address_as_written() {
        for url in [
            "dropterm://agent.review",
            "dropterm://agent.review?env=prod",
            "dropterm://agent.diff/a/b",
        ] {
            assert_eq!(tooltip(&hit(LinkKind::Tagged, url)), url, "{url}");
        }
    }

    #[test]
    fn a_malformed_dropterm_address_s_tooltip_is_the_address_as_written() {
        // Nothing to name in what the parser refuses: the address
        // stands as written, the click's refusal being the verdict's to
        // say.
        let seats = (1..=17)
            .map(|seat| format!("k{seat}=v"))
            .collect::<Vec<_>>()
            .join("&");
        let urls = [
            "dropterm://x".to_owned(),
            "dropterm://dropterm.".to_owned(),
            "dropterm://Dropterm.quit".to_owned(),
            "dropterm://dropterm.deploy?broken".to_owned(),
            "dropterm://dropterm.deploy?k=%zz".to_owned(),
            format!("dropterm://dropterm.deploy?{seats}"),
        ];
        for url in urls {
            assert_eq!(tooltip(&hit(LinkKind::Tagged, &url)), url, "{url}");
        }
    }
}

#[cfg(test)]
mod outside_link {
    use super::*;

    fn listed(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    /// The hit the gate answers an allowed link with: the address as
    /// sent in both fields, the kind of a link its source gave whole,
    /// and no path fields.
    fn the_hit(url: &str) -> LinkHit {
        LinkHit {
            kind: LinkKind::Tagged,
            url: url.to_owned(),
            text: url.to_owned(),
            path: None,
            line: None,
            col: None,
        }
    }

    fn not_allowed(namespace: &str) -> Result<LinkHit, String> {
        Err(format!("Outside links from '{namespace}' are not allowed"))
    }

    /// A namespace the user listed passes, whatever its rest carries,
    /// as the address was sent.
    #[test]
    fn an_allowed_outside_namespace_passes_the_gate() {
        let allowed = listed(&["agent", "tool-2"]);
        for url in [
            "dropterm://agent.ping",
            "dropterm://agent.open?file=a%20b&line=3",
            "dropterm://tool-2.run",
        ] {
            assert_eq!(outside_link(url, &allowed), Ok(the_hit(url)), "{url}");
        }
    }

    /// A namespace the user did not list is refused, the verdict
    /// naming it, beside other names and with no list at all; a listed
    /// name passes its namespace alone, never a longer one it begins.
    #[test]
    fn an_unlisted_outside_namespace_is_refused_with_the_outside_verdict() {
        assert_eq!(
            outside_link("dropterm://agent.ping", &listed(&["tool-2"])),
            not_allowed("agent")
        );
        assert_eq!(
            outside_link("dropterm://agent.ping", &[]),
            not_allowed("agent")
        );
        assert_eq!(
            outside_link("dropterm://tool-9.run", &listed(&["agent"])),
            not_allowed("tool-9")
        );
        assert_eq!(
            outside_link("dropterm://agents.ping", &listed(&["agent"])),
            not_allowed("agents")
        );
    }

    /// Each shape the parser refuses is refused by the gate too, its
    /// namespace listed or not, and never is a hit: no dot, an empty
    /// rest, a bad escape, a query past the caps. The verdict's slot is
    /// the slug that leads the address, when a dot ends it, and the
    /// address as written when it does not.
    #[test]
    fn a_malformed_outside_uri_is_refused_by_the_gate() {
        let allowed = listed(&["agent", "dropterm"]);
        for (url, slot) in [
            ("dropterm://agent", "dropterm://agent"),
            ("dropterm://agent.", "agent"),
            ("dropterm://dropterm.to%zz", "dropterm"),
            ("dropterm://dropterm.run?x=%e2%28%a1", "dropterm"),
            ("dropterm://Agent.ping", "dropterm://Agent.ping"),
            ("https://example.org/x", "https://example.org/x"),
        ] {
            assert_eq!(outside_link(url, &allowed), not_allowed(slot), "{url}");
        }
        let long_value = format!(
            "dropterm://dropterm.run?x={}",
            "a".repeat(MAX_LINK_ARG_BYTES + 1)
        );
        assert_eq!(outside_link(&long_value, &allowed), not_allowed("dropterm"));
        let seventeen_keys = format!(
            "dropterm://dropterm.run?{}",
            (0..=MAX_LINK_ARGS)
                .map(|at| format!("k{at}=v"))
                .collect::<Vec<_>>()
                .join("&")
        );
        assert_eq!(
            outside_link(&seventeen_keys, &allowed),
            not_allowed("dropterm")
        );
    }

    /// The slot of a refused address is the address as one printed
    /// line carries it ([`printable`]): a control character another
    /// program sent never reaches the line raw, and a long address is
    /// cut, so the verdict is one line whatever came in.
    #[test]
    fn a_refused_verdict_names_the_address_as_one_line() {
        let verdict = outside_link("https://example.org/x\nY", &[]).expect_err("refused");
        assert_eq!(
            verdict,
            "Outside links from 'https://example.org/x\\nY' are not allowed"
        );
        let long = format!("https://example.org/{}", "a".repeat(PRINTED_LINK_CHARS));
        assert_eq!(
            outside_link(&long, &[]),
            Err(format!(
                "Outside links from '{}...' are not allowed",
                &long[..PRINTED_LINK_CHARS]
            ))
        );
    }

    /// `DropTerm`'s own namespace is on the list or off it like any
    /// other: a palette action passes from outside only when the user
    /// listed `dropterm`, and it passes as sent, a query included.
    #[test]
    fn dropterm_passes_only_when_it_is_listed() {
        let url = "dropterm://dropterm.toggle_status_bar";
        assert_eq!(outside_link(url, &[]), not_allowed("dropterm"));
        assert_eq!(
            outside_link(url, &listed(&["agent"])),
            not_allowed("dropterm")
        );
        assert_eq!(outside_link(url, &listed(&["dropterm"])), Ok(the_hit(url)));
        let with_query = "dropterm://dropterm.script/deploy?env=prod&dry=true";
        assert_eq!(
            outside_link(with_query, &listed(&["dropterm"])),
            Ok(the_hit(with_query))
        );
    }

    /// The verdict is the one sentence, the spec's, with the namespace
    /// in its slot; every refusal the gate answers is built from it,
    /// and a slot carrying the slot's own words is filled once.
    #[test]
    fn the_outside_verdict_text_is_the_one_constant() {
        assert_eq!(
            OUTSIDE_LINK_NOT_ALLOWED,
            "Outside links from '<namespace>' are not allowed"
        );
        assert_eq!(
            outside_link_not_allowed("agent"),
            "Outside links from 'agent' are not allowed"
        );
        assert_eq!(
            outside_link("dropterm://agent.ping", &[]),
            Err(outside_link_not_allowed("agent"))
        );
        assert_eq!(
            outside_link_not_allowed("a<namespace>b"),
            "Outside links from 'a<namespace>b' are not allowed"
        );
    }

    // --- an address on one printed line ---

    /// An address that needs neither is given back as it stands, up to
    /// the cap exactly.
    #[test]
    fn a_clean_address_is_printed_as_it_stands() {
        assert_eq!(printable(""), "");
        assert_eq!(
            printable("https://example.org/a?b=c"),
            "https://example.org/a?b=c"
        );
        let at_the_cap = "a".repeat(PRINTED_LINK_CHARS);
        assert_eq!(printable(&at_the_cap), at_the_cap);
    }

    /// Every control character is escaped, on both ranges and the
    /// three named: nothing a terminal or the journal reads as a line
    /// break or an escape is left in the printed line.
    #[test]
    fn a_control_character_in_an_address_never_reaches_the_line_raw() {
        for control in [
            '\n', '\r', '\t', '\0', '\u{1b}', '\u{7f}', '\u{85}', '\u{9b}',
        ] {
            let printed = printable(&format!("a{control}b"));
            assert!(
                !printed.chars().any(char::is_control),
                "{control:?} reached the line raw: {printed:?}"
            );
            assert!(
                printed.starts_with('a') && printed.ends_with('b'),
                "the address is still named: {printed:?}"
            );
        }
        assert_eq!(printable("x\ny\rz\tw"), "x\\ny\\rz\\tw");
        assert_eq!(printable("x\u{1b}[31my"), "x\\u{1b}[31my");
        assert_eq!(printable("x\u{9b}y"), "x\\u{9b}y");
    }

    /// Past the cap the address is cut and the cut is marked, counted
    /// in characters, so a multi-byte letter costs one like the rest.
    #[test]
    fn an_address_past_the_cap_is_cut_with_a_mark() {
        let cut = format!("{}...", "a".repeat(PRINTED_LINK_CHARS));
        assert_eq!(printable(&"a".repeat(PRINTED_LINK_CHARS + 1)), cut);
        let wide = format!("{}...", "é".repeat(PRINTED_LINK_CHARS));
        assert_eq!(printable(&"é".repeat(PRINTED_LINK_CHARS + 1)), wide);
        assert_eq!(
            printable(&format!("{}é", "a".repeat(PRINTED_LINK_CHARS))),
            cut
        );
    }
}
