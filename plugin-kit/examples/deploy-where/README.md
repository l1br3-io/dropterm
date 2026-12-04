# Deploy where

A dialog that asks with a single-select list: the `pick` kind - items
to choose from, keyboard or click, the chosen row's `id` arriving as
the answer.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the deploy-where plugin's pick dialog over the pane: the title Deploy where? above two rows, Staging highlighted in the accent color and Production in red.">
</picture>

**What you should see:** bind or palette-pick `deploy-ask`
(`Ctrl+Shift+P`). A **Deploy where?** dialog opens with two rows:
Staging, and Production in the danger class. Up/Down move the
highlight, Enter or a click picks; the pick closes and the shared
`dropterm:` log gains one line - `deploy-where: picked staging` (or
`prod`). Escape or the scrim dismisses it and logs nothing.

## The files, one by one

**`plugin.json`** - the manifest. One command, `activation: []`.

**`plugin.lua`** - the script. The command calls `dropterm.dialog`
with `kind = 'pick'`, a `title`, and `items` - one to fifty rows, each
`id` (non-empty, unique; it becomes the answer's `element_id`) and
`label`, here plus `class = 'danger'` on Production, the style hook
the dialog-item rules address. `request_id` is echoed on every event
the dialog emits, so the `slot-event` branch answers this dialog
alone. `pick:select` carries the chosen row's `id` as `element_id`;
the demo logs it - with the comment marking where a real plugin acts
(`state`, `progress`, an output channel: surfaces that work from every
handler, where `send_text` would drop, since a `slot-event` carries no
pane to write to). `pick:dismiss` adds nothing.

## Surfaces this demonstrates

- the `pick` dialog kind - `kind = 'pick'`, the `items` list
- the pick's answers - `pick:select` (the row's `id` as
  `element_id`) and `pick:dismiss`
- `dropterm.command` - `deploy-ask` opens the pick
- `dropterm.dialog` - raising the pick dialog
- `dropterm.on` and the `slot-event` answer - the pick's select or dismiss arrives as a `slot-event`
- the manifest's `name` key; `commands` - `deploy-ask`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Input and pick kinds](../../../docs/docs/plugins.md#input-and-pick-kinds) -
  both asking kinds, the per-kind keysets, the answer words
- [Dialogs](../../../docs/docs/plugins.md#dialogs) - the one live seat,
  `request_id`, presses and dismisses
- [Script commands](../../../docs/docs/script-commands.md) - binding and
  dispatch
