# Plugin examples

A set of small, complete DropTerm plugins, each one folder, each
copy-paste runnable: drop it into your plugins dir and it works. Each
folder's README says what you should see, file by file, and which part
of the [plugin API](../../docs/docs/plugins.md) it is demonstrating. Scan
the index below by what you want; read the set and you have read the
API once, surface by surface - and
[color-showcase](color-showcase/README.md) paints every surface at
once.

The whole gallery in one shot: [corpus.md](corpus.md) is generated
from these dirs - every README and every file's text in one document.
The complete surface map - every closed name in the plugin contract,
each covered or explicitly waived - is [the coverage
map](../coverage.md).

Writing one over a plain chat model? The plugins page's
[Authoring with a chat model](../../docs/docs/plugins.md#authoring-with-a-chat-model)
carries the prompt to paste first; an example above, pasted whole, is
the brief that teaches the surface.

## The index

| I want | Example | The surface's docs |
|---|---|---|
| a chord that types into the pane | [paste-uptime](paste-uptime/README.md) | [commands and send_text](../../docs/docs/plugins.md#commands-and-send_text) |
| a context-menu row | [selection-tools](selection-tools/README.md) | [menu rows](../../docs/docs/plugins.md#menu-rows) |
| a chip in the chips band | [remote-chip](remote-chip/README.md) | [the band view's ctx](../../docs/docs/bands.md#the-band-views-ctx) |
| a chip with a click, and a dialog | [pomodoro](pomodoro/README.md) | [dialogs](../../docs/docs/plugins.md#dialogs) |
| a side-panel view with rows | [clipboard-history](clipboard-history/README.md) | [panel views](../../docs/docs/plugins.md#panel-views) |
| a filter field and row presses | [tasks-panel](tasks-panel/README.md) | [panel fields](../../docs/docs/plugins.md#panel-fields) |
| a declared Panel that floats | [deploy-panel](deploy-panel/README.md) | [panels](../../docs/docs/plugins.md#panels) |
| a progress item with a cancel | [deploy-progress](deploy-progress/README.md) | [progress](../../docs/docs/plugins.md#progress) |
| the plugin's own visible log | [build-log](build-log/README.md) | [output channels](../../docs/docs/plugins.md#output-channels) |
| a desktop notification per event | [bell-notify](bell-notify/README.md) | [terminal events](../../docs/docs/plugins.md#terminal-events) |
| to know when a job or shell ends | [job-exit](job-exit/README.md) | [terminal events](../../docs/docs/plugins.md#terminal-events) |
| to see that a command is running | [command-watch](command-watch/README.md) | [terminal events](../../docs/docs/plugin-runtime.md#terminal-events) |
| a step back to the directory a tab left | [dir-history](dir-history/README.md) | [terminal events](../../docs/docs/plugin-runtime.md#terminal-events) |
| a chip carrying what a pane last said | [pane-note](pane-note/README.md) | [a program's own variables](../../docs/docs/shell-integration.md#a-programs-own-variables-osc-1337-setuservar) |
| settings rows that steer a command | [toggle-greet](toggle-greet/README.md) | [settings rows](../../docs/docs/plugins.md#settings-rows) |
| tabs named after their directory | [tab-titles-by-dir](tab-titles-by-dir/README.md) | [script tab titles](../../docs/docs/tab-titles.md) |
| to act on tabs from script | [tab-tools](tab-tools/README.md) | [acting on tabs](../../docs/docs/bands.md#acting-on-tabs-droptermtabs) |
| to go to a project's tab, or open it there | [project-go](project-go/README.md) | [acting on tabs](../../docs/docs/bands.md#acting-on-tabs-droptermtabs) |
| a row on a tab's own right-click menu | [tab-menu](tab-menu/README.md) | [tab menu rows](../../docs/docs/plugin-manifest.md#tab-menu-rows) |
| to fill a tab with rows in place of its title | [tab-rows](tab-rows/README.md) | [filling a tab](../../docs/docs/bands.md#filling-a-tab-droptermtab_rows) |
| a band of your own | [bottom-band](bottom-band/README.md) | [declaring a band](../../docs/docs/bands.md#declaring-a-band) |
| to restyle what DropTerm paints | [accent-styles](accent-styles/README.md) | [the two sources](../../docs/docs/styling.md#the-two-sources) |
| every surface that takes color, all at once | [color-showcase](color-showcase/README.md) | [the two sources](../../docs/docs/styling.md#the-two-sources) |
| a pick-one dialog | [deploy-where](deploy-where/README.md) | [input and pick kinds](../../docs/docs/plugins.md#input-and-pick-kinds) |
| clipboard events and writes | [clipboard-history](clipboard-history/README.md) | [clipboard change](../../docs/docs/plugins.md#clipboard-change) |
| `state` that survives restarts | [pomodoro](pomodoro/README.md) | [state](../../docs/docs/plugins.md#state) |
| offered shell profiles | [ssh-profiles](ssh-profiles/README.md) | [profiles](../../docs/docs/plugins.md#profiles) |
| to refuse one action from a link | [link-guard](link-guard/README.md) | [link events](../../docs/docs/plugin-runtime.md#link-events) |
| to open a link yourself, the terminal staying put | [link-opener](link-opener/README.md) | [link events](../../docs/docs/plugin-runtime.md#link-events) |
| a command that runs off the plugin thread, its result back as an event | [job-spawn](job-spawn/README.md) | [background jobs](../../docs/docs/plugin-runtime.md#background-jobs) |

## Every example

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
| [deploy-panel](deploy-panel/README.md) | a declared Panel that floats and docks | manifest `panels`, the `panels` module, its three calls |
| [tab-tools](tab-tools/README.md) | every `tabs` verb from chords and a switcher | the `tabs` module, all seven `tabs.*` calls |
| [tab-menu](tab-menu/README.md) | two rows on a tab's own menu, setting and clearing its label | manifest `tab-menu` rows, `tabs.label`, the ctx `label`, the core labels badge |
| [tab-rows](tab-rows/README.md) | a remote shell's tab wearing two buttons, its name, and a color | `tab_rows`, a tab button's `copy` and its press, manifest `styles` on a `tab.<class>` rule |
| [build-log](build-log/README.md) | the plugin's own log in the rail | the `output` module, `output.line`, `output.clear` |
| [job-exit](job-exit/README.md) | a notification when a job or shell ends | the `child-exit` and `exit` terminal events |
| [command-watch](command-watch/README.md) | a chip while a command runs | the `command-started` and `child-exit` terminal events, a chips `panel_view` |
| [dir-history](dir-history/README.md) | a step back to the directory a tab left | the `cwd-changed` terminal event, `send_text` from a command, `state` |
| [pane-note](pane-note/README.md) | a chip carrying what a pane last said | the `user-var-changed` terminal event, the empty value as the clear, a chips `panel_view` |
| [accent-styles](accent-styles/README.md) | restyling from manifest and script | manifest `styles`, the style-rule keys, the `styles` module |
| [color-showcase](color-showcase/README.md) | every color-bearing surface painted at once, three palettes one chord away | manifest `styles`, `panel_view` in `chips` and `right-rail`, `tab_rows`, `command`, `dialog`, `output`, `state` |
| [bottom-band](bottom-band/README.md) | a band of your own at the bottom edge | manifest `bands`, the band keys, seating in a declared band |
| [toggle-greet](toggle-greet/README.md) | a toggle, a choice strip, a list and a JSON object that steer a command | the `boolean`, `enum`, `array` and `object` setting kinds, the `enum` row key |
| [deploy-where](deploy-where/README.md) | a pick-one dialog | the `pick` dialog kind, its select and dismiss |
| [link-guard](link-guard/README.md) | one action refused from a link | the `link-open` event, a `warn` answer, `activation` |
| [link-opener](link-opener/README.md) | a dev-server link opened with the terminal staying put | the `link-open` event, a `handled` answer, `open_url`, `activation` |
| [job-spawn](job-spawn/README.md) | a two-second job whose result lands in the plugin's log | `spawn`, the `output` module, `dropterm.command`, `activation` |

Start with paste-uptime - it is the whole loop (declare, register,
dispatch) at its smallest - then take the surfaces one at a time;
color-showcase shows them all in one window.

## Installing any example

A plugin lives in the config dir's `plugins/`, as its own folder:

```sh
dropterm plugin install plugin-kit/examples/paste-uptime
```

Install resolves that path against the directory you run the command
from, so run it from the checkout's root - or pass the folder's
absolute path from anywhere. The install checks the example the way
`plugin validate` does, says what it is about to run, and asks once.
The layout is
the format: a folder whose name is the plugin's id - a lowercase slug -
carrying `plugin.lua` (what runs) and `plugin.json` (what the host
advertises without running anything). DropTerm hot-reloads `plugins/`:
an example appears the moment it installs, and edits to it reload in
place. `dropterm plugin uninstall paste-uptime` removes it; your
settings for it stay, so a reinstall restores them.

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
