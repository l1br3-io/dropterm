# Project go

A palette command that jumps to a project. A pick dialog lists your
projects; the one you pick either selects the tab already working
there or opens a new tab in it. It demonstrates `dropterm.tabs.list()`,
which reads the tabs' rows from script, and `dropterm.tabs.new` with a
directory.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the project-go plugin's Go to project pick dialog over the pane: app focused in accent, dropterm and notes below.">
</picture>

**What you should see:** the list at the top of `plugin.lua` holds
three placeholder paths - put your own there first
([Customize](#customize)). Copy the folder into your plugins dir and
palette-pick `project-go` (`Ctrl+Shift+P`). A **Go to project**
dialog opens with one row per project, named by its last path segment.
Pick one with Enter or a click: a tab already working in that
directory comes to the front, and when none is there a new tab opens
in it. Pick the same project again and the tab comes to the front this
time. Escape or the scrim dismisses the dialog and nothing moves.

## The files, one by one

**`plugin.json`** - the manifest. One command, `project-go`, and
`activation: []`: the plugin loads on its first press.

**`plugin.lua`** - the script, in three parts.

The project list is a table of absolute paths at the top of the
script, the one place to edit:

```lua
local projects = {
  '/home/me/src/app',
  '/home/me/src/dropterm',
  '/home/me/notes',
}
```

The command builds one row per project for the pick dialog - `id` is
the directory itself and `label` its last path segment - and opens it
through `dropterm.dialog` with `kind = 'pick'` and a `request_id`.

The handler is the trip's second half. `dropterm.on('slot-event', …)`
answers that `request_id` alone, and `pick:select` alone; the chosen
row's `id` comes back as `element_id`, here the directory:

```lua
for _, tab in ipairs(dropterm.tabs.list()) do
  if tab.cwd == dir then
    dropterm.tabs.select(tab.id)
    return
  end
end
dropterm.tabs.new(nil, dir)
```

`dropterm.tabs.list()` answers the tabs in strip order, each row
`{ id, title, name, cwd, profile, label }`, as the shell last pushed
them; `cwd` stands only when the tab has one, so a tab without it is
skipped. The match is a plain string comparison. `tabs.new` gets no
profile, so the `+`'s own spawn opens the tab, in that directory in
place of the spawn's own. Both verbs work from a `slot-event` handler,
where a pane-writing verb such as `send_text` would drop.

## Surfaces this demonstrates

- `dropterm.tabs.list()` - the tabs' rows in strip order, read at the call
- `dropterm.tabs.new` with a directory - `tabs.new(nil, dir)` opens a tab there, through the `+`'s spawn
- `dropterm.tabs.select` - the tab already working there, brought to the front
- the `pick` dialog kind - one row per project, the chosen row's `id` arriving as `element_id`
- `dropterm.command` - `project-go` opens the pick
- `dropterm.dialog` - raising the pick dialog
- `dropterm.on` and the `slot-event` answer - the pick's select, behind its `request_id` guard
- the manifest's `name` key; `commands` - `project-go`, its `id` and `description`; `activation: []`, a plugin that loads on its first press

## Customize

- **Your projects:** put them in the list: absolute paths, one per
  row, with no trailing slash (the label is the last path segment). A
  path that is not a directory is refused at one log line, and nothing
  opens.
- **The same last segment:** two projects that end in the same name
  show the same label. The rows keep the list's order, and each still
  goes to its own directory.
- **A symbolic link:** a tab reports the directory the shell stands
  in, which is the link's target. List the path `pwd` prints inside
  the project, or every pick opens a new tab.
- **A profile's command:** `dropterm.tabs.new('work', dir)` opens the
  directory through that profile instead.
- **A long list:** a pick carries one to fifty rows.

## Reading further

- [Acting on tabs](../../../docs/docs/bands.md#acting-on-tabs-droptermtabs) - the nine verbs, `tabs.list()`'s rows, and `tabs.new`'s directory
- [Input and pick kinds](../../../docs/docs/plugins.md#input-and-pick-kinds) - both asking kinds, the per-kind keysets, the answer words
- [Dialogs](../../../docs/docs/plugins.md#dialogs) - the one live seat, `request_id`, presses and dismisses
- [Script commands](../../../docs/docs/script-commands.md) - binding and dispatch
