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
mod tests {
    use super::*;
    use crate::core::lua_host::{HostEvent, LuaHost};
    use serde_json::json;
    use std::fmt::Write as _;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    /// A per-test scratch directory under the system temp dir with a
    /// process- and test-unique name, removed (best-effort) on drop.
    /// Std only, the lua-host tests' own shape — the event fixture
    /// needs a plugins dir and nothing else.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let unique = format!(
                "dropterm-slots-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            );
            let path = std::env::temp_dir().join(unique);
            fs::create_dir_all(&path).expect("create scratch dir");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    /// The bus port every fixture script opens first.
    const PORT: &str = "local d = require('dropterm')";

    /// The event fixture's handler: one registered `slot-event`
    /// listener that verifies the payload's key count and every
    /// documented value in Lua — the no-extras half the Rust-side
    /// four-keys pin cannot see — and prints its verdict, forwarded
    /// one line per print.
    const LISTENER: &str = "\
d.on('slot-event', function(p)
  local n = 0
  for _ in pairs(p) do n = n + 1 end
  if n == 4
     and p.surface == 'status'
     and p.slot == 'net'
     and p.element_id == 'toggle'
     and p.kind == 'press' then
    print('slot-event payload exact')
  else
    print('slot-event payload wrong: count=' .. n)
  end
end)";

    /// Poll the host's outbound stream via the tick's own
    /// [`LuaHost::try_event`] drain until a log line matching
    /// `wanted` lands (the match included) or the deadline passes —
    /// the query surfaces' wait-for-the-reply rule, no silence
    /// heuristic.
    fn log_until(host: &LuaHost, wanted: impl Fn(&str) -> bool, timeout: Duration) -> Vec<String> {
        let deadline = Instant::now() + timeout;
        let mut lines = Vec::new();
        loop {
            match host.try_event() {
                Some(HostEvent::Log(line)) => {
                    let hit = wanted(&line);
                    lines.push(line);
                    if hit {
                        return lines;
                    }
                }
                Some(_) => {}
                None => {
                    if Instant::now() >= deadline {
                        return lines;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    // --- the byte-compat pin ---

    #[test]
    fn a_string_answer_serializes_to_todays_exact_bytes() {
        // Today's `text: String` crossed as a bare JSON string; the
        // untagged Text variant must produce the identical bytes or
        // every future serializer of the widened field breaks the
        // wire.
        let bytes = serde_json::to_vec(&SlotContent::Text("cwd is /home/u/src".to_owned()))
            .expect("a text answer serializes");
        assert_eq!(
            bytes,
            b"\"cwd is /home/u/src\"".as_slice(),
            "the string shape serializes as a bare string, today's exact bytes"
        );
    }

    #[test]
    fn a_string_answer_round_trips_through_serde() {
        let content = SlotContent::Text("branch ok".to_owned());
        let bytes = serde_json::to_vec(&content).expect("serializes");
        let back: SlotContent =
            serde_json::from_slice(&bytes).expect("the bare string parses back");
        assert_eq!(back, content);
    }

    #[test]
    fn a_styled_answer_round_trips_through_serde() {
        let content = SlotContent::Styled {
            spans: vec![
                Span {
                    text: " 1.2 MB/s".to_owned(),
                    class: None,
                    id: None,
                    style: vec![
                        Declaration::Color(SlotColor::parse("accent").expect("a token parses")),
                        Declaration::Icon("arrow-down".to_owned()),
                    ],
                },
                Span {
                    text: "↑".to_owned(),
                    class: None,
                    id: None,
                    style: vec![Declaration::Color(
                        SlotColor::parse("#1f9e7b").expect("a hex parses"),
                    )],
                },
            ],
        };
        let bytes = serde_json::to_vec(&content).expect("serializes");
        let back: SlotContent =
            serde_json::from_slice(&bytes).expect("the styled shape parses back");
        assert_eq!(back, content);
    }

    #[test]
    fn absent_span_keys_serialize_absent_not_null() {
        // The Lua vocabulary's shape: an unset color/icon is an
        // absent key, never a null — the handler-facing shape the
        // docs pin.
        let bytes = serde_json::to_vec(&Span {
            text: "x".to_owned(),
            class: None,
            id: None,
            style: Vec::new(),
        })
        .expect("a bare span serializes");
        assert_eq!(bytes, br#"{"text":"x"}"#.as_slice());
    }

    // --- SlotColor ---

    #[test]
    fn a_theme_token_and_a_hex_color_both_parse() {
        assert_eq!(
            SlotColor::parse("accent").expect("a token parses"),
            SlotColor::Token("accent".to_owned())
        );
        assert_eq!(
            SlotColor::parse("#1f9e7b").expect("a hex parses"),
            SlotColor::Hex("#1f9e7b".to_owned())
        );
    }

    #[test]
    fn a_malformed_hex_is_rejected() {
        // Only `#`-prefixed strings carry a syntax rule: exactly
        // `#rrggbb`. Anything else is a theme token, carried verbatim
        // — an unknown token degrades at the painter, like an
        // unknown icon name.
        for raw in ["#gg", "#12", "#12345", "#1234567", "#"] {
            let error = SlotColor::parse(raw).expect_err("a malformed color rejects");
            assert_eq!(error, SlotError::BadColor(raw.to_owned()));
        }
    }

    #[test]
    fn a_color_round_trips_as_its_raw_string() {
        for raw in ["accent", "#1f9e7b"] {
            let color = SlotColor::parse(raw).expect("parses");
            let bytes = serde_json::to_vec(&color).expect("serializes");
            assert_eq!(
                bytes,
                format!("\"{raw}\"").into_bytes().as_slice(),
                "the color crosses as its own string"
            );
        }
    }

    // --- the closed keyset ---

    #[test]
    fn an_unknown_span_key_yields_unknown_key() {
        let error = parse_content(
            &json!({
                "kind": "styled",
                "spans": [{ "text": "x", "bogus": 1 }],
            }),
            &mut Vec::new(),
        )
        .expect_err("an unknown span key rejects");
        assert_eq!(error, SlotError::UnknownKey("bogus".to_owned()));
    }

    #[test]
    fn an_unknown_content_key_yields_unknown_key() {
        let error = parse_content(
            &json!({
                "kind": "styled",
                "spans": [{ "text": "x" }],
                "bogus": true,
            }),
            &mut Vec::new(),
        )
        .expect_err("an unknown content key rejects");
        assert_eq!(error, SlotError::UnknownKey("bogus".to_owned()));
    }

    #[test]
    fn a_non_string_text_yields_wrong_type() {
        let error = parse_content(
            &json!({
                "kind": "styled",
                "spans": [{ "text": 3 }],
            }),
            &mut Vec::new(),
        )
        .expect_err("a numeric text rejects");
        assert_eq!(error, SlotError::WrongType("text"));
    }

    #[test]
    fn a_wrong_shaped_hook_yields_wrong_type() {
        // The hooks' own shapes are strict: a non-string class, id,
        // or non-table style is the standing type error. The removed
        // styling keys have no shape rule — they drop with one line.
        let error = parse_content(
            &json!({
                "kind": "styled",
                "spans": [{ "text": "x", "class": ["warn"] }],
            }),
            &mut Vec::new(),
        )
        .expect_err("a non-string class rejects");
        assert_eq!(error, SlotError::WrongType("class"));
        let error = parse_content(
            &json!({
                "kind": "styled",
                "spans": [{ "text": "x", "id": 7 }],
            }),
            &mut Vec::new(),
        )
        .expect_err("a non-string id rejects");
        assert_eq!(error, SlotError::WrongType("id"));
        let error = parse_content(
            &json!({
                "kind": "styled",
                "spans": [{ "text": "x", "style": "bold" }],
            }),
            &mut Vec::new(),
        )
        .expect_err("a non-table style rejects");
        assert_eq!(error, SlotError::WrongType("style"));
        // The removed keys: one line each, the rest renders.
        let mut drops = Vec::new();
        let content = parse_content(
            &json!({
                "kind": "styled",
                "spans": [{ "text": "x", "color": ["accent"], "icon": { "name": "x" } }],
            }),
            &mut drops,
        )
        .expect("the removed keys never reject");
        assert!(drops.len() == 2, "{drops:?}");
        assert!(matches!(content, SlotContent::Styled { .. }));
    }

    #[test]
    fn a_span_that_is_not_an_object_yields_wrong_type() {
        let error = parse_content(
            &json!({
                "kind": "styled",
                "spans": ["plain"],
            }),
            &mut Vec::new(),
        )
        .expect_err("a non-object span rejects");
        assert_eq!(error, SlotError::WrongType("span"));
    }

    #[test]
    fn a_missing_or_wrong_shaped_spans_array_yields_wrong_type() {
        let error = parse_content(&json!({ "kind": "styled" }), &mut Vec::new())
            .expect_err("a missing spans key rejects");
        assert_eq!(error, SlotError::MissingSpans);
        let error = parse_content(&json!({ "spans": "x" }), &mut Vec::new())
            .expect_err("a non-array spans rejects");
        assert_eq!(error, SlotError::WrongType("spans"));
    }

    #[test]
    fn a_non_string_non_object_content_yields_wrong_type() {
        for raw in [json!(42), json!(true), json!([1, 2])] {
            let error =
                parse_content(&raw, &mut Vec::new()).expect_err("a non-content shape rejects");
            assert_eq!(error, SlotError::WrongType("content"), "for {raw}");
        }
    }

    // --- the semantic rules ---

    #[test]
    fn empty_spans_yield_empty_spans() {
        let error = validate(&SlotContent::Styled { spans: vec![] })
            .expect_err("an empty spans list rejects");
        assert_eq!(error, SlotError::EmptySpans);
        let error =
            parse_content(&json!({ "spans": [] }), &mut Vec::new()).expect_err("and at the parse");
        assert_eq!(error, SlotError::EmptySpans);
        // Lua's empty table serializes as an empty object — the only
        // empty list a script can write — so it parses as the empty
        // list and lands on the same rule.
        let error = parse_content(&json!({ "spans": {} }), &mut Vec::new())
            .expect_err("the Lua empty table");
        assert_eq!(error, SlotError::EmptySpans);
    }

    #[test]
    fn too_many_spans_yield_too_many_spans() {
        assert_eq!(MAX_SPANS_PER_ANSWER, 16, "the picked budget stands");
        let spans: Vec<Span> = (0..MAX_SPANS_PER_ANSWER as u64)
            .map(|n| Span {
                text: n.to_string(),
                class: None,
                id: None,
                style: Vec::new(),
            })
            .collect();
        assert!(
            validate(&SlotContent::Styled {
                spans: spans.clone()
            })
            .is_ok(),
            "exactly the budget validates"
        );
        let error = validate(&SlotContent::Styled {
            spans: spans
                .into_iter()
                .chain(std::iter::once(Span {
                    text: "over".to_owned(),
                    class: None,
                    id: None,
                    style: Vec::new(),
                }))
                .collect(),
        })
        .expect_err("one past the budget rejects");
        assert_eq!(error, SlotError::TooManySpans);
    }

    #[test]
    fn a_bad_hex_on_a_hand_built_span_yields_bad_color() {
        // Hex is a validated form, but the enum's payloads stay
        // constructible — validate is the gate that catches a hand
        // built bad literal.
        let content = SlotContent::Styled {
            spans: vec![Span {
                text: "x".to_owned(),
                class: None,
                id: None,
                style: vec![Declaration::Color(SlotColor::Hex("#gg".to_owned()))],
            }],
        };
        let error = validate(&content).expect_err("a bad hex rejects");
        assert_eq!(error, SlotError::BadColor("#gg".to_owned()));
    }

    #[test]
    fn a_bad_kind_yields_bad_kind() {
        let error = parse_content(
            &json!({
                "kind": "fancy",
                "spans": [{ "text": "x" }],
            }),
            &mut Vec::new(),
        )
        .expect_err("an unknown kind rejects");
        assert_eq!(error, SlotError::BadKind("fancy".to_owned()));
    }

    // --- the valid shapes ---

    #[test]
    fn the_both_shapes_validate() {
        assert_eq!(
            validate(&SlotContent::Text("fine".to_owned())),
            Ok(()),
            "a text answer is always valid"
        );
        assert_eq!(
            validate(&SlotContent::Styled {
                spans: vec![Span {
                    text: " 1.2 MB/s".to_owned(),
                    class: None,
                    id: None,
                    style: vec![
                        Declaration::Color(SlotColor::parse("accent").expect("parses")),
                        Declaration::Icon("arrow-down".to_owned()),
                    ],
                }]
            }),
            Ok(()),
            "a well-formed styled answer validates"
        );
    }

    #[test]
    fn a_bare_string_parses_as_a_text_answer() {
        assert_eq!(
            parse_content(&json!("cwd is /home/u/src"), &mut Vec::new()).expect("parses"),
            SlotContent::Text("cwd is /home/u/src".to_owned())
        );
    }

    #[test]
    fn a_styled_payload_parses_to_the_typed_content() {
        // The hook model (style-engine SE2): the span's styling rides
        // `class`/`id`/`style` — the engine's validator parsed the
        // inline table at the boundary.
        let mut drops = Vec::new();
        let content = parse_content(
            &json!({
                "kind": "styled",
                "spans": [
                    { "text": " 1.2 MB/s", "class": "net metric", "id": "rx",
                      "style": { "font-weight": "bold", "color": "accent" } },
                ],
            }),
            &mut drops,
        )
        .expect("the spec's example parses");
        assert!(drops.is_empty(), "{drops:?}");
        assert_eq!(
            content,
            SlotContent::Styled {
                spans: vec![Span {
                    text: " 1.2 MB/s".to_owned(),
                    class: Some("net metric".to_owned()),
                    id: Some("rx".to_owned()),
                    style: vec![
                        Declaration::Weight(crate::core::style_engine::FontWeight::Bold),
                        Declaration::Color(SlotColor::Token("accent".to_owned())),
                    ],
                }]
            }
        );
    }

    #[test]
    fn a_span_carrying_a_removed_styling_key_costs_one_line_and_the_rest_renders() {
        // The break (style-engine spec): `color`/`icon` on a span are
        // removed keys — one line each, the key ignored, the rest of
        // the span renders.
        let mut drops = Vec::new();
        let content = parse_content(
            &json!({
                "kind": "styled",
                "spans": [
                    { "text": " 1.2 MB/s", "color": "accent", "icon": "arrow-down" },
                ],
            }),
            &mut drops,
        )
        .expect("the span parses by its hooks alone");
        let SlotContent::Styled { spans } = content else {
            panic!("parses");
        };
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].text, " 1.2 MB/s");
        assert_eq!(
            spans[0].style,
            Vec::new(),
            "the removed keys leave no style"
        );
        assert_eq!(
            drops,
            vec![
                "ignoring the removed styling key 'color' on a span; \
                 the 'style' hook replaces it"
                    .to_owned(),
                "ignoring the removed styling key 'icon' on a span; \
                 the 'style' hook replaces it"
                    .to_owned(),
            ]
        );
    }

    // --- the event path (the headless proof, slot-contract SL3) ---

    /// The documented payload crosses the existing emit arm: a
    /// registered `dropterm.on('slot-event', …)` handler receives
    /// exactly the four documented keys, no extras, values intact —
    /// proven in Lua, where the key count is observable. The first
    /// producer is `dialog-slot`; this task ships the contract's
    /// proof, nothing UI-side, no new inbound host arm.
    #[test]
    fn the_slot_event_crosses_the_bus_with_exactly_its_documented_payload() {
        let dir = TempDir::new("slot-event");
        fs::create_dir_all(dir.0.join("listener")).expect("the plugin dir");
        fs::write(
            dir.0.join("listener").join("plugin.lua"),
            format!("{PORT}\n{LISTENER}"),
        )
        .expect("the fixture writes");
        let host = LuaHost::new(&dir.0);
        let event = SlotEvent {
            surface: "status".to_owned(),
            slot: "net".to_owned(),
            element_id: "toggle".to_owned(),
            kind: "press".to_owned(),
            request_id: None,
            value: None,
        };
        // The existing LuaHostHandle::emit arm — the event-hooks
        // precedent, no new inbound host command.
        host.handle().emit(
            SLOT_EVENT,
            serde_json::to_value(&event).expect("the payload serializes"),
        );
        let lines = log_until(
            &host,
            |line| line.contains("slot-event payload"),
            Duration::from_secs(5),
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("slot-event payload exact")),
            "the handler must receive exactly the four documented keys with their values: {lines:?}"
        );
    }

    /// The input and pick words' fixture: one `slot-event` listener
    /// that prints each payload's kind and its sorted key list, so
    /// the Rust side asserts the count and the names in Lua, where
    /// both are observable.
    const KEY_LIST_LISTENER: &str = "\
d.on('slot-event', function(p)
  local keys = {}
  for key in pairs(p) do keys[#keys + 1] = key end
  table.sort(keys)
  print(p.kind .. ' carries ' .. table.concat(keys, ' '))
end)";

    #[test]
    fn the_input_and_pick_words_cross_the_bus_with_their_documented_keys() {
        let dir = TempDir::new("dialog-kinds");
        fs::create_dir_all(dir.0.join("listener")).expect("the plugin dir");
        fs::write(
            dir.0.join("listener").join("plugin.lua"),
            format!("{PORT}\n{KEY_LIST_LISTENER}"),
        )
        .expect("the fixture writes");
        let host = LuaHost::new(&dir.0);
        let dialog_event = |kind: &str, request_id: Option<&str>, value: Option<&str>| SlotEvent {
            surface: "dialog".to_owned(),
            slot: "dialog".to_owned(),
            element_id: String::new(),
            kind: kind.to_owned(),
            request_id: request_id.map(str::to_owned),
            value: value.map(str::to_owned),
        };
        let events = [
            dialog_event("input:submit", Some("new-branch"), Some("feature/x")),
            dialog_event("input:dismiss", Some("new-branch"), None),
            dialog_event("pick:select", Some("pick-target"), None),
            dialog_event("pick:dismiss", Some("pick-target"), None),
            dialog_event("input:submit", None, Some("feature/x")),
            dialog_event("pick:select", None, None),
            dialog_event("press", None, None),
        ];
        for event in &events {
            host.handle().emit(
                SLOT_EVENT,
                serde_json::to_value(event).expect("the payload serializes"),
            );
        }
        // The host thread dispatches in order, so the last word ends
        // the run: `press` is the only event carrying that kind.
        let lines = log_until(
            &host,
            |line| line.contains("press carries"),
            Duration::from_secs(5),
        );
        let carried: Vec<&str> = lines
            .iter()
            .filter_map(|line| line.split_once(" carries ").map(|(_, keys)| keys))
            .collect();
        assert_eq!(
            carried,
            [
                "element_id kind request_id slot surface value",
                "element_id kind request_id slot surface",
                "element_id kind request_id slot surface",
                "element_id kind request_id slot surface",
                "element_id kind slot surface value",
                "element_id kind slot surface",
                "element_id kind slot surface",
            ],
            "each word carries exactly its documented keys, in dispatch order"
        );
    }

    // --- the dialog vocabulary (dialog-slot, DS1) ---

    #[test]
    fn a_dialog_spec_parses_with_its_defaults() {
        // The hook model (style-engine SE2): the primary action is
        // the `accent` class; the shipped `accent` flag costs one
        // line and is ignored.
        let mut drops = Vec::new();
        let spec = parse_dialog(
            &json!({
                "title": "Build finished",
                "body": [{ "text": "done in 12.4s", "style": { "color": "green" } }],
                "buttons": [
                    { "id": "restart", "label": "Restart", "accent": true, "class": "accent" },
                    { "id": "dismiss", "label": "Dismiss" },
                ],
            }),
            &mut drops,
        )
        .expect("the spec's example parses");
        assert_eq!(spec.title, "Build finished");
        assert_eq!(spec.body.len(), 1);
        assert_eq!(spec.body[0].text, "done in 12.4s");
        assert_eq!(
            spec.body[0].style,
            vec![Declaration::Color(SlotColor::Token("green".to_owned()))]
        );
        let DialogKind::Buttons(buttons) = &spec.kind else {
            panic!("a table with no kind word is the button dialog");
        };
        assert_eq!(buttons.len(), 2);
        assert_eq!(
            buttons[0].class,
            Some("accent".to_owned()),
            "the accent class parses"
        );
        assert!(buttons[1].class.is_none());
        assert_eq!(
            drops,
            vec![
                "ignoring the removed styling key 'accent' on a button; \
                 the 'accent' class replaces it"
                    .to_owned()
            ]
        );
    }

    #[test]
    fn a_dialog_without_a_body_parses_empty() {
        // The minimal dialog: a title and one button. The body key is
        // optional; absent parses empty.
        let spec = parse_dialog(
            &json!({
                "title": "Ping",
                "buttons": [{ "id": "ok", "label": "OK" }],
            }),
            &mut Vec::new(),
        )
        .expect("parses");
        assert!(spec.body.is_empty());
        let DialogKind::Buttons(buttons) = &spec.kind else {
            panic!("a table with no kind word is the button dialog");
        };
        assert_eq!(buttons.len(), 1);
    }

    #[test]
    fn every_dialog_bad_shape_yields_its_typed_error() {
        // 0 buttons and 4 buttons.
        let error = parse_dialog(
            &json!({
                "title": "t", "buttons": [],
            }),
            &mut Vec::new(),
        )
        .expect_err("zero buttons");
        assert_eq!(error, DialogError::BadButtonCount(0));
        let error = parse_dialog(
            &json!({
                "title": "t",
                "buttons": [
                    { "id": "a", "label": "A" }, { "id": "b", "label": "B" },
                    { "id": "c", "label": "C" }, { "id": "d", "label": "D" },
                ],
            }),
            &mut Vec::new(),
        )
        .expect_err("four buttons");
        assert_eq!(error, DialogError::BadButtonCount(4));

        // An unknown key on the dialog table and on a button.
        let error = parse_dialog(
            &json!({
                "title": "t", "bogus": 1,
                "buttons": [{ "id": "a", "label": "A" }],
            }),
            &mut Vec::new(),
        )
        .expect_err("unknown dialog key");
        assert_eq!(error, DialogError::UnknownKey("bogus".to_owned()));
        let error = parse_dialog(
            &json!({
                "title": "t",
                "buttons": [{ "id": "a", "label": "A", "bogus": 1 }],
            }),
            &mut Vec::new(),
        )
        .expect_err("unknown button key");
        assert_eq!(error, DialogError::UnknownKey("bogus".to_owned()));

        // A non-string label and a missing title.
        let error = parse_dialog(
            &json!({
                "title": "t",
                "buttons": [{ "id": "a", "label": 3 }],
            }),
            &mut Vec::new(),
        )
        .expect_err("non-string label");
        assert_eq!(error, DialogError::WrongType("label"));

        // Duplicate and empty button ids.
        let error = parse_dialog(
            &json!({
                "title": "t",
                "buttons": [
                    { "id": "a", "label": "A" }, { "id": "a", "label": "B" },
                ],
            }),
            &mut Vec::new(),
        )
        .expect_err("duplicate ids");
        assert_eq!(error, DialogError::DuplicateButton("a".to_owned()));
        let error = parse_dialog(
            &json!({
                "title": "t",
                "buttons": [{ "id": "", "label": "A" }],
            }),
            &mut Vec::new(),
        )
        .expect_err("empty id");
        assert_eq!(error, DialogError::EmptyButtonId);

        // A body span failing the slot contract's own rules.
        let error = parse_dialog(
            &json!({
                "title": "t",
                "body": [{ "text": "x", "bogus": 1 }],
                "buttons": [{ "id": "a", "label": "A" }],
            }),
            &mut Vec::new(),
        )
        .expect_err("bad body span");
        assert_eq!(
            error,
            DialogError::Body(SlotError::UnknownKey("bogus".to_owned()))
        );

        // A non-object and a missing title.
        assert_eq!(
            parse_dialog(&json!(42), &mut Vec::new()).expect_err("non-object"),
            DialogError::WrongType("dialog")
        );
        assert_eq!(
            parse_dialog(
                &json!({ "buttons": [{ "id": "a", "label": "A" }] }),
                &mut Vec::new()
            )
            .expect_err("missing title"),
            DialogError::WrongType("title")
        );
    }

    #[test]
    fn a_dialog_spec_round_trips_through_serde() {
        let spec = parse_dialog(
            &json!({
                "title": "t",
                "body": [{ "text": "b", "style": { "icon": "↓" } }],
                "buttons": [{ "id": "ok", "label": "OK", "class": "accent" }],
            }),
            &mut Vec::new(),
        )
        .expect("parses");
        let back: DialogSpec =
            serde_json::from_slice(&serde_json::to_vec(&spec).expect("serializes"))
                .expect("round-trips");
        assert_eq!(back, spec);
    }

    // --- the input and pick kinds (input-slot, IS1) ---

    #[test]
    fn an_input_dialog_parses_with_its_placeholder_and_request_id() {
        // The input-slot spec's own example.
        let mut drops = Vec::new();
        let spec = parse_dialog(
            &json!({
                "kind": "input",
                "title": "New branch",
                "body": [{ "text": "The branch will track origin/main." }],
                "placeholder": "feature/…",
                "request_id": "new-branch",
            }),
            &mut drops,
        )
        .expect("the spec's input example parses");
        assert!(drops.is_empty(), "{drops:?}");
        assert_eq!(spec.title, "New branch");
        assert_eq!(spec.body[0].text, "The branch will track origin/main.");
        assert_eq!(spec.request_id.as_deref(), Some("new-branch"));
        assert_eq!(
            spec.kind,
            DialogKind::Input {
                placeholder: Some("feature/…".to_owned()),
                value: None,
            }
        );
    }

    #[test]
    fn an_input_dialog_seeds_its_field_from_value() {
        let spec = parse_dialog(
            &json!({ "kind": "input", "title": "Rename", "value": "main" }),
            &mut Vec::new(),
        )
        .expect("parses");
        assert_eq!(
            spec.kind,
            DialogKind::Input {
                placeholder: None,
                value: Some("main".to_owned()),
            }
        );
        assert_eq!(spec.request_id, None, "the request_id is optional");
    }

    #[test]
    fn a_pick_dialog_parses_its_items_in_declaration_order() {
        // The input-slot spec's own example, with the style hooks on
        // the second row: the class carries, the inline table parses
        // by the engine's one validator (a bad entry drops its line).
        let mut drops = Vec::new();
        let spec = parse_dialog(
            &json!({
                "kind": "pick",
                "title": "Deploy where?",
                "items": [
                    { "id": "staging", "label": "Staging" },
                    { "id": "prod", "label": "Production", "class": "danger",
                      "style": { "font-weight": "bold", "frob": "y" } },
                ],
                "request_id": "pick-target",
            }),
            &mut drops,
        )
        .expect("the spec's pick example parses");
        assert_eq!(spec.request_id.as_deref(), Some("pick-target"));
        let DialogKind::Pick { items } = &spec.kind else {
            panic!("a pick table parses as Pick");
        };
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "staging");
        assert_eq!(items[0].label, "Staging");
        assert_eq!(items[0].class, None);
        assert_eq!(items[0].style, Vec::new());
        assert_eq!(items[1].id, "prod");
        assert_eq!(items[1].label, "Production");
        assert_eq!(items[1].class, Some("danger".to_owned()));
        assert_eq!(
            items[1].style,
            vec![Declaration::Weight(
                crate::core::style_engine::FontWeight::Bold
            )]
        );
        assert_eq!(
            drops,
            vec!["ignoring unknown style property 'frob'".to_owned()]
        );
    }

    #[test]
    fn a_button_dialog_takes_a_request_id_and_none_of_the_new_kinds_keys() {
        let spec = parse_dialog(
            &json!({
                "title": "Ping",
                "request_id": "ping-1",
                "buttons": [{ "id": "ok", "label": "OK" }],
            }),
            &mut Vec::new(),
        )
        .expect("the request_id is optional on the button kind too");
        assert_eq!(spec.request_id.as_deref(), Some("ping-1"));
        assert!(matches!(spec.kind, DialogKind::Buttons(buttons) if buttons.len() == 1));
        for key in ["placeholder", "value", "items"] {
            let mut table = json!({
                "title": "Ping",
                "buttons": [{ "id": "ok", "label": "OK" }],
            });
            table[key] = json!(1);
            assert_eq!(
                parse_dialog(&table, &mut Vec::new()).expect_err("a new kind's key rejects"),
                DialogError::UnknownKey(key.to_owned()),
                "'{key}' belongs to another kind"
            );
        }
    }

    #[test]
    fn every_input_and_pick_bad_shape_yields_its_typed_error() {
        let rejected = |table: serde_json::Value| {
            parse_dialog(&table, &mut Vec::new()).expect_err("a bad shape rejects")
        };

        // The kind word: one outside the closed two, the button
        // kind's non-existent word, and a non-string.
        assert_eq!(
            rejected(json!({ "kind": "text", "title": "t" })),
            DialogError::BadDialogKind("text".to_owned())
        );
        assert_eq!(
            rejected(json!({
                "kind": "buttons", "title": "t",
                "buttons": [{ "id": "a", "label": "A" }],
            })),
            DialogError::BadDialogKind("buttons".to_owned())
        );
        assert_eq!(
            rejected(json!({ "kind": 3, "title": "t" })),
            DialogError::WrongType("kind")
        );

        // A key that belongs to another kind.
        assert_eq!(
            rejected(json!({
                "kind": "input", "title": "t",
                "buttons": [{ "id": "a", "label": "A" }],
            })),
            DialogError::UnknownKey("buttons".to_owned())
        );
        assert_eq!(
            rejected(json!({
                "kind": "pick", "title": "t", "items": [{ "id": "a", "label": "A" }],
                "buttons": [{ "id": "b", "label": "B" }],
            })),
            DialogError::UnknownKey("buttons".to_owned())
        );
        assert_eq!(
            rejected(json!({
                "kind": "pick", "title": "t", "items": [{ "id": "a", "label": "A" }],
                "placeholder": "hint",
            })),
            DialogError::UnknownKey("placeholder".to_owned())
        );
        assert_eq!(
            rejected(json!({ "kind": "input", "title": "t", "items": [] })),
            DialogError::UnknownKey("items".to_owned())
        );

        // The items list: missing, wrong-typed, a non-empty object.
        assert_eq!(
            rejected(json!({ "kind": "pick", "title": "t" })),
            DialogError::WrongType("items")
        );
        assert_eq!(
            rejected(json!({ "kind": "pick", "title": "t", "items": "staging" })),
            DialogError::WrongType("items")
        );
        assert_eq!(
            rejected(json!({ "kind": "pick", "title": "t", "items": { "a": 1 } })),
            DialogError::WrongType("items")
        );

        // One item: not an object, an unknown key, the id and label rules.
        assert_eq!(
            rejected(json!({ "kind": "pick", "title": "t", "items": ["staging"] })),
            DialogError::WrongType("item")
        );
        assert_eq!(
            rejected(json!({
                "kind": "pick", "title": "t",
                "items": [{ "id": "a", "label": "A", "bogus": 1 }],
            })),
            DialogError::UnknownKey("bogus".to_owned())
        );
        assert_eq!(
            rejected(json!({ "kind": "pick", "title": "t", "items": [{ "label": "A" }] })),
            DialogError::WrongType("id")
        );
        assert_eq!(
            rejected(json!({ "kind": "pick", "title": "t", "items": [{ "id": "a" }] })),
            DialogError::WrongType("label")
        );
        assert_eq!(
            rejected(json!({
                "kind": "pick", "title": "t",
                "items": [{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }],
            })),
            DialogError::DuplicateItem("a".to_owned())
        );
        assert_eq!(
            rejected(
                json!({ "kind": "pick", "title": "t", "items": [{ "id": "", "label": "A" }] })
            ),
            DialogError::EmptyItemId
        );
        assert_eq!(
            rejected(json!({
                "kind": "pick", "title": "t",
                "items": [{ "id": "a", "label": "A", "class": ["danger"] }],
            })),
            DialogError::WrongType("class")
        );

        // The input's two options and the request_id, wrong-typed.
        assert_eq!(
            rejected(json!({ "kind": "input", "title": "t", "placeholder": 3 })),
            DialogError::WrongType("placeholder")
        );
        assert_eq!(
            rejected(json!({ "kind": "input", "title": "t", "value": ["main"] })),
            DialogError::WrongType("value")
        );
        assert_eq!(
            rejected(json!({
                "title": "t", "request_id": 7,
                "buttons": [{ "id": "a", "label": "A" }],
            })),
            DialogError::WrongType("request_id")
        );

        // An empty request_id is no correlation key.
        assert_eq!(
            rejected(json!({
                "title": "t", "request_id": "",
                "buttons": [{ "id": "a", "label": "A" }],
            })),
            DialogError::EmptyRequestId
        );
        assert_eq!(
            rejected(json!({ "kind": "input", "title": "t", "request_id": "" })),
            DialogError::EmptyRequestId
        );
    }

    #[test]
    fn the_item_count_rule_bounds_a_pick_at_one_to_fifty() {
        assert_eq!(MAX_PICK_ITEMS, 50, "the picked cap stands");
        let pick = |count: usize| {
            json!({
                "kind": "pick",
                "title": "t",
                "items": (0..count)
                    .map(|n| json!({ "id": format!("item-{n}"), "label": "row" }))
                    .collect::<Vec<_>>(),
            })
        };
        assert!(
            parse_dialog(&pick(MAX_PICK_ITEMS), &mut Vec::new()).is_ok(),
            "exactly the cap parses"
        );
        assert_eq!(
            parse_dialog(&pick(MAX_PICK_ITEMS + 1), &mut Vec::new())
                .expect_err("one past the cap rejects"),
            DialogError::BadItemCount(MAX_PICK_ITEMS + 1)
        );
        // Zero, in both forms a script can write: the empty array and
        // Lua's empty table (see `parse_spans`).
        assert_eq!(
            parse_dialog(
                &json!({ "kind": "pick", "title": "t", "items": [] }),
                &mut Vec::new()
            )
            .expect_err("an empty array rejects"),
            DialogError::BadItemCount(0)
        );
        assert_eq!(
            parse_dialog(
                &json!({ "kind": "pick", "title": "t", "items": {} }),
                &mut Vec::new()
            )
            .expect_err("the Lua empty table rejects"),
            DialogError::BadItemCount(0)
        );
    }

    #[test]
    fn the_request_id_rule_bounds_it_at_sixty_four_characters() {
        assert_eq!(MAX_REQUEST_ID_CHARS, 64, "the house id length stands");
        let button = |request_id: String| {
            json!({
                "title": "t", "request_id": request_id,
                "buttons": [{ "id": "ok", "label": "OK" }],
            })
        };
        assert!(
            parse_dialog(&button("r".repeat(MAX_REQUEST_ID_CHARS)), &mut Vec::new()).is_ok(),
            "exactly the cap parses"
        );
        assert_eq!(
            parse_dialog(
                &button("r".repeat(MAX_REQUEST_ID_CHARS + 1)),
                &mut Vec::new()
            )
            .expect_err("one past the cap rejects"),
            DialogError::LongRequestId(MAX_REQUEST_ID_CHARS + 1)
        );
        // The cap counts characters, not bytes.
        assert!(
            parse_dialog(&button("é".repeat(MAX_REQUEST_ID_CHARS)), &mut Vec::new()).is_ok(),
            "sixty-four multibyte characters parse"
        );
    }

    #[test]
    fn an_input_and_a_pick_spec_round_trip_through_serde() {
        for table in [
            json!({
                "kind": "input", "title": "New branch", "placeholder": "feature/…",
                "value": "main", "request_id": "new-branch",
            }),
            json!({
                "kind": "pick", "title": "Deploy where?",
                "items": [{ "id": "prod", "label": "Production", "class": "danger" }],
            }),
        ] {
            let spec = parse_dialog(&table, &mut Vec::new()).expect("parses");
            let back: DialogSpec =
                serde_json::from_slice(&serde_json::to_vec(&spec).expect("serializes"))
                    .expect("round-trips");
            assert_eq!(back, spec, "for {table}");
        }
    }

    #[test]
    fn an_absent_request_id_serializes_absent_not_null() {
        let spec = parse_dialog(
            &json!({ "title": "Ping", "buttons": [{ "id": "ok", "label": "OK" }] }),
            &mut Vec::new(),
        )
        .expect("parses");
        let bytes = serde_json::to_vec(&spec).expect("serializes");
        assert!(
            !String::from_utf8_lossy(&bytes).contains("request_id"),
            "an unset key is absent, never a null: {}",
            String::from_utf8_lossy(&bytes)
        );
    }

    // --- the panel vocabulary (panel-slot, PS1) ---

    /// The text row an entry holds: every entry of these pins'
    /// answers is one.
    fn text_row(item: &PanelItem) -> &PanelRow {
        match item {
            PanelItem::Row(row) => row,
            PanelItem::Field(_) | PanelItem::Chip(_) => panic!("the entry is a text row"),
        }
    }

    #[test]
    fn a_rows_answer_parses_both_row_forms() {
        // The spec example's form: span keys directly on the row.
        // The removed styling keys cost one line each and are
        // ignored (style-engine SE2).
        let mut drops = Vec::new();
        let content = parse_panel_content(
            &json!({
                "kind": "panel",
                "rows": [
                    { "text": "ship the spec review" },
                    { "text": "walk the dialog", "color": "green", "icon": "◉" },
                ],
            }),
            &mut drops,
        )
        .expect("the spec's example parses");
        let PanelContent::Rows { rows } = content else {
            panic!("a rows table parses as Rows");
        };
        let rows: Vec<_> = rows.iter().map(text_row).collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].spans.len(), 1);
        assert_eq!(rows[0].spans[0].text, "ship the spec review");
        assert_eq!(rows[0].id, None, "positional ids are the stood default");
        assert_eq!(
            drops,
            vec![
                "ignoring the removed styling key 'color' on a row; \
                 the 'style' hook replaces it"
                    .to_owned(),
                "ignoring the removed styling key 'icon' on a row; \
                 the 'style' hook replaces it"
                    .to_owned(),
            ]
        );

        // The richer form: a spans array per row, with the optional
        // id key.
        let mut drops = Vec::new();
        let content = parse_panel_content(
            &json!({
                "rows": [
                    { "id": 7, "class": "task done",
                      "spans": [{ "text": "a" }, { "text": "b" }] },
                ],
            }),
            &mut drops,
        )
        .expect("the spans-array form parses");
        let PanelContent::Rows { rows } = content else {
            panic!("rows");
        };
        let rows: Vec<_> = rows.iter().map(text_row).collect();
        assert_eq!(rows[0].id, Some(7));
        assert_eq!(rows[0].class, Some("task done".to_owned()));
        assert_eq!(rows[0].spans.len(), 2);
        assert!(drops.is_empty(), "{drops:?}");
    }

    #[test]
    fn a_row_style_table_parses_by_the_shared_validator() {
        // The row's inline `style` table parses by the engine's one
        // validator; a bad entry drops its one line, the rest stands.
        let mut drops = Vec::new();
        let content = parse_panel_content(
            &json!({
                "rows": [
                    { "text": "x", "style": { "font-weight": "bold", "frob": "y" } },
                ],
            }),
            &mut drops,
        )
        .expect("parses");
        let PanelContent::Rows { rows } = content else {
            panic!("rows");
        };
        let rows: Vec<_> = rows.iter().map(text_row).collect();
        assert_eq!(
            rows[0].style,
            vec![Declaration::Weight(
                crate::core::style_engine::FontWeight::Bold
            )]
        );
        assert_eq!(
            drops,
            vec!["ignoring unknown style property 'frob'".to_owned()]
        );
    }

    #[test]
    fn a_slot_answer_parses_as_the_panel_content() {
        // The additive successor's first arm: flat content stays.
        for raw in [
            json!("plain"),
            json!({ "kind": "styled", "spans": [{ "text": "x" }] }),
        ] {
            let content =
                parse_panel_content(&raw, &mut Vec::new()).expect("the slot shape parses");
            assert!(matches!(content, PanelContent::Slot(_)), "for {raw}");
        }
    }

    #[test]
    fn every_panel_bad_shape_yields_its_typed_error() {
        // An unknown key on the rows table and on a row.
        let error = parse_panel_content(&json!({ "rows": [], "bogus": 1 }), &mut Vec::new())
            .expect_err("unknown rows-table key");
        assert_eq!(error, PanelError::UnknownKey("bogus".to_owned()));
        let error = parse_panel_content(
            &json!({
                "rows": [{ "text": "x", "bogus": 1 }],
            }),
            &mut Vec::new(),
        )
        .expect_err("unknown row key");
        assert_eq!(error, PanelError::UnknownKey("bogus".to_owned()));

        // A row with neither span keys nor a spans array.
        let error = parse_panel_content(&json!({ "rows": [{ "id": 3 }] }), &mut Vec::new())
            .expect_err("an empty row");
        assert_eq!(error, PanelError::WrongType("row"));

        // Duplicate row ids.
        let error = parse_panel_content(
            &json!({
                "rows": [{ "id": 3, "text": "a" }, { "id": 3, "text": "b" }],
            }),
            &mut Vec::new(),
        )
        .expect_err("duplicate ids");
        assert_eq!(error, PanelError::DuplicateRowId(3));

        // A non-numeric id.
        let error = parse_panel_content(
            &json!({
                "rows": [{ "id": "x", "text": "a" }],
            }),
            &mut Vec::new(),
        )
        .expect_err("non-numeric id");
        assert_eq!(error, PanelError::WrongType("id"));

        // A row span failing the slot rules.
        let error = parse_panel_content(
            &json!({
                "rows": [{ "text": 3 }],
            }),
            &mut Vec::new(),
        )
        .expect_err("non-string text");
        assert_eq!(error, PanelError::Body(SlotError::WrongType("text")));

        // Neither content shape: the slot arm's error, wrapped (the
        // panel answer's body failure is one surface).
        assert_eq!(
            parse_panel_content(&json!(42), &mut Vec::new()).expect_err("non-content"),
            PanelError::Body(SlotError::WrongType("content"))
        );
    }

    #[test]
    fn a_panel_content_round_trips_through_serde() {
        let content = parse_panel_content(
            &json!({
                "kind": "panel",
                "rows": [{ "id": 2, "text": "row" }],
            }),
            &mut Vec::new(),
        )
        .expect("parses");
        let back: PanelContent =
            serde_json::from_slice(&serde_json::to_vec(&content).expect("serializes"))
                .expect("round-trips");
        assert_eq!(back, content);
    }

    // --- the field row (panel-controls, CTL1) ---

    #[test]
    fn a_field_row_parses_with_all_four_keys() {
        let mut drops = Vec::new();
        let content = parse_panel_content(
            &json!({
                "rows": [{ "field": "q", "placeholder": "Filter…", "value": "cha", "set": 3 }],
            }),
            &mut drops,
        )
        .expect("a field row parses");
        assert!(drops.is_empty(), "a field row costs no line: {drops:?}");
        let PanelContent::Rows { rows } = content else {
            panic!("a rows table parses as Rows");
        };
        assert_eq!(
            rows,
            [PanelItem::Field(PanelField {
                field: "q".to_owned(),
                placeholder: Some("Filter…".to_owned()),
                value: Some("cha".to_owned()),
                set: Some(3),
            })]
        );
    }

    #[test]
    fn a_field_between_text_rows_keeps_the_order() {
        // The hint and the two travelling keys may stand or drop out:
        // a bare `{ field = 'id' }` is a field.
        let content = parse_panel_content(
            &json!({
                "rows": [
                    { "text": "above" },
                    { "field": "q", "placeholder": "Filter…" },
                    { "id": 4, "text": "below" },
                    { "field": "go" },
                ],
            }),
            &mut Vec::new(),
        )
        .expect("parses");
        let PanelContent::Rows { rows } = content else {
            panic!("a rows table parses as Rows");
        };
        let entries: Vec<String> = rows
            .iter()
            .map(|item| match item {
                PanelItem::Row(row) => format!("row {:?}", row.id),
                PanelItem::Field(field) => format!("field {}", field.field),
                PanelItem::Chip(chip) => format!("chip {}", chip.chip),
            })
            .collect();
        assert_eq!(
            entries,
            ["row None", "field q", "row Some(4)", "field go"],
            "each entry lays where the answer had it"
        );
        let [PanelItem::Row(above), PanelItem::Field(q), ..] = rows.as_slice() else {
            panic!("the first two entries are a text row and a field");
        };
        assert_eq!(above.spans[0].text, "above", "a text row is unchanged");
        assert_eq!(q.placeholder.as_deref(), Some("Filter…"));
        assert_eq!(
            (q.value.as_deref(), q.set),
            (None, None),
            "the optional keys stand alone"
        );
    }

    #[test]
    fn every_field_bad_shape_yields_its_typed_error() {
        let error = |row: serde_json::Value| {
            parse_panel_content(&json!({ "rows": [row] }), &mut Vec::new())
                .expect_err("a bad field row rejects the whole answer")
        };
        // `field` itself: a string, and not empty.
        assert_eq!(error(json!({ "field": 3 })), PanelError::WrongType("field"));
        assert_eq!(error(json!({ "field": "" })), PanelError::EmptyFieldId);
        // The two optional strings.
        assert_eq!(
            error(json!({ "field": "q", "placeholder": 3 })),
            PanelError::WrongType("placeholder")
        );
        assert_eq!(
            error(json!({ "field": "q", "value": 3, "set": 1 })),
            PanelError::WrongType("value")
        );
        // `set`: a non-negative whole number, nothing else.
        for bad in [json!(-1), json!(1.5), json!("1"), json!(true)] {
            assert_eq!(
                error(json!({ "field": "q", "value": "", "set": bad })),
                PanelError::WrongType("set"),
                "for set = {bad}"
            );
        }
        // A key of the other kind is unknown, and the removed styling
        // keys' leniency is a text row's: they were never a field's.
        assert_eq!(
            error(json!({ "field": "q", "text": "x" })),
            PanelError::UnknownKey("text".to_owned())
        );
        assert_eq!(
            error(json!({ "field": "q", "color": "green" })),
            PanelError::UnknownKey("color".to_owned())
        );
        // `value` and `set` travel together.
        assert_eq!(
            error(json!({ "field": "q", "value": "x" })),
            PanelError::LoneFieldKey("value")
        );
        assert_eq!(
            error(json!({ "field": "q", "set": 1 })),
            PanelError::LoneFieldKey("set")
        );
        // Two fields of one view sharing an id.
        assert_eq!(
            parse_panel_content(
                &json!({ "rows": [{ "field": "q" }, { "text": "x" }, { "field": "q" }] }),
                &mut Vec::new(),
            )
            .expect_err("two fields share an id"),
            PanelError::DuplicateFieldId("q".to_owned())
        );
    }

    #[test]
    fn a_rows_answer_carrying_a_field_round_trips_through_serde() {
        let content = parse_panel_content(
            &json!({
                "rows": [
                    { "field": "q", "placeholder": "Filter…" },
                    { "id": 2, "text": "row" },
                    { "field": "go", "value": "7", "set": 2 },
                ],
            }),
            &mut Vec::new(),
        )
        .expect("parses");
        let back: PanelContent =
            serde_json::from_slice(&serde_json::to_vec(&content).expect("serializes"))
                .expect("round-trips");
        assert_eq!(back, content);
    }

    // --- the chip row (panel-bands, PB1) ---

    /// A chip with plain text and every optional key but `action`,
    /// which never stands beside `copy`.
    #[test]
    fn a_chip_row_parses_with_its_keys() {
        let mut drops = Vec::new();
        let content = parse_panel_content(
            &json!({
                "rows": [{
                    "chip": "clock",
                    "text": "◷ 12:30",
                    "badge": "utc",
                    "tip": "Click to copy",
                    "class": "clock",
                    "copy": "12:30",
                }],
            }),
            &mut drops,
        )
        .expect("a chip row parses");
        assert!(drops.is_empty(), "a chip row costs no line: {drops:?}");
        let PanelContent::Rows { rows } = content else {
            panic!("a rows table parses as Rows");
        };
        assert_eq!(
            rows,
            [PanelItem::Chip(PanelChip {
                chip: "clock".to_owned(),
                text: Some("◷ 12:30".to_owned()),
                spans: None,
                badge: Some("utc".to_owned()),
                tip: Some("Click to copy".to_owned()),
                class: Some("clock".to_owned()),
                copy: Some("12:30".to_owned()),
                action: None,
            })]
        );
    }

    /// A chip labelled by spans may carry the one shell action in
    /// place of a copy value.
    #[test]
    fn a_chip_takes_spans_and_the_shell_action() {
        let content = parse_panel_content(
            &json!({
                "rows": [{
                    "chip": "scrolled",
                    "spans": [{ "text": "↑", "class": "chip-arrow" }, { "text": " 12" }],
                    "tip": "Scrolled back 12 lines",
                    "action": "scroll_to_bottom",
                }],
            }),
            &mut Vec::new(),
        )
        .expect("a chip row parses");
        let PanelContent::Rows { rows } = content else {
            panic!("a rows table parses as Rows");
        };
        assert_eq!(
            rows,
            [PanelItem::Chip(PanelChip {
                chip: "scrolled".to_owned(),
                text: None,
                spans: Some(vec![
                    Span {
                        text: "↑".to_owned(),
                        class: Some("chip-arrow".to_owned()),
                        id: None,
                        style: Vec::new(),
                    },
                    Span {
                        text: " 12".to_owned(),
                        class: None,
                        id: None,
                        style: Vec::new(),
                    },
                ]),
                badge: None,
                tip: Some("Scrolled back 12 lines".to_owned()),
                class: None,
                copy: None,
                action: Some(ChipAction::ScrollToBottom),
            })]
        );
    }

    /// The action set's second word (py-6 revival): the pasted
    /// chip's door, parsing to its variant.
    #[test]
    fn a_chip_takes_the_images_panel_action() {
        let content = parse_panel_content(
            &json!({
                "rows": [{
                    "chip": "pasted",
                    "text": "▦ 2 images",
                    "tip": "Pasted images in this tab. Click to open the panel",
                    "action": "open_images_panel",
                }],
            }),
            &mut Vec::new(),
        )
        .expect("a chip row parses");
        let PanelContent::Rows { rows } = content else {
            panic!("a rows table parses as Rows");
        };
        assert_eq!(
            rows,
            [PanelItem::Chip(PanelChip {
                chip: "pasted".to_owned(),
                text: Some("▦ 2 images".to_owned()),
                spans: None,
                badge: None,
                tip: Some("Pasted images in this tab. Click to open the panel".to_owned()),
                class: None,
                copy: None,
                action: Some(ChipAction::OpenImagesPanel),
            })]
        );
    }

    /// Every bad chip shape is its typed error, and the whole answer
    /// is rejected.
    #[test]
    fn every_chip_bad_shape_yields_its_typed_error() {
        let error = |row: serde_json::Value| {
            parse_panel_content(&json!({ "rows": [row] }), &mut Vec::new())
                .expect_err("a bad chip row rejects the whole answer")
        };
        // `chip` itself: a string, and not empty.
        assert_eq!(
            error(json!({ "chip": 3, "text": "x" })),
            PanelError::WrongType("chip")
        );
        assert_eq!(
            error(json!({ "chip": "", "text": "x" })),
            PanelError::EmptyChipId
        );
        // The label: exactly one of `text` and `spans`.
        assert_eq!(error(json!({ "chip": "c" })), PanelError::ChipLabel);
        assert_eq!(
            error(json!({ "chip": "c", "text": "x", "spans": [] })),
            PanelError::ChipLabel
        );
        assert_eq!(
            error(json!({ "chip": "c", "spans": "x" })),
            PanelError::Body(SlotError::WrongType("spans"))
        );
        // The four text keys.
        for key in ["badge", "tip", "class", "copy"] {
            let mut row = json!({ "chip": "c", "text": "x" });
            row[key] = json!(3);
            assert_eq!(error(row), PanelError::WrongType(key), "for {key}");
        }
        // `action`: the closed set, two words today.
        assert_eq!(
            error(json!({ "chip": "c", "text": "x", "action": 3 })),
            PanelError::WrongType("action")
        );
        assert_eq!(
            error(json!({ "chip": "c", "text": "x", "action": "run" })),
            PanelError::UnknownChipAction("run".to_owned())
        );
        assert_eq!(
            error(json!({ "chip": "c", "text": "x", "copy": "y", "action": "scroll_to_bottom" })),
            PanelError::ChipClick
        );
        // A key of the other kinds is unknown, and the removed styling
        // keys' leniency is a text row's alone.
        for key in ["id", "field", "style", "color", "icon"] {
            let mut row = json!({ "chip": "c", "text": "x" });
            row[key] = json!("x");
            assert_eq!(
                error(row),
                PanelError::UnknownKey(key.to_owned()),
                "for {key}"
            );
        }
        // Two chips of one view sharing an id.
        assert_eq!(
            parse_panel_content(
                &json!({ "rows": [{ "chip": "c", "text": "x" }, { "text": "row" }, { "chip": "c", "text": "y" }] }),
                &mut Vec::new(),
            )
            .expect_err("two chips share an id"),
            PanelError::DuplicateChipId("c".to_owned())
        );
    }

    /// A rows answer carrying a chip crosses the wire and comes back
    /// as itself: a chip labelled by `spans` must not read as a text
    /// row on the way back.
    #[test]
    fn a_rows_answer_carrying_a_chip_round_trips_through_serde() {
        let content = parse_panel_content(
            &json!({
                "rows": [
                    { "chip": "clock", "spans": [{ "text": "◷ 12:30" }], "badge": "utc" },
                    { "id": 2, "text": "row" },
                    { "chip": "jump", "text": "↑", "action": "scroll_to_bottom" },
                    { "field": "q", "placeholder": "Filter…" },
                ],
            }),
            &mut Vec::new(),
        )
        .expect("parses");
        let wire = serde_json::to_vec(&content).expect("serializes");
        let value: serde_json::Value = serde_json::from_slice(&wire).expect("is JSON");
        assert_eq!(
            value["rows"][0],
            json!({ "chip": "clock", "spans": [{ "text": "◷ 12:30" }], "badge": "utc" }),
            "an absent key is absent on the wire"
        );
        let back: PanelContent = serde_json::from_slice(&wire).expect("round-trips");
        assert_eq!(back, content);
    }

    // --- the render's flatten (the band's byte-compat pin) ---

    #[test]
    fn plain_text_concatenates_the_span_texts_and_keeps_a_text_whole() {
        assert_eq!(
            SlotContent::Text("cwd is /home/u/src".to_owned()).plain_text(),
            "cwd is /home/u/src",
            "a text answer is its own text"
        );
        assert_eq!(
            SlotContent::Styled {
                spans: vec![
                    Span {
                        text: "▼".to_owned(),
                        class: None,
                        id: None,
                        style: vec![
                            Declaration::Color(SlotColor::Token("accent".to_owned())),
                            Declaration::Icon("arrow-down".to_owned()),
                        ],
                    },
                    Span {
                        text: " 1.2 MB/s".to_owned(),
                        class: None,
                        id: None,
                        style: Vec::new(),
                    },
                ],
            }
            .plain_text(),
            "▼ 1.2 MB/s",
            "the span texts concatenate in order; icons and colors wait for the painter"
        );
    }

    // --- the event payload ---

    #[test]
    fn the_slot_event_serializes_exactly_its_four_keys() {
        let event = SlotEvent {
            surface: "status".to_owned(),
            slot: "net".to_owned(),
            element_id: "toggle".to_owned(),
            kind: "press".to_owned(),
            request_id: None,
            value: None,
        };
        let value = serde_json::to_value(&event).expect("serializes");
        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["surface", "slot", "element_id", "kind"]);
        let back: SlotEvent = serde_json::from_value(value).expect("round-trips");
        assert_eq!(back, event);
    }

    #[test]
    fn a_submit_event_serializes_exactly_its_six_keys() {
        let event = SlotEvent {
            surface: "dialog".to_owned(),
            slot: "dialog".to_owned(),
            element_id: String::new(),
            kind: "input:submit".to_owned(),
            request_id: Some("new-branch".to_owned()),
            value: Some("feature/x".to_owned()),
        };
        let value = serde_json::to_value(&event).expect("serializes");
        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "surface",
                "slot",
                "element_id",
                "kind",
                "request_id",
                "value"
            ]
        );
        let back: SlotEvent = serde_json::from_value(value).expect("round-trips");
        assert_eq!(back, event);
    }

    #[test]
    fn a_pick_event_serializes_exactly_its_five_keys() {
        let event = SlotEvent {
            surface: "dialog".to_owned(),
            slot: "dialog".to_owned(),
            element_id: "prod".to_owned(),
            kind: "pick:select".to_owned(),
            request_id: Some("pick-target".to_owned()),
            value: None,
        };
        let value = serde_json::to_value(&event).expect("serializes");
        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            ["surface", "slot", "element_id", "kind", "request_id"]
        );
    }

    #[test]
    fn a_submit_without_a_request_id_serializes_exactly_its_five_keys() {
        let event = SlotEvent {
            surface: "dialog".to_owned(),
            slot: "dialog".to_owned(),
            element_id: String::new(),
            kind: "input:submit".to_owned(),
            request_id: None,
            value: Some("feature/x".to_owned()),
        };
        let value = serde_json::to_value(&event).expect("serializes");
        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["surface", "slot", "element_id", "kind", "value"]);
    }

    // --- the vocabulary pin (the every_config_key_is_documented
    // pattern, slot-contract SL4) ---

    /// The contract's documented vocabulary: every key the Rust
    /// types declare, both `SlotColor` forms, the `slot-event` name,
    /// and the dialog's keys — a key added without its docs row
    /// fails the pin until the row follows. The backticked form is
    /// required, so a bare word elsewhere in the prose cannot
    /// satisfy the check. The words from [`BANDS_PAGE_KEYS_FROM`] on
    /// are the bands page's (panel-bands); the rest are the
    /// typed-answers section's.
    const DOCUMENTED_KEYS: [&str; 80] = [
        // the answer table's words
        "kind",
        "spans",
        // the span's words — the styling hooks (style-engine SE2);
        // `color`/`icon` are removed keys, one line each
        "text",
        "class",
        "style",
        "color",
        "icon",
        // the color's two forms: a theme token's example and the hex escape
        "accent",
        "#rrggbb",
        // the slot-event's name and payload words
        "slot-event",
        "surface",
        "slot",
        "element_id",
        // the dialog's words (dialog-slot)
        "title",
        "body",
        "buttons",
        "id",
        "label",
        // the input and pick kinds' words (input-slot); `kind` above
        // is the same key on the dialog table
        "request_id",
        "placeholder",
        "value",
        "items",
        "input:submit",
        "input:dismiss",
        "pick:select",
        "pick:dismiss",
        // the panel's words (panel-slot)
        "panel_view",
        "container",
        "right-rail",
        // the left rail's container word (left-rail), the second edge
        // rail a view's `container` names
        "left-rail",
        "rows",
        // the field row's words (panel-controls)
        "field",
        "input:change",
        // the output channel's words (output-channels)
        "output",
        "line",
        "clear",
        // the state store's words (plugin-storage)
        "state",
        "get",
        "set",
        // the progress seat's words (progress-slot); `title` above
        // is the same key on the options table
        "progress",
        "open",
        "advance",
        "finish",
        "total",
        "cancellable",
        // the clipboard's words (clipboard-verb): the table, its two
        // verbs, and the option both take
        "clipboard",
        "read",
        "write",
        "primary",
        // the Panel's word (panel-float): the view's key and the
        // channel's option, one spelling
        "panel",
        // the Panel calls' words (panel-verbs): the table, its two
        // calls that are no other section's word (`open` above is the
        // progress seat's, the same key), the suggestion, and its
        // four numbers
        "panels",
        "float",
        "dock",
        "bounds",
        "x",
        "y",
        "width",
        "height",
        // the chip's words (panel-bands): the row's keys beside `text`
        // and `class` above, and the press its plain form sends
        "chip",
        "badge",
        "tip",
        "copy",
        "action",
        "chip:press",
        // the band's words (panel-bands): the manifest key, its edge
        // and its three values, and the strip band's reserved id
        "bands",
        "edge",
        "top",
        "bottom",
        "free",
        "tab-strip",
        // the tabs' words (panel-bands): the verb table, its seven
        // verbs, and the strip's decoration source
        "tabs",
        "new",
        "select",
        "close",
        "rename",
        "duplicate",
        "move",
        "pin",
        "tab_chips",
        // the tab rows source's wrap choice (tab-rows)
        "wrap",
    ];

    /// Where the bands page's words start in [`DOCUMENTED_KEYS`]: the
    /// words before it are documented in the typed-answers section,
    /// the words from it in the bands page, each in its own page.
    const BANDS_PAGE_KEYS_FROM: usize = 58;

    /// The typed-answers section of docs/docs/plugin-runtime.md, split
    /// to its own H2 — a key named like prose elsewhere in the file
    /// cannot satisfy the check from outside the contract's own
    /// section. (The section moved here from plugins.md, rewrite DR4.)
    fn typed_answers_section() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-runtime.md");
        let (_, rest) = docs
            .split_once("## Typed answers")
            .expect("docs/docs/plugin-runtime.md carries the typed-answers section");
        rest
    }

    /// The Dialogs section of docs/docs/plugin-dialogs.md to the end
    /// of the page: the button dialog and the input and pick kinds.
    fn dialogs_section() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-dialogs.md");
        let (_, rest) = docs
            .split_once("## Dialogs")
            .expect("docs/docs/plugin-dialogs.md carries the Dialogs section");
        rest
    }

    /// The Output channels section of docs/docs/plugin-output.md.
    fn output_section() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-output.md");
        let (_, rest) = docs
            .split_once("## Output channels")
            .expect("docs/docs/plugin-output.md carries the Output channels section");
        rest
    }

    /// The Panels section of docs/docs/plugin-panels.md.
    fn panels_section() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-panels.md");
        let (_, rest) = docs
            .split_once("\n## Panels\n")
            .expect("docs/docs/plugin-panels.md carries the Panels section");
        rest
    }

    /// The State section of docs/docs/plugin-state.md.
    fn state_section() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-state.md");
        let (_, rest) = docs
            .split_once("\n## State\n")
            .expect("docs/docs/plugin-state.md carries the State section");
        rest
    }

    /// The Progress section of docs/docs/plugin-output.md.
    fn progress_section() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-output.md");
        let (_, rest) = docs
            .split_once("\n## Progress\n")
            .expect("docs/docs/plugin-output.md carries the Progress section");
        rest
    }

    /// The Clipboard section of docs/docs/plugin-state.md.
    fn clipboard_section() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-state.md");
        let (_, rest) = docs
            .split_once("\n## Clipboard\n")
            .expect("docs/docs/plugin-state.md carries the Clipboard section");
        rest
    }

    /// The pages the slot vocabulary is documented on, concatenated:
    /// typed answers, the dialogs, the panel views, the panels, the
    /// output channels, state, progress, and the clipboard.
    fn slot_docs() -> String {
        let mut docs = String::new();
        docs.push_str(typed_answers_section());
        docs.push_str(dialogs_section());
        docs.push_str(panel_views_section());
        docs.push_str(panels_section());
        docs.push_str(output_section());
        docs.push_str(state_section());
        docs.push_str(progress_section());
        docs.push_str(clipboard_section());
        docs
    }

    /// The first of `keys` the section lacks, if any.
    fn undocumented_in<'a>(section: &str, keys: &[&'a str]) -> Option<&'a str> {
        keys.iter()
            .copied()
            .find(|key| !section.contains(&format!("`{key}`")))
    }

    #[test]
    fn every_slot_vocabulary_key_is_documented() {
        let (typed_answers, bands) = DOCUMENTED_KEYS.split_at(BANDS_PAGE_KEYS_FROM);
        assert_eq!(
            undocumented_in(&slot_docs(), typed_answers),
            None,
            "a vocabulary key ships undocumented in the slot pages' sections"
        );
        assert_eq!(
            undocumented_in(bands_page(), bands),
            None,
            "a chip, band, or tabs word ships undocumented in docs/docs/bands.md"
        );
    }

    /// The dialog spec's Lua example, verbatim — the dialog-slot
    /// spec's own shape, the docs teaching what the port parses.
    const DIALOG_EXAMPLE: &str = "dropterm.dialog({
  title = 'Build finished',
  body  = { { text = 'release build done in 12.4s',
             style = { color = 'green' } } },
  buttons = {
    { id = 'restart', label = 'Restart', class = 'accent' },
    { id = 'dismiss', label = 'Dismiss' },
  },
})";

    /// The panel spec's Lua example, verbatim — the panel-slot
    /// spec's own shape, the docs teaching what the port parses.
    const PANEL_EXAMPLE: &str = "dropterm.panel_view('tasks', {
  container = 'right-rail',
  title = 'Tasks',
}, function(ctx)
  return { kind = 'panel', rows = {
    { text = 'ship the spec review' },
    { text = 'walk the dialog', class = 'task done',
      style = { color = 'green', icon = '◉' } },
  } }
