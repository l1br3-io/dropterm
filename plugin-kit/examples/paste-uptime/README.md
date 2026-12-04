# Paste uptime

One command that types the system uptime into the pane. Copy this folder
into your plugins dir and it works, no other steps required. It
demonstrates the plugin API's smallest complete loop: a manifest
declaring a command, a runtime command registration, and
`dropterm.send_text`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with paste-uptime's chord result: the system uptime typed at the prompt as if entered by hand, up 2 weeks, 3 days, 4 hours, 51 minutes.">
</picture>

**What you should see:** the command ships unbound - only you bind it.

1. Open Settings → Keybindings, find **paste-uptime** under **Script
   commands**, and bind it to a chord.
2. Press the chord anywhere in the terminal. The uptime lands in the pane
   as if you typed it, and the command runs.
3. Or press `Ctrl+Shift+P` and pick **paste-uptime** from the palette's
   Script commands section.

## The files, one by one

**`plugin.json`** - the manifest declares the command, so its row shows
on the Keybindings page and in the command palette before the script has
ever run:

```json
"commands": [
  { "id": "paste-uptime", "description": "Paste the system uptime into the pane" }
]
```

**`plugin.lua`** - the script registers the handler that a press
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

## Surfaces this demonstrates

- the `commands` manifest key - a row's `id` and `description`
- `dropterm.command` - the registration a declared row dispatches to
- `dropterm.send_text` - typing into the pane the chord ran on
- the manifest's `name` key; `commands` - `paste-uptime`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Customize

- Replace `uptime -p` with any quick command whose first line is worth
  typing: `git rev-parse --abbrev-ref HEAD` (the branch), `date`,
  `wl-copy`-style pipelines.
- Declare a [menu row](../../../docs/docs/plugins.md#menu-rows) to reach the same
  command from the terminal's context menu.

## Reading further

- [Plugins](../../../docs/docs/plugins.md) - the runtime, the manifest, the trust model
- [Script commands](../../../docs/docs/script-commands.md) - binding, dispatch, `send_text`
