# Job exit

The job-done doorbell's other half: a desktop notification when a
pane's work ends. `child-exit` fires per finished command; `exit`
fires as the pane's shell tears down.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window, and beside it the job-exit plugin's desktop notification: a card titled DropTerm reading Tab 3: job finished (exit 0).">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the listeners stand from launch. In
any pane, run a quick job (`sleep 2`) and watch the desktop
notification land when it wraps up, with its exit status in the text.
Close the pane, and a second notification announces the shell itself
exiting. (No `notify-send` on the machine, nothing shows; nothing else
changes.)

## The files, one by one

**`plugin.json`** - the manifest. No commands and no views - two event
listeners only. `activation: ["on_startup"]` is what makes them work:
an event never activates a lazy plugin, so a plugin that only hears
events must load at host start. Strip the key and the script sleeps
and hears nothing.

**`plugin.lua`** - the script. `dropterm.on('child-exit', …)` receives
`{ tab, code }` - the pane and the job's exit status - and raises one
`notify-send` naming both. `dropterm.on('exit', …)` receives
`{ tab }`, the pane whose shell is tearing down, and announces it. The
 payloads are minimal on purpose: `tab` is an opaque id, meaningful
only to correlate events.

## Surfaces this demonstrates

- the terminal event `child-exit` - a command finished, `{ tab, code }`
- the terminal event `exit` - the shell exited, `{ tab }`
- `dropterm.on` - registering both handlers
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Reading further

- [Terminal events](../../../docs/docs/plugins.md#terminal-events) - the seven
  events and their payloads
- [Activation](../../../docs/docs/plugins.md#activation) - lazy, `on_startup`,
  `on_startup_finished`
- [Bell](../../../docs/docs/bell.md) - the doorbell's first half
