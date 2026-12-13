# Job spawn

A command that runs off the plugin thread and reports back as an
event. `job-spawn` starts `sleep 2; echo done`, answers at once, and
about two seconds later the result lands in the plugin's own output
channel: the exit code and what the command wrote.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the job-spawn plugin's job section in the right rail: job 1 started, then job 1 exited 0, wrote: done.">
</picture>

**What you should see:** copy the folder into your plugins dir, then
open Settings → Side Panel → **Show the right side panel** and bind or
palette-pick `job-spawn` (`Ctrl+Shift+P`). A **job** section appears
below the rail's panel views, and the press costs no wait: its row,
`job 1 started`, is there at once while the command still runs. About
two seconds later the result row lands: `job 1 exited 0, wrote: done`.
Ids count up from 1 for as long as DropTerm runs, so a second press
adds `job 2 started` and its result below the first pair.

The two seconds are the point: nothing waits on them. DropTerm keeps
ticking, and another plugin's command still answers at once.

## The files, one by one

**`plugin.json`** - the manifest. One command, `job-spawn`, and
`activation: ["on_startup"]`. The key loads the script at host start,
so the result handler stands registered before any job starts. An
event never activates a lazy plugin: a handler that is not loaded when
its result lands never hears it.

**`plugin.lua`** - the script. `dropterm.output('job')` opens the
channel, the way `build-log` opens its own, and the script clears it
as it loads. The `job-spawn` handler calls
`dropterm.spawn('sleep 2; echo done', { event = 'job-spawn-done' })`,
which starts the command on a thread of its own and answers the job's
id at once; the handler writes the start row and returns. When the
command ends, its result arrives as an ordinary event under
`job-spawn-done`, and the handler that `dropterm.on` registered writes
it: `p.id`, `p.exit_code`, `p.stdout` with its trailing newline
dropped, and `p.timed_out`. No `timeout` is given, so the default of
30 seconds holds.

Three things to know when you write your own:

- The event name is yours and nothing reserves it. Every handler under
  the name, in every loaded plugin, hears the result, so this one
  carries the plugin's own id.
- A refused call answers `nil` and says why in one `dropterm:` log
  line: a command that is not a string, an option the call does not
  know, or the seventeenth job at once. The script tests for `nil`, so
  a refusal writes no start row.
- A job runs in DropTerm's own directory and environment, never the
  pane's, and it gets nothing on stdin. It suits work that does not
  depend on the pane: a build, a poll, a fetch.

## Surfaces this demonstrates

- `dropterm.spawn` - `dropterm.spawn(command, { event })` starts a job
  and answers its id
- the `output` module - `dropterm.output('job')` opens the channel
- `output.line` - `log:line(text)` appends one row
- `output.clear` - `log:clear()` empties the channel as the script
  loads
- `dropterm.on` - the result handler, under the event the job was
  given
- `dropterm.command` - `job-spawn`
- the manifest's `commands` key - one row, its `id` and its
  `description`; `activation: ["on_startup"]`, loading at host start

## Reading further

- [Background jobs](../../../docs/docs/plugin-runtime.md#background-jobs) - the
  call, its guards, and how a result is delivered
- [Output channels](../../../docs/docs/plugins.md#output-channels) - the
  handle, the caps, what survives what
- [Activation](../../../docs/docs/plugins.md#activation) - lazy, `on_startup`,
  `on_startup_finished`
