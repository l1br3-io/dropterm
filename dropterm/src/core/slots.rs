//! The typed-slot contract (typed-slots initiative, slot-contract
//! spec): the closed answer vocabulary every slot surface shares —
//! plain text today, styled spans as the additive upgrade — the
//! fail-loud validation rules, and the id-carrying event payload the
//! interactive slots report back with. Pure data and pure validation:
//! no toolkit dependency (the core/bin split, pinned by
//! `tests/core_is_toolkit_free.rs`), no port code — the parse at the
//! Lua boundary lives with [`crate::core::lua_host`], the render with
//! the band.
//!
//! The contract's shape is closed: unknown keys, wrong types, and
//! malformed colors each cost the answer one [`SlotError`] — the
//! caller's bug, one log line, the answer discarded — and every
//! vocabulary change is additive (new keys join as new releases;
//! existing keys never change meaning). A wrong shape never raises
//! into the terminal.

use serde::{Deserialize, Serialize};

use crate::core::style_engine::Declaration;

/// The styled answer's span budget — the evolution constant capping
/// one answer's spans so a runaway script cannot bloat the band's
/// layout pass. Picked once at the contract's birth (spec ruling:
/// 16); raising it is an additive release.
pub const MAX_SPANS_PER_ANSWER: usize = 16;

/// One pick list's item budget (input-slot spec): a pick carries one
/// to this many items. Fifty rows need no virtualization; raising it
/// is an additive release.
pub const MAX_PICK_ITEMS: usize = 50;

/// A dialog `request_id`'s character budget (input-slot spec): the
/// house id length, so a correlation key echoes in every event
/// without inflating them.
pub const MAX_REQUEST_ID_CHARS: usize = 64;

/// The interactive-slot bus event's name: one event, a `kind` field
/// in the payload (spec open-question 3's ruling) — per-slot event
/// names never join the bus.
pub const SLOT_EVENT: &str = "slot-event";

/// One slot color: a theme token name or a `#rrggbb` literal
/// (spec open-question 1's ruling). Resolution is the painter's job
/// (`styled-status-slot`), never the contract's — an unknown token
/// name degrades at render, exactly like an unknown icon name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotColor {
    /// A theme token name — the theme's own vocabulary, carried
    /// verbatim.
    Token(String),
    /// A `#rrggbb` literal, validated at parse (`#` + exactly six hex
    /// digits), carried verbatim (the painter re-parses at render).
    Hex(String),
}

impl SlotColor {
    /// Parse one raw color string: a leading `#` demands exactly
    /// `#rrggbb`; anything else is a theme token, accepted as held.
    pub fn parse(raw: &str) -> Result<Self, SlotError> {
        let malformed = raw.starts_with('#')
            && !(raw.len() == 7 && raw[1..].bytes().all(|b| b.is_ascii_hexdigit()));
        if malformed {
            return Err(SlotError::BadColor(raw.to_owned()));
        }
        Ok(if raw.starts_with('#') {
            SlotColor::Hex(raw.to_owned())
        } else {
            SlotColor::Token(raw.to_owned())
        })
    }

    /// The color's wire form: the string it was parsed from.
    pub fn as_str(&self) -> &str {
        match self {
            SlotColor::Token(token) => token,
            SlotColor::Hex(hex) => hex,
        }
    }
}

/// The color crosses the wire as its raw string — the vocabulary's
/// one-byte-per-value shape, token and hex alike.
impl Serialize for SlotColor {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for SlotColor {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        SlotColor::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// One span of styled slot content. Closed keyset: new keys join as
/// additive releases, existing keys never change meaning
/// (lua-declarative-ui-precedents, Neovim's contract). The styling
/// rides the hooks (style-engine spec): `class`, `id`, and the
/// inline `style` table — the shipped `color`/`icon` keys are
/// removed, one drop line each, the rest of the span renders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    /// The span's text — the only part the contract guarantees to
    /// render (the styled band concatenates span texts).
    pub text: String,
    /// Space-separated class names — the selector's `.class` parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// The span's id — the selector's `#id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The span's inline declarations (the `style` table), parsed by
    /// the engine's validator at the boundary — one vocabulary for
    /// the Lua tables and the manifest both.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style: Vec<Declaration>,
}

/// One slot's typed answer. `Text` is the v1 shape and stays valid
/// forever; `Styled` is the additive upgrade. Untagged serde: a text
/// answer crosses the wire as a bare string — today's exact bytes —
/// and a styled one as its `kind`/`spans` table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SlotContent {
    /// The plain-string shape every existing script returns.
    Text(String),
    /// The styled shape: an ordered flat span list — flat only, no
    /// nesting (spec open-question 2's ruling).
    Styled { spans: Vec<Span> },
}

impl SlotContent {
    /// The answer's text under this module's contract: a text answer
    /// is its own text; a styled answer renders the span texts
    /// concatenated in order, icons and colors ignored — the painter
    /// upgrade (`styled-status-slot`) is theirs. The band's
    /// byte-identical pin rides this: every existing script's text
    /// answer flattens to exactly the string it returned.
    pub fn plain_text(&self) -> String {
        match self {
            SlotContent::Text(text) => text.clone(),
            SlotContent::Styled { spans } => spans
                .iter()
                .map(|span| span.text.as_str())
                .collect::<String>(),
        }
    }
}

