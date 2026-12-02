# Toggle greet

Settings rows that change behavior: a boolean toggle and an enum
choice strip, both rendering on Settings' Plugins page, both read back
by the dispatch that uses them.

**What you should see:** Settings → Plugins shows the plugin's group
with two rows - **Loud greetings** (a toggle) and **Flavor** (a choice
strip: formal, casual, kernely) - standing the moment the plugin is
copied, no interpreter needed. Bind or palette-pick `greet` and the
pane types the formal greeting. Flip **Loud** on and `greet` SHOUTS.
Pick **kernely** and the greeting dawns in kernel-speak. No reload:
the next dispatch reads the saved values.

## The files, one by one

**`plugin.json`** - the manifest. Two settings rows: `loud`, `type`
`boolean`, default `false` - the page renders a toggle; `flavor`,
`type` `enum`, whose required `enum` list carries the three words and
whose `default` names one of them. Each row also carries the shape
clipboard-history's number row has: `key`, `label`, `description`. The
rows render grouped by plugin, with no interpreter alive; an enum
default outside its list would be a row error - logged once, the row
skipped.

**`plugin.lua`** - the script. The command's handler takes the second
argument, `s`, whose `settings` field is the plugin's saved values as
they ride every dispatch. The `flavor` value picks a line from the
`GREETINGS` table (with a fallback if the key is somehow absent); the
`loud` boolean, read as a plain `true`/`false`, upper-cases it and
adds the exclamation. `send_text` types the result into the pane the
chord ran on.

## Surfaces this demonstrates

- the `boolean` setting kind - a toggle row driving behavior
- the `enum` setting kind - a choose-one row, its `enum` list required
- the setting-row `enum` key - the choices list itself

## Reading further

- [Settings rows](../../../docs/docs/plugins.md#settings-rows) - the six
  kinds, the editors, the row errors
- [Settings in ctx](../../../docs/docs/plugins.md#settings-in-ctx) - how the
  values ride the dispatch
- [Script commands](../../../docs/docs/script-commands.md) - binding and
  dispatch
