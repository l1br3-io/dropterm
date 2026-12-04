---
title: Keybindings
sidebar_label: Keybindings
hide_title: true
description: "Every default chord and how to rebind."
redirect_from:
  - /keybindings/
---

# Keybindings

Every app-level shortcut and its default chords, in the same groups Settings' editor uses; each row names the action's config id (the `custom_key_binds` vocabulary).

## The defaults

| Action | Default chords | Action id |
|---|---|---|
| Select all | `Ctrl+Shift+A` | `select_all` |
| Copy | `Ctrl+Shift+C` | `copy` |
| Copy (primary selection) | *None* - ships unbound | `copy_primary` |
| Paste | `Ctrl+Shift+V` | `paste` |
| Paste primary selection | `Shift+Insert` | `paste_primary` |
| New tab | `Ctrl+Shift+T` | `new_tab` |
| New tab (home directory) | `Ctrl+Shift+H` | `new_tab_home` |
| Duplicate tab | `Ctrl+Shift+D` | `duplicate_tab` |
| Close tab | `Ctrl+Shift+W` | `close_tab` |
| Rename tab | `Ctrl+Shift+R` | `rename_tab` |
| Next tab | `Ctrl+PageDown` / `Ctrl+Tab` | `next_tab` |
| Previous tab | `Ctrl+PageUp` / `Ctrl+Shift+Tab` | `prev_tab` |
| Move tab left | `Ctrl+Shift+PageUp` | `move_tab_left` |
| Move tab right | `Ctrl+Shift+PageDown` | `move_tab_right` |
| Activate tab 1-9 | `Ctrl+Shift+1` … `Ctrl+Shift+9` | `activate_tab_1` … `activate_tab_9` |
| Activate last tab | `Ctrl+Shift+0` | `activate_last_tab` |
| Zoom in | `Ctrl+=` / `Ctrl++` / `Ctrl+Shift+=` / `Ctrl+Shift++` | `zoom_in` |
| Zoom out | `Ctrl+-` / `Ctrl+Shift+-` | `zoom_out` |
| Zoom reset | `Ctrl+0` | `zoom_reset` |
| Clear scrollback | `Ctrl+Shift+K` | `clear_scrollback` |
| Scroll to bottom | `Ctrl+Shift+End` | `scroll_to_bottom` |
| Hide the overlay | `Ctrl+Shift+Q` | `hide` |
| Open settings | `Ctrl+Shift+I` | `settings` |
| Open the command palette | `Ctrl+Shift+P` | `command_palette` |
| Toggle the images panel | `Ctrl+Shift+O` | `images_panel` |
| Toggle the chips band | `Ctrl+Shift+B` | `toggle_status_bar` |
| Toggle the tab bar | `Ctrl+Shift+J` | `toggle_tab_strip` |
| Toggle the side panel | *None* - ships unbound | `toggle_panel_rail` |
| Toggle the left side panel | *None* - ships unbound | `toggle_left_rail` |
| Quit DropTerm | *None* - ships unbound | `quit` |

