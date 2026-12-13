---
title: Settings
sidebar_label: Settings window
hide_title: true
description: "The ten pages, the setup wizard, and how the popup behaves."
redirect_from:
  - /settings/
---

# Settings

Every DropTerm setting is editable in Settings, and every edit applies the moment you commit it - there is no Apply button. The one exception is the Profiles page's edit form, a transactional draft with its own Save and Cancel.

Settings is a popup drawn inside the drop-down. It covers the terminal - the tab strip, the pane, the bands - and the terminal keeps its size: nothing moves when it opens, nothing is hidden to make room.

- The summon key and the tray toggle hide or show the whole terminal, whatever is on it.
- A popup returns as it was left: on its page, with its query and an unsaved profile draft intact.
- A popup follows the terminal's [`hide_on_focus_loss`](configuration.md#behavior-toggles) switch and has no rule of its own. Switch off: Settings stays over the terminal when you click another window, until you close it or the terminal hides. Switch on: clicking away hides the terminal with Settings on it, and the next show returns it as left.

## Opening Settings

Five ways in:

- press `Ctrl+Shift+I` while the terminal has keyboard focus,
- pick "Settings…" in the terminal's context menu,
- click the gear button at the right end of the tab strip (it lays whenever the strip stands),
- pick a `Settings: …` row in the command palette (ten, one per page, [command palette](command-palette.md)),
- pick "Settings…" in a band's right-click menu.

Every trigger opens Settings on the requested page (Appearance when none is named). A trigger while it is open switches the page. The terminal stays where it is - nothing is hidden for Settings, nothing is brought back when it closes.

## The header and the layout

- Header across the top of the popup: the title "Settings" at its left, a close button at its right end; the page column and the content under it.
- While Settings reads the lists behind two of its dropdowns - your installed fonts for the font picker, and on Windows your WSL distributions for the shell dropdown - the header shows a spinner reading **Loading…**. Settings opens and takes your input meanwhile; those dropdowns list their rows as soon as the read finishes.
- The terminal never changes size for Settings. When the terminal is shorter than the content, the content scrolls and the header stays where it is.
- Below 752 px of width the page column is gone. The header carries the search box and a dropdown naming the open page. The dropdown lists every page, or under a query only the pages with a match. The content pane fills the rest.

## The sidebar

The page column on the left lists ten pages under three headers, the open page marked:

**Terminal**

