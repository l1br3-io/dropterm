# Pane note

A chip in the chips band carrying what a pane last said. Any program
or prompt inside a pane sets it with one escape sequence, OSC 1337
`SetUserVar` - the channel iTerm2 and WezTerm read too - and the empty
value clears it. It demonstrates the `user-var-changed` terminal event:
a payload a program writes on purpose, a name and a value the plugin
reads.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the pane-note plugin's deploying chip in the chips band, set by the printf at the prompt.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the listener stands from launch. Set
the `NOTE` variable in any pane:

```sh
printf '\033]1337;SetUserVar=NOTE=%s\007' "$(printf 'deploying' | base64)"
```

The `deploying` chip appears in the chips band. Set it again with
another value and the chip follows; set it empty and the chip is gone:

```sh
printf '\033]1337;SetUserVar=NOTE=\007'
```

A report that breaks the rule - a name with a space in it, a value
that is not base64 - forwards nothing and costs one line in the log.

## The files, one by one

**`plugin.json`** - the manifest. No command, no settings:
`activation: ["on_startup"]`, because an event never activates a lazy
plugin - the listener has to stand before the first prompt.

**`plugin.lua`** - the script. `dropterm.on('user-var-changed', …)`
receives `{ tab, name, value }` for every variable any pane declares,
and keeps one of them, the newest `NOTE`:

```lua
if p.name ~= 'NOTE' then return end   -- another variable: not ours
if p.value == '' then
  note = nil   -- the empty value clears: there is no unset
else
  note = p.value
end
```

The note is one plugin-local variable, not a table keyed by `tab`, so
it does not say which pane sent it: whichever pane declared the newest
value, that is the note. The band view answers a chip while a note
stands and `nil` otherwise, so the chip's whole life is the value's
own. The chip sets `copy`, so a click copies the note.

## Surfaces this demonstrates

- the terminal event `user-var-changed` - a pane's program declared a variable, `{ tab, name, value }`
- the empty value as the clear - there is no unset
- `dropterm.on` - registering the listener
- `dropterm.panel_view` seated in the `chips` container - the chip the note raises, with a `copy` click
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Keep another variable: change the name the handler keeps, or keep a
  table keyed by `name` and answer one chip per variable.
- The payload is program-declared text, the trust class of a tab's
  title: whatever runs in the pane can set it, so read it as a label,
  never as a command.
- A long value makes a wide chip. The band fits what it can - chips
  wrap, then elide, then drop - so cut the value in the view if the
  chip should stay short.

## Reading further

- [Terminal events](../../../docs/docs/plugin-runtime.md#terminal-events) - the events and their payloads
- [A program's own variables: OSC 1337 SetUserVar](../../../docs/docs/shell-integration.md#a-programs-own-variables-osc-1337-setuservar) - the sequence, DropTerm's five rules, the refusal line
- [Bands and chips](../../../docs/docs/bands.md) - the band, the chip's keys, the ctx mirror
