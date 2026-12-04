# Bell notify

When a pane rings the terminal bell, this plugin raises a desktop
notification. A long build that ends with `printf '\a'` reaches you even
when the drop-down is hidden - the doorbell pattern every terminal
notifier is built on. It demonstrates the manifest's `activation` list
and the terminal event bus, here the `bell` event.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window, and beside it the bell-notify plugin's desktop notification: a card titled DropTerm reading Tab 3 rang the bell.">
</picture>

**What you should see:** the plugin needs `notify-send` (libnotify) on
PATH, the usual desktop notification tool; without it the call fails
quietly and nothing else changes.

1. In any pane, run `printf '\a'`. A notification lands: **Tab 3 rang
   the bell** (your tab's id).
2. Make a real job ring it: `sleep 5; printf '\a'` - hide the terminal
   and the notification still arrives.
3. Many shells ring the bell on tab-completion failures; that shows up
   here too.

## The files, one by one

**`plugin.json`** - the manifest, and the one subtlety of this example:

```json
"activation": ["on_startup"]
```

An event never activates a lazy plugin - only a command press does - so
a plugin that wants to hear events declares `on_startup` and its script
loads at host start. Without it, no handler is registered when the bell
rings, and nothing happens, silently.

**`plugin.lua`** - the script registers for the event:

```lua
dropterm.on('bell', function(p)
  os.execute(string.format("notify-send 'DropTerm' 'Tab %d rang the bell' ...", p.tab))
end)
```

The payload is `{ tab }` - the ringing pane's tab id, the same opaque
number every terminal event carries. A handler that raises costs one
log line and never stops its siblings. `os.execute` runs as you - the
trust model applies, this is your own config executing.

## Surfaces this demonstrates

- the `activation` manifest key with `on_startup` - loading at host
  start so an event can be heard
- the `bell` terminal event and its `{ tab }` payload
- `dropterm.on` - registering a handler on the event bus
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Only want the notification while the terminal is hidden? Watch
  `focus-lost` and `focus-gained` to track that yourself.
- Swap `notify-send` for anything your desktop likes - a sound with
  `paplay`, a message over D-Bus, a webhook.
- Ring on `child-exit` instead (`{ tab, code }`) to be told of every
  finished command, not only bells.

## Reading further

- [Terminal events](../../../docs/docs/plugins.md#terminal-events) - the seven events and their payloads
- [Activation](../../../docs/docs/plugins.md#activation) - lazy, `on_startup`, `on_startup_finished`
- [Bell](../../../docs/docs/bell.md) - the bell itself and the per-tab latch
