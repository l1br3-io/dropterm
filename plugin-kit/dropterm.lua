-- SPDX-License-Identifier: GPL-3.0-only
--
-- The LuaCATS stub for the DropTerm plugin port (the plugin-authoring
-- initiative, module `plugin-stub`): the whole runtime surface
-- `require('dropterm')` hands a plugin, annotated for the author's
-- editor (LSP diagnostics before any run) and for the authoring agent
-- (a machine-readable surface list). It annotates; it does not
-- execute — a stub, never a shim. The module class is bound to a
-- local and returned, the convention a Lua language server reads to
-- type `require('dropterm')` once the kit's folder is in
-- `workspace.library`.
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
-- The twenty-one names the port installs, in the vocabulary's own
-- declaration order (`module.set`, `dropterm/src/core/lua_host/port.rs`).

---@class dropterm
---@field on fun(event: string, handler: dropterm.EventHandler): nil
---@field emit fun(event: string, payload?: any): nil
---@field styles fun(rules: dropterm.StyleRule[]): nil
---@deprecated
---@field status_segment nil
---@field tab_title fun(handler: dropterm.TabTitleHandler): nil
---@field tab_chips fun(handler: dropterm.TabChipsHandler): nil
---@field tab_rows fun(handler: dropterm.TabRowsHandler): nil
---@field command fun(name: string, description: string, handler: dropterm.CommandHandler, opts?: dropterm.CommandOptions): nil
---@field send_text fun(text: string): nil
---@field open_url fun(url: string, opts?: dropterm.OpenUrlOptions): nil
---@field hide fun(): nil
---@field run fun(name: string, opts?: dropterm.RunOptions): nil
---@field dialog fun(spec: dropterm.DialogSpec): nil
---@field panel_view fun(id: string, config: dropterm.PanelViewConfig, handler: dropterm.PanelViewHandler): nil
---@field output fun(name: string, options?: dropterm.OutputOptions): dropterm.OutputHandle|nil
---@field state dropterm.State
---@field progress dropterm.Progress
---@field tabs dropterm.Tabs
---@field clipboard dropterm.Clipboard
---@field panels dropterm.Panels
---@field spawn fun(command: string, opts: dropterm.SpawnOptions): integer|nil

local dropterm = {}