/// One slot answer's failure, typed. Every variant is a script bug
/// costing exactly one log line and the answer — never a raise into
/// the terminal (the house one-log-line culture).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotError {
    /// A key outside the closed vocabulary — in a span or on the
    /// content table.
    UnknownKey(String),
    /// A known key held the wrong shape (a number for `text`, an
    /// object for `icon`, …). The payload is the key's name.
    WrongType(&'static str),
    /// The styled answer's spans array stood empty.
    EmptySpans,
    /// More spans than [`MAX_SPANS_PER_ANSWER`] allows.
    TooManySpans,
    /// A `#`-prefixed color that is not exactly `#rrggbb`.
    BadColor(String),
    /// The content table's `kind`, when present, is not `styled`.
    BadKind(String),
    /// The styled shape's `spans` key stood missing.
    MissingSpans,
}

impl std::fmt::Display for SlotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SlotError::UnknownKey(key) => write!(f, "unknown key '{key}'"),
            SlotError::WrongType(key) => write!(f, "the '{key}' key has the wrong type"),
            SlotError::EmptySpans => write!(f, "the spans array is empty"),
            SlotError::TooManySpans => {
                write!(f, "more than {MAX_SPANS_PER_ANSWER} spans")
            }
            SlotError::BadColor(color) => write!(
                f,
                "the color '{color}' is neither a theme token nor #rrggbb"
            ),
            SlotError::BadKind(kind) => write!(f, "the kind '{kind}' is not 'styled'"),
            SlotError::MissingSpans => write!(f, "the spans key is missing"),
        }
    }
}

/// The styling keys the break removed (style-engine spec): a script
/// still carrying one costs one drop line and the key's effect —
/// the rest of the span renders. The `style` hook and the rules
/// replace them; there is no deprecation ladder (nothing released
/// carried them).
pub const REMOVED_STYLING_KEYS: [&str; 2] = ["color", "icon"];

/// Parse one slot answer's typed payload from its serde form — the
/// object a script returned for a styled answer (the `kind`/`spans`
/// table, the port's own `side` word already lifted off), or a bare
/// string for a text answer. Shape errors surface typed; the parsed
/// content is validated ([`validate`]) before it returns, so a green
/// parse is a green contract. The removed styling keys' one-line
/// drops land in `drops` (the caller logs; the rest renders).
pub fn parse_content(
    value: &serde_json::Value,
    drops: &mut Vec<String>,
) -> Result<SlotContent, SlotError> {
    match value {
        serde_json::Value::String(text) => Ok(SlotContent::Text(text.clone())),
        serde_json::Value::Object(map) => {
            const CONTENT_KEYS: [&str; 2] = ["kind", "spans"];
            for key in map.keys() {
                if !CONTENT_KEYS.contains(&key.as_str()) {
                    return Err(SlotError::UnknownKey(key.clone()));
                }
            }
            if let Some(kind) = map.get("kind") {
                let kind = kind.as_str().ok_or(SlotError::WrongType("kind"))?;
                if kind != "styled" {
                    return Err(SlotError::BadKind(kind.to_owned()));
                }
            }
            let Some(spans) = map.get("spans") else {
                return Err(SlotError::MissingSpans);
            };
            let spans = parse_spans(spans, drops)?;
            let content = SlotContent::Styled { spans };
            validate(&content)?;
            Ok(content)
        }
        _ => Err(SlotError::WrongType("content")),
    }
}

/// Parse one spans array against the closed keyset — the styled
/// answer's list and the dialog body's shared rule.
pub fn parse_spans(
    value: &serde_json::Value,
    drops: &mut Vec<String>,
) -> Result<Vec<Span>, SlotError> {
    // Lua's empty table serializes as an empty object — the only
    // empty list a script can write — so both empty forms parse as
    // the empty list, and a non-empty object stays a shape error.
    let spans = match value {
        serde_json::Value::Array(spans) => spans,
        serde_json::Value::Object(map) if map.is_empty() => {
            return Ok(Vec::new());
        }
        _ => return Err(SlotError::WrongType("spans")),
    };
    let mut parsed = Vec::with_capacity(spans.len().min(MAX_SPANS_PER_ANSWER));
    for span in spans {
        parsed.push(parse_span(span, drops)?);
    }
    Ok(parsed)
}

/// Parse one span object against the closed keyset: `text` required
/// and string, the hooks `class`/`id`/`style` when present,
/// nothing else. The removed styling keys cost one drop line each
/// and are ignored — the rest of the span renders.
fn parse_span(span: &serde_json::Value, drops: &mut Vec<String>) -> Result<Span, SlotError> {
    const SPAN_KEYS: [&str; 4] = ["text", "class", "id", "style"];
    let Some(map) = span.as_object() else {
        return Err(SlotError::WrongType("span"));
    };
    for key in map.keys() {
        if REMOVED_STYLING_KEYS.contains(&key.as_str()) {
            drops.push(format!(
                "ignoring the removed styling key '{key}' on a span; \
                 the 'style' hook replaces it"
            ));
        } else if !SPAN_KEYS.contains(&key.as_str()) {
            return Err(SlotError::UnknownKey(key.clone()));
        }
    }
    let text = map
        .get("text")
        .and_then(serde_json::Value::as_str)
        .ok_or(SlotError::WrongType("text"))?;
    let class = match map.get("class") {
        Some(raw) => Some(
            raw.as_str()
                .ok_or(SlotError::WrongType("class"))?
                .to_owned(),
        ),
        None => None,
    };
    let id = match map.get("id") {
        Some(raw) => Some(raw.as_str().ok_or(SlotError::WrongType("id"))?.to_owned()),
        None => None,
    };
    let mut style = Vec::new();
    if let Some(table) = map.get("style") {
        if table.as_object().is_none() {
            return Err(SlotError::WrongType("style"));
        }
        let parsed = crate::core::style_engine::parse_declarations(table);
        drops.extend(parsed.drops);
        style = parsed.declarations;
    }
    Ok(Span {
        text: text.to_owned(),
        class,
        id,
        style,
    })
}

