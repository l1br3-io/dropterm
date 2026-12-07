---
title: Script commands
sidebar_label: Script commands
hide_title: true
description: "Your plugin's commands as keybindable rows: `dropterm.command`, binding in Settings, `dropterm.send_text`."
redirect_from:
  - /script-commands/
---

# Script commands

Your Lua plugin can register commands that act like the built-ins: bindable to a chord in Settings, listed in the [command palette](command-palette.md), placeable in the terminal's context menu. This `plugins/uptime.lua`

```lua
local dropterm = require('dropterm')

dropterm.command('paste-uptime', 'Paste system uptime into the pane', function(p)
  dropterm.send_text(io.popen('uptime'):read())
end)
```

gives Settings a `paste-uptime` row. Bind it, press the chord, and the uptime lands in the focused pane as if you typed it. The [plugins page](plugins.md) covers the runtime - the lazy host, hot reload, the one-second cap - and the trust model: a plugin is your own config executing as you, complete standard library, no sandbox.

## Register a command

The call is `dropterm.command(name, description, handler)`, with an optional fourth argument for a command that takes a link's arguments ([below](#link-arguments)).

- The name is a slug: lowercase letters, digits, hyphens, at most 64 characters. It is the command's identity for keeps - the keybindings file stores its chord under `script/<name>` ([keybindings](keybindings.md)). Anything else is refused with one `dropterm:` log line. The call does not raise.
- Registering a name again replaces the earlier command - its description and handler - with one log line.
- Settings shows one row per live command under **Script commands**. Load or reload the script and the rows follow. A command that stops registering loses its row, and its stored chord stays in the keybinds file, inert - nothing fires it until the command registers again. Deleting the script and reloading is the same.

## Bind a chord

Bind in Settings, the same capture as a built-in row: click the row's binding chip, press the chord. `Escape` cancels. A chord another row holds is refused, the holder named - your script's rows count like any other. A command starts unbound: only you can give it a chord, and scripts can't claim one themselves. The binding persists under `script/<name>` and re-applies at every launch.

## Run a command

Five ways in:

- **A bound chord** - press it in the pane.
- **The palette** - every live command sits in the palette's **Script commands** section, bound or not.
- **The context menu** - a manifest's [`menu` rows](plugins.md#menu-rows) place declared commands at the pointer. A pick runs the command through the same dispatch, and which rows show is your say through `context_menu_rows` ([configuration](configuration.md#context-menu)).
- **A tab's own right-click menu** - a manifest's [`tab-menu`](plugin-manifest.md#tab-menu-rows) rows stand on every tab under one `Plugins` entry. A pick runs the command on the clicked tab, active or not, and nothing activates it - through the same dispatch, a lazy plugin loading for it the way a chord press does.
- **A link** - a `dropterm://dropterm.script/<name>` address printed in the pane ([DropTerm links](dropterm-links.md)), run by `Ctrl+click` with the terminal left open. A query on the link rides in as `args` ([below](#link-arguments)).

All five dispatch the same: fire-and-forget - the handler runs under the same one-second cap as any plugin call ([plugins](plugins.md)) - and nothing waits on it. A chord run's handler receives `{ tab }`, the id of the pane the chord landed in: the same opaque number the [terminal events](plugins.md#terminal-events) carry. A `tab-menu` run receives the chord-run keys, its `tab` the clicked tab's id. A menu run receives those keys plus three more, each a string or nil: `selection` (the selected text), `word` (the run of non-blank characters around the clicked cell), `cwd` (the pane's working directory). A link run receives the chord-run keys plus `args`, the link's query as a table of strings, its `tab` the tab the link sits on. A handler that raises costs one log line, and the terminal and every other command are unaffected. When the tab the command ran on wears a [label](bands.md#the-core-labels), the ctx carries it as `label`, a `{ text, color }` table, on chord, palette, terminal-menu, tab-menu, and link runs alike; a tab with no label has no key. A press on a command that is no longer registered - or never was - dispatches to nobody, with one log line.

## Link arguments

A command can take its input from a [DropTerm link](dropterm-links.md), which carries a query after the row's name: `dropterm://dropterm.script/deploy?env=prod`. The call's fourth argument opts the command in:

```lua
dropterm.command('deploy', 'Deploy the pane', function(p)
  dropterm.send_text('deploying to ' .. (p.args.env or 'staging'))
end, { link_args = true })
```

- **`p.args` is a table of strings**, the query's keys and values percent-decoded: `env` is `'prod'` for the link above. A link with no query gives an empty table.
- **Only a command that opted in receives a query.** Sent to any other row, the link gets the verdict "This action takes no arguments" and nothing runs.
- **A bad option costs one `dropterm:` log line**, and the command still registers.

## `send_text` - write into the pane

`dropterm.send_text(text)` sends keystrokes to a pane: raw input on the typed-key path, no bracketed-paste wrapping, no newline handling - include `\n` yourself when you want Enter. Any plugin handler can call it, not only command handlers: an [event](plugins.md#terminal-events) handler or a [chip's band view](bands.md#the-band-views-ctx) too. Where the write lands follows the ctx the handler holds:

- from a command handler, the pane the command ran on - for a `tab-menu` row's pick, the clicked tab, active or not;
- from a terminal-event handler, the event's own tab;
- from anywhere with no tab in ctx - a load-time call, a `slot-event` handler - the call drops with one log line, nothing written.

The call returns at once and the write lands on the next UI tick. A tab whose pane exited since the dispatch drops the write with one log line, nothing written. No return value. One ordering guarantee: sends land in the order they were made. The rest of the plugin API lives on the [plugins page](plugins.md) - `dropterm.tabs` and friends ([bands](bands.md)).