-- `on(event, handler)` registers on the bus. `event` is any word —
-- custom event names are legal, so the vocabulary's lint never errors
-- over `on(<event>)` (decision 9). The terminal's own life delivers
-- under ten closed names, each with a payload class below
-- (docs/plugins.md, "Terminal events"): `bell`, `title`, `title-reset`,
-- `user-var-changed`, `command-started`, `child-exit`, `exit`,
-- `cwd-changed`, `focus-gained`, `focus-lost`. One more closed
-- name, `clipboard-change` (the same page's section by that name),
-- reaches only the plugins declaring the `clipboard-watch` permission.
-- Every interactive answer arrives under `slot-event` (the page's
-- "Typed answers"), with its payload class below.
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

---@class dropterm.EventUserVar
---The `user-var-changed` event: a program in the pane declared a
---variable (the OSC 1337 SetUserVar report). `name` and `value` are
---program-declared text, the trust class of an OSC 0/2 title; an
---empty `value` is the empty string, and there is no unset. Pinned:
---the `TermEvent::InlineImage` forward in `dropterm/src/terminal/view.rs`.
---@field tab integer
---@field name string
---@field value string

---@class dropterm.EventCommandStarted
---The `command-started` event: a command started (the OSC 133;C
---report), the start half of `child-exit`. Every mark is a new
---command; the mark carries no command text, so the running name
---stays the status mirror's `foreground` fact. Pinned: the
---`TermEvent::CommandStart` forward in `dropterm/src/terminal/view.rs`.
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

---@class dropterm.EventCwd
---The `cwd-changed` event: a tab's working directory moved. The tick
---that polls each pane latches it (a standing OSC 7 report, else the
---`/proc` read) and speaks only for a known directory that differs
---from the last value latched for the tab. Pinned: the title sync in
---`dropterm/src/app_shell/tabs.rs`.
---@field tab integer
---@field cwd string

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

---@class dropterm.EventLink
---The shared link payload, the one shape the link events send
---(docs/plugins.md, "Link events"). `tab` is the pane the link sits
---in; `url` is the address as it will be opened; `text` is the
---on-screen text; `kind` is `tagged`, `spotted` or `path`. `path`,
---`line` and `col` appear for a `path` link only, `line` and `col`
---only when the text named them; an absent field is absent, never
---nil. `via` rides the `link-open` payload alone: `click`, `menu`,
---`picker` or `outside`. Pinned: `links::LinkHit::payload` and the
---keyset pins in `dropterm/src/core/links.rs`.
---@field tab integer
---@field url string
---@field text string
---@field kind string
---@field path? string
---@field line? integer
---@field col? integer
---@field via? string

---The `link-open` chain's answer: `{ handled = true }` claims the
---link, `{ warn = 'text' }` refuses it with the verdict, and anything
---else — nil included — passes it to the next handler. A non-table
---answer, or a table carrying a key other than `handled` and `warn`,
---costs one log line and passes.
---@alias dropterm.LinkAnswer { handled: boolean|nil }|{ warn: string|nil }

---@alias dropterm.LinkOpenHandler fun(link: dropterm.EventLink): dropterm.LinkAnswer

---The `link-hover` handler: watch-only (docs/plugin-runtime.md, "Link
---events"). The payload is the shared link shape without `via`; the
---leave's is `{ tab }` alone. Reaches the plugins declaring the
---`link-watch` permission alone, inside the hovered tab's scope, and
---whatever the handler returns is dropped.
---@alias dropterm.LinkHoverHandler fun(link: dropterm.EventLink): nil

---@class dropterm.EventSlot
---The `slot-event` event: every interactive answer, from the dialog
---surface, the progress chip and the panel views (docs/plugins.md,
---"Typed answers"). Pinned: `slots::SLOT_EVENT` and the `SlotEvent`
---payload in `dropterm/src/core/slots.rs`. `request_id` rides a
---dialog's events and `value` the input kinds; each is absent
---otherwise.
---@field surface string
---@field slot string
---@field element_id string
---@field kind string
---@field request_id? string
---@field value? string

-- ── The tables and the channel handle ───────────────────────────────
-- The five table names and the handle `dropterm.output` returns, with
-- every nested call the vocabulary carries.

---@class dropterm.State
---The calling plugin's own key-value store, kept by the host
---(docs/plugins.md, "State"; `state_table.set` in `lua_host/port.rs`).
---A stored value is JSON: booleans, numbers, strings, arrays and
---objects of those, nested at most 125 tables deep. A `get` hands
---back the plugin's own copy; `set` with no value (or `nil`) deletes.
---@field get fun(key: string): any
---@field set fun(key: string, value?: any): nil

---@class dropterm.Progress
---The chips band's one live item (docs/plugins.md, "Progress";
---`install_progress` in `lua_host/tables.rs`). One item at a time; the chip
---leads the band while it stands, and never outlives its interpreter.
---Both counts are whole numbers above zero: the runtime's
---`progress_count` reads an integer or a whole float.
---@field open fun(id: string, opts?: dropterm.ProgressOptions): nil
---@field advance fun(id: string, by?: number): nil
---@field finish fun(id: string): nil

---@class dropterm.Tabs
---The nine tab verbs (docs/bands.md, "Acting on tabs"; `install_tabs` in
---`lua_host/tables.rs`): eight act on the strip, and `list` reads it. Every
---acting verb is checked at the call against the tab list the shell last
---pushed: a good call answers `true` and rides one event to the shell, a
---wrong-shaped argument or an unknown id answers `false` at one log line.
---A `move` index is counted from 1, as Lua counts. `new` opens a tab through
---the `+`'s spawn or the named profile's; a second argument, an absolute
---path to a directory that stands, opens it there in place of the spawn's
---own directory, and never picks the profile. `list` answers the
---fleet's rows as the shell last pushed them, in strip order, each shaped
---as the tab-rows ask carries its rows, and rides no event.
---@field new fun(profile?: string, cwd?: string): boolean
---@field select fun(id: integer): boolean
---@field close fun(id: integer): boolean
---@field rename fun(id: integer, title: string): boolean
---@field duplicate fun(id: integer): boolean
---@field move fun(id: integer, index: integer): boolean
---@field pin fun(id: integer): boolean
---@field label fun(id: integer, text: string, color?: string): boolean
---@field list fun(): dropterm.TabRowsInfo[]

---One tab's label (docs/bands.md, "Acting on tabs"; `core/tabs.rs`):
---the marker painted beside the title, a short text and the palette
---word its badge wears. An empty text clears the label, and a nil
---color is `accent`.
---@class (exact) dropterm.TabLabel
---@field text string
---@field color string

---@class dropterm.Clipboard
---The clipboard's text, read and written (docs/plugins.md,
---"Clipboard"; `install_clipboard` in `lua_host/tables.rs`). Text only, as
---UTF-8; one 1 MiB cap bounds both calls. Both run on the host
---thread, and every other plugin waits behind them — keep them in a
---command or event handler.
---@field read fun(opts?: dropterm.ClipboardOptions): string|nil
---@field write fun(text: string, opts?: dropterm.ClipboardOptions): boolean