/// Validate one slot answer against the contract's semantic rules —
/// the gate every [`SlotContent`] crosses, at the port (parse-built)
/// and for hand-built content (the future Rust-side slots). Shape
/// errors cannot exist on a typed [`SlotContent`]; what remains is
/// the span budget, the empty list, and the hex form.
pub fn validate(content: &SlotContent) -> Result<(), SlotError> {
    let SlotContent::Styled { spans } = content else {
        return Ok(());
    };
    if spans.is_empty() {
        return Err(SlotError::EmptySpans);
    }
    if spans.len() > MAX_SPANS_PER_ANSWER {
        return Err(SlotError::TooManySpans);
    }
    for span in spans {
        for declaration in &span.style {
            if let Declaration::Color(SlotColor::Hex(hex)) = declaration {
                // Re-derive through the parser: the hex form is a
                // validated shape, hand-built payloads included.
                SlotColor::parse(hex)?;
            }
            if let Declaration::Background(SlotColor::Hex(hex)) = declaration {
                SlotColor::parse(hex)?;
            }
        }
    }
    Ok(())
}

/// One plugin-opened dialog (dialog-slot spec, grown by input-slot):
/// a title, a message of spans, and what it asks, its [`DialogKind`].
/// A closed keyset per kind — new keys join as additive releases,
/// existing keys never change meaning (the contract's evolution
/// rule, one more tenant).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DialogSpec {
    /// The modal's title bar text.
    pub title: String,
    /// The message: spans, the slot contract's own styled runs.
    pub body: Vec<Span>,
    /// The script's correlation key, echoed in every event this
    /// dialog emits; absent when the script gave none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// What the dialog asks. Under the button kind: one to three
    /// buttons with unique non-empty ids, and a press carries the id
    /// back over [`SLOT_EVENT`].
    pub kind: DialogKind,
}

/// What a dialog asks. Exactly one kind per dialog: the button row
/// (a table with no `kind` word), a text field, or a single-select
/// list. An enum rather than optional fields beside `buttons`, so a
/// table cannot be two kinds at once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DialogKind {
    /// The button row: a press carries the pressed id back.
    Buttons(Vec<DialogButton>),
    /// One text field, seeded with `value` and hinted by
    /// `placeholder`; Enter submits the typed text.
    Input {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
    /// A single-select list in declaration order; a pick carries the
    /// chosen item's id back.
    Pick { items: Vec<DialogItem> },
}

/// One dialog button. The id doubles as the style hook's `#id`; the
/// primary action is the `accent` class now (the shipped `accent`
/// flag is removed — the host builtin rule on `dialog-button.accent`
/// carries the look).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DialogButton {
    /// The press event's `element_id` — the handler's address.
    pub id: String,
    /// The visible label.
    pub label: String,
    /// Space-separated class names — the selector's `.class` parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// The button's inline declarations (the `style` table), parsed
    /// by the engine's validator at the boundary.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style: Vec<Declaration>,
}

/// One pick item (input-slot): the id doubles as the style hook's
/// `#id` and rides a pick back as the event's `element_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DialogItem {
    /// The pick event's `element_id`, the handler's address.
    pub id: String,
    /// The visible row text.
    pub label: String,
    /// Space-separated class names — the selector's `.class` parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// The row's inline declarations (the `style` table), parsed by
    /// the engine's validator at the boundary.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style: Vec<Declaration>,
}

/// One dialog spec's failure, typed — the script's bug, one log
/// line, nothing opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogError {
    /// A key outside the closed vocabulary — on the dialog, a
    /// button, or a pick item.
    UnknownKey(String),
    /// A known key held the wrong shape. The payload is the key's
    /// name (`dialog` itself for a non-object).
    WrongType(&'static str),
    /// The buttons list stood outside one to three.
    BadButtonCount(usize),
    /// Two buttons shared an id — presses would be ambiguous.
    DuplicateButton(String),
    /// A button id stood empty.
    EmptyButtonId,
    /// A body span failed the slot contract's own rules.
    Body(SlotError),
    /// The `kind` word is neither `input` nor `pick`. A table with
    /// no `kind` is the button dialog, so the button kind has no
    /// word of its own.
    BadDialogKind(String),
    /// The items list stood outside one to [`MAX_PICK_ITEMS`].
    BadItemCount(usize),
    /// Two items shared an id, so picks would be ambiguous.
    DuplicateItem(String),
    /// An item id stood empty.
    EmptyItemId,
    /// The `request_id` stood empty: an id that echoes nothing is
    /// no correlation key.
    EmptyRequestId,
    /// The `request_id` ran past [`MAX_REQUEST_ID_CHARS`]. The
    /// payload is the length it had.
    LongRequestId(usize),
}

