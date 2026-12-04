---
title: Settings
sidebar_label: Settings window
hide_title: true
description: "The eleven pages, the setup wizard, and how the popup behaves."
---
# Settings

Every setting editable here; every edit applies at commit - no Apply button. One exception: the Profiles edit form, a buffered draft with Save and Cancel. Settings is a popup inside the drop-down covering tab strip, pane, bands; the terminal keeps its size. Edits reach the running tabs at once, seen when Settings closes. The summon key and tray toggle hide or show the whole terminal, whatever is on it. A popup returns as left - page, query, draft - and follows the terminal's [`hide_on_focus_loss`](configuration.md#behavior-toggles) switch, no rule of its own: off, it stays over the terminal when another window is clicked; on, a click away hides the terminal with it.

## Opening Settings

`Ctrl+Shift+I` with keyboard focus; "Settings…" in the terminal's context menu; the gear at the strip's right end (lays whenever the strip stands); a `Settings: …` palette row (eleven, one per page, [command palette](command-palette.md)); "Settings…" in a band's right-click menu. A trigger opens the named page (Appearance default); while open, it switches pages. The terminal stays put.

## The header and the layout

Header: title left, close button right. Short terminal: content scrolls, header stays. Below 752 px the page column goes; the header carries search and a page dropdown - every page, or matches only.

## The sidebar

Eleven pages under three headers, open page marked:

