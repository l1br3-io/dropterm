-- SPDX-License-Identifier: GPL-3.0-only
--
-- The LuaCATS stub for the DropTerm plugin port (the plugin-authoring
-- initiative, module `plugin-stub`): the whole runtime surface
-- `require('dropterm')` hands a plugin, annotated for the author's
-- editor (LSP diagnostics before any run) and for the authoring agent
-- (a machine-readable surface list). It annotates; it does not
-- execute — a stub, never a shim.
--
-- The vocabulary table (`core::plugins_vocabulary`, the file
-- `dropterm/src/core/plugins_vocabulary.rs`) is the single source the
-- stub invents nothing outside: a name absent from the table must not
-- appear here, and vice versa — the pin test
-- (`dropterm/tests/plugin_stub_pins.rs`) holds both directions, and
-- byte-compiles this file with the host's own vendored Lua 5.4.
-- The table's advisory rows (the container words, decision 9) appear
-- marked as advisory in the comments, a lint's warning and never an
-- error. `status_segment` appears only as its explicitly retired
-- annotation: the port still registers it, and it takes no seat.

---@meta

-- ── The module ──────────────────────────────────────────────────────
-- The sixteen names the port installs, in the vocabulary's own
-- declaration order (`module.set`, `dropterm/src/core/lua_host.rs`).

---@class dropterm
---@field on fun(event: string, handler: dropterm.EventHandler): nil
---@field emit fun(event: string, payload?: any): nil
---@field styles fun(rules: dropterm.StyleRule[]): nil
---@deprecated
---@field status_segment nil
---@field tab_title fun(handler: dropterm.TabTitleHandler): nil
---@field tab_chips fun(handler: dropterm.TabChipsHandler): nil
---@field command fun(name: string, description: string, handler: dropterm.CommandHandler): nil
---@field send_text fun(text: string): nil
---@field dialog fun(spec: dropterm.DialogSpec): nil
---@field panel_view fun(id: string, config: dropterm.PanelViewConfig, handler: dropterm.PanelViewHandler): nil
---@field output fun(name: string, options?: dropterm.OutputOptions): dropterm.OutputHandle|nil
---@field state dropterm.State
---@field progress dropterm.Progress
---@field tabs dropterm.Tabs
---@field clipboard dropterm.Clipboard
---@field panels dropterm.Panels