impl std::fmt::Display for DialogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DialogError::UnknownKey(key) => write!(f, "unknown key '{key}'"),
            DialogError::WrongType(key) => write!(f, "the '{key}' key has the wrong type"),
            DialogError::BadButtonCount(count) => {
                write!(f, "{count} buttons — a dialog carries one to three")
            }
            DialogError::DuplicateButton(id) => {
                write!(f, "two buttons share the id '{id}'")
            }
            DialogError::EmptyButtonId => write!(f, "a button id is empty"),
            DialogError::Body(error) => write!(f, "the body: {error}"),
            DialogError::BadDialogKind(kind) => {
                write!(f, "the kind '{kind}' is neither 'input' nor 'pick'")
            }
            DialogError::BadItemCount(count) => {
                write!(f, "{count} items — a pick carries one to {MAX_PICK_ITEMS}")
            }
            DialogError::DuplicateItem(id) => {
                write!(f, "two items share the id '{id}'")
            }
            DialogError::EmptyItemId => write!(f, "an item id is empty"),
            DialogError::EmptyRequestId => write!(f, "the request_id is empty"),
            DialogError::LongRequestId(len) => {
                write!(
                    f,
                    "the request_id is {len} characters; a request_id carries at most \
                     {MAX_REQUEST_ID_CHARS}"
                )
            }
        }
    }
}

/// The `kind` word as read off a dialog table. It decides which
/// closed keyset the table answers to, so it is read before anything
/// else on the table is.
#[derive(Clone, Copy)]
enum KindWord {
    /// A table with no `kind` word: the button dialog, which has no
    /// word of its own.
    Buttons,
    Input,
    Pick,
}

impl KindWord {
    fn read(map: &serde_json::Map<String, serde_json::Value>) -> Result<Self, DialogError> {
        match map.get("kind") {
            None => Ok(Self::Buttons),
            Some(raw) => match raw.as_str() {
                Some("input") => Ok(Self::Input),
                Some("pick") => Ok(Self::Pick),
                Some(word) => Err(DialogError::BadDialogKind(word.to_owned())),
                None => Err(DialogError::WrongType("kind")),
            },
        }
    }

    /// The keys the dialog table takes under this kind. A key of
    /// another kind is an unknown key here.
    fn keyset(self) -> &'static [&'static str] {
        const BUTTONS: &[&str] = &["title", "body", "buttons", "request_id"];
        const INPUT: &[&str] = &[
            "title",
            "body",
            "kind",
            "request_id",
            "placeholder",
            "value",
        ];
        const PICK: &[&str] = &["title", "body", "kind", "request_id", "items"];
        match self {
            Self::Buttons => BUTTONS,
            Self::Input => INPUT,
            Self::Pick => PICK,
        }
    }
}

/// Parse one dialog spec from its serde form (dialog-slot DS1,
/// input-slot IS1). The `kind` word picks the closed keyset; then
/// the title, the body's spans under the slot contract's own rules,
/// and the optional `request_id`; then the kind's own part. That is
/// the one-to-three button rule with unique non-empty ids, the two
/// optional input strings, or the one-to-[`MAX_PICK_ITEMS`] item
/// rule with unique non-empty ids. The removed styling keys' drops
/// land in `drops` (the caller logs).
pub fn parse_dialog(
    value: &serde_json::Value,
    drops: &mut Vec<String>,
) -> Result<DialogSpec, DialogError> {
    let map = value.as_object().ok_or(DialogError::WrongType("dialog"))?;
    let word = KindWord::read(map)?;
    let keyset = word.keyset();
    for key in map.keys() {
        if !keyset.contains(&key.as_str()) {
            return Err(DialogError::UnknownKey(key.clone()));
        }
    }
    let title = map
        .get("title")
        .and_then(serde_json::Value::as_str)
        .ok_or(DialogError::WrongType("title"))?;
    if title.is_empty() {
        return Err(DialogError::WrongType("title"));
    }
    let body = match map.get("body") {
        Some(raw) => parse_spans(raw, drops).map_err(DialogError::Body)?,
        None => Vec::new(),
    };
    let request_id = parse_request_id(map.get("request_id"))?;
    let kind = match word {
        KindWord::Buttons => DialogKind::Buttons(parse_buttons(map, drops)?),
        KindWord::Input => DialogKind::Input {
            placeholder: optional_string(map, "placeholder")?,
            value: optional_string(map, "value")?,
        },
        KindWord::Pick => DialogKind::Pick {
            items: parse_items(map.get("items"), drops)?,
        },
    };
    Ok(DialogSpec {
        title: title.to_owned(),
        body,
        request_id,
        kind,
    })
}

