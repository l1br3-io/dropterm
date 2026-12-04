---
title: Rich input
sidebar_label: Rich input
hide_title: true
description: "The suggestions over your shell's own line behind `input_mode`."
---
# Rich input

DropTerm can finish your command line the way [Warp](https://docs.warp.dev/terminal/editor) does - the rest of the command as dim ghost text, and a completion menu over the line - behind one setting, without taking the line away from your shell. The default is `native`: the bare shell, every keystroke forwarded verbatim, no ghost, no menu.

This page covers the two modes, where and when the suggestions show, the keys the menu claims, the menu's layout, and the settings. What gets suggested, and from where, is [Autosuggestions'](autosuggestions.md) page.

## The two modes

`input_mode` in [Configuration](configuration.md#auto-complete) (globally, or per profile through the profile field of the same name):

| Mode | Behavior |
|---|---|
| **`native`** (the default) | the bare shell. Every keystroke reaches the PTY verbatim; nothing suggests and nothing is drawn. |
| **`rich`** | your shell's own line with the suggestions over it. Every keystroke still reaches the shell as in `native`, so the shell's editing, history, and key bindings are yours; DropTerm reads the typed text off the screen and draws two overlays after it: the ghost and the completion menu. |

There is one input on screen either way - the shell's, with the shell's caret - and the shell keeps its line discipline, echo, and history. No shell integration is required.

The setup wizard's suggestions page offers to turn `rich` on in one press; the default stays `native` until you answer it ([settings](settings.md)).

## Where and when the overlays show

Both overlays show only in a **live** pane: focused, nothing running in the foreground (vim, ssh, cargo), scrolled to the bottom, and a prompt DropTerm can recognize. A new tab's first prompt, at the top of its still-empty screen, is live. When any of that fails the overlays stand aside and every key is the shell's: a hidden suggestion costs a little richness, a wrongly shown one would type into a program's input. The overlays return on their own when the prompt is live again, and flipping the mode in Settings applies live.

## The keys

With the menu closed, every key is the shell's except the few named here:

| Key | The menu is closed | The menu is showing |
|---|---|---|
| a printable key | the shell's | goes to the shell; the menu stays open and its rows follow the typed text |
| Up / Down | the shell's (its history) | move the highlight, wrapping at both ends |
| Shift+Tab | the shell's | step backwards |
| Tab | types the letters every matching row shares - a single row to its end, with a space - and otherwise is the shell's own Tab | types the letters the rows still share, the list staying over what is left; with nothing left to type, closes the list and is the shell's own Tab |
| Enter | the shell's (runs the line) | completes the highlighted row and closes; on a line that already equals the row, closes and runs |
| Escape | clears the ghost while it shows - it stays cleared until the line changes - and otherwise is the shell's | closes the menu and clears the ghost behind it, the line untouched |
| Ctrl+Space | shows the list when a row has letters to add to the word you typed, otherwise the shell's | closes the list, nothing sent to the shell |
| Right / Alt+Right | accepts the ghost whole / one word while it shows, otherwise the shell's | closes the menu first, then the same |
| any other key | the shell's | closes the menu, then the key's own meaning |

The list opens three ways: as you type (with `input_auto_popup`), by a Tab that types letters, and by Ctrl+Space, which opens it without typing anything and closes it when pressed again; with no row able to add letters it is the shell's own key. Tab never only opens the list and never moves the highlight (the arrow keys do that): it types, or it is the shell's own key. When DropTerm knows the candidates the letters are the ones bash's own Tab would type; when it does not (no exact match, a loose match such as another case, nothing left to add, or matches that share no next letter) the shell completes its own way or lists, and you type on until a row matches. Completions see through `$(...)` substitutions, pipes, and `;` chains - the segment the cursor stands in is what completes.

## The menu's layout

The menu is a panel over the prompt row, never a second input:

| Part | The fact |
|---|---|
| **Rows** | two lines each: the label on top, its description in dim text under it, and the type badge (cmd, flag, folder, file, hist, env, sub) at the panel's right edge. `input_compact_rows` makes a row one line, the description right-aligned before the badge. |
| **Columns** | the row icons share one fixed column, as wide as the widest of them, so the labels start at one edge whatever their icon; the badges end at one edge. A label or description too long for its room is cut with an ellipsis. |
| **The panel** | about 560 px wide at the default font, at the pane's left edge. It sits above the prompt row when it fits there and otherwise below it. It shows at most 8 rows and never grows past about half the pane; the rest scroll under Up and Down. |
| **Sizes** | every size follows the character cell, so zooming the font scales the whole menu with the text. |

## The limits of the screen read

DropTerm reads your line off the screen, which sets these limits:

- Suggestions work only on a prompt row that has not wrapped and whose text starts with the prompt. The honest-silence rules in [Autosuggestions](autosuggestions.md) apply where the shell's prompt cannot be recognized.
- A row completes the typed text only when its label starts with that text, case included. A row matched loosely still lists, but inserts nothing; Enter on it closes the menu.
- DropTerm's view of the line is the shell's echo of it. In the instant between a keystroke and its echo, a menu key can act on the line as it was.
- The prompt is read again whenever a prompt is due: when the shell reports one starting ([shell integration](shell-integration.md), default on) and when an external command finishes. A prompt that changes while nothing runs - `cd` under a prompt that shows the directory, a venv's `activate`, a branch in the prompt - is picked up at its own prompt. Without the marks, only a finishing command re-reads the prompt, so a `cd` on `sh` leaves the suggestions keyed to the old one until the next external command finishes.

## The settings

Settings' Auto complete page carries every key (see [Configuration](configuration.md#auto-complete) for the full table): the mode, the ghost and menu toggles, the auto-popup, and the menu's chrome - row descriptions, type badges, row icons, the argument hint line, each its own key, all default on, with `compact_rows` as the density switch.

That is the whole overlay surface: what the overlays *say* is [Autosuggestions'](autosuggestions.md) page, the prompt marks beneath them are [shell integration](shell-integration.md)'s, and every key behind them is [configuration](configuration.md#auto-complete)'s.