Every default binds `Ctrl+Shift+<key>` on Linux (`Cmd+Shift+<key>` on macOS). The only exceptions are the three sanctioned families: the zoom cluster (`Ctrl+=`/`Ctrl++`/`Ctrl+-`/`Ctrl+0`, or `Cmd+` on macOS), tab cycling (`Ctrl+Tab`, `Ctrl+PageUp`/`Ctrl+PageDown`, or `Cmd+` on macOS), and `Shift+Insert` for primary paste. New defaults follow this standard; a bare `Ctrl+<letter>` is always the shell's byte, never the app's. `Ctrl+Space` is the shell's too - the NUL byte (readline's set-mark) - with one exception, a rule of `rich` mode and not a binding: at a live prompt `rich` mode takes plain `Ctrl+Space` to show or hide the completion list when a row has letters to add, as it takes Tab and Right when they have something to type ([the menu](autosuggestions.md#the-menu)).

- The numbered activation binds follow cosmic-term's strict rule, widened a digit: digits 1-9 activate that tab, and 0 always takes the last tab. On Linux, Shift+digit reports as the shifted glyph - `Ctrl+Shift+9` arrives as `Ctrl+( ` - and fires the same seat. On layouts where digits themselves sit behind Shift (AZERTY and friends), the numbered seats don't match out of the box; rebind the seat once on the Keybindings page and the captured chord works.
- The cycling pair is browser-style: `Ctrl+Tab` / `Ctrl+Shift+Tab` walk the tab list alongside `Ctrl+PageUp`/`PageDown`.
- `copy_primary` ships unbound: middle-click already pastes the primary selection; bindable like every other action.
- `toggle_panel_rail` and `toggle_left_rail` ship unbound too: no chord was ruled for either; both bind the same way.
- `quit` ships unbound for the same reason: the verb already has two doors - the tray's Quit, the terminal context menu's Quit DropTerm (under **More**); a chord is yours to add.

The strip's right-click menu can hide the whole tab-bar band, gear and all; `Ctrl+Shift+J` - or **Toggle the tab bar** in the [command palette](command-palette.md) - shows it again. A binding stored under the band's namespace id, `toggle_band_tab-strip`, reaches the same action.

The per-profile verbs - New profile tab and Switch profile tab - are deliberately not keybindable: they act on a config-list index, not a stable user-facing id, so they live only in the context menus.

## Why some bare keys stay free

Shortcuts sit behind `Ctrl+Shift+` because the bare `Ctrl+` chord is a byte the shell owns: `Ctrl+I` is the TAB byte (0x09, tab completion), `Ctrl+H` the backspace byte (0x08), `Ctrl+B` readline's cursor-back, `Ctrl+P` readline's previous-history, `Ctrl+R` reverse history search, `Ctrl+D` end-of-file. The app never binds them. Bare `Ctrl+digit` stays free too - only the `Ctrl+=`/`-`/`0` zoom cluster and its Shift-held forms bind.

The zoom chords come in Shift-optional pairs: matching is exact on modifiers, and typing `+` holds Shift on US-style layouts, so without the Shift-held forms a literal `Ctrl++` press arrives dead. `Ctrl+Shift+_` is the one form deliberately left unbound - on those layouts it is how a Shift-held `Ctrl+-` arrives, and that byte belongs to the shell (0x1F, readline undo).

## Customizing

One binding per action, set in the [Settings](settings.md#keybindings-page) editor (two-press capture: arm, press the chord - a chord another action holds is refused with the holder named) or hand-edited in the config file ([configuration](configuration.md#keybindings)). A custom binding replaces *all* of that action's default chords; removing the entry reverts to defaults. **Clear** on a row unbinds the action: no chord fires it, the row reads `None`, and the chord is free for another action. **Revert** brings the defaults back. By hand, a cleared action is an entry with an empty key: `"hide": (modifiers: [], key: "")`. A cleared action keeps its command-palette row and the context-menu rows it had. A committed rebind or clear applies to the next key press, no restart.

A [script command](script-commands.md) a plugin registered binds through the same editor: its row appears under a **Script commands** section while the command is live, ships unbound, stores its chord under the `script/<name>` key. A stored binding for a command whose script is gone stays in the file, inert; the row returns when the command registers again.

A [Panel](plugins.md#panels) binds the same way: its row appears under a **Plugin panels** section as soon as the Panel stands, ships unbound, stores its chord under the `panel/<id>` key. A stored binding for a Panel whose plugin is gone stays in the file, inert; the row returns when the Panel stands again. The chord summons the Panel as its palette row does.

## The summon key

The summon - the global key that toggles the drop-down from anywhere while DropTerm is hidden - differs from the table above: it must fire without DropTerm holding the keyboard, so it lives outside `custom_key_binds` on every platform.

**macOS**: DropTerm's own in-app global hotkey, `Alt+Space` by default (iTerm2's familiar default), registered through Carbon's `RegisterEventHotKey` - no Accessibility permission, ever. Toggles the drop-down from anywhere: Finder, a fullscreen app, another Space. Change it in the [Settings window](settings.md)'s **Summon hotkey** field (the Drop-down card): submit commits; an invalid spec refuses and snaps back; the row carries the registration state beneath the input (the chord when registered, the refusal's reason when another app holds the key); a save re-registers live, no restart. On quit the key releases; a relaunch re-registers from the config ([`hotkey`](configuration.md)). If another app holds the chord: DropTerm logs the refusal, the field says so, and the CLI verbs (`dropterm toggle`) keep working.

**Windows**: DropTerm's own global hotkey, `` Ctrl+` `` by default - the key the other Windows drop-down terminals use - registered through Windows' `RegisterHotKey`, per user, no admin rights. Toggles the drop-down from anywhere, one true-exclusive-fullscreen window aside ([known issues](known-issues.md)). Change it in [Settings](settings.md)' **Summon hotkey** field (the Drop-down card): submit commits; an invalid spec refuses and snaps back; the row carries the registration state beneath the input (the chord when registered, the refusal's reason when another program holds the key); a save re-registers live, no restart. A taken key leaves nothing registered: DropTerm logs the refusal, the field says so, and the CLI verbs (`dropterm.exe toggle`) and the tray icon keep working - type a free chord in the field and it registers. On quit the key releases; a relaunch re-registers from the config ([`hotkey`](configuration.md)). The setup wizard asks once about **Start with Windows**, switch on: confirming writes the login entry that runs `dropterm.exe --hidden` at sign-in, so the key works right away after a reboot; the switch lives beside the field and follows it live ([`start_at_login`](configuration.md)).

**Linux**: the summon key is bound outside the app, in the desktop's own shortcut settings - no row in the table above. Every desktop runs the same command, `dropterm` (a bare `dropterm` is `dropterm toggle`); per-desktop recipes: [README: Setting up the shortcut](https://github.com/l1br3-io/dropterm#setting-up-the-shortcut). The `hotkey` config key parses but is inert: no in-app registration exists on Linux, and the writer/onboarding surface keeps its seat.

| Desktop | Where the bind is made | What it summons |
|---|---|---|
| COSMIC | Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts, or the Keybindings tab's **Global** group (**Configure for me**) | the drop-down |
| sway, Hyprland, KDE Plasma | the window manager's or desktop's own settings (see the README) | the drop-down |
| GNOME | Settings → Keyboard → View and Customize Shortcuts → Custom Shortcuts → Add Shortcut | a normal window (experimental), which the bundled Shell extension shapes like a drop-down (experimental) |
| Xfce | Settings → Keyboard → Application Shortcuts → Add | a normal window (experimental) |

GNOME: the bind is made by hand - DropTerm reads a bound shortcut only on COSMIC, so the **Global** group lists none there and the setup wizard's summon page takes **I've set the key** for its answer. GNOME has no layer-shell, so the key summons a normal window instead of a drop-down ([Known issues](known-issues.md)). With the tarball's GNOME Shell extension switched on (experimental), the key summons the same window, shaped like a drop-down: the extension changes the window's shape, not the bind. The GNOME recipe has not yet been walked by hand.

Xfce is the same on X11: the bind is made by hand, the **Global** group lists nothing, the wizard's summon page is answered the same way, and the key summons the experimental window mode instead of a drop-down. Type `dropterm toggle` as the command, click OK, press the key. The tab and dialog names are Xfce's own, from [its keyboard documentation](https://docs.xfce.org/xfce/xfce4-settings/keyboard); this recipe has not been walked by hand.

From a script, the same bind is a GNOME custom keybinding under `org.gnome.settings-daemon.plugins.media-keys`: add a path to `custom-keybindings`, then set `name`, `command`, and `binding` through the relocatable `org.gnome.settings-daemon.plugins.media-keys.custom-keybinding` schema. `custom-keybindings` holds the whole list - keep the entries already there.
