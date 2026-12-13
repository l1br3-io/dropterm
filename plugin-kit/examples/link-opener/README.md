# Link opener

One plugin, one habit: a dev server's link opens without the terminal
stepping aside. The `link-open` hook asks the plugins before anything
opens; this handler claims the loopback addresses - `localhost` and
`127.0.0.1`, any port - and hands them to the system's app itself with
`dropterm.open_url`, no options, so the terminal stays in view. The
core rules, asked last, would have opened the same browser and hidden
the terminal once the open landed. Every other link passes through
untouched.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with link-opener claiming a loopback link: http://localhost:3000 underlined in the pane, the window staying put while the browser opens.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the handler stands from launch.
Print a loopback address in any pane and Ctrl+click it:

```sh
printf 'http://localhost:3000\n'
```

The address opens in the system's browser and **the DropTerm window
stays put**. Print any other address - `https://example.com` - and
Ctrl+click: the browser opens and the terminal tucks away, the core
rules answering as always; summon it back with your chord. Remove the
plugin and the loopback click hides the terminal like every other.

## The files, one by one

**`plugin.json`** - the manifest. No commands and no views - one event
listener only. `activation: ["on_startup"]` is what makes it work: an
event never activates a lazy plugin, so a plugin that only hears events
must load at host start. Strip the key and the script sleeps and hears
nothing.

**`plugin.lua`** - the script. `d.on('link-open', …)` receives the link
- `{ tab, url, text, kind, via }` - and claims one family of addresses:

```lua
if local_url(link.url) then
  d.open_url(link.url)
  return { handled = true }
end
```

`open_url` is the same door the core rules use: the address goes to
whatever the system opens it with. Its options table takes one key,
`hide`; an absent table hides nothing, and that absence is the whole
point here. The `{ handled = true }` answer is what makes the open the
plugin's: the walk stops, the core rules are never asked. Any other
address gets no answer, which passes the link on to the next handler
and then the core rules - the three answers are `handled`, `warn`, and
passing.

## Surfaces this demonstrates

- the `link-open` link event and its `{ tab, url, text, kind, via }` payload
- a handler's answer - `{ handled = true }` claims the link, no return passes it on
- `dropterm.open_url` - opening an address the way the core rules do, its one-key options table
- `dropterm.on` - registering the handler
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Claim one port only: `url:match('^http://localhost:3000/')` - the
  rest of the loopback goes through the core rules as before.
- The other lever: `d.open_url(link.url, { hide = true })` claims the
  open and still tucks the terminal away, or a different address
  entirely can stand in the one that was clicked.
- The payload's `via` tells you where the open came from - `click`,
  `menu`, `picker` or `outside` - so the behavior can differ per door.

## Reading further

- [Link events](../../../docs/docs/plugin-runtime.md#link-events) - both events,
  their payloads, the three answers
- [Opening a link](../../../docs/docs/links.md#opening-a-link) - the chord, the
  core rules, the verdicts
- [Activation](../../../docs/docs/plugins.md#activation) - lazy, `on_startup`,
  `on_startup_finished`
