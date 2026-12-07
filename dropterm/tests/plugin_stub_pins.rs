// SPDX-License-Identifier: GPL-3.0-only

//! The stub's pins (plugin-stub chunk): `plugin-kit/dropterm.lua` is
//! held to the vocabulary and to the documented shapes — byte-compiled
//! with the crate's vendored Lua 5.4 (never executed), its annotated
//! names held equal to `core::plugins_vocabulary`'s runtime rows both
//! directions, and its shape classes held to the field lists the docs
//! and the host's validators use. Paths from `CARGO_MANIFEST_DIR`, the
//! lib through `dropterm::core` — the house shape of the sibling pins.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dropterm::core::plugins_vocabulary::{self, VocabGroup, VocabPin};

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
    let plain = format!("---@class {class}");
    let exact = format!("---@class (exact) {class}");
    let mut lines = stub.lines().peekable();
    let mut found = false;
    for line in lines.by_ref() {
        if line == plain || line == exact {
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
    assert_fields(&stub, "dropterm.EventUserVar", &["tab", "name", "value"]);
    assert_fields(&stub, "dropterm.EventCommandStarted", &["tab"]);
    assert_fields(&stub, "dropterm.EventChildExit", &["tab", "code"]);
    assert_fields(&stub, "dropterm.EventExit", &["tab"]);
    assert_fields(&stub, "dropterm.EventCwd", &["tab", "cwd"]);
    assert_fields(&stub, "dropterm.EventFocusGained", &["tab"]);
    assert_fields(&stub, "dropterm.EventFocusLost", &["tab"]);
    assert_fields(&stub, "dropterm.EventClipboardChange", &["text"]);
    assert_fields(
        &stub,
        "dropterm.EventSlot",
        &[
            "surface",
            "slot",
            "element_id",
            "kind",
            "request_id",
            "value",
        ],
    );
    // A job's result (plugin-jobs): the five keys the event carries,
    // and `spawn`'s options beside it.
    assert_fields(
        &stub,
        "dropterm.JobResult",
        &["id", "exit_code", "stdout", "stderr", "timed_out"],
    );
    assert_fields(&stub, "dropterm.SpawnOptions", &["event", "timeout"]);
}

/// The ctx shapes the handlers receive: the command run's keys
/// (`run_command` in `lua_host/dispatch.rs` — `{ tab, settings }`, a
/// menu run adding the three pointer keys, a link run adding `args`
/// for a command that opted in), the tab-title ask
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
        &[
            "tab",
            "settings",
            "selection",
            "word",
            "cwd",
            "label",
            "args",
        ],
    );
    assert_fields(&stub, "dropterm.CommandOptions", &["link_args"]);
    assert_fields(&stub, "dropterm.RunOptions", &["args"]);
    assert_fields(
        &stub,
        "dropterm.TabTitleCtx",
        &["tab", "title", "settings", "cwd", "profile"],
    );
    assert_fields(
        &stub,
        "dropterm.TabInfo",
        &["id", "title", "cwd", "profile", "label"],
    );
    assert_fields(
        &stub,
        "dropterm.TabRowsInfo",
        &["id", "title", "name", "cwd", "profile", "label"],
    );
    assert_fields(&stub, "dropterm.TabDecoration", &["badge", "class", "tip"]);
    assert_fields(&stub, "dropterm.TabLabel", &["text", "color"]);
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

