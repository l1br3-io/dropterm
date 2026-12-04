# Deploy panel

A Panel you declare in the manifest and drive from your own code:
declare it, seat one view in it, then float, open, and dock it from
three commands - the same moves the palette row and the dock button
make, because the calls end in exactly those.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the deploy-panel plugin's panel floated: a titled window named Deploy inside the drop-down, reading Deploy target: this machine, with the note to bind deploy-float or pick the panel in the palette.">
</picture>

**What you should see:** a **Deploy** row under *Plugin panels* in the
command palette (`Ctrl+Shift+P`) the moment the plugin is copied -
declaring needs no interpreter. Bind `deploy-float`, or add the
panel's palette row to a chord, and the panel pops out as a titled
window inside the drop-down; `deploy-open` does the same (the declared
act is a float here); `deploy-dock` puts it back in the right rail.
The rail itself stands behind Settings → Side Panel → **Show the right
side panel**; a floating panel shows regardless.

## The files, one by one

**`plugin.json`** - the manifest. `panels` declares the Panel: `id`
`deploy` (its palette row binds under `panel/deploy`), `title`
"Deploy" (the floating window's header and the palette row), and
`on_summon: "float"` - picking the row pops the Panel out instead of
flashing it in the rail. `commands` declares the three chords. The
Panel stands from install; the commands need the script loaded once.

**`plugin.lua`** - the script. The `panel_view` call seats one view in
the right rail and names `panel = 'deploy'`, spelling out its
membership (a view that names no Panel joins its plugin's own Panel
anyway; only a view in the right rail joins a Panel at all). Its two
rows show the pane's ssh destination from the status mirror, absent
facts handled with `or`. The three commands call
`dropterm.panels.float` (with a first-open bounds suggestion, applied
once), `dropterm.panels.open` (the declared act - a float here; on a
floating panel it only raises it, so it can run again and again), and
`dropterm.panels.dock` (a no-op on a docked panel - there is no close,
because closing a panel is docking it).

## Surfaces this demonstrates

- manifest `panels` - the declared Panel: `id`, `title`, `on_summon`
- the `panels` module - `panels.open`, `panels.float`, `panels.dock`,
  each answering `true`/`false`
- the summon words - `float` declared; `reveal` is the same key's
  other value (the default when the key is absent)
- `dropterm.panel_view` - the view seated in the `right-rail` container that joins the Panel, so it has a member to float
- `dropterm.command` - `deploy-float`, `deploy-open` and `deploy-dock`
- the manifest's `name` key; `commands` - `deploy-float`, `deploy-open`, `deploy-dock`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Panels](../../../docs/docs/plugins.md#panels) - membership, summoning, the
  floating window, the three calls
- [Panel views](../../../docs/docs/plugins.md#panel-views) - the seating verb
- [Script commands](../../../docs/docs/script-commands.md) - binding and
  dispatch
