# Tab tools

Every verb the `dropterm.tabs` table carries, reached from a chord or
a click: open, close, pin, duplicate, move, rename, and select.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the tab-tools plugin's Tabs section in the right rail: one row per tab, a press on which selects it.">
</picture>

**What you should see:** bind the six `tab-*` chords (Settings →
Keybindings, under **Script commands**). `tab-new` opens a tab;
`tab-pin-this`, `tab-duplicate-this`, and `tab-move-first` act on the
tab the chord ran on; `tab-close-this` closes that tab through the
usual close gate; `tab-rename` asks in a dialog and renames it. The
right rail gains a **Tabs** view listing every tab - pressing a row
selects it. The rail stands behind Settings → Side Panel → **Show the
right side panel**.

## The files, one by one

**`plugin.json`** - the manifest. Six commands, `activation: []` -
nothing loads until the first chord is pressed, then the registrations
exist for the session.

**`plugin.lua`** - the script. The whole tab list reaches a script
only as the `tab_chips` decoration hook's argument, so the example
registers a decoration handler that only reads the list into
`tab_list` and answers no badges - it changes nothing the strip
paints. The switcher's `panel_view` lays one row per tab, the row's
`id` carrying the tab id; a `slot-event` press calls
`dropterm.tabs.select` with it. Each command dispatch carries
`{ tab }` - the pane the chord ran on - so `tabs.close`, `tabs.pin`
(a toggle; a pinned tab refuses `move` and `close`), `tabs.duplicate`,
and `tabs.move` (to index 1, Lua counting) aim there. `tab-rename`
opens an input dialog, and its `input:submit` calls `tabs.rename` with
the name - an empty submit clears the rename. Every verb is checked
against the tab list the shell last pushed: a stale id answers `false`
at one log line, nothing raises.

## Surfaces this demonstrates

- the `tabs` module - `dropterm.tabs`
- all seven calls - `tabs.new`, `tabs.select`, `tabs.close`,
  `tabs.rename`, `tabs.duplicate`, `tabs.move`, `tabs.pin`
- `dropterm.tab_chips` - the switcher's badge on the current tab
- `dropterm.panel_view` seated in the `right-rail` container - the
  switcher view listing the tabs
- `dropterm.dialog` - the input dialog `tab-rename` opens, its
  `input:submit` carrying the name
- `dropterm.command` - the six chords
- the `slot-event` answer - the rename dialog's `input:submit`
- the manifest's `name` key; `commands` - `tab-new`, `tab-close-this`, `tab-pin-this`, `tab-duplicate-this`, `tab-move-first`, `tab-rename`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Acting on tabs](../../../docs/docs/bands.md#acting-on-tabs-droptermtabs) -
  the seven verbs, the checks, the refusals
- [Decorating tabs](../../../docs/docs/bands.md#decorating-tabs-droptermtab_chips) -
  the hook this example borrows its list from
- [Panel views](../../../docs/docs/plugins.md#panel-views) - the seating verb
- [Input and pick kinds](../../../docs/docs/plugins.md#input-and-pick-kinds) -
  the rename dialog