/// The button kind's part of a dialog table: the `buttons` list,
/// one to three, unique non-empty ids.
fn parse_buttons(
    map: &serde_json::Map<String, serde_json::Value>,
    drops: &mut Vec<String>,
) -> Result<Vec<DialogButton>, DialogError> {
    const BUTTON_KEYS: [&str; 4] = ["id", "label", "class", "style"];
    let Some(buttons) = map.get("buttons") else {
        return Err(DialogError::WrongType("buttons"));
    };
    // Lua's empty table rides as an empty object (see
    // [`parse_spans`]) — zero buttons, the count rule's own error.
    let buttons = match buttons {
        serde_json::Value::Array(buttons) => buttons,
        serde_json::Value::Object(map) if map.is_empty() => {
            return Err(DialogError::BadButtonCount(0));
        }
        _ => return Err(DialogError::WrongType("buttons")),
    };
    if buttons.is_empty() || buttons.len() > 3 {
        return Err(DialogError::BadButtonCount(buttons.len()));
    }
    let mut parsed = Vec::with_capacity(buttons.len());
    let mut seen = std::collections::HashSet::new();
    for button in buttons {
        let map = button.as_object().ok_or(DialogError::WrongType("button"))?;
        for key in map.keys() {
            if key == "accent" {
                drops.push(
                    "ignoring the removed styling key 'accent' on a button; \
                     the 'accent' class replaces it"
                        .to_owned(),
                );
            } else if !BUTTON_KEYS.contains(&key.as_str()) {
                return Err(DialogError::UnknownKey(key.clone()));
            }
        }
        let id = map
            .get("id")
            .and_then(serde_json::Value::as_str)
            .ok_or(DialogError::WrongType("id"))?;
        if id.is_empty() {
            return Err(DialogError::EmptyButtonId);
        }
        if !seen.insert(id.to_owned()) {
            return Err(DialogError::DuplicateButton(id.to_owned()));
        }
        let label = map
            .get("label")
            .and_then(serde_json::Value::as_str)
            .ok_or(DialogError::WrongType("label"))?;
        let (class, style) = parse_hooks(map, drops)?;
        parsed.push(DialogButton {
            id: id.to_owned(),
            label: label.to_owned(),
            class,
            style,
        });
    }
    Ok(parsed)
}

/// The pick kind's part of a dialog table: the `items` list, one to
/// [`MAX_PICK_ITEMS`], unique non-empty ids, in declaration order.
fn parse_items(
    raw: Option<&serde_json::Value>,
    drops: &mut Vec<String>,
) -> Result<Vec<DialogItem>, DialogError> {
    const ITEM_KEYS: [&str; 4] = ["id", "label", "class", "style"];
    let Some(raw) = raw else {
        return Err(DialogError::WrongType("items"));
    };
    // Lua's empty table rides as an empty object (see
    // [`parse_spans`]), so zero items lands on the count rule's own
    // error.
    let items = match raw {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Object(map) if map.is_empty() => {
            return Err(DialogError::BadItemCount(0));
        }
        _ => return Err(DialogError::WrongType("items")),
    };
    // The count rule runs before any allocation, so an oversized
    // list costs nothing to refuse.
    if items.is_empty() || items.len() > MAX_PICK_ITEMS {
        return Err(DialogError::BadItemCount(items.len()));
    }
    let mut parsed = Vec::with_capacity(items.len());
    let mut seen = std::collections::HashSet::new();
    for item in items {
        let map = item.as_object().ok_or(DialogError::WrongType("item"))?;
        for key in map.keys() {
            if !ITEM_KEYS.contains(&key.as_str()) {
                return Err(DialogError::UnknownKey(key.clone()));
            }
        }
        let id = map
            .get("id")
            .and_then(serde_json::Value::as_str)
            .ok_or(DialogError::WrongType("id"))?;
        if id.is_empty() {
            return Err(DialogError::EmptyItemId);
        }
        if !seen.insert(id.to_owned()) {
            return Err(DialogError::DuplicateItem(id.to_owned()));
        }
        let label = map
            .get("label")
            .and_then(serde_json::Value::as_str)
            .ok_or(DialogError::WrongType("label"))?;
        let (class, style) = parse_hooks(map, drops)?;
        parsed.push(DialogItem {
            id: id.to_owned(),
            label: label.to_owned(),
            class,
            style,
        });
    }
    Ok(parsed)
}

/// The optional `request_id`: a non-empty string of at most
/// [`MAX_REQUEST_ID_CHARS`] characters.
fn parse_request_id(raw: Option<&serde_json::Value>) -> Result<Option<String>, DialogError> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let id = raw.as_str().ok_or(DialogError::WrongType("request_id"))?;
    if id.is_empty() {
        return Err(DialogError::EmptyRequestId);
    }
    let length = id.chars().count();
    if length > MAX_REQUEST_ID_CHARS {
        return Err(DialogError::LongRequestId(length));
    }
    Ok(Some(id.to_owned()))
}

/// An optional string key: absent is `None`, and anything but a
/// string is the key's own type error.
fn optional_string(
    map: &serde_json::Map<String, serde_json::Value>,
    key: &'static str,
) -> Result<Option<String>, DialogError> {
    match map.get(key) {
        Some(raw) => raw
            .as_str()
            .map(|text| Some(text.to_owned()))
            .ok_or(DialogError::WrongType(key)),
        None => Ok(None),
    }
}

/// The style hooks a button and a pick item share: the optional
/// `class` and the inline `style` table, parsed by the engine's one
/// validator. A bad entry drops its line, the rest stands.
fn parse_hooks(
    map: &serde_json::Map<String, serde_json::Value>,
    drops: &mut Vec<String>,
) -> Result<(Option<String>, Vec<Declaration>), DialogError> {
    let class = match map.get("class") {
        Some(raw) => Some(
            raw.as_str()
                .ok_or(DialogError::WrongType("class"))?
                .to_owned(),
        ),
        None => None,
    };
    let mut style = Vec::new();
    if let Some(table) = map.get("style") {
        if table.as_object().is_none() {
            return Err(DialogError::WrongType("style"));
        }
        let parsed = crate::core::style_engine::parse_declarations(table);
        drops.extend(parsed.drops);
        style = parsed.declarations;
    }
    Ok((class, style))
}

