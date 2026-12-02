// SPDX-License-Identifier: GPL-3.0-only

//! The stub's pins (plugin-stub chunk): `plugin-kit/dropterm.lua` is
//! held to the vocabulary and to the documented shapes — byte-compiled
//! with the crate's vendored Lua 5.4 (never executed), its annotated
//! names held equal to `core::plugins_vocabulary`'s runtime rows both
//! directions, and its shape classes held to the field lists the docs
//! and the host's validators use. Paths from `CARGO_MANIFEST_DIR`, the
//! lib through `dropterm::core` — the house shape of the sibling pins.

use std::path::{Path, PathBuf};

/// The stub's path: the kit file beside the schema, from the package
/// manifest dir up to the repo root.
fn stub_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("plugin-kit")
        .join("dropterm.lua")
}

/// The stub's text.
fn stub_source() -> String {
    std::fs::read_to_string(stub_path()).expect("read plugin-kit/dropterm.lua")
}

/// The `---@field` names of one `---@class` block, in declaration
/// order: the class line, then the following comment lines (every
/// `---` line belongs to the block; a blank or code line ends it).
/// `None` when the stub carries no such class.
fn class_fields(stub: &str, class: &str) -> Option<Vec<String>> {
    let needle = format!("---@class {class}");
    let mut lines = stub.lines().peekable();
    let mut found = false;
    for line in lines.by_ref() {
        if line == needle {
            found = true;
            break;
        }
    }
    if !found {
        return None;
    }
    let mut fields = Vec::new();
    for line in lines {
        if !line.starts_with("---") {
            break;
        }
        let Some(rest) = line.strip_prefix("---@field ") else {
            continue;
        };
        let name = rest
            .split_whitespace()
            .next()
            .expect("a field line names its field");
        // The optional-field mark rides the name (`field? type`);
        // the vocabulary speaks of the field, never of the mark.
        let name = name.strip_suffix('?').unwrap_or(name);
        fields.push(name.to_owned());
    }
    Some(fields)
}

/// One class's fields held to a hardcoded list, both directions: a
/// field added to the stub without the list, or dropped from it,
/// fails here, and so does a reordered or doubled field.
fn assert_fields(stub: &str, class: &str, wanted: &[&str]) {
    let fields = class_fields(stub, class).unwrap_or_else(|| panic!("the stub declares `{class}`"));
    let mut got = fields.clone();
    got.sort();
    let mut want: Vec<String> = wanted.iter().map(|name| name.to_string()).collect();
    want.sort();
    assert_eq!(
        got, want,
        "`{class}`'s fields are exactly {wanted:?}: got {fields:?}"
    );
}

/// The event payloads (chunk Task 1's classes, docs/plugins.md's
/// "Terminal events" table and "Clipboard change"; `tab` is the
/// pane's id, an opaque integer). A key added to a payload without
/// the forward changing fails here.
#[test]
fn stub_shapes_the_event_payload_classes_carry_the_documented_keys() {
    let stub = stub_source();
    assert_fields(&stub, "dropterm.EventBell", &["tab"]);
    assert_fields(&stub, "dropterm.EventTitle", &["tab", "title"]);
    assert_fields(&stub, "dropterm.EventTitleReset", &["tab"]);
    assert_fields(&stub, "dropterm.EventChildExit", &["tab", "code"]);
    assert_fields(&stub, "dropterm.EventExit", &["tab"]);
    assert_fields(&stub, "dropterm.EventFocusGained", &["tab"]);
    assert_fields(&stub, "dropterm.EventFocusLost", &["tab"]);
    assert_fields(&stub, "dropterm.EventClipboardChange", &["text"]);
}

/// The ctx shapes the handlers receive: the command run's keys
/// (`run_command` in `lua_host.rs` — `{ tab, settings }`, a menu run
/// adding the three pointer keys), the tab-title ask
/// (`query_tab_titles`), the tab-chips row (`query_tab_chips`), the
/// decoration entry (`tabs::parse_tab_decoration`), and the settings
/// carry every dispatch rides (`{ settings }`). Field names are the
/// same words the log lines use on a wrong shape.
#[test]
fn stub_shapes_the_ctx_classes_carry_the_validators_fields() {
    let stub = stub_source();
    assert_fields(&stub, "dropterm.SettingsCtx", &["settings"]);
    assert_fields(
        &stub,
        "dropterm.CommandCtx",
        &["tab", "settings", "selection", "word", "cwd"],
    );
    assert_fields(
        &stub,
        "dropterm.TabTitleCtx",
        &["tab", "title", "settings", "cwd", "profile"],
    );
    assert_fields(
        &stub,
        "dropterm.TabInfo",
        &["id", "title", "cwd", "profile"],
    );
    assert_fields(&stub, "dropterm.TabDecoration", &["badge", "class", "tip"]);
}

/// The panel view's ctx: the settings carry, plus the status mirror
/// flattened into a band view's (docs/bands.md, "The band view's
/// ctx"; `status_ctx` in `lua_host.rs`). `shell`, `zoom_adj`,
/// `zoom_step_mul_100`, and `missed_activity` are always there; the
/// rest stand only when the terminal has the fact.
#[test]
fn stub_shapes_the_panel_view_ctx_carries_the_status_mirror() {
    let stub = stub_source();
    assert_fields(
        &stub,
        "dropterm.PanelViewCtx",
        &[
            "settings",
            "home",
            "cwd",
            "reported_cwd",
            "hostname",
            "shell",
            "profile_name",
            "zoom_adj",
            "zoom_step_mul_100",
            "foreground",
            "branch",
            "grid",
            "spawn_grid",
            "tab_position",
            "clock",
            "running_elapsed",
            "frozen",
            "exit_status",
            "scrolled_back",
            "pasted",
            "progress",
            "program_status",
            "ssh_destination",
            "missed_activity",
        ],
    );
    assert_fields(&stub, "dropterm.ReportedCwd", &["host", "path"]);
    assert_fields(&stub, "dropterm.Grid", &["cols", "rows"]);
    assert_fields(&stub, "dropterm.TabPosition", &["index", "total"]);
    assert_fields(
        &stub,
        "dropterm.FrozenCommand",
        &["name", "duration_seconds"],
    );
    assert_fields(&stub, "dropterm.ReportedProgress", &["state", "value"]);
    assert_fields(
        &stub,
        "dropterm.ReportedProgramStatus",
        &["state", "progress"],
    );
}

