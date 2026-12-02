# paste-uptime - the minimal plugin

One command that types the system uptime into the pane. Copy this folder
into your plugins dir and it works, no other steps required.

**What it teaches:** a manifest declaring a command, a runtime command
registration, and `dropterm.send_text` - the plugin API's smallest
complete loop.

## Install

```sh
mkdir -p ~/.config/io.github.l1br3_io.dropterm/plugins
cp -r plugin-kit/examples/paste-uptime ~/.config/io.github.l1br3_io.dropterm/plugins/
```

DropTerm hot-reloads `plugins/`: the command appears without a restart.

## Try it

1. Open Settings → Keybindings, find **paste-uptime** under **Script
   commands**, and bind it to a chord (it ships unbound - only you bind).
2. Press the chord anywhere in the terminal. The uptime lands in the pane
   as if you typed it, and the command runs.
3. Or press `Ctrl+Shift+P` and pick **paste-uptime** from the palette's
   Script commands section.

## How it works

`plugin.json` declares the command:

```json
"commands": [
  { "id": "paste-uptime", "description": "Paste the system uptime into the pane" }
]
```

A declared command renders bindable and palette-searchable from launch,
with no script running. `plugin.lua` registers the handler that a press
dispatches to:

```lua
dropterm.command('paste-uptime', 'Paste the system uptime into the pane', function(p)
  ...
  dropterm.send_text(line .. '\n')
end)
```

The handler receives `{ tab }` - the pane the chord landed on - and
`send_text` writes there as raw input, exactly the typed-key path: the
`\n` is part of the text, not added for you.

## Customize

- Replace `uptime -p` with any quick command whose first line is worth
  typing: `git rev-parse --abbrev-ref HEAD` (the branch), `date`,
  `wl-copy`-style pipelines.
- Declare a [menu row](../../../docs/docs/plugins.md#menu-rows) to reach the same
  command from the terminal's context menu.

## Details

- [Plugins](../../../docs/docs/plugins.md) - the runtime, the manifest, the trust model
- [Script commands](../../../docs/docs/script-commands.md) - binding, dispatch, `send_text`