---@class dropterm.Panels
---The Panel verbs (docs/plugins.md, "Panels" — "A plugin's own
---calls"; `install_panels` in `lua_host/tables.rs`). Each call names any
---standing Panel by its id — the ids are one flat space — and
---answers `true` when the Panel stands and the call was queued,
---`false` at one log line otherwise. There is no `close`: closing a
---Panel is docking it.
---@field open fun(id: string, bounds?: dropterm.PanelBounds): boolean
---@field float fun(id: string, bounds?: dropterm.PanelBounds): boolean
---@field dock fun(id: string): boolean

---@class dropterm.OutputHandle
---The handle `dropterm.output` returns (docs/plugins.md, "Output
---channels"; the handle's `line`/`clear` sets in `lua_host/port.rs`). A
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
---Receives the tab list and answers, per tab id, a decoration. Every
---registered source is asked and the answers merge per tab and per
---key, the later registration's key standing on a clash; a tab the
---answers leave out, or give an empty entry, wears nothing
---(docs/bands.md, "Decorating tabs" and "Several sources").

---@alias dropterm.TabRowsHandler fun(tabs: dropterm.TabRowsInfo[]): dropterm.TabRowsAnswer
---Receives the tab list and answers, per tab id, what the tab shows:
---a style class, a wrap choice, and rows that replace the tab's own
---title and badge (docs/bands.md, "Filling a tab:
---`dropterm.tab_rows`").

---@alias dropterm.CommandHandler fun(ctx: dropterm.CommandCtx): nil
---Fire-and-forget: no reply arm, the sending side never waits
---(docs/script-commands.md).

---@alias dropterm.PanelViewHandler fun(ctx: dropterm.PanelViewCtx): dropterm.PanelAnswer|nil
---A `nil` answer hides the view this round; a wrong shape costs one
---log line and the view keeps its prior content (docs/plugins.md,
---"Panel views").

-- ── The shapes the handlers receive and answer ──────────────────────
-- Field names are the same words the host's shape validators use on
-- a wrong shape (`core/slots.rs`, `core/tabs.rs`, and the asks in
-- `lua_host/dispatch.rs`); each class's doc names where it is pinned. A key
-- outside a class's keyset costs the answer its one log line — the
-- closed-set rule every shape here follows.

---The settings carry the second handler argument wraps: the
---dispatching plugin's declared rows (docs/plugins.md, "Settings in
---ctx"; `settings_object` in `lua_host/host_thread.rs`). Every declared row
---appears, filled with the stored value or the row's default — never
---missing, an empty table for a plugin with no rows. The value's type
---follows the declared kind: a `boolean` row carries a boolean, a
---`string` row a string, a `number` row a number, an `enum` row the
---chosen word (a string), an `array` row an array, an `object` row a
---table.
---@class dropterm.SettingsCtx
---@field settings table<string, any>

---A command run's ctx (docs/script-commands.md; `run_command` in
---`lua_host/dispatch.rs`): the chord run gives `tab` and `settings`; a menu
---run (docs/plugins.md, "Menu rows") adds the three pointer keys
---beside them, each present only when the pane has the fact — an
---absent key, a real nil in the handler. A link run (a
---`dropterm://dropterm.<name>` address opened in the pane) adds `args`,
---the link's query with every value a string, and only a command that
---opted in (`dropterm.CommandOptions`) ever gets one. `label` stands when the
---_ctx tab_ has a label, on every run kind (docs/bands.md,
---"Acting on tabs").
---@class dropterm.CommandCtx
---@field tab integer
---@field settings table<string, any>
---@field selection? string
---@field word? string
---@field cwd? string
---@field label? dropterm.TabLabel
---@field args? table<string, string>

---`dropterm.command`'s one-key options (`command_options` in
---`lua_host/tables.rs`): `link_args = true` lets the query of a
---`dropterm://dropterm.<name>` link reach the handler as the ctx's
---`args`. A command that did not opt in is never handed one.
---@class (exact) dropterm.CommandOptions
---@field link_args? boolean

---`dropterm.run`'s one-key options (`run_options` in
---`lua_host/tables.rs`): `args` are what a row that opted in receives
---as its ctx's `args`, every value a string; a run without them
---carries none.
---@class (exact) dropterm.RunOptions
---@field args? table<string, string>