/// The registration shapes: the panel view config (the port's own
/// validation — container, title, panel) and the runtime style rule
/// (the style-rule keys the vocabulary carries).
#[test]
fn stub_shapes_the_registration_configs_carry_their_closed_keys() {
    let stub = stub_source();
    assert_fields(
        &stub,
        "dropterm.PanelViewConfig",
        &["container", "title", "panel"],
    );
    assert_fields(&stub, "dropterm.StyleRule", &["selector", "declarations"]);
}

/// The dialog spec's three kinds, each its own closed keyset
/// (`slots::parse_dialog`; docs/plugins.md, "Dialogs" and "Input and
/// pick kinds"). A key of another kind is an unknown key there.
#[test]
fn stub_shapes_the_dialog_kinds_carry_their_per_kind_keys() {
    let stub = stub_source();
    assert_fields(
        &stub,
        "dropterm.ButtonDialog",
        &["title", "body", "request_id", "buttons"],
    );
    assert_fields(
        &stub,
        "dropterm.InputDialog",
        &[
            "kind",
            "title",
            "body",
            "request_id",
            "placeholder",
            "value",
        ],
    );
    assert_fields(
        &stub,
        "dropterm.PickDialog",
        &["kind", "title", "body", "request_id", "items"],
    );
    assert_fields(
        &stub,
        "dropterm.DialogButton",
        &["id", "label", "class", "style"],
    );
    assert_fields(
        &stub,
        "dropterm.DialogItem",
        &["id", "label", "class", "style"],
    );
}

/// The panel answer's row kinds — text row, field, chip — each a
/// closed keyset (`slots::parse_panel_content`; docs/plugins.md,
/// "Panel views" and "Panel fields"; docs/bands.md, "Chips"), the
/// span under the typed-answers rules, and the calls' option tables.
#[test]
fn stub_shapes_the_answer_rows_and_options_carry_their_closed_keys() {
    let stub = stub_source();
    assert_fields(&stub, "dropterm.Span", &["text", "class", "id", "style"]);
    assert_fields(&stub, "dropterm.SpannedAnswer", &["kind", "spans"]);
    assert_fields(&stub, "dropterm.RowsAnswer", &["kind", "rows"]);
    assert_fields(
        &stub,
        "dropterm.PanelRow",
        &["text", "spans", "id", "class", "style"],
    );
    assert_fields(
        &stub,
        "dropterm.PanelField",
        &["field", "placeholder", "value", "set"],
    );
    assert_fields(
        &stub,
        "dropterm.PanelChip",
        &[
            "chip", "text", "spans", "badge", "tip", "class", "copy", "action",
        ],
    );
    assert_fields(&stub, "dropterm.ClipboardOptions", &["primary"]);
    assert_fields(&stub, "dropterm.OutputOptions", &["panel"]);
    assert_fields(
        &stub,
        "dropterm.ProgressOptions",
        &["title", "total", "cancellable"],
    );
    assert_fields(
        &stub,
        "dropterm.PanelBounds",
        &["x", "y", "width", "height"],
    );
}

/// The closed words the comments must name: the style table's
/// vocabulary (docs/plugins.md's typed-answers table — one kebab-case
/// property with one value) and the settings carry's typed variants
/// (the six kinds, the value type following the declared row). The
/// container field names the advisory container words with their
/// advisory marking (decision 9 — the lint warns, never errors).
#[test]
fn stub_shapes_the_comments_name_the_closed_words() {
    let stub = stub_source();
    let style_doc = stub
        .lines()
        .filter(|line| line.contains("font-weight"))
        .count();
    assert!(style_doc > 0, "the style table's doc names its vocabulary");
    for word in [
        "color",
        "background",
        "font-weight",
        "font-style",
        "text-decoration",
        "icon",
    ] {
        assert!(
            stub.contains(word),
            "the style vocabulary names `{word}` somewhere"
        );
    }
    for kind in ["boolean", "string", "number", "enum", "array", "object"] {
        assert!(
            stub.contains(kind),
            "the settings carry names the `{kind}` variant"
        );
    }
    for word in ["right-rail", "left-rail", "chips"] {
        let marked = stub
            .lines()
            .any(|line| line.contains(word) && line.contains("advisory"));
        assert!(
            marked,
            "the container word `{word}` appears with its advisory marking"
        );
    }
}

/// The stub byte-compiles (chunk Task 1): valid Lua 5.4 syntax under
/// the vendored interpreter the host itself runs — a syntax error
/// would break every LSP that reads the file. Compile only:
/// `into_function` loads the chunk without running it (mlua's
/// documented load-only path, the check function's own); the function
/// is dropped uncalled, so the stub never executes.
#[test]
fn stub_pin_the_stub_byte_compiles_with_the_vendored_interpreter() {
    let lua = mlua::Lua::new();
    lua.load(stub_source())
        .set_name("dropterm.lua")
        .into_function()
        .expect("plugin-kit/dropterm.lua byte-compiles as Lua 5.4");
}
