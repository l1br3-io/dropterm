# Command watch

A chip in the chips band that stands while a command runs - in any
tab, shown or hidden - and clears the moment it ends. It demonstrates
the start half of the command lifecycle: `command-started` and
`child-exit` bracket every command the shell integration marks, so a
long build in a hidden tab is visible from the band the moment the
drop-down opens.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the command-watch plugin's ▶ running chip in the chips band while sleep 30 runs at the prompt.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the listeners stand from launch.
Start any command (`sleep 30`): the `▶ running` chip appears the
moment the command starts, whether or not the drop-down is open. When
the command ends, the chip is gone. Without shell integration no mark
arrives, nothing fires, and the chip stays silent - DropTerm guesses
nothing from a prompt.

## The files, one by one

**`plugin.json`** - the manifest. No command, no settings:
`activation: ["on_startup"]`, because an event never activates a lazy
plugin - the listeners have to stand before the first prompt.

**`plugin.lua`** - the script. `dropterm.on('command-started', …)`
raises one plugin-local flag and `dropterm.on('child-exit', …)`
clears it; the flag tracks one command at a time across the fleet -
every start raises it, every exit clears it. The band view answers a
chip while the flag stands and `nil` otherwise, so the chip's whole
life is the command's own: raised at the start mark, cleared at the
exit mark.

## Surfaces this demonstrates

- the terminal event `command-started` - a command started, `{ tab }`
- the terminal event `child-exit` - the same command's end, clearing the flag
- `dropterm.on` - registering the two listeners
- `dropterm.panel_view` seated in the `chips` container - the chip the flag raises
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Track one flag per tab instead: keep a table keyed by the payloads'
  `tab`, raise it on `command-started`, clear it on `child-exit`, and
  the chip can show how many tabs are running something.
- Name the command: the mark carries no command text, so read
  `ctx.foreground` in the view - the status mirror's fact for the
  pane's running program - or set `copy` on the chip so a click
  carries something away.

## Reading further

- [Terminal events](../../../docs/docs/plugin-runtime.md#terminal-events) - the events and their payloads
- [Bands and chips](../../../docs/docs/bands.md) - the band, the chip's keys, the ctx mirror
