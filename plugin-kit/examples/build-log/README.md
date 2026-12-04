# Build log

The plugin's own visible log: an output channel. One titled section in
the right rail that only this plugin writes to, a command streams a
job's lines into it, another clears it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the build-log plugin's build section in the right rail: a start stamp, the machine's facts from uname and uptime, and the done line, one row per streamed line.">
</picture>

**What you should see:** Settings → Side Panel → **Show the right side
panel**, then bind or palette-pick `log-run` (`Ctrl+Shift+P`). A
**build** section appears below the rail's panel views, one row per
streamed line: a start stamp, the machine's facts, a done line.
`log-clear` empties it; the section itself stands until the plugin is
removed.

## The files, one by one

**`plugin.json`** - the manifest. Two commands, `activation: []` -
nothing loads until the first chord or palette pick.

**`plugin.lua`** - the script. `dropterm.output('build')` opens the
channel - the name is a slug, the identity is the pair (plugin, name),
and calling it again returns a handle to the same channel. The script
clears the channel as it loads, because a channel lives in the host:
lines survive a hot reload, and load-time lines would append to them.
`log-run` appends one `log:line` row per line `io.popen` yields, then
a done line; `log-clear` calls `log:clear()`, which empties the
channel but leaves its section standing. Two caps hold by design: the
newest 200 lines (the oldest leave first), 4,096 bytes per line.

## Surfaces this demonstrates

- the `output` module - `dropterm.output(name)`
- `output.line` - `handle:line(text)` appends one row
- `output.clear` - `handle:clear()` empties the channel
- `dropterm.command` - `log-run` and `log-clear`
- the manifest's `name` key; `commands` - `log-run`, `log-clear`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Output channels](../../../docs/docs/plugins.md#output-channels) - the
  handle, the caps, what survives what
- [Panel views](../../../docs/docs/plugins.md#panel-views) - the rail the
  channel stands in
- [Script commands](../../../docs/docs/script-commands.md) - binding and
  dispatch