---One tab-title ask (docs/tab-titles.md, "The provider contract";
---`query_tab_titles` in `lua_host/dispatch.rs`): the raw OSC 0/2 report (the
---empty string when the tab has none), the settings carry, and the tab's
---facts, each present only when the tab has it.
---@class dropterm.TabTitleCtx
---@field tab integer
---@field title string
---@field settings table<string, any>
---@field cwd? string
---@field profile? string

---One row of the tab-chips ask's list (docs/bands.md, "Decorating
---tabs"; `query_tab_chips` in `lua_host/dispatch.rs`). `label` stands only
---when the tab has one.
---@class dropterm.TabInfo
---@field id integer
---@field title string
---@field cwd? string
---@field profile? string
---@field label? dropterm.TabLabel

---One tab's decoration (docs/bands.md; `tabs::parse_tab_decoration`):
---a badge, a class, a tip — never the label. An entry carrying no
---key, or any other key (`text` among them), costs one line and the
---tab keeps its prior decoration.
---@class (exact) dropterm.TabDecoration
---@field badge? string
---@field class? string
---@field tip? string

---One row of the tab-rows ask's list, and of `tabs.list()`'s answer
---(docs/bands.md, "Filling a tab: `dropterm.tab_rows`"; `tab_rows_ctx` in
---`lua_host/dispatch.rs`): the badge ask's row plus `name`, the title the
---strip shows on the tab (a user rename first, without the pin and
---attention marks), and `label` when the tab has one.
---@class dropterm.TabRowsInfo
---@field id integer
---@field title string
---@field name string
---@field cwd? string
---@field profile? string
---@field label? dropterm.TabLabel

---One tab's tab-rows answer (docs/bands.md; `tabs::parse_tab_content`):
---the tab's style class, whether its text wraps, and the rows that
---replace its own title and badge. An entry with no `rows`, or an
---empty one, leaves the app's own tab in place. A field row, any other
---key, or a wrong type costs one line and the tab keeps its prior
---answer.
---@class (exact) dropterm.TabContent
---@field class? string
---@field wrap? boolean
---@field rows? (dropterm.PanelRow|dropterm.PanelChip)[]

---The tab-rows answer: per tab id, the tab's content, or nil for the
---app's own tab.
---@alias dropterm.TabRowsAnswer table<integer, dropterm.TabContent|nil>

---A panel ask's ctx (docs/plugins.md, "Panel views"; docs/bands.md,
---"The band view's ctx"; `query_panel_views` and `status_ctx` in
---`lua_host/dispatch.rs`). A rail view receives `settings` alone; a view
---seated in a band — the tab-strip band too — receives the status
---mirror flattened beside it. The mirror is what the tick already
---gathered: `shell`, `zoom_adj`, `zoom_step_mul_100`, and
---`missed_activity` are always there; the rest stand only when the
---terminal has the fact, an absent key for an absent fact.
---@class dropterm.PanelViewCtx
---@field settings table<string, any>
---@field home? string
---@field cwd? string
---@field reported_cwd? dropterm.ReportedCwd
---@field hostname? string
---@field shell string
---@field profile_name? string
---@field zoom_adj integer
---@field zoom_step_mul_100 integer
---@field foreground? string
---@field branch? string
---@field grid? dropterm.Grid
---@field spawn_grid? dropterm.Grid
---@field tab_position? dropterm.TabPosition
---@field clock? string
---@field running_elapsed? number
---@field frozen? dropterm.FrozenCommand
---@field exit_status? integer
---@field scrolled_back? integer
---@field pasted? integer
---@field progress? dropterm.ReportedProgress
---@field program_status? dropterm.ReportedProgramStatus
---@field ssh_destination? string
---@field missed_activity boolean

---The shell's own cwd report (OSC 7): the remote pair.
---@class dropterm.ReportedCwd
---@field host string
---@field path string

---The terminal's cell dimensions.
---@class dropterm.Grid
---@field cols integer
---@field rows integer

---The active tab's position in the strip.
---@class dropterm.TabPosition
---@field index integer
---@field total integer