-- `on(event, handler)` registers on the bus. `event` is any word —
-- custom event names are legal, so the vocabulary's lint never errors
-- over `on(<event>)` (decision 9). The terminal's own life delivers
-- under seven closed names, each with a payload class below
-- (docs/plugins.md, "Terminal events"): `bell`, `title`, `title-reset`,
-- `child-exit`, `exit`, `focus-gained`, `focus-lost`. One more closed
-- name, `clipboard-change` (the same page's section by that name),
-- reaches only the plugins declaring the `clipboard-watch` permission.
-- `emit(event, payload?)` dispatches to every handler registered for
-- `event`, in registration order; the reserved word `status-refresh`
-- is translated into a requery, never dispatched.

-- ── The event payloads ──────────────────────────────────────────────
-- One class per closed event name; `tab` is the pane's tab id, an
-- opaque integer stable for the pane's life. Pinned: the vocabulary's
-- terminal-event rows (their `forward_to_lua` sites) and
-- docs/plugins.md's events table.

---@class dropterm.EventBell
---The `bell` event: the terminal bell (`printf '\a'`). Pinned: the
---`TermEvent::Bell` forward in `dropterm/src/terminal/view.rs`.
---@field tab integer

---@class dropterm.EventTitle
---The `title` event: an OSC 0/2 report, change-gated — only when the
---title actually moves. Pinned: the OSC 0/2 forward in
---`dropterm/src/terminal/view.rs`.
---@field tab integer
---@field title string

---@class dropterm.EventTitleReset
---The `title-reset` event: the title cleared (an empty OSC 0/2
---report), only when one was set. Pinned: the `TermEvent::ResetTitle`
---forward in `dropterm/src/terminal/view.rs`.
---@field tab integer

---@class dropterm.EventChildExit
---The `child-exit` event: a command finished (the OSC 133;D report).
---Pinned: the OSC 133;D forward in `dropterm/src/terminal/view.rs`.
---@field tab integer
---@field code integer

---@class dropterm.EventExit
---The `exit` event: the tab's shell exited, as the pane tears down.
---Pinned: the teardown forward in `dropterm/src/terminal/view.rs`.
---@field tab integer

---@class dropterm.EventFocusGained
---The `focus-gained` event: the DropTerm window became
---keyboard-active. Pinned: the focus forward in
---`dropterm/src/app_shell.rs`.
---@field tab integer

---@class dropterm.EventFocusLost
---The `focus-lost` event: the window stopped being keyboard-active.
---Pinned: the focus forward in `dropterm/src/app_shell.rs`.
---@field tab integer

---@class dropterm.EventClipboardChange
---The `clipboard-change` event: one payload key, what the clipboard
---holds now (docs/plugins.md, "Clipboard change"). Delivered only to
---the plugins holding the `clipboard-watch` permission. Pinned:
---`lua_host::CLIPBOARD_CHANGE_EVENT`.
---@field text string

-- ── The tables and the channel handle ───────────────────────────────
-- The five table names and the handle `dropterm.output` returns, with
-- every nested call the vocabulary carries.

---@class dropterm.State
---The calling plugin's own key-value store, kept by the host
---(docs/plugins.md, "State"; `state_table.set` in `lua_host.rs`).
---A stored value is JSON: booleans, numbers, strings, arrays and
---objects of those, nested at most 125 tables deep. A `get` hands
---back the plugin's own copy; `set` with no value (or `nil`) deletes.
---@field get fun(key: string): any
---@field set fun(key: string, value?: any): nil

---@class dropterm.Progress
---The chips band's one live item (docs/plugins.md, "Progress";
---`install_progress` in `lua_host.rs`). One item at a time; the chip
---leads the band while it stands, and never outlives its interpreter.
---@field open fun(id: string, opts?: dropterm.ProgressOptions): nil
---@field advance fun(id: string, by?: integer): nil
---@field finish fun(id: string): nil

---@class dropterm.Tabs
---The seven tab verbs (docs/bands.md, "Acting on tabs";
---`install_tabs` in `lua_host.rs`). Every verb is checked at the call
---against the tab list the shell last pushed: a good call answers
---`true` and rides one event to the shell, a wrong-shaped argument or
---an unknown id answers `false` at one log line. A `move` index is
---counted from 1, as Lua counts.
---@field new fun(profile?: string): boolean
---@field select fun(id: integer): boolean
---@field close fun(id: integer): boolean
---@field rename fun(id: integer, title: string): boolean
---@field duplicate fun(id: integer): boolean
---@field move fun(id: integer, index: integer): boolean
---@field pin fun(id: integer): boolean

---@class dropterm.Clipboard
---The clipboard's text, read and written (docs/plugins.md,
---"Clipboard"; `install_clipboard` in `lua_host.rs`). Text only, as
---UTF-8; one 1 MiB cap bounds both calls. Both run on the host
---thread, and every other plugin waits behind them — keep them in a
---command or event handler.
---@field read fun(opts?: dropterm.ClipboardOptions): string|nil
---@field write fun(text: string, opts?: dropterm.ClipboardOptions): boolean

