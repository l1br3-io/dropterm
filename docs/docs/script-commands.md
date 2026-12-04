---
title: Script commands
sidebar_label: Script commands
hide_title: true
description: "Plugins registering keybindable commands: `dropterm.command`, the dispatch, `dropterm.send_text`."
redirect_from:
  - /script-commands/
---

# Script commands

A Lua plugin can register named commands; they become keybindable like the built-in verbs: a row in Settings' Keybindings page, a bindable chord, a press that runs the script's handler. A `plugins/uptime.lua` like this

```lua
local dropterm = require('dropterm')

dropterm.command('paste-uptime', 'Paste system uptime into the pane', function(p)
  dropterm.send_text(io.popen('uptime'):read())
end)
```

shows a `paste-uptime` row in settings; the bound chord sends the uptime into the focused pane as if typed. The [plugins page](plugins.md) covers the runtime - the lazy host, hot reload, the timeout machinery - and the trust model: a plugin is your own config executing as you, complete standard library, no sandbox.

## Registration

`dropterm.command(name, description, handler)` registers. The name is a slug - lowercase letters, digits, hyphens, at most 64 characters: it is the command's persisted identity, stored under `script/<name>` in the [`custom_key_binds`](keybindings.md) map, where a built-in verb's binding lives. Anything else rejects at the port with one `dropterm:` log line, never a raise. A duplicate registration replaces the earlier one in place - one live seat per name, the last registration's description and handler - and logs one line.

Rows follow the live registry: the host reports the registered set at every load and reload, and the editor renders one row per live command under a **Script commands** section beside the built-ins. A reload that leaves a command unregistered removes its row; its stored binding stays in the keybinds file, inert - no row, no error, a press dispatches to nobody with one log line. Deleting the script and reloading is the same.

## Binding and dispatch

Bind in settings, the same capture flow as built-in rows: click the row's binding chip, press the chord, Escape cancels. A command ships unbound - only a user binding can hold its chord. Conflicts resolve against every row's effective binding, script rows included. The chord persists under `script/<name>` and re-applies at every launch through the same overlay as the built-ins.

A press resolves exactly as a built-in verb's - the pane's key handler matches the chord and hands the verb up. Dispatch is fire-and-forget into the host: the handler runs there under the timeout machinery, no reply to wait on. The handler receives `{ tab }` - the id of the pane the chord landed in, the same opaque number the [terminal events](plugins.md#terminal-events) carry. A handler that raises costs one log line; the terminal and sibling commands are unaffected. A command reloaded away between binding and press - or never registered - dispatches to nobody with one log line.

The terminal's context menu is another way in. A manifest's [`menu`](plugins.md#menu-rows) rows place the declared commands at the pointer, selection standing; a pick runs the command through this same dispatch - fire-and-forget, a lazy plugin loading for it the way a chord press does. That run's handler receives the chord-run keys plus three more, each a string or nil: `selection` (the selected text), `word` (the run of non-blank characters around the clicked cell), `cwd` (the pane's working directory). Which rows show is the user's say, through `context_menu_rows` on the [configuration page](configuration.md#context-menu).

Scripts never bind chords themselves; the user binds, in settings, only. Three invocation surfaces: the settings chord, the [command palette](command-palette.md)'s Script commands section, and a manifest's `menu` rows. A command none of them reaches has no invocation until one does.

## `send_text` - the one verb

`dropterm.send_text(text)` was v1's only host-side verb (a larger verb set was declined - each verb is a permanent API commitment); the [plugins page](plugins.md) carries the verbs added since, among them `dropterm.tabs`, a table of tab verbs rather than a command (see [bands](bands.md)). Bus-global: every handler holds it, not only command handlers - an [event](plugins.md#terminal-events) handler or a [chip's band view](plugins.md#bands-chips-and-tabs) can call it too. Only a dispatch that knows a tab can send anywhere:

- from a command handler, the write lands on the pane the command was invoked on;
- from a terminal-event handler, on the event's own tab;
- from anywhere with no ctx tab - a load-time call, a segment handler - the call drops with one log line.

The bytes are raw input, exactly the typed-key path: no bracketed-paste wrapping, no newline handling - a script wanting a return includes `\n` itself. Returns immediately - fire-and-forget both directions - and the write lands on the next UI tick. A dead tab (the pane exited since the dispatch) drops the write with one log line, nothing written. No return value; no ordering guarantee beyond channel FIFO.