- **General** (the General information block - the version line, the **Open config file** button, the **Run setup again** button, the **About** button, and the project link - over the Dropdown section's hide on focus loss, slide animation, and start-at-login switch, and the Advanced section's `respect_panel`, `layer`, `keyboard_mode` rows)
- **Appearance** (the font picker, size, opacity, the dark and light color scheme pickers - [theming](theming.md#color-schemes) - and the Application theme dropdown)
- **Window** (height, width, alignment, edge)
- **Tabs** (the hide button, new-tab placement and directory, close confirmation, session persistence)
- **Side panel** (each side panel's switch and its section list - its own section below)
- **Terminal** (shell, arguments, default directory, scrollback, the scrollbar, bell notifications, inline images, shell integration)
- **Auto complete** (input mode, the ghost, the suggestion menu - [configuration](configuration.md#auto-complete))

**Profiles & keys**

- **Profiles** (the profile manager - its own section below)
- **Keybindings** (the shortcut editor - its own section below)

**Plugins**

- **Plugins** (the plugin manager - its own section below)

Every exposed control appears exactly once across the ten pages. A section page renders each section's title over one bordered group of its rows. Nothing folds away.

Clicking a page swaps the content pane and writes nothing. An in-flight draft elsewhere survives the turn. The one exception is leaving Profiles, which clears its draft and any armed delete.

## Search

- The search box (the magnifier) sits at the top of the page column, or in the header when the terminal is narrow. It narrows the pages and their rows as you type.
- A row matches when every whitespace-separated word of the query appears in its title, its description, or a keyword - every row's config key name is a keyword, so `font_size` and "font size" both find the font-size row, ignoring case.
- The sidebar keeps only the pages with a match, under their surviving headers; the content pane keeps only the matching rows, which stay fully editable - a toggle in a filtered row writes through the same path as any other.
- No match anywhere: a "No matching settings" state naming the query.
- Clearing the query restores every page and lands on the page you picked while searching, or on the page that was open before you typed.
- The query is display-only: searching never writes, and its state drops when Settings closes.

Two pages answer differently:

- The Profiles page matches as a whole, by keyword (profile, shell, command, environment), and always shows whole.
- The Keybindings page answers the query with its own rows - the same filter its own box uses - and hides its own box for the duration, so two search boxes never compete. The box returns when the query clears, with its own text intact.

Escape takes the query as a layer of its own: with a non-empty query it clears and Settings stands. With an empty one it goes on to the next layer (below).

The command palette's `Settings: …` rows are a separate surface and do not answer the search's keywords.

## Keybindings page

At the top, above the in-app groups, the **Global** group holds the summon key's row - "Toggle the overlay" - with the chords that summon DropTerm read-only (`None` while unbound):

- the setup walk for your desktop beneath; on COSMIC an "Open keyboard settings" button that opens the page the walk describes;
- a "Set up the summon key…" button that opens the setup wizard on its summon page, over Settings (below);
- while DropTerm set a key itself, the row also carries **Remove the key DropTerm set**: it deletes exactly the entry DropTerm wrote and touches nothing you bound by hand.

The global key differs from every row below it: on Linux it must fire while the terminal is hidden, so it lives in the desktop's own shortcut config rather than in `custom_key_binds` - this row shows what is bound there and how to bind more, and never captures. On macOS and Windows the summon is DropTerm's own global key: the **Global** group's "Toggle the overlay" row carries a click-to-capture chip, a **Revert** button whenever the chord differs from the platform default, and the live registration status directly beneath (`registered: ...` or `not registered (...): ...`). The start-at-login switch (**Start at login** on macOS, **Start with Windows** on Windows) lives in the General page's Dropdown section - see [keybindings](keybindings.md#the-summon-key).

On first run, with a setup question still owed, the **setup wizard** opens over the terminal on Linux, macOS, and Windows: a popup that covers it whole, with its own header (the title "Set up" and a close button). It asks each question once, a page at a time, with a step indicator above and Back and a forward button below.

- It is drawn inside the terminal's own window, so it can never land behind the terminal; on a terminal shorter than a page needs, the page scrolls between the indicator and the footer.
- A page's own button or the footer's **Skip** settles it for good (persisted as [`onboarding_dismissed`](configuration.md) for the summon page, [`gnome_extension_asked`](configuration.md) for the extension page). A settled page never returns by itself.
- GNOME: a second page, the GNOME Shell extension (experimental) - it appears only when the desktop reports the extension installed and switched off, and **Turn on** or **Skip** settles it.
- **Suggestions**: turns on suggestions as you type ([rich input](rich-input.md)); it is not offered while that mode is already on.
- **Plugins**: introduces plugins ([plugins](plugins.md)) - prints the plugins folder, notes that a plugin runs with full user access, and offers **Read the plugin guide**, which opens the online guide and changes nothing. It has no completing button of its own. The footer's **Skip** (or **Next**) settles it as [`onboarding_plugins_settled`](configuration.md).
- **Start at login** on macOS, **Start with Windows** on Windows: a switch that ships on. **Confirm** writes [`start_at_login`](configuration.md) at once - the login entry follows - and settles the page as [`onboarding_start_at_login_settled`](configuration.md); **Skip** leaves the setting as it is and settles the page. With `start_at_login` already on the page is satisfied, so a first run skips it.
- The summon page is Linux's alone: macOS and Windows register their own summon key, so a first run there walks **Suggestions**, **Plugins**, and the login page, never the summon page - the **Global** capture chip on the Keybindings page is the summon setup there ([keybindings](keybindings.md#the-summon-key)).
- Leaving it, by the header's close button or by Escape, answers nothing; the next cold start offers the same page again.

The summon page's paths:

- **Set up manually** shows the walk and - on COSMIC - an "Open keyboard settings" button plus **Check again**, which re-reads the shortcut store. A found chord replaces the page's content with one line, "DropTerm is summoned with <chord>.", and the Global row's display updates to show it. Finding nothing leaves the page standing with a "No summon key was found yet." line.
- **I've set the key** (every desktop) takes your word that the key is bound, settles the page, and moves on; DropTerm reads nothing.
- **Configure for me**: on COSMIC it appears wherever the shortcut store can carry a write - a store already holding entries, or a fresh session with none yet - and stays away on other desktops and wherever the store cannot be read, never as a dead control.
- **Use F12** assigns Yakuake's default in one press.
- **Choose another key…** arms a capture, and the next chord takes the same path - a bare modifier press keeps the capture armed, Escape cancels.
- A chord another entry already holds is refused with that entry's name, and nothing is written. The system defaults' own chords are refused the same way. A chord you `Disable`d in COSMIC Settings is taken over.
- A commit writes exactly one entry into COSMIC's custom shortcuts - it appears in COSMIC Settings → Keyboard → Custom Shortcuts listed as "DropTerm" and running your installed `dropterm` - refreshes the Global row's display, and lands on that same line with the chord. Nothing writes except on one of the seat's button presses.

The footer follows the origin:

- On first run it offers **Skip** and no Close.
- From Settings (**Run setup again**, below) the pages come with **Back**, **Next**, and **Close**, every askable page, asked or not, the login page's switch starting at the setting's current state.
- **Set up the summon key…** (the Global group, above) opens the summon page alone with **Close** only.
- Both Settings openers show the wizard over Settings; leaving it there, by **Close** or the header's close button, leaves the page unanswered and returns you to Settings as you left it.
- A warm launch (a D-Bus forward, a toggle summon) never opens the wizard.

The General page opens on the **General information** block, above the Dropdown and Advanced sections. The block's rows, top to bottom:

- the version line,
- **Open config file** - opens `config.ron`, this build's own store ([configuration](configuration.md)), in the system's default viewer,
- **First-run setup**, whose **Run setup again** button opens the wizard from its first page with every question it can ask, settled or not (on Linux, macOS, and Windows); an answer there settles the page like a first-run answer,
- **About DropTerm**, whose **Open** button brings up the About card - the version, the description, the support link, the config path, and the license - over Settings,
- **Project**, a link to the repository at `github.com/l1br3-io/dropterm`.

The Dropdown section sits beneath the block, followed by the Advanced section (Linux only).

The editor is a search box on top, then every bindable action grouped (Clipboard, Tabs, Zoom, Other). Each row shows its effective binding: the custom chord if one is set, otherwise every default chord joined (`Ctrl + + / Ctrl + = / Ctrl + Shift + + / Ctrl + Shift + =` for zoom-in), or `None` for actions that ship unbound or are cleared. The full default table lives in [keybindings](keybindings.md).

Rebinding is two presses: press the row's binding to arm the capture, then press the chord. While armed, the capture owns every key press inside Settings - nothing reaches the terminal. Escape or the hint's Cancel ends it without changes. Capturing a chord another action already holds shows an inline error naming the holder and writes nothing.

Rules:

- One binding per action: a new chord replaces the action's previous bindings entirely. The row's undo affordance reverts to the defaults.
- **Clear** removes the binding: the row reads `None`, no chord fires the action, and the chord is free for another row. **Revert** restores the defaults. A cleared action keeps its command-palette row and the context-menu rows it had.
- A committed rebind applies to the very next key press and persists across restarts.
- Editing the config file by hand while the app runs has the same effect - the file is watched, and a save reaches the open tabs within a fraction of a second. Entries with unknown ids are skipped with a warning, never fatal; an entry with an empty key clears the action.
- The on-disk shape is documented in [configuration](configuration.md#keybindings).

The numbered activation rows are one per digit, 1 through 9, with 0 as "Activate last tab". The per-profile new-tab actions are deliberately not keybindable.

## Profiles page

The page holds the profile list, the edit form, and the default-profile picker.

- The list shows one row per profile in config order - the same order the tab bar `+`'s dropdown and the context menu's submenu use.
- Each row is a thumbnail of the tab it opens: a scheme swatch chip (the profile's palette miniaturized; a hollow frame when it follows the global look), the name above the command as a dimmed `$` prompt line, and a `default` tag when the picker names this row.
- The row's actions are tooltip'd icon buttons - edit pencil, clone, delete, move up/down; clicking the identity column selects it.

**Delete is two-step inline, never a dialog.** A trash press arms that row - the trash becomes a Confirm / Keep pair right on the row. Only one row is ever armed. Confirming deletes immediately and, if the deleted profile was the default, clears the default in the same interaction.

**While a form draft is open, the list is locked** - every row button, the add button, and selection itself render disabled until Save or Cancel. The default-profile picker stays live, and an armed delete waits out the draft.

### The edit form

The form is the one buffered island in Settings: nothing writes until Save - the footer's button or an Enter in any input. Its fields:

| Field | Rules |
|---|---|
| Name, Command | Text, required. The name must be non-blank and not another profile's. |
| Working directory | Text, optional; never existence-checked. |
| Color scheme | The same swatch picker as the Appearance page, with a leading **Inherit** row showing the global scheme resolved for the current mode. |
| Font size, Scrollback | Text; empty means inherit the global value - the placeholder names it (`inherits 14`). |
| Environment variables | One key/value pair per entry, with add and per-row remove. |

Save validates the whole draft at once and writes exactly once when every field passes: the command must parse to a program, the scheme (if set) must be a built-in, the font size must sit in the 6-32 band, the scrollback must be a number (clamping like the global input), and every env key must be non-empty and free of `=`. A failed Save writes nothing and shows every offending field's inline error at once. Typing in a field clears only its error. An unchanged Edit draft's Save closes the form without writing. A valid Save closes on the row it wrote.

- The scheme recolors the profile's running tabs live, and the tab bar and panels with them while one of those tabs is active; command, cwd, font size, scrollback, and env apply to the profile's next spawn - a running tab is never re-launched.
- Add and Clone open the same form; Clone seeds a copy under a unique `name (copy)` name.
- A draft is page-local: leaving the page - or closing Settings - clears it and any armed delete, so a reopened Profiles page starts from the config.
- Cancel and Escape both drop the draft with no write; Settings stays open beneath Escape.

## Plugins page

The page is the plugin manager. Every plugin's [manifest](plugins.md#the-manifest) speaks here without its script running: the declared [settings rows](plugins.md#settings-rows), grouped by plugin, each with the editor its type calls for. A row's edit writes the store at once and reaches the plugin on its next dispatch.

The page opens with a **Plugins folder** card showing the path under [the default config directory](configuration.md#the-default-config-directory) and an **Open plugins folder** button. The button is always shown whether or not any plugin declares settings, profiles, or permissions: it creates the `plugins/` folder when it does not exist yet and opens it in the system's file manager, on every platform. With nothing declared at all, the empty state sits directly beneath the card.

- A plugin that [declares a permission](plugins.md#permissions) says so on its card: `clipboard-watch` shows **Can watch the clipboard** under the plugin's name.
- A plugin that declares only a permission still gets a card, with no rows box.
- There is no switch for it: your say is the plugin's presence, or the permission's in its `plugin.json`.

### Offered profiles

A plugin that [declares profiles](plugins.md#profiles) shows an **Offered profiles** block under its rows - one card per offer: the profile's name, the full command line in the terminal's font, the working directory when declared, each environment pair. Everything it would set is on the card - nothing runs until you add it, and one sentence above the first offer on the page says so.

The page reads the card's state from your profiles each time it draws:

| Your profiles | The card shows |
|---|---|
| none carries the name | **Add to profiles** |
| one carries the name and equals the declaration | **Added** |
| one carries the name and differs from the declaration | **Update**, with the hint `replaces your '<name>'` |
| the profile form would reject the declaration | the form's reason, and no button - a scheme it does not know, a font size outside 6-32, an env key holding `=` |

- **Add to profiles** and **Update** write through the same path as the [Profiles form's](#the-edit-form) Save - one whole-list write, no dialog. The page refreshes when the config echo lands.
- An added profile is an ordinary profile from that moment: it lists in the `+` folder, Switch Profile, and the palette; it is editable on the [Profiles page](#profiles-page); it outlives the plugin.
- **Update** replaces the profile of that name with what the plugin declares now, on the click only.
- Nothing records where a profile came from: rename one you want to keep before accepting an update over it.
- A plugin with offers and no settings rows still gets a card.

## Side panel page

The page is your say over the side panel: the rail that stands at the drawer's right edge and shows [panel views and output channels](plugins.md#panel-views). It holds the right rail's switch and list, and below them the left side panel's own pair.

- **Show the side panel** stands or removes the rail. The rail is off until you switch it on; nothing appears uninvited.
- **Sections** lists the rail's sections in the order the rail shows them, across every plugin. Each row is the section's title over its address (a panel view's view id, an output channel's `plugin-id/name`), with a toggle and **Up** and **Down**.
- One rule: the rail shows exactly the ticked rows, top to bottom.
- An unticked section is hidden from the rail, keeps its seat and its content, and stays on the page as an unticked row marked *hidden*; tick it again and it returns to the rail, at the end of the list.
- **Up** and **Down** move a ticked row one slot; they are disabled on an unticked row and at the two ends, where a press would change nothing.
- A listed id nothing stands behind - a plugin not installed, or a lazy one not loaded yet - is a ticked row marked *not loaded*. Untick it to drop the entry from the list.
- With no section standing, the page says so and lists nothing.
- The list is written whole, as [`panel_rail_sections`](configuration.md#panel-rail). Nothing is written before the first press. That press writes every standing section with its one change.
- A press lands on the running config at once, so two quick presses cannot leave the page behind the file. The rail itself is seen when Settings closes, since it sits under the popup while that is open.
- The same switch is a palette row, **Toggle the side panel**, shipped without a chord and bindable on the [Keybindings page](#keybindings-page) or in `keybinds.ron` under `toggle_panel_rail`.
- Both keys are yours alone: no script writes either one.

Below the right's, the page carries the left side panel's own pair, the same two cards one rail over:

- **Show the left side panel** stands or removes the rail at the drawer's left edge, where a plugin's view is seated by its author's `container = 'left-rail'` ([panel views](plugins.md#panel-views)).
- Its **Sections** list holds that rail's views alone - no output channel stands on the left - with the same one rule, the same *hidden* and *not loaded* marks, and **Up** and **Down** as the right's.
- The list is written whole, as [`left_rail_sections`](configuration.md#the-left-rail), and a press lands on the running config at once, like a press on the right's.
- The same switch is a palette row, **Toggle the left side panel**, shipped without a chord and bindable on the [Keybindings page](#keybindings-page) or in `keybinds.ron` under `toggle_left_rail`.
- Both rails may stand at once, the column between them; both keys are yours alone, as the right's are.

## While Settings is open

- The terminal takes no input while Settings covers it: typing goes to the popup's own inputs and nowhere else, and nothing a mouse does over the popup reaches the terminal, the bands, or their menus beneath it.
- Escape peels one layer at a time. An open picker popover (scheme or font) closes first. Then an armed keybind capture cancels. Then an open profile draft or an armed profile delete cancels. Then a non-empty search clears (Settings standing, [search](#search)). Only with none of these left does Escape close Settings.
- The header's close button closes it too, as does the chord (`Ctrl+Shift+I`) pressed inside it.
- A close - the button, Escape, the chord - drops the drafts and per-open page state (the reopen-fresh rule, the search state with them) and returns the keyboard to the terminal, so typing lands at the prompt with no click.
- While Settings shows, the command palette, the images panel, and a band's menu do not open; opening Settings closes the palette.
- A tab's close confirmation still draws above Settings, as it draws above every overlay.

## When each edit takes effect

Each control carries a short description of what it does; when its edit takes effect is what this table records. With Settings covering the terminal, "live" means it applies to the running tabs at once - the effect is seen when Settings closes:

| Field | Applies |
|---|---|
| `height_percent`, `width_percent`, `h_align`, `edge` | live - reshapes the surface in place, seen when Settings closes (deferred mid-drag and mid-slide) |
| `panel_rail_enabled` | live - the rail stands or leaves on the next frame; a press in Settings or the palette lands at once |
| `panel_rail_sections` | live - the rail lays its sections in the new order on the next frame; a press in Settings lands at once |
| `left_rail_enabled` | live - the left rail stands or leaves on the next frame; a press in Settings or the palette lands at once |
| `left_rail_sections` | live - the left rail lays its views in the new order on the next frame; a press in Settings lands at once |
| `hide_button_enabled` | live - the hide button leaves or returns on the tab strip's next frame |
| `scrollbar_visible` | live - the strip stands or leaves on the next tick's pass, the grid reflowing to the new width |
| `font_name`, `font_size`, `opacity`, `color_scheme_dark`, `color_scheme_light`, `theme_preference` | live, applied to the running tabs at once. `font_size` and the scheme pair apply to every tab whose profile does not override that field |
| `respect_panel` | live - a shown drop-down re-places itself in place (one recreate with the shape standing, the anchor-edit path); a hidden one picks the value up at its next show. In window mode the switch is disabled and pinned on: the setting has no effect there ([known issues](known-issues.md)). On Windows the switch is disabled and pinned on: the setting has no effect - the taskbar is always kept clear |
| `layer`, `keyboard_mode` | next show - a shown surface is never recreated for these |
| `custom_key_binds` | instant - the very next key press uses the new chord |
| `hotkey` | live - capturing or reverting the **Global** summon chip on Keybindings re-registers the chord at once, no restart, and the registration status beneath the row follows the same save. On Linux the key parses and is inert (the compositor's external binding stays the summon path) |
| `start_at_login` | live - the login entry follows at once: on writes it, off removes it, and removing an absent entry succeeds (Windows's Run key, macOS's LaunchAgents plist); on Linux the key loads and does nothing |
| `shell`, `args`, `scrollback_lines`, `new_tab_cwd`, `default_cwd` | new tabs only |
| `shell_integration` | next spawn - the key reads once per spawn, a flip governing the shells spawned after it (a running shell keeps the integration it was spawned with) |
| `profiles` (color_scheme, font_size) | live - an edit recolors or re-sizes the profile's running tabs without a respawn, and the tab bar and panels recolor with the scheme of an active profile tab |
| `profiles` (command, cwd, env, scrollback_lines), `default_profile` | next spawn - a running tab is never re-launched |
| `hide_on_focus_loss` | live - a shown drop-down's keyboard hold re-resolves in place (the stay-open flip downgrades an exclusive grab to shared before the next focus loss); a hidden one resolves at its next show. The hide gate itself reads the flip at the next focus loss |
| `session_persistence_enabled`, `slide_animation_enabled`, `bell_notification_enabled`, `new_tab_after_current` | next trigger - the session toggle at the next save/restore, the slide toggle at the next transition, the bell toggle at the next bell, placement at the next new tab |
| `close_confirmation_enabled` | next close - the key is read at request time |
| `input_ghost` | live - a showing ghost disappears on the echo; re-enabling suggests again at the next typed prefix (the menu untouched) |
| `input_menu` | live - a showing menu closes the moment the switch lands; re-enabling re-arms Tab and the auto-pop at the next typed prefix |
| `input_auto_popup` | live - the next typed prefix pops (or declines) the menu on its own; off leaves the list to Tab and Ctrl+Space |
| `input_mode`, `input_descriptions`, `input_badges`, `input_icons`, `input_argument_hint`, `input_compact_rows` | live - the next frame repaints the menu and its chrome in place (a mode flip stands the overlays down to the bare shell, or brings them back over the prompt row) |
| `autosuggestions_paths_enabled`, `autosuggestions_commands_enabled`, `autosuggestions_history_context` | live - the next typed prefix answers under the new providers |
| `autosuggestions_delay_ms` | live - the delay resolves at every update: a lowered value can reveal a waiting suggestion, a raised one re-arms the wait |
| `autosuggestions_completions_extended` | live - the table reloads on the echo: off answers the embedded floor alone (the installed file's commands stop completing), on adds the tier beside it again (a re-toggle reuses the already-parsed file; a system data file does not change under a running app) |
| `images_enabled` | live - off makes the next OSC 1337 sequence inert (nothing decodes or places, no error; already-placed images keep rendering), on renders from the next sequence ([images](images.md)) |

These toggles (the Tabs page and the General page's Dropdown section) default to `true` - with one exception, the slide animation, which ships off:

- `session_persistence_enabled` is symmetric: `false` stops session saves *and* skips launch restore. The existing saved session is never deleted or rewritten by disabling.
- `slide_animation_enabled` ships `false`: show/hide is instant unless you opt into the 150 ms slide with `true`.
- `new_tab_after_current`: `false` appends new tabs at the end of the list (Guake's default ordering) instead of directly after the active tab. `Ctrl+Shift+T`, `Ctrl+Shift+H`, the tab bar's `+`, and the remote `new-tab` follow it; duplicates always land after the active tab, and session restore keeps the saved order.
- `close_confirmation_enabled`: `false` restores instant, unconfirmed closes ([configuration](configuration.md#close-confirmation)).
- `hide_button_enabled`: the strip's hide button ships shown; `false` removes it, live ([configuration](configuration.md#behavior-toggles)).

## Input ranges and limitations

Controls constrain input to the same ranges as the config - `height_percent` 10-100, `width_percent` 30-100, `opacity` 0-100, `scrollback_lines` non-negative, `autosuggestions_delay_ms` a plain 0-65535 milliseconds. An out-of-band entry rejects rather than clamps, and the write path never persists an out-of-range value. One known limitation: the `args` input splits on whitespace with no quoting support - arguments containing spaces stay config-file-only.