/// One panel view's row (panel-slot spec): the row's spans — the
/// spec example's own span-keys form parses as a single-span row,
/// the richer `spans` array carries many — and the optional `id`
/// key, the additive escape over the positional default. The style
/// hooks ride the row (`class`, the inline `style` table); the
/// row's numeric `id` doubles as the style hook's `#id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelRow {
    pub spans: Vec<Span>,
    /// The row's own event id, when the script named it; `None`
    /// rides the positional index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    /// Space-separated class names — the selector's `.class` parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// The row's inline declarations (the `style` table), parsed by
    /// the engine's validator at the boundary.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style: Vec<Declaration>,
}

/// One field of a panel view's answer (panel-controls spec): a
/// single-line text input, addressed by its id inside its view. A
/// field is no press target; its events carry `field` as the
/// `element_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelField {
    /// The field's id: non-empty, unique inside its view.
    pub field: String,
    /// The hint painted while the field is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// The text the script puts in the field. The host applies it only
    /// when `set` differs from the last value it applied, so an answer
    /// repeating a constant `value` never wipes what the user typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// The counter `value` travels with: a changed `set` applies
    /// `value`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<u64>,
}

/// One chip of a view's answer (panel-bands spec): a drawn status
/// item, addressed by its id inside its view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelChip {
    /// The chip's id: the press event's `element_id`. Non-empty,
    /// unique inside the view.
    pub chip: String,
    /// The label: plain text, or spans with classes (the row's
    /// existing shape). Exactly one of the two stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spans: Option<Vec<Span>>,
    /// A small trailing label (a count, a state word).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    /// The hover tip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
    /// The style hook: the `chip` element's class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// Clicking copies this value in the shell, with no event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
    /// Clicking runs this host action in the shell, with no event.
    /// At most one of `copy` and `action` stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<ChipAction>,
}

/// What a chip's click does in the shell (panel-bands spec): a
/// closed set, two words today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChipAction {
    ScrollToBottom,
    /// The pasted-images panel's door (py-6 revival): the panel
    /// opens over the active tab, wherever the chip sits.
    OpenImagesPanel,
}

/// One entry of a view's `rows` list: a text row (the button), a
/// field, or a chip. Untagged on the wire like [`PanelContent`]. The
/// three are told apart at the parse by the `field` and `chip` keys,
/// never by serde: a row table carrying either takes its own closed
/// keyset. The chip stands first because untagged serde tries the
/// variants in order, and a chip labelled by `spans` has a text
/// row's shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PanelItem {
    Chip(PanelChip),
    Row(PanelRow),
    Field(PanelField),
}

/// One panel view's answer (panel-slot spec): the additive successor
/// to [`SlotContent`] (the evolution rule) — flat content stays the
/// slot's shapes; panels add rows. Untagged: a bare string or spans
/// table crosses as [`PanelContent::Slot`], a rows table as
/// [`PanelContent::Rows`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PanelContent {
    Slot(SlotContent),
    Rows { rows: Vec<PanelItem> },
}

/// One panel answer's failure, typed — the script's bug, one log
/// line, the view keeps its prior content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelError {
    /// A key outside the closed vocabulary — on the rows table or a
    /// row.
    UnknownKey(String),
    /// A known key held the wrong shape (`content` itself for a
    /// non-table).
    WrongType(&'static str),
    /// Two rows shared the script-named id — presses would be
    /// ambiguous.
    DuplicateRowId(u32),
    /// A field row's id was the empty string.
    EmptyFieldId,
    /// Two fields of one view shared an id — their events would be
    /// ambiguous.
    DuplicateFieldId(String),
    /// A field row carried `value` without `set`, or `set` without
    /// `value`: the two travel together.
    LoneFieldKey(&'static str),
    /// A row span failed the slot contract's own rules.
    Body(SlotError),
    /// A chip's id was the empty string.
    EmptyChipId,
    /// Two chips of one view shared an id — their presses would be
    /// ambiguous.
    DuplicateChipId(String),
    /// A chip carried both `text` and `spans`, or neither.
    ChipLabel,
    /// A chip carried both `copy` and `action`: a click does one.
    ChipClick,
    /// A chip's `action` named a word outside the closed set.
    UnknownChipAction(String),
}

impl std::fmt::Display for PanelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PanelError::UnknownKey(key) => write!(f, "unknown key '{key}'"),
            PanelError::WrongType(key) => write!(f, "the '{key}' key has the wrong type"),
            PanelError::DuplicateRowId(id) => write!(f, "two rows share the id {id}"),
            PanelError::EmptyFieldId => write!(f, "a field's id is empty"),
            PanelError::DuplicateFieldId(id) => write!(f, "two fields share the id '{id}'"),
            PanelError::LoneFieldKey(key) => write!(
                f,
                "a field's '{key}' key stands alone: 'value' and 'set' travel together"
            ),
            PanelError::Body(error) => write!(f, "a row: {error}"),
            PanelError::EmptyChipId => write!(f, "a chip's id is empty"),
            PanelError::DuplicateChipId(id) => write!(f, "two chips share the id '{id}'"),
            PanelError::ChipLabel => {
                write!(f, "a chip needs exactly one of 'text' and 'spans'")
            }
            PanelError::ChipClick => write!(
                f,
                "a chip's 'copy' and 'action' stand together; a click does one"
            ),
            PanelError::UnknownChipAction(word) => write!(f, "unknown chip action '{word}'"),
        }
    }
}