/// The `on()` comment's closed terminal words: the count word and the
/// name list move together (docs/plugins.md, "Terminal events" —
/// ten names today, the window's pair and the link pair included by
/// their own sections). A name added to the table without the
/// comment — or a comment naming a word the table dropped — fails
/// here.
#[test]
fn stub_pin_the_on_comment_names_the_closed_terminal_words() {
    let stub = stub_source();
    let comments: String = stub
        .lines()
        .filter(|line| line.trim_start().starts_with("--"))
        .collect();
    assert!(
        comments.contains("under ten closed names"),
        "the on() comment's count word follows the table's ten terminal events"
    );
    for word in [
        "bell",
        "title",
        "title-reset",
        "user-var-changed",
        "command-started",
        "child-exit",
        "exit",
        "cwd-changed",
        "focus-gained",
        "focus-lost",
    ] {
        assert!(
            comments.contains(&format!("`{word}`")),
            "the on() comment's list names `{word}`"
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

/// The table classes and the vocabulary prefix each carries: the
/// module's five tables and the channel handle, whose leaves are the
/// vocabulary's nested calls (`state.get`, `output.line`, …). A
/// class added for a new table, or a nested-call group renamed in
/// the vocabulary, must update this map — the pin below holds both
/// sides to it.
const TABLE_CLASSES: &[(&str, &str)] = &[
    ("dropterm.State", "state"),
    ("dropterm.Progress", "progress"),
    ("dropterm.Tabs", "tabs"),
    ("dropterm.Clipboard", "clipboard"),
    ("dropterm.Panels", "panels"),
    ("dropterm.OutputHandle", "output"),
];

/// The stub's module surface and the vocabulary's module names are
/// held equal, both directions (chunk Task 3): the twenty-one names the
/// port installs, and not one beside them. A name added to the stub
/// without the table — or dropped from either — fails here.
#[test]
fn stub_pin_the_module_names_are_held_equal_to_the_vocabulary() {
    let stub = stub_source();
    let mut stub_names =
        class_fields(&stub, "dropterm").expect("the stub declares the `dropterm` module class");
    stub_names.sort();
    let mut vocabulary: Vec<&str> = plugins_vocabulary::rows_in(VocabGroup::ModuleName)
        .map(|row| row.name)
        .collect();
    vocabulary.sort();
    assert_eq!(
        stub_names, vocabulary,
        "the stub's module fields are exactly the vocabulary's module names"
    );
}

/// The stub's nested calls and the vocabulary's are held equal, both
/// directions: each table class's leaves are exactly the
/// `<prefix>.` rows the table carries — a leaf added to the stub
/// without a row, a row without a leaf, a class without a group, or
/// a group without a class fails here.
#[test]
fn stub_pin_the_nested_calls_are_held_equal_to_the_vocabulary() {
    let stub = stub_source();
    let mut by_prefix: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for row in plugins_vocabulary::rows_in(VocabGroup::NestedCall) {
        let (prefix, leaf) = row
            .name
            .split_once('.')
            .expect("a nested call is a dotted name");
        by_prefix.entry(prefix).or_default().push(leaf);
    }
    for (prefix, leaves) in &by_prefix {
        let Some((class, _)) = TABLE_CLASSES.iter().find(|(_, p)| p == prefix) else {
            panic!("the vocabulary's `{prefix}.` calls name no stub class");
        };
        let mut stub_leaves =
            class_fields(&stub, class).unwrap_or_else(|| panic!("the stub declares `{class}`"));
        stub_leaves.sort();
        let mut want: Vec<&str> = leaves.clone();
        want.sort();
        assert_eq!(
            stub_leaves, want,
            "`{class}`'s leaves are exactly the `{prefix}.` calls"
        );
    }
    for (class, prefix) in TABLE_CLASSES {
        assert!(
            by_prefix.contains_key(prefix),
            "the stub's `{class}` carries `{prefix}.` calls the vocabulary does not name"
        );
    }
}

/// The table's advisory rows appear in the stub with their advisory
/// marking (chunk Task 3; decision 9 — the lint warns, never
/// errors): today the three container words, on the container
/// field's doc.
#[test]
fn stub_pin_the_advisory_rows_appear_marked_advisory() {
    let stub = stub_source();
    let advisory: Vec<&str> = plugins_vocabulary::rows()
        .iter()
        .filter(|row| matches!(row.pin, VocabPin::Advisory { .. }))
        .map(|row| row.name)
        .collect();
    assert_eq!(
        advisory.len(),
        3,
        "the table's advisory rows are the three container words: {advisory:?}"
    );
    for name in advisory {
        assert!(
            stub.lines()
                .any(|line| line.contains(name) && line.contains("advisory")),
            "the advisory row `{name}` appears in the stub with its advisory marking"
        );
    }
}

/// `status_segment` appears only as its explicitly retired
/// annotation (chunk Task 1's criterion): the module class names it
/// — the port still registers it — and the annotation is no live
/// signature, the retirement recorded beside it.
#[test]
fn stub_pin_status_segment_is_only_a_retired_annotation() {
    let stub = stub_source();
    let field = stub
        .lines()
        .find(|line| line.starts_with("---@field status_segment"))
        .expect("the module class names status_segment");
    assert!(
        field.ends_with(" nil"),
        "status_segment carries no live signature, only the retirement: {field}"
    );
    assert!(
        stub.lines()
            .any(|line| line.contains("status_segment") && line.contains("retired")),
        "the annotation records the retirement"
    );
}

/// The shapes the plugin passes or answers are `(exact)`: the host
/// refuses an invented key with one log line, and the stub says so
/// before any run. The stub also binds its class to a local and
/// returns it, the convention a Lua language server reads to type
/// `require('dropterm')`.
#[test]
fn stub_pin_the_shapes_are_exact_and_the_module_is_bound_and_returned() {
    let stub = stub_source();
    assert!(
        stub.contains("\nlocal dropterm = {}\n"),
        "the module class is bound to a local"
    );
    assert!(
        stub.trim_end().ends_with("return dropterm"),
        "the stub returns the module"
    );
    for class in [
        "dropterm.ButtonDialog",
        "dropterm.InputDialog",
        "dropterm.PickDialog",
        "dropterm.DialogButton",
        "dropterm.DialogItem",
        "dropterm.Span",
        "dropterm.PanelViewConfig",
        "dropterm.OutputOptions",
        "dropterm.StyleRule",
        "dropterm.ClipboardOptions",
        "dropterm.ProgressOptions",
        "dropterm.OpenUrlOptions",
        "dropterm.SpawnOptions",
        "dropterm.CommandOptions",
        "dropterm.RunOptions",
        "dropterm.PanelBounds",
        "dropterm.TabDecoration",
        "dropterm.TabContent",
        "dropterm.SpannedAnswer",
        "dropterm.RowsAnswer",
        "dropterm.PanelRow",
        "dropterm.PanelField",
        "dropterm.PanelChip",
    ] {
        assert!(
            stub.lines()
                .any(|line| line == format!("---@class (exact) {class}")),
            "`{class}` is exact: a table the plugin writes, closed"
        );
    }
}

/// The two calls that take options say so in their signatures
/// (`command`'s fourth parameter and `run`'s second, the port's
/// `command_options` and `run_options` in `lua_host/tables.rs`): a
/// language server reading the stub must flag the options' shapes and
/// nothing else about them.
#[test]
fn stub_pin_the_command_and_run_signatures_name_their_options() {
    let stub = stub_source();
    assert!(
        stub.contains(
            "---@field command fun(name: string, description: string, handler: dropterm.CommandHandler, opts?: dropterm.CommandOptions): nil"
        ),
        "`command`'s fourth parameter is its optional options table"
    );
    assert!(
        stub.contains("---@field run fun(name: string, opts?: dropterm.RunOptions): nil"),
        "`run`'s second parameter is its optional options table"
    );
}

/// The progress counts accept a whole number: the runtime's
/// `progress_count` reads an integer or a whole float above zero.
#[test]
fn stub_pin_the_progress_counts_are_whole_numbers() {
    let stub = stub_source();
    assert!(
        stub.contains("---@field advance fun(id: string, by?: number): nil"),
        "`progress.advance`'s count is a number"
    );
    assert!(
        stub.contains("---@field total? number"),
        "`progress.open`'s total is a number"
    );
}

/// The repo points a Lua language server at the kit: a `.luarc.json`
/// at the root adds `plugin-kit/` to the workspace library, so the
/// examples' `require('dropterm')` is typed in an editor opened on the
/// repository.
#[test]
fn stub_pin_the_repo_points_a_lua_server_at_the_kit() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.luarc.json");
    let config: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("read {}: {err}", path.display())),
    )
    .unwrap_or_else(|err| panic!("{} parses: {err}", path.display()));
    assert_eq!(
        config["workspace.library"],
        serde_json::json!(["${workspaceFolder}/plugin-kit"]),
        "the library list names the kit"
    );
}