end)";

    /// The Panel views section of docs/docs/plugin-panels.md.
    fn panel_views_section() -> &'static str {
        let docs = include_str!("../../../docs/docs/plugin-panels.md");
        let (_, rest) = docs
            .split_once("## Panel views")
            .expect("docs/docs/plugin-panels.md carries the Panel views section");
        rest
    }

    #[test]
    fn the_docs_carry_the_panel_example_verbatim() {
        assert!(
            panel_views_section().contains(PANEL_EXAMPLE),
            "the panel spec's Lua example must appear verbatim in the docs"
        );
    }

    #[test]
    fn the_docs_carry_the_dialog_example_verbatim() {
        assert!(
            dialogs_section().contains(DIALOG_EXAMPLE),
            "the dialog spec's Lua example must appear verbatim in the docs"
        );
    }

    // --- the input and pick kinds' docs pins (input-slot, IS4) ---

    /// The input-slot spec's Lua example, verbatim.
    const INPUT_EXAMPLE: &str = "\
dropterm.dialog({
  kind = 'input',
  title = 'New branch',
  body = { { text = 'The branch will track origin/main.' } },
  placeholder = 'feature/…',
  request_id = 'new-branch',
})
dropterm.on('slot-event', function(p)
  if p.request_id == 'new-branch' and p.kind == 'input:submit' then
    print('creating branch ' .. p.value)
  end
end)";

    /// The input-slot spec's pick example, verbatim.
    const PICK_EXAMPLE: &str = "\
dropterm.dialog({
  kind = 'pick',
  title = 'Deploy where?',
  items = {
    { id = 'staging', label = 'Staging' },
    { id = 'prod', label = 'Production', class = 'danger' },
  },
  request_id = 'pick-target',
})
dropterm.on('slot-event', function(p)
  if p.kind == 'pick:select' and p.element_id == 'prod' then
    print('deploying to production')
  end
end)";

    #[test]
    fn the_docs_carry_the_input_example_verbatim() {
        assert!(
            dialogs_section().contains(INPUT_EXAMPLE),
            "the input-slot spec's Lua example must appear verbatim in the docs"
        );
    }

    #[test]
    fn the_docs_carry_the_pick_example_verbatim() {
        assert!(
            dialogs_section().contains(PICK_EXAMPLE),
            "the input-slot spec's pick example must appear verbatim in the docs"
        );
    }

    /// Run a docs example's Lua as a plugin script and return the
    /// dialog it opens: the docs must teach a shape the port accepts,
    /// not merely one that reads well.
    fn dialog_opened_by(example: &str) -> DialogSpec {
        let dir = TempDir::new("docs-example");
        fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
        fs::write(
            dir.0.join("example").join("plugin.lua"),
            format!("dropterm = require('dropterm')\n{example}"),
        )
        .expect("the fixture writes");
        let host = LuaHost::new(&dir.0);
        // Any work item loads the scripts; the example's top-level
        // call opens its dialog as it loads.
        host.handle().emit(SLOT_EVENT, serde_json::json!({}));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match host.try_event() {
                Some(HostEvent::OpenDialog { spec }) => return spec,
                Some(_) => {}
                None => {
                    assert!(
                        Instant::now() < deadline,
                        "the example opens no dialog: {example}"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    #[test]
    fn the_docs_input_example_opens_the_dialog_it_shows() {
        let spec = dialog_opened_by(INPUT_EXAMPLE);
        assert_eq!(spec.title, "New branch");
        assert_eq!(spec.body[0].text, "The branch will track origin/main.");
        assert_eq!(spec.request_id.as_deref(), Some("new-branch"));
        assert_eq!(
            spec.kind,
            DialogKind::Input {
                placeholder: Some("feature/…".to_owned()),
                value: None,
            }
        );
    }

    #[test]
    fn the_docs_pick_example_opens_the_dialog_it_shows() {
        use crate::core::slots::DialogItem;
        let spec = dialog_opened_by(PICK_EXAMPLE);
        assert_eq!(spec.title, "Deploy where?");
        assert_eq!(spec.request_id.as_deref(), Some("pick-target"));
        assert_eq!(
            spec.kind,
            DialogKind::Pick {
                items: vec![
                    DialogItem {
                        id: "staging".to_owned(),
                        label: "Staging".to_owned(),
                        class: None,
                        style: Vec::new(),
                    },
                    DialogItem {
                        id: "prod".to_owned(),
                        label: "Production".to_owned(),
                        class: Some("danger".to_owned()),
                        style: Vec::new(),
                    },
                ],
            }
        );
    }

    #[test]
    fn the_pin_catches_an_undocumented_key() {
        // The pin's own teeth, demonstrated once on a fixture: a
        // section carrying every key but `icon` fails the same
        // checker the real docs pass.
        let mut fixture = String::new();
        for key in DOCUMENTED_KEYS {
            if key != "icon" {
                let _ = writeln!(fixture, "`{key}` row");
            }
        }
        assert_eq!(
            undocumented_in(&fixture, &DOCUMENTED_KEYS),
            Some("icon"),
            "the checker must find a key the fixture omits"
        );
    }

    // --- the output channel's docs pins (output-channels, OC4) ---

    /// The output-channels spec's first Lua example, verbatim.
    const OUTPUT_EXAMPLE: &str = "\
local build = dropterm.output('build')
build:line('compile started')
build:line('compile done in 12.4s')
build:clear()";

    /// The output-channels spec's handler example, verbatim: a channel
    /// opened inside a command handler is that plugin's own.
    const OUTPUT_HANDLER_EXAMPLE: &str = "\
dropterm.command('build', 'Run the build', function()
  local log = dropterm.output('build')
  log:line('compile started')
end)";

    #[test]
    fn the_docs_carry_the_output_example_verbatim() {
        assert!(
            output_section().contains(OUTPUT_EXAMPLE),
            "the output-channels spec's first Lua example must appear verbatim in the docs"
        );
    }

    #[test]
    fn the_docs_carry_the_output_handler_example_verbatim() {
        assert!(
            output_section().contains(OUTPUT_HANDLER_EXAMPLE),
            "the output-channels spec's handler example must appear verbatim in the docs"
        );
    }

    /// Run a docs example's Lua as the script of a plugin named
    /// `example`, and return the channel traffic it raises — `open`,
    /// `line`, and `clear` rows in arrival order. The load's last
    /// registry report says the top-level calls are in; `command`,
    /// when given, then runs once, and its first line says its handler
    /// is done.
    fn output_traffic_of(example: &str, command: Option<&str>) -> Vec<String> {
        let dir = TempDir::new("docs-output-example");
        fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
        fs::write(
            dir.0.join("example").join("plugin.lua"),
            format!("dropterm = require('dropterm')\n{example}"),
        )
        .expect("the fixture writes");
        let host = LuaHost::new(&dir.0);
        let mut traffic = Vec::new();
        let wants_line = command.is_some();
        let mut loaded = false;
        let mut sent = !wants_line;
        let mut ran = false;
        // Any work item loads the script; the example's top-level
        // calls run as it loads.
        host.handle().emit(SLOT_EVENT, json!({}));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let Some(event) = host.try_event() else {
                assert!(
                    Instant::now() < deadline,
                    "the example raises no more channel traffic: {example}"
                );
                if loaded && sent && (ran || !wants_line) {
                    return traffic;
                }
                if loaded && !sent {
                    sent = true;
                    host.send(crate::core::lua_host::HostCommand::RunCommand {
                        name: command.expect("a command to run").to_owned(),
                        tab: 1,
                    });
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            loaded |= matches!(event, HostEvent::PanelViewsSync { .. });
            ran |= sent && matches!(event, HostEvent::OutputLine { .. });
            match event {
                HostEvent::OutputOpen { plugin, name, .. } => {
                    traffic.push(format!("open {name} by {plugin}"));
                }
                HostEvent::OutputLine { name, text, .. } => {
                    traffic.push(format!("line {name}: {text}"));
                }
                HostEvent::OutputClear { name, .. } => {
                    traffic.push(format!("clear {name}"));
                }
                _ => {}
            }
        }
    }

    #[test]
    fn the_docs_output_example_raises_the_traffic_it_shows() {
        assert_eq!(
            output_traffic_of(OUTPUT_EXAMPLE, None),
            vec![
                "open build by example".to_owned(),
                "line build: compile started".to_owned(),
                "line build: compile done in 12.4s".to_owned(),
                "clear build".to_owned(),
            ],
            "the docs' first example must open the channel, write both lines, and clear it"
        );
    }

    #[test]
    fn the_docs_output_handler_example_opens_its_channel_from_the_handler() {
        assert_eq!(
            output_traffic_of(OUTPUT_HANDLER_EXAMPLE, Some("build")),
            vec![
                "open build by example".to_owned(),
                "line build: compile started".to_owned(),
            ],
            "the docs' handler example must open the channel under its own plugin and write its line"
        );
    }

    // --- the Panels' docs pins (panel-float, PF9) ---

    /// The Panels section's Lua example, verbatim: a view naming a
    /// Panel and a channel naming one.
    const PANELS_DOC_EXAMPLE: &str = "\
dropterm.panel_view('tasks', {
  container = 'right-rail',
  title = 'Tasks',
  panel = 'review',
}, function(ctx)
  return { kind = 'panel', rows = { { text = 'ship the spec review' } } }
end)
local log = dropterm.output('review-log', { panel = 'review' })
log:line('review opened')";

    #[test]
    fn the_docs_carry_the_panels_example_verbatim() {
        assert!(
            panels_section().contains(PANELS_DOC_EXAMPLE),
            "the Panels section's Lua example must appear verbatim in the docs"
        );
    }

    /// Run the Panels example's Lua as the script of a plugin named
    /// `example`, and return what it raises, in arrival order: each
    /// channel open as `open <name> in <panel>`, each line, and the
    /// registry report's rows as `view <id> in <panel>`.
    fn panels_example_traffic() -> Vec<String> {
        let dir = TempDir::new("docs-panels-example");
        fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
        fs::write(
            dir.0.join("example").join("plugin.lua"),
            format!("dropterm = require('dropterm')\n{PANELS_DOC_EXAMPLE}"),
        )
        .expect("the fixture writes");
        let host = LuaHost::new(&dir.0);
        let mut traffic = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        // Any work item loads the script; the example's calls run as
        // it loads, and the report closes the load.
        host.handle().emit(SLOT_EVENT, json!({}));
        loop {
            let Some(event) = host.try_event() else {
                assert!(
                    Instant::now() < deadline,
                    "the example raises no more traffic"
                );
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            let reported = match event {
                HostEvent::OutputOpen {
                    plugin,
                    name,
                    panel,
                } => {
                    traffic.push(format!(
                        "open {name} in {} by {plugin}",
                        panel.as_deref().unwrap_or("no panel")
                    ));
                    false
                }
                HostEvent::OutputLine { name, text, .. } => {
                    traffic.push(format!("line {name}: {text}"));
                    false
                }
                HostEvent::PanelViewsSync { views } => {
                    for view in views {
                        traffic.push(format!(
                            "view {} in {}",
                            view.id,
                            view.panel.as_deref().unwrap_or("no panel")
                        ));
                    }
                    true
                }
                _ => false,
            };
            if reported {
                return traffic;
            }
        }
    }

    #[test]
    fn the_docs_panels_example_names_its_panel_as_it_shows() {
        assert_eq!(
            panels_example_traffic(),
            vec![
                "open review-log in review by example".to_owned(),
                "line review-log: review opened".to_owned(),
                "view tasks in review".to_owned(),
            ],
            "the example's view and channel both join the Panel it names"
        );
    }

    // --- the Panel calls' docs pins (panel-verbs, PV4) ---

    /// The Panel calls' example, verbatim: a command that floats the
    /// Panel `dev` where the plugin first wants it.
    const PANEL_CALLS_DOC_EXAMPLE: &str = "\
local dropterm = require('dropterm')

-- A command that shows the plugin's panel where the plugin first wants it.
dropterm.command('show-build', 'Show the build panel', function()
  dropterm.panels.float('dev', { x = 40, y = 48, width = 560, height = 320 })
end)";

    #[test]
    fn the_docs_carry_the_panel_calls_example_verbatim() {
        assert!(
            panel_views_section().contains(PANEL_CALLS_DOC_EXAMPLE),
            "the Panel calls' Lua example must appear verbatim in the docs"
        );
    }

    /// Run the Panel calls example as the script of a plugin whose
    /// manifest declares the Panel `dev`, press its command once, and
    /// return the calls that rode, as `(call, panel, suggestion)`.
    fn panel_calls_example_traffic() -> Vec<(
        crate::core::lua_host::PanelCall,
        String,
        Option<crate::core::lua_host::PanelSuggestion>,
    )> {
        let dir = TempDir::new("docs-panel-calls-example");
        fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
        fs::write(
            dir.0.join("example").join("plugin.json"),
            r#"{ "activation": ["on_startup"], "panels": [{ "id": "dev", "title": "Dev" }] }"#,
        )
        .expect("the fixture writes");
        fs::write(
            dir.0.join("example").join("plugin.lua"),
            PANEL_CALLS_DOC_EXAMPLE,
        )
        .expect("the fixture writes");
        let host = LuaHost::new(&dir.0);
        let mut calls = Vec::new();
        let mut loaded = false;
        let mut pressed = false;
        // Any work item loads the script; the command presses once
        // the registry's report says its registration is in.
        host.handle().emit(SLOT_EVENT, json!({}));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let Some(event) = host.try_event() else {
                assert!(
                    Instant::now() < deadline,
                    "the example raises no more traffic"
                );
                if loaded {
                    if pressed {
                        return calls;
                    }
                    pressed = true;
                    host.send(crate::core::lua_host::HostCommand::RunCommand {
                        name: "show-build".to_owned(),
                        tab: 1,
                    });
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            loaded |= matches!(event, HostEvent::CommandsSync { .. });
            if let HostEvent::PanelVerb {
                call,
                panel,
                bounds,
            } = event
            {
                calls.push((call, panel, bounds));
            }
        }
    }

    #[test]
    fn the_docs_panel_calls_example_floats_its_panel_at_its_suggestion() {
        assert_eq!(
            panel_calls_example_traffic(),
            vec![(
                crate::core::lua_host::PanelCall::Float,
                "dev".to_owned(),
                Some(crate::core::lua_host::PanelSuggestion {
                    x: 40.,
                    y: 48.,
                    w: 560.,
                    h: 320.,
                }),
            )],
            "the example's command must float the Panel it names, at the place it suggests"
        );
    }

    // --- the state store's docs pins (plugin-storage, STO4) ---

    /// The plugin-storage spec's Lua example, verbatim.
    const STATE_EXAMPLE: &str = "\
local dropterm = require('dropterm')
local runs = dropterm.state.get('runs') or 0
dropterm.state.set('runs', runs + 1)
dropterm.state.set('last-run', { at = os.time(), ok = true })";

    #[test]
    fn the_docs_carry_the_state_example_verbatim() {
        assert!(
            state_section().contains(STATE_EXAMPLE),
            "the plugin-storage spec's Lua example must appear verbatim in the docs"
        );
    }

    // --- the field's docs pins (panel-controls, CTL5) ---

    /// The panel-controls spec's Lua example, verbatim: a filter whose
    /// field row comes first and whose handler keeps each change and
    /// pulls a refresh.
    const FIELD_EXAMPLE: &str = "\
local items = { 'alpha', 'bravo', 'charlie' }
local query, set = '', 0
dropterm.panel_view('search', {
  container = 'right-rail',
  title = 'Search',
}, function()
  local rows = {
    { field = 'q', placeholder = 'Filter…', value = query, set = set },
  }
  for _, item in ipairs(items) do
    if item:sub(1, #query) == query then
      rows[#rows + 1] = { text = item }
    end
  end
  return { rows = rows }
end)
dropterm.on('slot-event', function(p)
  if p.slot == 'search' and p.kind == 'input:change' then
    query = p.value
    dropterm.emit('status-refresh')
  end
end)";

    #[test]
    fn the_docs_carry_the_field_example_verbatim() {
        assert!(
            panel_views_section().contains(FIELD_EXAMPLE),
            "the panel-controls spec's field example must appear verbatim in the docs"
        );
    }

    /// The next host event `wanted` accepts, or panic naming every
    /// event passed over (a five-second deadline).
    fn wait_event(host: &LuaHost, wanted: impl Fn(&HostEvent) -> bool) -> HostEvent {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut passed = Vec::new();
        loop {
            if let Some(event) = host.try_event() {
                if wanted(&event) {
                    return event;
                }
                passed.push(format!("{event:?}"));
            } else {
                assert!(
                    Instant::now() < deadline,
                    "the host raised no event the pin waited for; passed over: {passed:?}"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    /// The next panel answer for `token`: its rows. Panics naming the
    /// ask if none lands before the deadline.
    fn wait_panel_answer(host: &LuaHost, token: u64) -> Vec<crate::core::lua_host::PanelAnswerRow> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match host.try_event() {
                Some(HostEvent::PanelAnswer {
                    token: asked,
                    values,
                    ..
                }) if asked == token => return values,
                Some(_) => {}
                None => {
                    assert!(
                        Instant::now() < deadline,
                        "the panel answer for ask {token} never landed"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    /// One laid entry as a line: `field <id>` or `row <text>`.
    fn entry_line(item: &PanelItem) -> String {
        match item {
            PanelItem::Field(field) => format!("field {}", field.field),
            PanelItem::Row(row) => format!(
                "row {}",
                row.spans
                    .iter()
                    .map(|span| span.text.as_str())
                    .collect::<String>()
            ),
            PanelItem::Chip(chip) => format!("chip {}", chip.text.as_deref().unwrap_or_default()),
        }
    }

    /// Run the field example's Lua as a plugin script and drive it as
    /// the shell does: one ask, a change of `br` and the refresh it
    /// pulls, one more ask. Returns what each ask answered, one line
    /// per entry.
    fn field_example_answers() -> Vec<Vec<String>> {
        let dir = TempDir::new("field-example");
        fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
        fs::write(
            dir.0.join("example").join("plugin.lua"),
            format!("dropterm = require('dropterm')\n{FIELD_EXAMPLE}"),
        )
        .expect("the fixture writes");
        let host = LuaHost::new(&dir.0);
        // Any work item loads the script; the example registers its
        // view and its handler as it loads.
        host.handle().emit(SLOT_EVENT, json!({}));
        wait_event(&host, |event| {
            matches!(event, HostEvent::PanelViewsSync { views }
                if views.iter().any(|view| view.id == "search"))
        });
        let mut asks = Vec::new();
        for (token, change) in [(1, None), (2, Some("br"))] {
            if let Some(text) = change {
                host.panel_input("search", "q", text, false);
                wait_event(&host, |event| matches!(event, HostEvent::SegmentsDirty));
            }
            host.send(crate::core::lua_host::HostCommand::PanelAsk {
                token,
                views: vec!["search".to_owned()],
                mirror: serde_json::Value::Null,
            });
            let values = wait_panel_answer(&host, token);
            let lines: Vec<String> = values
                .iter()
                .filter_map(|row| match &row.content {
                    Some(PanelContent::Rows { rows }) => {
                        Some(rows.iter().map(entry_line).collect::<Vec<_>>())
                    }
                    _ => None,
                })
                .flatten()
                .collect();
            asks.push(lines);
        }
        asks
    }

    /// The docs' field example is a working filter on this host: the
    /// first ask answers the field and the three rows, a change of
    /// `br` reaches the owning handler and pulls a refresh, and the
    /// next ask answers `bravo` alone.
    #[test]
    fn the_docs_field_example_filters_through_its_field() {
        assert_eq!(
            field_example_answers(),
            [
                vec![
                    "field q".to_owned(),
                    "row alpha".to_owned(),
                    "row bravo".to_owned(),
                    "row charlie".to_owned(),
                ],
                vec!["field q".to_owned(), "row bravo".to_owned()],
            ],
            "the ask's answer carries the field, and the change narrows the rows"
        );
    }

    // --- the progress seat's docs pins (progress-slot, PG4) ---

    /// The progress-slot spec's Lua example, verbatim.
    const PROGRESS_EXAMPLE: &str = "\
local dropterm = require('dropterm')
dropterm.progress.open('deploy', { title = 'Deploying', total = 10, cancellable = true })
dropterm.progress.advance('deploy', 3)
dropterm.progress.finish('deploy')
dropterm.on('slot-event', function(p)
  if p.kind == 'cancel' and p.element_id == 'deploy' then
    -- the user clicked the chip: stop the work, then finish it
    dropterm.progress.finish('deploy')
  end
end)";

    #[test]
    fn the_docs_carry_the_progress_example_verbatim() {
        assert!(
            progress_section().contains(PROGRESS_EXAMPLE),
            "the progress-slot spec's Lua example must appear verbatim in the docs"
        );
    }

    /// The clipboard-verb spec's Lua example, verbatim.
    const CLIPBOARD_EXAMPLE: &str = "\
local dropterm = require('dropterm')

dropterm.command('upper-case', 'Upper-case what the clipboard holds', function()
  local text = dropterm.clipboard.read()  -- the text, or nil when the clipboard holds none
  if text then
    dropterm.clipboard.write(text:upper())  -- true, or false
  end
end)

-- the primary selection, either way
local selection = dropterm.clipboard.read({ primary = true })
dropterm.clipboard.write('chosen', { primary = true })";

    #[test]
    fn the_docs_carry_the_clipboard_example_verbatim() {
        assert!(
            clipboard_section().contains(CLIPBOARD_EXAMPLE),
            "the clipboard-verb spec's Lua example must appear verbatim in the docs"
        );
    }

    // --- the bands page's pins (panel-bands, PB21) ---

    /// The bands page: the author's page for bands, chips, and tabs,
    /// the second doc source beside the typed-answers section.
    fn bands_page() -> &'static str {
        include_str!("../../../docs/docs/bands.md")
    }

    /// The bands spec's clock example, verbatim from its first line
    /// of code. The block it stands in opens with a comment naming a
    /// `res/plugins/core-chips/` path the build never had, so the
    /// page and this pin leave that line out.
    const CLOCK_EXAMPLE: &str = "\
dropterm.panel_view('clock', { container = 'chips', title = 'Clock' }, function(ctx)
  return { rows = {
    { chip = 'clock', text = '◷ ' .. ctx.clock, copy = ctx.clock,
      tip = 'Click to copy' },
  } }
end)";

    /// The bands spec's scrolled example, verbatim with its comment.
    const SCROLLED_EXAMPLE: &str = "\
-- The scrolled chip: shown only off the bottom, its click the jump
dropterm.panel_view('scrolled', { container = 'chips', title = 'Scrolled' }, function(ctx)
  local lines = ctx.scrolled_back
  if not lines or lines == 0 then return nil end
  return { rows = {
    { chip = 'scrolled', text = '↑' .. lines, class = 'scrolled',
      tip = 'Scrolled back ' .. lines .. ' lines. Click to jump to bottom.',
      action = 'scroll_to_bottom' },
  } }
end)";

    /// The bands spec's build-widget example, verbatim.
    const BUILD_WIDGET_EXAMPLE: &str = "\
local busy = false
dropterm.panel_view('build', {
  container = 'tab-strip',
  title = 'Build',
}, function()
  return { rows = {
    { chip = 'build', text = busy and 'building…' or 'ok',
      tip = 'The build widget' },
  } }
end)";

    /// The bands spec's command-chip example, corrected: the spec's
    /// text calls a `format` it never defines (the embedded plugin
    /// defines it above the view), so a view written as the spec
    /// stands raises on its first ask. The example carries the
    /// function ahead of the spec's text, which follows verbatim.
    const COMMAND_CHIP_EXAMPLE: &str = "\
-- A duration as the old band wrote it: `0:04`, `2:41`, and `1:00:00`
-- past the hour.
local function format(seconds)
  seconds = math.floor(seconds)
  local hours = math.floor(seconds / 3600)
  local minutes = math.floor((seconds % 3600) / 60)
  local secs = seconds % 60
  if hours > 0 then
    return string.format('%d:%02d:%02d', hours, minutes, secs)
  end
  return string.format('%d:%02d', minutes, secs)
end

-- The command chip (core-chips): the live elapsed, the frozen pair,
-- the failed exit in the attention class
local ATTENTION = { class = 'attention' }

dropterm.panel_view('command', { container = 'chips', title = 'Command' }, function(ctx)
  local name, seconds
  if ctx.running_elapsed then
    name, seconds = ctx.foreground, ctx.running_elapsed
  elseif ctx.frozen then
    name, seconds = ctx.frozen.name, ctx.frozen.duration_seconds
  else
    return nil
  end
  local failed = ctx.exit_status ~= nil and ctx.exit_status ~= 0
  return { rows = {
    { chip = 'command', text = '⧗ ' .. name .. ' ' .. format(seconds),
      class = failed and 'attention' or nil,
      copy = failed and tostring(ctx.exit_status) or name,
      tip = failed and 'Last command failed. Click to copy the code.'
        or 'Click to copy the name' },
  } }
end)";

    /// The bands spec's `Shell`-mode title recipe, verbatim. Its `tab`
    /// is the handler's own parameter, the ctx table, whose `title` is
    /// the tab's raw report.
    const SHELL_TITLE_EXAMPLE: &str = "\
-- A plugin that names tabs the way the old `Shell` mode did
dropterm.tab_title(function(tab)
  return (tab.title ~= '' and tab.title) or nil
end)";

    /// The bands spec's tab-chips example, verbatim.
    const TAB_CHIPS_EXAMPLE: &str = "\
-- The strip's decoration source: a badge, a class, a tip; never the label
dropterm.tab_chips(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    if tab.title == 'ssh' or tab.title:match('^ssh ') then
      out[tab.id] = { badge = 'remote', tip = 'A remote shell' }
    end
  end
  return out
end)";

    /// The tab-rows spec's example, verbatim: a filled tab's rows and
    /// the press a chip reports.
    const TAB_ROWS_EXAMPLE: &str = "\
-- A tab's rows: two chips and the tab's name; a long name wraps
dropterm.tab_rows(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    local host = tab.title:match('^ssh ([%w%._%-]+)')
    if host then
      out[tab.id] = { class = 'remote', rows = {
        { chip = 'host', text = '⇄', tip = 'Copy the host', copy = host },
        { chip = 'dup',  text = '⧉', tip = 'Open a copy of this tab' },
        { text = tab.name },
      } }
    elseif #tab.name > 24 then
      out[tab.id] = { wrap = true }
    end
  end
  return out
end)

-- A chip with neither `copy` nor `action` reports its press to this
-- plugin alone, naming its tab. Read `surface` first: on this surface
-- `slot` is the tab's id, a number.
dropterm.on('slot-event', function(p)
  if p.surface == 'tab' and p.kind == 'chip:press' and p.element_id == 'dup' then
    dropterm.tabs.duplicate(p.slot)
  end
end)";

    /// The typed-answers section's example since `status_segment`
    /// retired: its styled span, now a chip's label.
    const TYPED_CHIP_EXAMPLE: &str = "\
dropterm.panel_view('net', { container = 'chips', title = 'Net' }, function()
  return { rows = {
    { chip = 'net', spans = {
      { text = ' 1.2 MB/s', class = 'net metric', id = 'rx',
        style = { ['font-weight'] = 'bold', color = 'accent', icon = '↓' } },
    } },
  } }
end)";

    /// A `slot-event` handler printing one line per event it
    /// receives: what an owner's handler sees.
    const PRESS_LISTENER: &str = "\
dropterm.on('slot-event', function(p)
  print('press ' .. p.kind .. ' ' .. p.surface .. ' ' .. p.slot .. ' ' .. p.element_id)
end)";

    #[test]
    fn the_bands_page_carries_the_clock_example_verbatim() {
        assert!(
            bands_page().contains(CLOCK_EXAMPLE),
            "docs/docs/bands.md must carry the clock example verbatim"
        );
    }

    #[test]
    fn the_bands_page_carries_the_scrolled_example_verbatim() {
        assert!(
            bands_page().contains(SCROLLED_EXAMPLE),
            "docs/docs/bands.md must carry the scrolled example verbatim"
        );
    }

    #[test]
    fn the_bands_page_carries_the_build_widget_example_verbatim() {
        assert!(
            bands_page().contains(BUILD_WIDGET_EXAMPLE),
            "docs/docs/bands.md must carry the build-widget example verbatim"
        );
    }

    #[test]
    fn the_bands_page_carries_the_command_chip_example_verbatim() {
        assert!(
            bands_page().contains(COMMAND_CHIP_EXAMPLE),
            "docs/docs/bands.md must carry the command-chip example verbatim"
        );
    }

    #[test]
    fn the_bands_page_carries_the_shell_title_example_verbatim() {
        assert!(
            bands_page().contains(SHELL_TITLE_EXAMPLE),
            "docs/docs/bands.md must carry the `Shell`-mode title recipe verbatim"
        );
    }

    #[test]
    fn the_bands_page_carries_the_tab_chips_example_verbatim() {
        assert!(
            bands_page().contains(TAB_CHIPS_EXAMPLE),
            "docs/docs/bands.md must carry the tab-chips example verbatim"
        );
    }

    #[test]
    fn the_bands_page_carries_the_tab_rows_example_verbatim() {
        assert!(
            bands_page().contains(TAB_ROWS_EXAMPLE),
            "docs/docs/bands.md must carry the tab-rows example verbatim"
        );
    }

    #[test]
    fn the_typed_answers_section_carries_its_chip_example_verbatim() {
        assert!(
            typed_answers_section().contains(TYPED_CHIP_EXAMPLE),
            "docs/docs/plugin-runtime.md's typed-answers section must carry its chip example verbatim"
        );
    }

    /// A plugin dir whose manifest declares the band `chips` and
    /// activates at startup, `script` its plugin.lua after the
    /// `require('dropterm')` line, whose local the examples'
    /// `dropterm.` calls resolve.
    fn chips_plugin(dir: &TempDir, script: &str) {
        let dir = dir.0.join("chips");
        fs::create_dir_all(&dir).expect("the plugin dir");
        fs::write(
            dir.join("plugin.json"),
            r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
        )
        .expect("the manifest writes");
        fs::write(
            dir.join("plugin.lua"),
            format!("local dropterm = require('dropterm')\n{script}"),
        )
        .expect("the script writes");
    }

    /// A manifest-less plugin `id` whose plugin.lua is `script` after
    /// the `require('dropterm')` line: it loads eager, and a
    /// `tab-strip` view of its own needs no declared band.
    fn plain_plugin(dir: &TempDir, id: &str, script: &str) {
        let dir = dir.0.join(id);
        fs::create_dir_all(&dir).expect("the plugin dir");
        fs::write(
            dir.join("plugin.lua"),
            format!("local dropterm = require('dropterm')\n{script}"),
        )
        .expect("the script writes");
    }

    /// Wake the host and wait until the view `id` holds a seat.
    fn wait_view_seated(host: &LuaHost, id: &str) {
        host.handle().emit(SLOT_EVENT, json!({}));
        wait_event(host, |event| {
            matches!(event, HostEvent::PanelViewsSync { views }
                if views.iter().any(|view| view.id == id))
        });
    }

    /// One ask of `views` over `mirror`: the answers that land, and
    /// every event the host sent before them on the trip (a work item
    /// sends all it has to before its answer).
    fn ask_views(
        host: &LuaHost,
        views: &[&str],
        mirror: serde_json::Value,
    ) -> (Vec<crate::core::lua_host::PanelAnswerRow>, Vec<String>) {
        host.send(crate::core::lua_host::HostCommand::PanelAsk {
            token: 1,
            views: views.iter().map(|view| (*view).to_owned()).collect(),
            mirror,
        });
        let mut passed = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match host.try_event() {
                Some(HostEvent::PanelAnswer {
                    token: 1, values, ..
                }) => return (values, passed),
                Some(event) => passed.push(format!("{event:?}")),
                None => {
                    assert!(
                        Instant::now() < deadline,
                        "the panel answer for ask 1 never landed; passed over: {passed:?}"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    /// One chip answer: a rows table of the one chip.
    fn chip_row(
        chip: &str,
        text: &str,
        class: Option<&str>,
        copy: Option<&str>,
        tip: Option<&str>,
        action: Option<ChipAction>,
    ) -> PanelContent {
        PanelContent::Rows {
            rows: vec![PanelItem::Chip(PanelChip {
                chip: chip.to_owned(),
                text: Some(text.to_owned()),
                spans: None,
                badge: None,
                tip: tip.map(str::to_owned),
                class: class.map(str::to_owned),
                copy: copy.map(str::to_owned),
                action,
            })],
        }
    }

    /// One ask's answer for the view `id`.
    fn answered(rows: &[crate::core::lua_host::PanelAnswerRow], id: &str) -> Option<PanelContent> {
        rows.iter()
            .find(|row| row.id == id)
            .and_then(|row| row.content.clone())
    }

    /// Put a declaration list in a canonical order. A span's inline
    /// `style` crosses as a Lua table, and Lua walks string keys in
    /// an order that differs from interpreter to interpreter, so a
    /// pin compares the declarations as a set.
    fn sorted_declarations(style: &mut [Declaration]) {
        style.sort_by_key(|declaration| format!("{declaration:?}"));
    }

    /// The docs' chip examples are working views on this host, driven
    /// as the shell drives them. One ask answers each: the
    /// typed-answers example as a chip with its span list, and the
    /// clock with its copy value. The copy chip's answer carries
    /// `copy` and no `action`, the shape the shell's click fork reads
    /// to write the clipboard and send nothing to Lua, and the ask's
    /// own trip sends the owner no press. A press on the plain chip,
    /// the command the shell sends for a chip with neither verb,
    /// reaches the owning plugin's `slot-event` handler with the four
    /// keys.
    #[test]
    fn the_docs_chip_examples_answer_an_ask_and_a_plain_press_reaches_the_owner() {
        let chips = TempDir::new("docs-chips");
        chips_plugin(
            &chips,
            &format!("{TYPED_CHIP_EXAMPLE}\n{CLOCK_EXAMPLE}\n{PRESS_LISTENER}"),
        );
        let host = LuaHost::new(&chips.0);
        wait_view_seated(&host, "clock");
        let (rows, trip) = ask_views(&host, &["net", "clock"], json!({ "clock": "12:30" }));
        let Some(PanelContent::Rows { rows: net }) = answered(&rows, "net") else {
            panic!(
                "the typed-answers example answers no rows: {:?}",
                answered(&rows, "net")
            );
        };
        assert_eq!(net.len(), 1, "one chip row: {net:?}");
        let PanelItem::Chip(chip) = &net[0] else {
            panic!("the row is no chip: {:?}", net[0]);
        };
        assert_eq!(
            (
                chip.chip.as_str(),
                chip.text.as_ref(),
                chip.badge.as_ref(),
                chip.tip.as_ref(),
                chip.class.as_ref(),
                chip.copy.as_ref(),
                chip.action.as_ref(),
            ),
            ("net", None, None, None, None, None, None),
            "the example's chip carries its span list and nothing else"
        );
        let Some([span]) = chip.spans.as_deref() else {
            panic!("the chip's label is one span: {:?}", chip.spans);
        };
        assert_eq!(
            (
                span.text.as_str(),
                span.class.as_deref(),
                span.id.as_deref()
            ),
            (" 1.2 MB/s", Some("net metric"), Some("rx")),
            "the span's text, class, and id"
        );
        let mut style = span.style.clone();
        sorted_declarations(&mut style);
        assert_eq!(
            style,
            vec![
                Declaration::Color(SlotColor::Token("accent".to_owned())),
                Declaration::Icon("↓".to_owned()),
                Declaration::Weight(crate::core::style_engine::FontWeight::Bold),
            ],
            "the span's three declarations, compared as a set: their order is Lua's"
        );
        assert_eq!(
            answered(&rows, "clock"),
            Some(chip_row(
                "clock",
                "◷ 12:30",
                None,
                Some("12:30"),
                Some("Click to copy"),
                None
            )),
            "the clock chip carries the mirror's clock and its copy value"
        );
        assert!(
            trip.iter().all(|event| !event.contains("press ")),
            "the ask's trip sends the owner no press: {trip:?}"
        );

        let strip = TempDir::new("docs-widget");
        plain_plugin(
            &strip,
            "build",
            &format!("{BUILD_WIDGET_EXAMPLE}\n{PRESS_LISTENER}"),
        );
        let host = LuaHost::new(&strip.0);
        wait_view_seated(&host, "build");
        let (rows, _) = ask_views(&host, &["build"], serde_json::Value::Null);
        assert_eq!(
            answered(&rows, "build"),
            Some(chip_row(
                "build",
                "ok",
                None,
                None,
                Some("The build widget"),
                None
            )),
            "the widget answers its plain chip, idle"
        );
        host.panel_chip("build", "build");
        let press = wait_event(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("press ")),
        );
        assert!(
            matches!(
                press,
                HostEvent::Log(ref line) if line.ends_with("press chip:press panel build build")
            ),
            "the owner's handler receives surface, slot, and element_id under kind `chip:press`: {press:?}"
        );
    }

    /// The docs' command-chip example is a working view: it answers
    /// off the mirror's three command facts, and answers nil when no
    /// command ran.
    #[test]
    fn the_docs_command_chip_example_answers_off_the_mirror() {
        let dir = TempDir::new("docs-command");
        chips_plugin(&dir, COMMAND_CHIP_EXAMPLE);
        let host = LuaHost::new(&dir.0);
        wait_view_seated(&host, "command");
        let command = |facts: serde_json::Value| {
            let (rows, _) = ask_views(&host, &["command"], facts);
            answered(&rows, "command")
        };
        assert_eq!(
            command(json!({ "foreground": "cargo", "running_elapsed": 4.0 })),
            Some(chip_row(
                "command",
                "⧗ cargo 0:04",
                None,
                Some("cargo"),
                Some("Click to copy the name"),
                None
            )),
            "a running command shows its live elapsed"
        );
        assert_eq!(
            command(json!({
                "frozen": { "name": "make", "duration_seconds": 161.0 },
                "exit_status": 3,
            })),
            Some(chip_row(
                "command",
                "⧗ make 2:41",
                Some("attention"),
                Some("3"),
                Some("Last command failed. Click to copy the code."),
                None
            )),
            "a failed command wears the attention class and copies its code"
        );
        assert_eq!(
            command(json!({})),
            None,
            "with no command the view answers nil"
        );
    }
}