/// Parse one panel answer from its serde form (panel-slot, PS1):
/// the slot's own shapes pass through; a rows table parses each row
/// in both its forms — the spec example's span-keys row (one span)
/// and the spans-array row — and a row carrying `field` as a field
/// row (panel-controls), under its own keyset. The removed styling
/// keys' drops land in `drops` (the caller logs).
pub fn parse_panel_content(
    value: &serde_json::Value,
    drops: &mut Vec<String>,
) -> Result<PanelContent, PanelError> {
    let Some(map) = value.as_object() else {
        // A bare string (or anything non-table): the slot's own rules
        // decide, and the answer rides the Slot arm.
        let content = parse_content(value, drops).map_err(PanelError::Body)?;
        return Ok(PanelContent::Slot(content));
    };
    let Some(rows) = map.get("rows") else {
        // No rows key: the slot's own shapes (kind/spans/string) and
        // their own closed keyset decide.
        let content = parse_content(value, drops).map_err(PanelError::Body)?;
        return Ok(PanelContent::Slot(content));
    };
    for key in map.keys() {
        if key != "rows" && key != "kind" {
            return Err(PanelError::UnknownKey(key.clone()));
        }
    }
    Ok(PanelContent::Rows {
        rows: parse_panel_rows(rows, drops)?,
    })
}

/// Parse a `rows` table's rows (panel-slot PS1): each row in both its
/// forms, the spec example's span-keys row and the spans-array row, a
/// row carrying `field` as a field row (panel-controls), and a row
/// carrying `chip` as a chip (panel-bands), each under its own closed
/// keyset. The removed styling keys' drops land in `drops` (the caller
/// logs). A `rows` that is not an array is the `rows` type error.
pub fn parse_panel_rows(
    rows: &serde_json::Value,
    drops: &mut Vec<String>,
) -> Result<Vec<PanelItem>, PanelError> {
    const ROW_KEYS: [&str; 5] = ["id", "spans", "text", "class", "style"];
    let rows = rows.as_array().ok_or(PanelError::WrongType("rows"))?;
    let mut parsed = Vec::with_capacity(rows.len());
    let mut seen = std::collections::HashSet::new();
    let mut seen_fields = std::collections::HashSet::new();
    let mut seen_chips = std::collections::HashSet::new();
    for row in rows {
        let map = row.as_object().ok_or(PanelError::WrongType("row"))?;
        if map.contains_key("chip") {
            // A chip row: its own keyset, its own refusals.
            let chip = parse_chip(map, drops)?;
            if !seen_chips.insert(chip.chip.clone()) {
                return Err(PanelError::DuplicateChipId(chip.chip));
            }
            parsed.push(PanelItem::Chip(chip));
            continue;
        }
        if map.contains_key("field") {
            // A field row: its own keyset, its own refusals.
            let field = parse_field(map)?;
            if !seen_fields.insert(field.field.clone()) {
                return Err(PanelError::DuplicateFieldId(field.field));
            }
            parsed.push(PanelItem::Field(field));
            continue;
        }
        for key in map.keys() {
            if REMOVED_STYLING_KEYS.contains(&key.as_str()) {
                drops.push(format!(
                    "ignoring the removed styling key '{key}' on a row; \
                     the 'style' hook replaces it"
                ));
            } else if !ROW_KEYS.contains(&key.as_str()) {
                return Err(PanelError::UnknownKey(key.clone()));
            }
        }
        let spans = if let Some(raw) = map.get("spans") {
            parse_spans(raw, drops).map_err(PanelError::Body)?
        } else {
            // The spec example's form: span keys on the row
            // (plus the row's own `id`, which is no span's) —
            // one span, the styled rules for its keys. A row
            // with no text key at all is an empty row (the
            // shape error), a wrong-shaped text the type error.
            if !map.contains_key("text") {
                return Err(PanelError::WrongType("row"));
            }
            let span = Span {
                text: map
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .ok_or(PanelError::Body(SlotError::WrongType("text")))?
                    .to_owned(),
                class: None,
                id: None,
                style: Vec::new(),
            };
            vec![span]
        };
        let id = match map.get("id") {
            Some(raw) => Some(
                u32::try_from(raw.as_u64().ok_or(PanelError::WrongType("id"))?)
                    .map_err(|_| PanelError::WrongType("id"))?,
            ),
            None => None,
        };
        if let Some(id) = id
            && !seen.insert(id)
        {
            return Err(PanelError::DuplicateRowId(id));
        }
        let class = match map.get("class") {
            Some(raw) => Some(
                raw.as_str()
                    .ok_or(PanelError::WrongType("class"))?
                    .to_owned(),
            ),
            None => None,
        };
        let mut style = Vec::new();
        if let Some(table) = map.get("style") {
            if table.as_object().is_none() {
                return Err(PanelError::WrongType("style"));
            }
            let parsed = crate::core::style_engine::parse_declarations(table);
            drops.extend(parsed.drops);
            style = parsed.declarations;
        }
        parsed.push(PanelItem::Row(PanelRow {
            spans,
            id,
            class,
            style,
        }));
    }
    Ok(parsed)
}

/// A field row's closed keyset (panel-controls spec): the text row's
/// keys are not a field's, and the reverse.
const FIELD_KEYS: [&str; 4] = ["field", "placeholder", "value", "set"];

