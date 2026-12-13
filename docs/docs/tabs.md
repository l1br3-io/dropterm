---
title: The tab strip
sidebar_label: Tab strip
hide_title: true
description: "The drop-down's tab bar: open, switch, rename, pin, reorder, and close tabs, and the bar's own menu."
---
# The tab strip

The tab strip is the drop-down's tab bar. It stands at the top edge of the drop-down, whether the drop-down hangs from the top of your screen (the default) or rises from the bottom: one row per open terminal, a `+` for new tabs, the hide button - the arrow that puts the terminal away (`Ctrl+Shift+Q`) - and the Settings gear. Hide the whole strip with `Ctrl+Shift+J`, and bring it back the same way.

## Read a tab

A row shows, left to right:

- **Marks ahead of the title** - `📌` the tab is pinned. `•` the tab picked up activity while in the background. `🔔` it rang the bell. Both marks clear the moment you open the tab.
- **The title** - `Terminal 1` until something names it: the shell's own title report, or a plugin deriving titles ([tab titles](tab-titles.md)). Your own rename outranks both.
- **A plugin badge** - a row a plugin adds after the title, or in place of it ([bands](bands.md)).
- **`×`** - closes that tab.

## Open a tab

- `Ctrl+Shift+T` opens a plain tab. `Ctrl+Shift+H` opens one at your home directory. `Ctrl+Shift+D` duplicates the active tab.
- The `+` opens a plain tab. Right-press it for the profile menu, one row per profile. With no profiles in your config it stays a plain button ([profiles](configuration.md#profiles)).
- New tabs land directly after the active one (`new_tab_after_current`), and start in the active tab's directory unless `new_tab_cwd` says otherwise ([configuration](configuration.md#shell-and-directories)).
- From a script, run `dropterm new-tab` with `--cwd`, `--cmd`, or `--profile` ([CLI reference](cli.md)).

## Move between tabs

- Click a row.
- `Ctrl+Tab` or `Ctrl+PageDown` steps to the next tab; `Ctrl+Shift+Tab` or `Ctrl+PageUp` to the previous one. Both wrap at the ends.
- `Ctrl+Shift+1` through `Ctrl+Shift+8` jump straight to the first eight tabs. `Ctrl+Shift+9` jumps to the last one, whatever its count.
- The [command palette](command-palette.md) carries a **Go to tab: <title>** row per tab, and a **Switch to profile** row per profile.

The full table of chords is in [keybindings](keybindings.md).

## Rename, pin, reorder

Right-click a row for the tab menu: **New Tab**, **Rename Tab**, **Duplicate Tab**, **Pin Tab**, a **Switch Profile** list when profiles exist, **Move Tab Left** and **Move Tab Right**, and the close rows. From the keyboard:

- **Rename** - `Ctrl+Shift+R`, or double-click the row, type, and press `Enter`. An empty name drops the rename and the derived title returns.
- **Pin** - a pinned tab keeps its spot: it never closes, and it neither drags nor moves. **Unpin Tab** puts it back in play.
- **Reorder** - drag a row and the others make room: the rows you pass slide aside and the slot under the pointer opens, with a copy of the dragged row following the pointer. Release to drop it there; release away from the strip to put it back. `Ctrl+Shift+PageUp` and `Ctrl+Shift+PageDown` move it one place.

## Close tabs

- Click the row's `×`, middle-click anywhere on the row, or press `Ctrl+Shift+W`.
- The row's menu adds **Close Other Tabs** and **Close Tabs to the Right** - that one hides on the rightmost tab.
- The guardrail: with `close_confirmation_enabled` on (the default), a tab whose terminal runs a foreground process asks before it closes. A shell at a prompt closes without a question. `close_confirmation_enabled: false` restores instant closes ([configuration](configuration.md#close-confirmation)).

## Many tabs

- Every row keeps the width its title asks for. A title too long for the row ends in `…`, and the strip scrolls instead of squeezing - a wheel or trackpad swipe over the rows, with `+` and the gear fixed at the right corner. The tab you land on scrolls into view on its own.
- Wrapping a title onto two lines, or filling a tab with rows of your own, is a plugin's move: `dropterm.tab_rows` ([filling a tab](bands.md#filling-a-tab-droptermtab_rows)).

## The bar itself

- Right-click the strip - on the band, not a row: **Move to top**, **Move to bottom**, **Hide**, then **New Tab**, **Pasted Images…**, **Settings…**.
- Drag the strip's handle (its inner edge) taller or shorter. It clamps at a floor and at half the column.
- Your choices - edge, height, hidden - are remembered across restarts in `panels.ron` in the state directory. No config key governs a band ([configuration](configuration.md#bands)).
- Hid the strip by accident? `Ctrl+Shift+J` shows it again, and so does **Toggle the tab bar** in the palette. The terminal's right-click menu carries it under **More** ([common tasks](howto.md)).

## What a restart brings back

Sessions save your tabs: their order, titles, renames, directories, profiles, pin state, and which one was active - reboots included. What a plugin drew onto a tab is not saved. It re-answers at launch ([sessions](sessions.md)).
