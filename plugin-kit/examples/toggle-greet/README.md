# Toggle greet

Settings rows that change behavior: a boolean toggle, an enum choice
strip, an array and an object, all rendering on Settings' Plugins page,
all read back by the dispatch that uses them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the toggle-greet plugin's greeting typed into the pane: the formal greeting, the extra line Have a good one., and the sign-off -- you.">
</picture>

**What you should see:** Settings → Plugins shows the plugin's group
with four rows - **Loud greetings** (a toggle), **Flavor** (a choice
strip: formal, casual, kernely), **Extra lines** (a JSON text area
holding a list) and **Signature** (a JSON text area holding an object)
- standing the moment the plugin is copied, no interpreter needed.
Bind or palette-pick `greet` and the pane types the formal greeting,
then each extra line, then the sign-off. Flip **Loud** on and `greet`
SHOUTS. Pick **kernely** and the greeting dawns in kernel-speak. Add a
line to **Extra lines** or change the name in **Signature** and the
next `greet` types it. No reload: the next dispatch reads the saved
values.

## The files, one by one

**`plugin.json`** - the manifest. Four settings rows. `loud`, `type`
`boolean`, default `false` - the page renders a toggle. `flavor`,
`type` `enum`, whose required `enum` list carries the three words and
whose `default` names one of them. `extras`, `type` `array`, whose
`default` is a list - the page renders a JSON text area. `signature`,
`type` `object`, whose `default` is an object with two keys - the same
editor. Each row also carries the shape clipboard-history's number row
has: `key`, `label`, `description`. The rows render grouped by plugin,
with no interpreter alive; a default outside its row's kind would be
a row error - logged once, the row skipped. The manifest closes with
the one command the script registers, `greet`, under `activation: []`:
a lazy plugin that loads on its first press.

**`plugin.lua`** - the script. The command's handler takes the second
argument, `s`, whose `settings` field is the plugin's saved values as
they ride every dispatch. The `flavor` value picks a line from the
`GREETINGS` table (with a fallback if the key is somehow absent); the
`loud` boolean, read as a plain `true`/`false`, upper-cases it and
adds the exclamation. The `extras` array arrives as a Lua sequence and
is typed one line per entry; the `signature` object arrives as a hash
table and is typed as its prefix and name. `send_text` types each
line into the pane the chord ran on.

## Surfaces this demonstrates

- the `boolean` setting kind - a toggle row driving behavior
- the `enum` setting kind - a choose-one row, its `enum` list required
- the `array` setting kind - a JSON list, arriving as a Lua sequence
- the `object` setting kind - a JSON object, arriving as a Lua table
- the setting-row `enum` key - the choices list itself
- a settings row's `key`, `type`, `label`, `default` and `description`
- `dropterm.command` and `dropterm.send_text` - `greet` types the lines
- the manifest's `name` key; `commands` - `greet`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Settings rows](../../../docs/docs/plugins.md#settings-rows) - the six
  kinds, the editors, the row errors
- [Settings in ctx](../../../docs/docs/plugins.md#settings-in-ctx) - how the
  values ride the dispatch
- [Script commands](../../../docs/docs/script-commands.md) - binding and
  dispatch
