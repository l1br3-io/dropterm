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

/// The contract's documented vocabulary: every key the Rust
/// types declare, both `SlotColor` forms, the `slot-event` name,
/// and the dialog's keys — a key added without its docs row
/// fails the pin until the row follows. The backticked form is
/// required, so a bare word elsewhere in the prose cannot
/// satisfy the check. The words from [`BANDS_PAGE_KEYS_FROM`] on
/// are the bands page's (panel-bands); the rest are the
/// typed-answers section's.
const DOCUMENTED_KEYS: [&str; 81] = [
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
    // the tabs' words (panel-bands): the verb table, its eight
    // verbs, and the strip's decoration source
    "tabs",
    "new",
    "select",
    "close",
    "rename",
    "duplicate",
    "move",
    "pin",
    "label",
    "tab_chips",
    // the tab rows source's wrap choice (tab-rows)
    "wrap",
];

/// The bands page: the author's page for bands, chips, and tabs,
/// the second doc source beside the typed-answers section.
fn bands_page() -> &'static str {
    include_str!("../../../../docs/docs/bands.md")
}

/// The Clipboard section of docs/docs/plugin-state.md.
fn clipboard_section() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-state.md");
    let (_, rest) = docs
        .split_once("\n## Clipboard\n")
        .expect("docs/docs/plugin-state.md carries the Clipboard section");
    rest
}

/// The Dialogs section of docs/docs/plugin-dialogs.md to the end
/// of the page: the button dialog and the input and pick kinds.
fn dialogs_section() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-dialogs.md");
    let (_, rest) = docs
        .split_once("## Dialogs")
        .expect("docs/docs/plugin-dialogs.md carries the Dialogs section");
    rest
}

/// The Output channels section of docs/docs/plugin-output.md.
fn output_section() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-output.md");
    let (_, rest) = docs
        .split_once("## Output channels")
        .expect("docs/docs/plugin-output.md carries the Output channels section");
    rest
}

/// The Panel views section of docs/docs/plugin-panels.md.
fn panel_views_section() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-panels.md");
    let (_, rest) = docs
        .split_once("## Panel views")
        .expect("docs/docs/plugin-panels.md carries the Panel views section");
    rest
}

/// The Panels section of docs/docs/plugin-panels.md.
fn panels_section() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-panels.md");
    let (_, rest) = docs
        .split_once("\n## Panels\n")
        .expect("docs/docs/plugin-panels.md carries the Panels section");
    rest
}

/// The Progress section of docs/docs/plugin-output.md.
fn progress_section() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-output.md");
    let (_, rest) = docs
        .split_once("\n## Progress\n")
        .expect("docs/docs/plugin-output.md carries the Progress section");
    rest
}

/// The State section of docs/docs/plugin-state.md.
fn state_section() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-state.md");
    let (_, rest) = docs
        .split_once("\n## State\n")
        .expect("docs/docs/plugin-state.md carries the State section");
    rest
}

/// The typed-answers section of docs/docs/plugin-runtime.md, split
/// to its own H2 — a key named like prose elsewhere in the file
/// cannot satisfy the check from outside the contract's own
/// section. (The section moved here from plugins.md, rewrite DR4.)
fn typed_answers_section() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-runtime.md");
    let (_, rest) = docs
        .split_once("## Typed answers")
        .expect("docs/docs/plugin-runtime.md carries the typed-answers section");
    rest
}

/// The first of `keys` the section lacks, if any.
fn undocumented_in<'a>(section: &str, keys: &[&'a str]) -> Option<&'a str> {
    keys.iter()
        .copied()
        .find(|key| !section.contains(&format!("`{key}`")))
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

mod dialog_slot;
mod event_payload;
mod input_slot;
mod output_channels;
mod panel_bands;
mod panel_controls;
mod panel_float;
mod panel_slot;
mod panel_verbs;
mod slot_answer;
mod slot_contract;
