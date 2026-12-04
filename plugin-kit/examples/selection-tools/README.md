# Selection tools

Select text in the terminal, right-click, and two rows - **Upper case**
and **Lower case** - retype it in the pane in that case. It demonstrates
a manifest's `menu` rows, the `when: 'selection'` gating, and the extra
handler keys a menu run carries.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the selection-tools plugin's context menu open over a selected line: the rows Upper case and Lower case standing above Settings… behind their own divider.">
</picture>

**What you should see:**

1. Select some text in the terminal - a path, an identifier, anything.
2. Right-click the selection. The two rows stand above **Settings…**
   behind their own divider.
3. Pick **Upper case**. The selection lands in the pane, upper-cased,
   as if typed, and runs.

Both commands are bindable too - they show under **Script commands** on
the Keybindings page like any plugin command. On a chord press the
handler still runs; it just has no selection to work on and does
nothing.

## The files, one by one

**`plugin.json`** - the manifest does the advertising - two commands, two
menu rows naming them, each gated with `when: 'selection'`:

```json
"menu": [
  { "label": "Upper case", "command": "selection-upper", "when": "selection" }
]
```

`when` takes `selection` (only with a selection), `word` (only with a
word under the click), or nothing (always). The menu rows' shape is
checked at the manifest scan; a wrong row costs one log line and the
row, never the plugin.

**`plugin.lua`** - the script registers the handlers. A menu run's handler
receives the keys a chord run gives it (`{ tab }`) and three more beside
them:

```lua
dropterm.command('selection-upper', '...', function(p)
  if p.selection and p.selection ~= '' then
    dropterm.send_text(flatten(p.selection):upper() .. '\n')
  end
end)
```

- `p.selection` - the selected text
- `p.word` - the run of non-blank characters under the clicked cell
- `p.cwd` - the pane's working directory

## Surfaces this demonstrates

- the `commands` manifest key - `selection-upper` and `selection-lower`
- the `menu` manifest key - a row's `label`, `command` and `when`, with
  the `selection` word
- `dropterm.command` and `dropterm.send_text`
- the manifest's `name` key; `commands` - `selection-upper`, `selection-lower`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Customize

- Add a **Title case** row, or one that wraps the selection in quotes.
- Use `when: 'word'` for a row that works on the word under the pointer
  - an "open this path" row, for instance.
- Which of a plugin's menu rows show, and in what order, is the user's
  say, through `context_menu_rows` in the configuration.

## Reading further

- [Menu rows](../../../docs/docs/plugins.md#menu-rows) - the row keys and the shape checks
- [Script commands](../../../docs/docs/script-commands.md) - the dispatch both surfaces share