---The last finished command: the name the host last sampled running,
---its duration in seconds.
---@class dropterm.FrozenCommand
---@field name string
---@field duration_seconds number

---The running command's own progress report (OSC 9;4): the state
---word is one of `in_progress`, `error`, `indeterminate`, `paused`.
---@class dropterm.ReportedProgress
---@field state string
---@field value number

---The program's own status report (OSC 7501): the state word is one
---of `idle`, `working`, `done`, `blocked`, `error`.
---@class dropterm.ReportedProgramStatus
---@field state string
---@field progress number

---The registration config (docs/plugins.md, "Panel views"; the
---port's own validation in `lua_host/port.rs`).
---@class (exact) dropterm.PanelViewConfig
---The container word: 'right-rail', 'left-rail', and 'chips' are the advisory container words (decision 9 — any standing band id joins them, so the legal set is open and the lint warns, never errors); 'tab-strip' and the id of any band a manifest declares are legal too.
---@field container string
---The section's title; a missing or empty title is refused.
---@field title string
---The Panel the view joins: a Panel's id, a slug. Membership rides a
---rail view alone — a band or strip view joins no Panel whatever its
---`panel` says, at one line while the seat stands.
---@field panel? string

---The channel factory's options (docs/plugins.md, "Panels" —
---membership; `output_panel` in `lua_host/tables.rs`): the one-key table.
---An absent table is a channel of the plugin's auto-Panel.
---@class (exact) dropterm.OutputOptions
---@field panel? string

---One rule of a runtime style sheet (docs/plugins.md, "Typed
---answers"; the style-rule keys the vocabulary carries;
---`style_engine::parse_rule_object`). One call replaces the caller's
---whole sheet.
---@class (exact) dropterm.StyleRule
---@field selector string
---@field declarations table<string, string>

---The dialog spec is one kind per dialog (docs/plugins.md, "Dialogs"
---and "Input and pick kinds"; `slots::parse_dialog`): the button row
---(a table with no `kind` word), a text field, or a single-select
---list. `title`, `body`, and `request_id` are common to all three;
---each kind's other keys are its own closed keyset — a key of
---another kind is an unknown key there.
---@alias dropterm.DialogSpec dropterm.ButtonDialog|dropterm.InputDialog|dropterm.PickDialog

---The button dialog: one to three buttons with unique non-empty ids;
---a dialog with zero or four opens nothing. Escape, the scrim's
---press, and a focus escape each emit the dismiss kind.
---@class (exact) dropterm.ButtonDialog
---@field title string
---@field body? dropterm.Span[]
---@field request_id? string
---@field buttons dropterm.DialogButton[]

---The input dialog: one single-line text field. Enter submits (the
---`input:submit` answer carries `value`); Escape, the scrim, Cancel,
---and a focus escape dismiss. Takes no `buttons` — the host's own OK
---and Cancel serve the pointer.
---@class (exact) dropterm.InputDialog
---@field kind 'input'
---@field title string
---@field body? dropterm.Span[]
---@field request_id? string
---@field placeholder? string
---@field value? string

---The pick dialog: a single-select list, one to fifty items in the
---order they list. Up and Down move the highlight; Enter or a click
---selects, the chosen row's id riding the `pick:select` answer.
---@class (exact) dropterm.PickDialog
---@field kind 'pick'
---@field title string
---@field body? dropterm.Span[]
---@field request_id? string
---@field items dropterm.DialogItem[]

---One dialog button: the id doubles as the style hook's `#id` and is
---the press answer's element id.
---@class (exact) dropterm.DialogButton
---@field id string
---@field label string
---@field class? string
---@field style? dropterm.StyleTable

---One pick item: the id doubles as the style hook's `#id` and rides
---a pick back as the answer's element id.
---@class (exact) dropterm.DialogItem
---@field id string
---@field label string
---@field class? string
---@field style? dropterm.StyleTable

