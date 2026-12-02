# Plugin examples

A set of small, complete DropTerm plugins, each one folder, each
copy-paste runnable: drop it into your plugins dir and it works. Each
folder's README says what you should see, file by file, and which part
of the [plugin API](../../docs/docs/plugins.md) it is demonstrating - read the
set and you have read the API once, one surface per plugin.

| Folder | What you get | Surfaces it demonstrates |
|---|---|---|
| [paste-uptime](paste-uptime/README.md) | a chord that types the uptime | manifest commands, `dropterm.command`, `send_text` |
| [selection-tools](selection-tools/README.md) | Upper/Lower case on the context menu | `menu` rows, the `selection`/`word` ctx |
| [bell-notify](bell-notify/README.md) | a desktop notification per bell | terminal events, `activation` |
| [remote-chip](remote-chip/README.md) | a chip showing the pane's ssh host | the chips band, the ctx mirror, `copy` clicks |
| [clipboard-history](clipboard-history/README.md) | a clipboard history in the side panel | `clipboard-watch`, `clipboard-change`, `state`, a rail `panel_view`, a settings row |
| [tasks-panel](tasks-panel/README.md) | a task list in the side panel | panel fields, row presses, an input dialog, `state` |
| [pomodoro](pomodoro/README.md) | a 25-minute chip, a done-dialog | a chip with a click, dialogs, `state`, wall-clock time |
| [deploy-progress](deploy-progress/README.md) | a job chip with a percentage and cancel | `dropterm.progress`, the cancel intent |
| [tab-titles-by-dir](tab-titles-by-dir/README.md) | tabs named after their directory | `tab_title`, `tab_chips` |
| [ssh-profiles](ssh-profiles/README.md) | offered shell profiles, no code | manifest `profiles`, a manifest-only plugin |

Start with paste-uptime - it is the whole loop (declare, register,
dispatch) at its smallest - and the rest each add one surface.

## Installing any example

A plugin lives in the config dir's `plugins/`, as its own folder:

```sh
mkdir -p ~/.config/io.github.l1br3_io.dropterm/plugins
cp -r paste-uptime ~/.config/io.github.l1br3_io.dropterm/plugins/
```

(From a checkout, prefix the folder with `examples/`.) The layout is
the format: a folder whose name is the plugin's id - a lowercase slug -
carrying `plugin.lua` (what runs) and `plugin.json` (what the host
advertises without running anything). DropTerm hot-reloads `plugins/`:
an example appears the moment you copy it, and edits to it reload in
place. Remove the folder and it is gone.

The dev build uses its own config dir; the setup wizard's plugins page
prints the folder your build reads.

## What to expect after copying

- A plugin with **commands** ships them unbound: bind chords on
  Settings' Keybindings page under **Script commands**, or pick the
  commands from the palette (`Ctrl+Shift+P`).
- A plugin that seats a view in a **side panel** needs the rail:
  Settings → Side Panel → **Show the right side panel**. The history
  and the tasks record either way.
- A plugin that **hears events** declares `on_startup` for you - do
  not strip it from the manifest, or the script sleeps and hears
  nothing.
- A plugin that declares **profiles** runs nothing on install: its
  offers stand on Settings' Plugins page until you add them.

## The one rule, stated plainly

A plugin is your own config executing as you, with the complete Lua
5.4 standard library - `io`, `os`, everything. There is no sandbox and
none is claimed: a plugin can read and write your files, spawn
processes, and block. Treat a plugin the way you treat a shell rc file
- these examples included; read them before you paste them.

## Reading further

- [Plugins](../../docs/docs/plugins.md) - the runtime, the manifest, the trust model
- [Script commands](../../docs/docs/script-commands.md) - binding and dispatch
- [Bands and chips](../../docs/docs/bands.md) - the chip's keys, the ctx mirror, `dropterm.tabs`
- [Script tab titles](../../docs/docs/tab-titles.md) - the naming provider
- [Styling](../../docs/docs/styling.md) - restyling what plugins paint, from the manifest
