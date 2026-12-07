---
title: Command palette
sidebar_label: Command palette
hide_title: true
description: "`Ctrl+Shift+P` over every app verb: fuzzy search, every action one keystroke away."
---
# Command palette

One search box over every app verb: press `Ctrl+Shift+P`, type a fragment,
press Enter. It opens over the live terminal as an in-window panel - the
terminal stays visible beneath the dim scrim, and typing goes to the palette,
never to the shell under it.

## What it lists

The catalog composes fresh at every open, matching the session as it stands:

| Row | What it is |
|---|---|
| Every keybindable action | the whole registry the [keybindings](keybindings.md) table documents, grouped under its four groups, each row showing its effective chord beside the label (your rebinds included) |
| **Close Other Tabs** and **Close Tabs to the Right** | the per-tab menu's verbs, acting on the active tab |
| **New tab: <profile>** and **Switch to profile: <profile>** | one pair per profile, in config order |
| **Go to tab: <title>** | one row per open tab, covering positions beyond the nine keybound slots |
| **Settings: <page>** | each of [Settings](settings.md)' eleven pages, opening it directly at that page |
| **Toggle the <band> band** | one row per band, shown or hidden alike: the chips band (`Toggle the chips band`, `Ctrl+Shift+B`), the tab strip (**Toggle the tab bar**, `Ctrl+Shift+J` - the way back once the strip's own menu hid it), and every band a plugin declares |
| **<Panel title>** | one row per standing [Panel](plugins.md#panels), under **Plugin panels**: picking the row summons that Panel alone, revealing its sections in the side panel or floating them as a titled window inside the drop-down, and picking it again is the other way round. Unbound until you bind `panel/<id>` |
| **Scheme: <name>** | every scheme in the merged registry (the built-ins plus your own [theme files](theming.md#user-defined-scheme-files)), applied live |

With an empty query the rows show under their section headers in registry
order. Typing replaces the sections with one flat list of the matches, best
first.

Every row has an id, and the id is the row's name in a
[DropTerm link](dropterm-links.md): `dropterm://dropterm.scheme:Dracula` runs the row
the list shows as **Scheme: Dracula**, `dropterm://dropterm.script/deploy` a
plugin's command `deploy` ([script commands](script-commands.md)).

## Searching

The matcher is fuzzy, multi-word, and case-insensitive - the same matcher
WezTerm, Zed, and Helix converged on. `scroll clear` finds Clear scrollback,
`drac` finds Dracula, and a dropped letter (`scrllback`) still finds its
row. Every keystroke re-scores the whole catalog: the top match is selected,
Down/Up move, and Enter or a click runs the selected row. Clearing the query
returns the sectioned catalog with nothing selected, as it opened.

## Dismissal and the chord

Four ways out: Escape, a click on the scrim outside the panel, the keyboard leaving the palette (a click on the terminal), or the open chord again - `Ctrl+Shift+P` is a toggle. The palette always closes before a picked action runs. Nothing executes under the modal.

While the palette holds the keyboard, other app chords wait - typing filters, never reaching the terminal. The chord is a normal bindable action (`command_palette`): rebind it in the [keybindings editor](keybindings.md#customizing) like any other, and the palette answers the chord your config holds, not the default. The default is the peers' `P`. The images panel rides `Ctrl+Shift+O`, and one chord is one action.

## What is not in it

The palette runs no shell commands - no surveyed terminal's palette does. A plugin's commands are here, in the palette's Script commands section: every `dropterm.command` a plugin registers is a row ([script commands](script-commands.md)), and a plugin's Panels are here too, under Plugin panels ([panels](plugins.md#panels)). The [research record](research/command-palette.md) carries the survey and that seam's shape.