---@class dropterm.Panels
---The Panel verbs (docs/plugins.md, "Panels" — "A plugin's own
---calls"; `install_panels` in `lua_host.rs`). Each call names any
---standing Panel by its id — the ids are one flat space — and
---answers `true` when the Panel stands and the call was queued,
---`false` at one log line otherwise. There is no `close`: closing a
---Panel is docking it.
---@field open fun(id: string, bounds?: dropterm.PanelBounds): boolean
---@field float fun(id: string, bounds?: dropterm.PanelBounds): boolean
---@field dock fun(id: string): boolean

---@class dropterm.OutputHandle
---The handle `dropterm.output` returns (docs/plugins.md, "Output
---channels"; the handle's `line`/`clear` sets in `lua_host.rs`). A
---channel is the plugin's own visible log: one titled section in the
---right rail, its newest 200 lines, a line at most 4,096 bytes.
---@field line fun(self: dropterm.OutputHandle, text: string|number): nil
---@field clear fun(self: dropterm.OutputHandle): nil

-- ── The handlers ────────────────────────────────────────────────────

---@alias dropterm.EventHandler fun(payload: any, settings_ctx: dropterm.SettingsCtx): nil
---The payload stays the handler's first argument exactly as the event
---documents it; the settings ctx rides the second.

---@alias dropterm.TabTitleHandler fun(ctx: dropterm.TabTitleCtx): string|nil
---Returns the tab's new title — the empty string honored verbatim —
---or `nil`, no opinion: the tab falls back to its `Terminal N`
---default (docs/tab-titles.md, "The provider contract").

---@alias dropterm.TabChipsHandler fun(tabs: dropterm.TabInfo[]): table<integer, dropterm.TabDecoration|nil>
---Receives the tab list and answers, per tab id, a decoration — a tab
---the answer leaves out, or whose entry is nil or empty, wears
---nothing (docs/bands.md, "Decorating tabs").

---@alias dropterm.CommandHandler fun(ctx: dropterm.CommandCtx): nil
---Fire-and-forget: no reply arm, the sending side never waits
---(docs/script-commands.md).

---@alias dropterm.PanelViewHandler fun(ctx: dropterm.PanelViewCtx): dropterm.PanelAnswer|nil
---A `nil` answer hides the view this round; a wrong shape costs one
---log line and the view keeps its prior content (docs/plugins.md,
---"Panel views").

-- ── The shapes the handlers receive and answer ──────────────────────
-- Declared here so the signatures above resolve; their fields carry
-- the next slice (the chunk's Task 2).

---@class dropterm.SettingsCtx
---The settings carry the second handler argument wraps: the
---dispatching plugin's declared rows, every one present, filled with
---the stored value or the row's default.

---@class dropterm.CommandCtx
---A command run's ctx: the invoking pane's id and the settings
---carry; a menu run adds the three pointer keys beside them.

---@class dropterm.TabTitleCtx
---One tab ask: the raw OSC 0/2 report and the tab's facts.

---@class dropterm.TabInfo
---One row of the tab chips ask's list.

---@class dropterm.TabDecoration
---One tab's decoration: a badge, a class, a tip — never the label.

---@class dropterm.PanelViewCtx
---A panel ask's ctx: the settings carry; a band view receives the
---status mirror flattened beside it.

---@class dropterm.PanelViewConfig
---The registration config: where the view seats and what it titles.

---@class dropterm.OutputOptions
---The channel factory's options: the one-key `{ panel }` table.

---@class dropterm.StyleRule
---One rule of a runtime style sheet.

---@alias dropterm.DialogSpec dropterm.ButtonDialog|dropterm.InputDialog|dropterm.PickDialog
---The dialog spec is one kind per dialog: the button row (a table
---with no `kind` word), a text field, or a single-select list — each
---kind its own closed keyset.

---@class dropterm.ButtonDialog
---The button dialog: one to three buttons, unique non-empty ids.

---@class dropterm.InputDialog
---The input dialog: one single-line text field, Enter submits.

---@class dropterm.PickDialog
---The pick dialog: a single-select list, one to fifty items.

---@alias dropterm.PanelAnswer string|dropterm.SpannedAnswer|dropterm.RowsAnswer
---A flat answer (a string or styled spans) paints as one row; the
---`rows` shape paints one row per entry.

---@class dropterm.SpannedAnswer
---The styled flat answer: an ordered flat span list, no nesting.

---@class dropterm.RowsAnswer
---The rows answer: one entry per row — text rows, fields, chips.

---@class dropterm.ClipboardOptions
---The clipboard calls' one-key options table.

---@class dropterm.ProgressOptions
---The progress item's options: a closed set of three.

---@class dropterm.PanelBounds
---A Panel's first-open suggestion: four pixel numbers.
