# Link guard

One plugin, one rule: a `dropterm://dropterm.quit` link does not quit
DropTerm. The `link-open` hook asks the plugins before anything opens,
and a handler that returns `{ warn = 'text' }` refuses the link and
puts `text` on screen. Every other link falls through to the core
rules untouched.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with link-guard refusing a quit link: the red verdict chip quit is refused from a link leading the band over the pane's dropterm://dropterm.quit.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the handler stands from launch.
Print the link in any pane and Ctrl+click it:

```sh
printf 'dropterm://dropterm.quit\n'
```

The verdict **quit is refused from a link** shows in the pane and
DropTerm stays open. Remove the plugin and the same click runs the
`quit` action.

## The files, one by one

**`plugin.json`** - the manifest. No commands and no views - one event
listener only. `activation: ["on_startup"]` is what makes it work: an
event never activates a lazy plugin, so a plugin that only hears events
must load at host start. Strip the key and the script sleeps and hears
nothing.

**`plugin.lua`** - the script. `d.on('link-open', …)` receives the link
- `{ tab, url, text, kind, via }` - and answers for one address only:

```lua
if link.url == 'dropterm://dropterm.quit' then
  return { warn = 'quit is refused from a link' }
end
```

Any other address gets no answer, which passes the link on to the next
handler and then the core rules. A handler may also take a link for
its own with `{ handled = true }`.

## Surfaces this demonstrates

- the `link-open` link event and its `{ tab, url, text, kind, via }` payload
- a handler's answer - `{ warn = 'text' }` refuses the link, no return passes it on
- `dropterm.on` - registering the handler
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Reading further

- [Link events](../../../docs/docs/plugin-runtime.md#link-events) - both events,
  their payloads, the three answers
- [Links](../../../docs/docs/links.md) - what a link is, and what a plugin can change
- [Activation](../../../docs/docs/plugins.md#activation) - lazy, `on_startup`,
  `on_startup_finished`