/// Parse one field row (panel-controls spec): `field` a non-empty
/// string, `placeholder` and `value` strings when they stand, `set` a
/// non-negative whole number, and `value` and `set` standing together
/// or not at all. Each refusal is typed, so the caller's one line
/// names the script's bug and the whole answer is rejected.
fn parse_field(map: &serde_json::Map<String, serde_json::Value>) -> Result<PanelField, PanelError> {
    for key in map.keys() {
        if !FIELD_KEYS.contains(&key.as_str()) {
            return Err(PanelError::UnknownKey(key.clone()));
        }
    }
    let field = map
        .get("field")
        .and_then(serde_json::Value::as_str)
        .ok_or(PanelError::WrongType("field"))?
        .to_owned();
    if field.is_empty() {
        return Err(PanelError::EmptyFieldId);
    }
    let placeholder = string_key(map, "placeholder")?;
    let value = string_key(map, "value")?;
    let set = match map.get("set") {
        Some(raw) => Some(raw.as_u64().ok_or(PanelError::WrongType("set"))?),
        None => None,
    };
    if value.is_some() != set.is_some() {
        return Err(PanelError::LoneFieldKey(if value.is_some() {
            "value"
        } else {
            "set"
        }));
    }
    Ok(PanelField {
        field,
        placeholder,
        value,
        set,
    })
}

/// An optional string key of a row's closed keyset: its text when it
/// stands, `None` when it is absent, and the key's own type error when
/// it stands as anything but a string.
fn string_key(
    map: &serde_json::Map<String, serde_json::Value>,
    key: &'static str,
) -> Result<Option<String>, PanelError> {
    match map.get(key) {
        Some(raw) => raw
            .as_str()
            .map(|text| Some(text.to_owned()))
            .ok_or(PanelError::WrongType(key)),
        None => Ok(None),
    }
}

/// A chip row's closed keyset (panel-bands spec): the label is
/// `text` or `spans`, and a text row's other keys are not a chip's.
const CHIP_KEYS: [&str; 8] = [
    "chip", "text", "spans", "badge", "tip", "class", "copy", "action",
];

/// Parse one chip row (panel-bands spec): `chip` a non-empty string,
/// exactly one of `text` and `spans` as the label, the four text keys
/// strings when they stand, `action` a word of the closed set, and
/// `copy` and `action` never together. The removed styling keys'
/// leniency is a text row's alone: a chip's keyset is closed. Each
/// refusal is typed, so the caller's one line names the script's bug
/// and the whole answer is rejected.
fn parse_chip(
    map: &serde_json::Map<String, serde_json::Value>,
    drops: &mut Vec<String>,
) -> Result<PanelChip, PanelError> {
    for key in map.keys() {
        if !CHIP_KEYS.contains(&key.as_str()) {
            return Err(PanelError::UnknownKey(key.clone()));
        }
    }
    let chip = map
        .get("chip")
        .and_then(serde_json::Value::as_str)
        .ok_or(PanelError::WrongType("chip"))?
        .to_owned();
    if chip.is_empty() {
        return Err(PanelError::EmptyChipId);
    }
    let text = string_key(map, "text")?;
    if text.is_some() == map.contains_key("spans") {
        return Err(PanelError::ChipLabel);
    }
    let spans = match map.get("spans") {
        Some(raw) => Some(parse_spans(raw, drops).map_err(PanelError::Body)?),
        None => None,
    };
    let badge = string_key(map, "badge")?;
    let tip = string_key(map, "tip")?;
    let class = string_key(map, "class")?;
    let copy = string_key(map, "copy")?;
    let action = match map.get("action") {
        Some(raw) => Some(match raw.as_str().ok_or(PanelError::WrongType("action"))? {
            "scroll_to_bottom" => ChipAction::ScrollToBottom,
            "open_images_panel" => ChipAction::OpenImagesPanel,
            word => return Err(PanelError::UnknownChipAction(word.to_owned())),
        }),
        None => None,
    };
    if copy.is_some() && action.is_some() {
        return Err(PanelError::ChipClick);
    }
    Ok(PanelChip {
        chip,
        text,
        spans,
        badge,
        tip,
        class,
        copy,
        action,
    })
}

/// One interactive slot's report, riding [`SLOT_EVENT`] over the bus:
/// which surface's slot, which element inside its content, which
/// interaction. The payload's four keys are closed — a handler
/// receives exactly these and nothing else (the headless proof is
/// this module's event-path test). A dialog's answer adds up to two
/// optional keys. No other event carries `request_id`; a panel
/// field's `input:change` and `input:submit` carry `value` (the
/// second event-path test), and a panel chip's `chip:press` carries
/// neither.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotEvent {
    /// The slot surface that produced the event (`"status"`,
    /// `"dialog"`, … — additive as surfaces land).
    pub surface: String,
    /// The slot's registration id — the segment name, the dialog id.
    pub slot: String,
    /// The element inside the slot's content the interaction hit.
    pub element_id: String,
    /// The interaction kind — the consumer surfaces grow their own
    /// closed sets (`press`, `dismiss`, …) as they land.
    pub kind: String,
    /// The dialog's `request_id`, echoed in every event that dialog
    /// emits; absent when the script gave none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// What the user typed: it rides `input:submit`, on the dialog
    /// and on a panel field, and a panel field's `input:change`;
    /// absent on every other kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[cfg(test)]
mod tests;