---A panel answer is a table: the styled flat answer paints as one
---row, the `rows` shape one row per entry (docs/plugins.md, "Typed
---answers"). The host reads a table; any other type costs one log
---line and the view keeps its prior content (the panel ask in
---`dropterm/src/core/lua_host/dispatch.rs`).
---@alias dropterm.PanelAnswer dropterm.SpannedAnswer|dropterm.RowsAnswer

---The styled flat answer: the typed-answers shape, an ordered flat
---span list, no nesting. `kind` must be `'styled'` when present.
---@class (exact) dropterm.SpannedAnswer
---@field kind? 'styled'
---@field spans dropterm.Span[]

---The rows answer: one entry per row — text rows, fields, chips.
---`kind` is tolerated (the docs' `'panel'` word) and read by nothing.
---@class (exact) dropterm.RowsAnswer
---@field kind? string
---@field rows dropterm.PanelItem[]

---@alias dropterm.PanelItem dropterm.PanelRow|dropterm.PanelField|dropterm.PanelChip

---One text row: the span keys directly on the row (one span) or a
---`spans` array for many. The numeric `id` is the press answer's
---element id, the positional index (0, the first row) standing in
---when absent; a field first takes its place in the numbering.
---@class (exact) dropterm.PanelRow
---@field text? string
---@field spans? dropterm.Span[]
---@field id? integer
---@field class? string
---@field style? dropterm.StyleTable

---One field row: a single-line input painted in row order among the
---rows. A field is no press target; its `input:change` and
---`input:submit` answers carry `field` as the element id. `value`
---travels with `set` — one without the other costs the answer its
---line; a changed `set` applies `value`, the same `set` never
---replacing what the user typed.
---@class (exact) dropterm.PanelField
---@field field string
---@field placeholder? string
---@field value? string
---@field set? integer

---One chip (docs/bands.md, "Chips"): a drawn status item. `text` and
---`spans` — exactly one of the two — are the label; `copy` and
---`action` never stand together, a click does one thing. A chip
---carrying neither sends the owning plugin's handler the press.
---@class (exact) dropterm.PanelChip
---@field chip string
---@field text? string
---@field spans? dropterm.Span[]
---@field badge? string
---@field tip? string
---@field class? string
---@field copy? string
---@field action? 'scroll_to_bottom'

---The span: the typed-answers shape (docs/plugins.md; the four keys
---`slots::parse_span` admits). The removed `color`/`icon` span keys
---cost one line each — the `style` hook replaces them.
---@class (exact) dropterm.Span
---@field text string
---@field class? string
---@field id? string
---@field style? dropterm.StyleTable

---The inline declarations: one kebab-case property with one value,
---the style engine's closed vocabulary — `color`, `background`,
---`font-weight`, `font-style`, `text-decoration`, `icon`. The words
---resolve against the chips band's palette (`accent`, `attention`,
---`fg`, `bg`, the ANSI names and their bright forms); a `#rrggbb`
---literal paints directly.
---@alias dropterm.StyleTable table<string, string>

---The clipboard calls' one-key options (docs/plugins.md,
---"Clipboard"; `clipboard_options` in `lua_host/tables.rs`). `true`
---addresses the primary selection instead of the clipboard.
---@class (exact) dropterm.ClipboardOptions
---@field primary? boolean

---The progress item's options: a closed set of three
---(docs/plugins.md, "Progress"; `progress_options` in
---`lua_host/tables.rs`). `title` defaults to the id; a missing `total`
---shows `…`; `cancellable` defaults to `false`.
---@class (exact) dropterm.ProgressOptions
---@field title? string
---@field total? number
---@field cancellable? boolean

---A Panel's first-open suggestion (docs/plugins.md, "Panels"; the
---bounds parse in `lua_host/tables.rs`): four pixel numbers, all four
---required. A first-open default only — the user's drag and resize
---win from then on, and the clamp is the shell's.
---@class (exact) dropterm.PanelBounds
---@field x number
---@field y number
---@field width number
---@field height number

---`dropterm.open_url`'s one-key options (docs/plugin-runtime.md, "Link
---events"; `open_url_options` in `lua_host/tables.rs`): `true` hides the
---terminal once the address opened. An absent table, nil, or an empty
---one hides nothing.
---@class (exact) dropterm.OpenUrlOptions
---@field hide? boolean

---`dropterm.spawn`'s options (`spawn_options` in `lua_host/tables.rs`):
---`event` names the event the result arrives under, any word, and
---`timeout` is a number of seconds the command may run.
---@class (exact) dropterm.SpawnOptions
---@field event string
---@field timeout? number

---A job's result: the payload of the event `dropterm.spawn` was told to
---deliver under (`JobResult` in `lua_host.rs`). `id` is the number
---`spawn` returned; `exit_code` is -1 when the job could not start;
---`stdout` and `stderr` are what the command wrote; `timed_out` is true
---when the job's timeout ended it.
---@class dropterm.JobResult
---@field id integer
---@field exit_code integer
---@field stdout string
---@field stderr string
---@field timed_out boolean

return dropterm
