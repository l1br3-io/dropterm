# Dir history

A step back: the directory a tab left, one command away. Each tab
remembers where it came from, and one command returns it there, the way
`cd -` does.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with dir-history's return trip: cd '/tmp' typed at the prompt, back to the directory the tab left.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the listener stands from launch. In
any tab, `cd` somewhere (`cd /tmp`), then run **Return this tab to the
directory it left** from the command palette or a chord you bound: the
tab receives `cd` with the directory you left, and you are back where
you started. Run it once more and you return the other way, because the
step back was itself a move. A tab that never moved types nothing. Run
the command at a prompt: `send_text` writes as if typed, so a running
command receives the line when it ends.

## The files, one by one

**`plugin.json`** - the manifest. One command, `dir-back`, and
`activation: ["on_startup"]`: the listener has to stand before the
first `cd`, and an event never activates a lazy plugin.

**`plugin.lua`** - the script. `dropterm.on('cwd-changed', …)` receives
`{ tab, cwd }` each time a tab's working directory moves, in a hidden
tab as in the active one, and keeps the tab's last two directories in
`dropterm.state`. `dropterm.command` registers the return trip:
`send_text` writes the `cd` into the tab the command ran on, with the
path quoted so a space or an apostrophe in it stays one argument. The
command sends from its own run because that is the handler with a
pane; `send_text` writes nowhere inside a `slot-event`.

## Surfaces this demonstrates

- the terminal event `cwd-changed` - a tab's working directory moved, `{ tab, cwd }`
- `dropterm.on` - registering the listener
- `dropterm.command` and `dropterm.send_text` - the return trip, from the handler that has a pane
- `dropterm.state` - the plugin's own store, holding each tab's pair
- the manifest's `name` and `commands` keys; `activation: ["on_startup"]`, loading at host start

## Customize

- Keep the whole history per tab, and step back several directories.
- A panel view listing the directories a tab visited, newest first.

## Reading further

- [Terminal events](../../../docs/docs/plugin-runtime.md#terminal-events) - the events and their payloads
- [State](../../../docs/docs/plugin-state.md) - the plugin's own store
- [Script commands](../../../docs/docs/script-commands.md) - binding and dispatch