| Header | Pages |
|---|---|
| **Terminal** | Appearance (font, size, opacity, schemes, Application theme), Window (height, width, alignment, edge), Tabs (hide button, new-tab placement/directory, close confirmation, sessions), Side panel ([below](#side-panel-page)), Dropdown (hide on focus loss, slide), Terminal (shell, args, default directory, scrollback, bell, images, shell integration), Auto complete (input mode, ghost, menu, chrome toggles, provider knobs), Advanced (`respect_panel`, `layer`, `keyboard_mode`, **Run setup again**). |
| **Profiles & keys** | Profiles ([below](#profiles-page)), Keybindings ([below](#keybindings-page)). |
| **Plugins** | Plugins ([below](#plugins-page)). |

Keys behind every card: [configuration](configuration.md); schemes: [theming](theming.md#color-schemes). Every control appears exactly once; a section page is one bordered group; nothing folds away. Clicking a page swaps the pane, writes nothing; a draft elsewhere survives the turn. Leaving Profiles clears its draft and armed delete.

## Search

The box (magnifier) tops the page column, or the header on a narrow terminal. It narrows pages and rows as you type. A row matches when every query word is in its title, description, or a keyword - every row's config key name is one, so `font_size` and "font size" both find it - ignoring case. Sidebar keeps matching pages; pane keeps matching rows, editable - a filtered toggle writes normally. No match: "No matching settings", naming the query. Clearing restores every page; lands on the page picked while searching, else the prior one. Display-only - never writes; the state drops when Settings closes. Two pages differ: Profiles matches whole, by keyword (profile, shell, command, environment), always whole; Keybindings answers with its own rows - its own filter - hiding its box while the query stands; it returns when the query clears, text intact. Escape peels the query as a layer: non-empty clears it; empty moves to the next layer (below). The palette's `Settings: …` rows ignore these keywords.

## Keybindings page

Above the in-app groups, the **Global** group: the summon key's row ("Toggle the overlay"), chords currently summoning read-only (`None` unbound), the setup walk beneath, on COSMIC "Open keyboard settings" for the page the walk describes. When DropTerm set a key itself: **Remove the key DropTerm set** - deletes exactly DropTerm's entry, nothing hand-bound. The global key differs from every row below: it must fire while the terminal is hidden, so it lives in the desktop's shortcut config, not `custom_key_binds` - the row shows what is bound there and how to bind more; never captures. (macOS/Windows: DropTerm's own key - **Summon hotkey**, **Start with Windows** in the Drop-down card - [keybindings](keybindings.md#the-summon-key).)

**The setup wizard**: first run with a question owed - a popup over the terminal ("Set up", close button), each question once, a page at a time, step indicator above, Back/forward below, drawn inside the terminal's window (never behind it), scrolling when short. A page's button or **Skip** settles it for good; settled pages never return alone. Close or Escape answers nothing - the next cold start offers the same page. Linux today; Windows' first run asks nothing.

| Page | Asks | Settled as |
|---|---|---|
| Summon | the walk; **Set up manually**, **I've set the key**, **Configure for me** (below); "Don't ask again" gone - any answer settles | [`onboarding_dismissed`](configuration.md) |
| GNOME Shell extension (experimental) | only when reported installed and off; **Turn on**/**Skip** | [`gnome_extension_asked`](configuration.md) |
| Suggestions | rich input in one press; skipped while on; default stays `native` ([rich input](rich-input.md)) | - |
| Plugins | prints the folder, notes full user access, **Read the plugin guide** (online, no change); **Skip**/**Next** settles ([plugins](plugins.md)) | [`onboarding_plugins_settled`](configuration.md) |

| Summon page paths | |
|---|---|
| **Set up manually** | the walk; COSMIC adds "Open keyboard settings" + **Check again** (re-reads the store): found → "DropTerm is summoned with <chord>.", Global row updated; not found → "No summon key was found yet." |
| **I've set the key** | your word the key is bound; settles, moves on - DropTerm reads nothing |
| **Configure for me** | the writer's seat: COSMIC only, where the store can carry a write; absent elsewhere, never a dead control. **Use F12** = Yakuake's default, one press; **Choose another key…** arms a capture - next chord takes the path, bare modifier keeps armed, Escape cancels. A held chord refused, named, nothing written; system defaults refused the same; a `Disable`d chord taken over. A commit writes one COSMIC custom-shortcuts entry - "DropTerm", your installed `dropterm` - refreshes the Global row, lands on the found line. Writes only on button presses. |

Footer follows origin: first run, **Skip**, no Close; from Settings, **Back**/**Next**/**Close** over every askable page; **Set up the summon key…** = summon page alone, **Close** only. Both openers show the wizard over Settings; leaving it leaves the page unanswered. A warm launch never opens it. Advanced's **Setup** card: **Run setup again** - first page, every askable question; an answer settles like a first-run one.

The editor: search box, then every bindable action grouped (Clipboard, Tabs, Zoom, Other). Each row shows its effective binding - custom, else defaults joined (`Ctrl + + / Ctrl + = / Ctrl + Shift + + / Ctrl + Shift + =` zoom-in), else `None`; full default table: [keybindings](keybindings.md). Rebind: arm the row, press the chord - armed, the capture owns every key press inside Settings; Escape/Cancel ends without changes; a held chord errors inline, naming the holder, writing nothing.

| Editor rules | |
|---|---|
| one binding per action | a new chord replaces the action's bindings; undo reverts to defaults |
| apply | the next key press; persists across restarts |
| hand edits | the file is watched - same effect; unknown ids, bad keys: warning, never fatal |
| on disk | [configuration](configuration.md#keybindings) |
| numbered activation | 1-8, 9 = "Activate last tab"; per-profile new-tab actions not keybindable |

## Profiles page

The list, the edit form, the default-profile picker. List: one row per profile, config order - the `+` dropdown's and context submenu's order. Each row a thumbnail of its tab: scheme swatch chip (palette miniaturized; hollow when global-following), name over command as a dimmed `$` line, `default` tag when picked. Tooltip'd icon buttons - edit, clone, delete, move; clicking the identity selects.

| List rules | |
|---|---|
| delete | two-step inline, no dialog: trash arms the row (becomes Confirm / Keep); one armed at a time; confirm deletes at once, clearing the default if it was one |
| draft open | the list locks until Save or Cancel; the default picker stays live; an armed delete waits |
| draft lifetime | page-local: leaving or closing clears it and any armed delete; Cancel/Escape drop it, no write, Settings stays beneath Escape |

### The edit form

The one buffered island: nothing writes until Save - the footer's button or Enter in any input.

| Field | Rules |
|---|---|
| Name, Command | Text, required; name non-blank, unique. |
| Working directory | Text, optional; never existence-checked. |
| Color scheme | Appearance swatch picker, leading **Inherit** = global scheme resolved now. |
| Font size, Scrollback | Text; empty inherits (`inherits 14`). |
| Environment variables | key/value pairs, add, per-row remove. |

Save validates the whole draft, writes once when every field passes: command parses to a program; scheme a built-in; font size 6-32; scrollback a number (clamps like the global input); env keys non-empty, no `=`. Failed: writes nothing, every offending field errors at once; typing clears its own. Unchanged draft: Save closes without writing; valid: closes on the row. The scheme recolors running tabs live; command, cwd, font size, scrollback, env apply next spawn. Add/Clone share the form, Clone seeding `name (copy)`.

## Plugins page

The plugin manager: every plugin's [manifest](plugins.md#the-manifest) speaks here without its script running - declared [settings rows](plugins.md#settings-rows) grouped by plugin, each with its type's editor; an edit writes the store at once, next dispatch. Nothing declared: the page says so and offers **Open plugins folder** - creates `plugins/` under [the default config directory](configuration.md#the-default-config-directory) when absent, opens it everywhere. A [permission](plugins.md#permissions) shows on the card (`clipboard-watch` → **Can watch the clipboard**); permission-only plugins still get a card, no rows box; no switch - your say is the plugin's presence, or the permission in its `plugin.json`. [Declared profiles](plugins.md#profiles) show an **Offered profiles** block - one card per offer: name, full command line, the working directory when declared, env pairs, the state (**Add to profiles**, **Added**, **Update**, or the form's reason, no button) - nothing runs until added. States and write rules: [the offered profiles](plugin-manifest.md#profiles); the write goes through the [form's](#the-edit-form) Save path.

## Side panel page

Your say over the side panel - the right-edge rail showing [panel views and output channels](plugins.md#panel-views) - right rail's switch and list, left pair below. **Show the side panel** stands/removes the rail: off until switched, nothing uninvited. **Sections** lists the rail's sections in rail order - title over address (a view's id, a channel's `plugin-id/name`), a toggle, **Up**, **Down**. One rule: the rail shows exactly the ticked rows, top to bottom. Unticked: hidden, seat and content kept, marked *hidden*; re-ticked, returns at the end. **Up**/**Down** move a ticked row one slot; disabled unticked, at the ends. A listed id nothing stands behind (absent plugin, lazy unloaded): ticked, marked *not loaded*; untick drops it. None standing: said so, nothing listed.

The list writes whole ([`panel_rail_sections`](configuration.md#panel-rail)); nothing before the first press, which writes every standing section with its one change. A press lands on the running config at once - quick presses cannot leave the page behind; the rail is seen when Settings closes. The switch is also palette row **Toggle the side panel**, unbound, bindable on the [Keybindings page](#keybindings-page) or `toggle_panel_rail` in `keybinds.ron`; yours alone. Below: the left panel's pair, same cards one rail over - left views alone (`container = 'left-rail'` seats them; no channel stands left), written whole as [`left_rail_sections`](configuration.md#the-left-rail), palette row **Toggle the left side panel** under `toggle_left_rail`. Both rails may stand; both keys yours alone.

## While Settings is open

The terminal takes no input: typing goes to the popup's inputs; mouse actions over it reach nothing beneath. Escape peels layers: picker popover, armed capture, draft or armed delete, non-empty search ([search](#search)) - none left, Settings closes. The header's close button and `Ctrl+Shift+I` inside close it too. Any close drops drafts and per-open state (reopen-fresh, search state), returning the keyboard - typing lands at the prompt, no click. While open: the palette, images panel, band menus do not open; opening Settings closes the palette. A tab's close confirmation still draws above, as above every overlay.

## When each edit takes effect

Each control states beside itself when its edit applies; under the popup, "live" = the running tabs at once. The per-key timing table lives on [configuration](configuration.md).
