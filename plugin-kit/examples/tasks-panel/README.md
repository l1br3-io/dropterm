# Tasks panel

A small task list in the right side panel: type in the filter field to
narrow the list, click a task to mark it done (or reopen it), add tasks
from a dialog, clear the done ones with a command. The list survives
reloads and restarts. It demonstrates a `panel_view` with a text
**field** (the filter), row presses that carry an id back to the
script, an input **dialog** with a `request_id`, two commands, and
`dropterm.state` as the store behind all of it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the tasks-panel plugin's Tasks section in the right rail: a Filter field, one open task with an open-circle icon, and one done task in green with a filled-circle icon.">
</picture>

**What you should see:**

1. Turn on the right side panel if it is not on: Settings → Side Panel
   → **Show the right side panel**.
2. Press `Ctrl+Shift+P`, pick **Add a task in a dialog**, type
   `ship the examples`, Enter. The task appears in the panel.
3. Click the task once - it turns green with a ◉. Click again to
   reopen it.
4. Add two more tasks, type in the **Filter…** field, and watch the
   list narrow as you type - no Enter needed.
5. Run **Remove the done tasks** from the palette.

Both commands show on the Keybindings page under **Script commands**,
so `tasks-add` can live on a chord.

## The files, one by one

**`plugin.json`** - the manifest declares the two commands, `tasks-add`
and `tasks-clear-done`, both registered by the script.

**`plugin.lua`** - the script. The view. The answer paints a field row
first, then one row per task. The field is a real single-line input in
the rail: a click gives it the keyboard, Enter submits, Escape returns
it to the terminal.

```lua
dropterm.panel_view(VIEW_ID, { container = 'right-rail', title = 'Tasks' },
  function(ctx)
    local rows = { { field = 'filter', placeholder = 'Filter…',
                     value = query, set = set } }
    ...
    return { kind = 'panel', rows = rows }
  end)
```

The host keeps what the user typed - each ask would otherwise wipe it.
The script only sets the text with `value` and a **changed** `set`; this
plugin never does, so the typed filter stays. Done tasks carry their
own `style` (`color = 'green'`, an `icon`) under the typed-answers
rules.

The events. Every slot answer arrives as one `slot-event`, and the
handler sorts by what it is:

| Event | The keys that matter | What the script does |
|---|---|---|
| `input:change` | `slot`, `value` | keeps the filter text, pulls a repaint |
| `press` | `slot`, `element_id` | toggles the task at that index |
| `input:submit` | `surface = 'dialog'`, `request_id`, `value` | adds the task |

Pulling a repaint is the one `emit` in the gallery:
`dropterm.emit('status-refresh')`, the reserved word the host turns
into a fresh ask of the views.

Two details worth copying:

- While one field change waits, a newer one replaces it - the handler
  sees the newest text once, never a queue of keystrokes.
- The dialog's events echo its `request_id` (`tasks-add`), so the
  branch answers this dialog alone; the panel field's own
  `input:submit` carries no `request_id` and cannot land there.

The store. The list is an array of `{ text, done }` objects under
one `state` key - one of the JSON shapes state accepts. The host keeps
it in `plugins-state.json`, so tasks outlive a hot reload and a
restart.

## Surfaces this demonstrates

- the `commands` manifest key - `tasks-add` and `tasks-clear-done`
- `dropterm.panel_view` seated in the `right-rail` container, with a
  field row and pressable task rows
- the `slot-event` answer - `input:change`, `press` and `input:submit`
- `dropterm.dialog` - the input dialog, its events echoing `request_id`
- `dropterm.emit` with the reserved `status-refresh` word
- `dropterm.state.get` and `dropterm.state.set` - the task list
- `dropterm.on` - the slot-event listener
- the manifest's `name` key; `commands` - `tasks-add`, `tasks-clear-done`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Customize

- Sort undone tasks first, or show a `{ text = '3 of 5 done' }` line.
- Add a **Break down** button row that opens a `kind = 'pick'` dialog
  to choose a task and then an input to rename it.
- Move the view to `container = 'left-rail'` - the same view, the left
  gate's rules.

## Reading further

- [Panel views](../../../docs/docs/plugins.md#panel-views) - seats, asks, rows, presses
- [Panel fields](../../../docs/docs/plugins.md#panel-fields) - the field keys, the `value`/`set` dance, the keyboard
- [Input and pick kinds](../../../docs/docs/plugins.md#input-and-pick-kinds) - the dialog that asks
- [State](../../../docs/docs/plugins.md#state) - what a value may be, the caps
