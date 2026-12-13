---
title: FAQ
sidebar_label: FAQ
hide_title: true
description: "The recurring questions, answered directly."
redirect_from:
  - /faq/
---

# FAQ

For upstream compositor bugs rather than usage questions, see [Known issues](known-issues.md).

## Setup and the shortcut

**Why doesn't the terminal appear when I press my shortcut?**
The toggle must be a *COSMIC custom shortcut* running `dropterm` - DropTerm cannot register hotkeys itself (next question). Some Shift-modified custom shortcuts fail to fire on COSMIC. Prefer an unshifted key like `F12`. For a walkthrough, see [README: Setting up the shortcut](https://github.com/l1br3-io/dropterm#setting-up-the-shortcut). [Known issues](known-issues.md) tracks the Shift bug. On COSMIC you can skip the walkthrough: the setup wizard's **Configure for me** - also reachable from the Keybindings tab's Global group ("Set up the summon key…") - writes the custom shortcut (**Use F12**, or capture your own chord). [Settings](settings.md) describes the seat and the remove button.

**Why can't DropTerm register its own global hotkey?**
COSMIC has no XDG `GlobalShortcuts` portal, so no app can register one. Binding a COSMIC custom shortcut is the only path ([Known issues](known-issues.md)). Windows is the opposite: DropTerm registers its own global hotkey, `` Ctrl+` `` by default, editable in Settings' **Summon hotkey** field with the registration verdict beneath it.

**Is there a Flatpak?**
No: cosmic-comp does not expose the layer-shell and toplevel-management protocols a true drop-down needs to sandboxed clients. A sandboxed DropTerm could not drop down at all ([Known issues](known-issues.md)).

**Which platforms does it run on?**
- Drop-down: COSMIC and other Wayland desktops offering the layer-shell protocol (sway, Hyprland, KDE Plasma).
- GNOME (no layer-shell) and X11 sessions: experimental window mode - the same shortcut summons a normal terminal window, without the drop-down's anchoring and always-on-top ([portability plan](research/portability-plan.md)). On GNOME the GNOME Shell extension bundled with the tarball (experimental) adds the anchoring, the always-on-top, and the slide back. On X11 nothing does.
- macOS: takes the one-command installer - Apple-Silicon only (`DropTerm.app` in `~/Applications/` plus a `~/.local/bin/dropterm` CLI symlink; launch from Spotlight or Finder with no Terminal window; unsigned, so approve it once via right-click → Open or Privacy & Security). An Intel Mac is refused by name ([README: On macOS](https://github.com/l1br3-io/dropterm#on-macos)).
- Windows: installer and zip on the [releases page](https://github.com/l1br3-io/dropterm/releases). The summon key `` Ctrl+` `` is built in and changeable in Settings. The setup wizard asks about Start with Windows once. PowerShell and every WSL distribution on the machine sit in the shell dropdown ([README: On Windows](https://github.com/l1br3-io/dropterm#on-windows)).

**DropTerm asked whether to turn on a GNOME Shell extension. What is it?**
GNOME has no layer-shell, so the terminal opens as a normal window, wherever the desktop puts it. The tarball carries a small GNOME Shell extension (experimental) that places that window at the top or bottom edge of the screen, above other windows and on every workspace, and slides it in and out from that edge - the drop-down's behavior elsewhere. The setup wizard asks once, on a start after the login that follows the install: **Turn on**, or **Skip** to leave it off. Either answer settles the page, and **Run setup again** (Settings, the General page) brings it back. To change it later: GNOME's Extensions app, or `gnome-extensions enable dropterm@l1br3-io.github.io`. The window stays in Alt-Tab while shown. The extension needs a login after every install or upgrade. The terminal does not slide where GNOME itself animates no window ([Known issues](known-issues.md), [animation](animation.md)).

**How do I uninstall it?**
Remove the two `dropterm*` binaries from `/usr/bin`, the `io.github.l1br3_io.dropterm*` files under `/usr/share/{applications,icons,metainfo}/`, and the `dropterm@l1br3-io.github.io` directory under `/usr/share/gnome-shell/extensions/` - or, from a source checkout, `sudo just uninstall` ([README: Installing](https://github.com/l1br3-io/dropterm#installing)). On macOS: quit DropTerm, then remove `~/Applications/DropTerm.app`, the `~/.local/bin/dropterm` symlink, and `~/Library/Application Support/io.github.l1br3_io.dropterm/completions-extended.toml` (or the copy under `$XDG_DATA_HOME`), plus any `PATH` line the installer added. On Windows: uninstall from the Apps list - the uninstaller removes the program, the Start-menu entry, and the Start-with-Windows login entry, and leaves the settings and the session in place, as the Linux and macOS uninstalls do.

## Behavior

**Why does the terminal stay open when I click another window? Can I make it hide?**
That is `hide_on_focus_loss`, off by default: the terminal shares keyboard focus like a normal window - click away to type elsewhere, click it to take focus back - and the summon key, the tray, the close button, or `Ctrl+Shift+Q` puts it away. For the hotkey-driven drop-down instead - click away and it is gone; press the key and it is back, shell intact - turn **Hide on focus loss** on (the Dropdown page of the [Settings](settings.md)) or write `true` to the key ([configuration](configuration.md#behavior-toggles)).

**Does my shell session survive the hide? What about a reboot?**
Hiding preserves the *live* session: only the surface is destroyed, the PTY keeps running, so a `sleep` or an editor outlives every toggle. A reboot cannot preserve live processes. What restores is the layout: tabs with their directories, profiles, and renames save on change and come back on launch (`session_persistence_enabled`, on by default) ([sessions](sessions.md)).

**Does copied text survive hiding the terminal?**
Yes - the copy does not ride the terminal's surface: the pane's own copies ride GPUI's clipboard while it holds the keyboard. Every focus-free write (an OSC 52 store from a background tab, the primary selection) rides the data-control protocol, so the last copy outlives every hide/show cycle. Copying while visible but unfocused (or even hidden) lands all the same. For the mechanics, see [Known issues](known-issues.md).

**Why can't I select text while vim (or tmux, htop) is running?**
Those programs turn on mouse reporting: every press goes to the program - the mode working as asked. Hold **Shift** to take the pointer back: Shift+drag selects, Shift+right-click opens the context menu, Copy (`Ctrl+Shift+C`) copies that selection like any other. The same escape hatch alacritty, kitty, and gnome-terminal offer. The scroll wheel stays the program's even with Shift held.

**Why doesn't DropTerm appear in the dock or Alt-Tab? Can I get it back?**
By design, and no - the running terminal's window is never listed in the dock or the window switcher. Summons: the app-library icon (a cold click starts DropTerm and shows the drop-down, a warm click toggles it), the tray icon where the desktop hosts one (on Windows the notification area always hosts it), your shortcut, or the CLI. The window stays out of both listings for its whole life. Older versions had a dock-presence setting. A config file still carrying it loads fine - the unknown key is ignored.

**Is there a tray icon?**
On desktops that host StatusNotifierItem - the COSMIC panel, KDE, XFCE, waybar - yes: left-click toggles the drop-down, and the menu carries About and Quit. About is a card drawn inside the terminal, centered over a dimmed pane: the version, the description, the support link, the config path, the license. A hidden terminal is shown first. The card closes by its close button, Escape, or a click beside it. Vanilla GNOME without the AppIndicator extension hosts no SNI, so there is no icon - the app-library, shortcut, and CLI summons are unaffected.

**Why does the window flash or recreate when it hides?**
Hiding destroys the layer surface. The next show builds a fresh one - deliberately, to sidestep a cosmic-comp bug other layer-shell clients hit when a surface is updated after its role is destroyed. Designed path, not a glitch ([Known issues](known-issues.md)).

**How do I keep it from covering my panel or dock?**
It does by default: `respect_panel` ships as `true`, so the drop-down places itself inside the compositor's usable area on its configured layer. With an autohide panel expect a few pixels of reserved handle strip. To cover the panel: `respect_panel: false` ([configuration](configuration.md#layer-focus-and-panels)). In window mode (GNOME, X11) the answer is fixed: the GNOME extension always places the terminal inside the work area, below the top bar. The switch is disabled and pinned on. On X11 the desktop places the window ([known issues](known-issues.md)).

## Tabs and suggestions

**Which shells does it run?**
Whatever you point it at: the `shell` key takes a path (`/usr/bin/fish`), the settings picker lists `/etc/shells`, unset falls back to `$SHELL`, then `/bin/sh`. On Windows the unset chain runs `pwsh.exe`, then `powershell.exe`, the first found on `PATH`, else the literal `powershell.exe`. The picker lists what `PATH` holds - `pwsh.exe`, `powershell.exe`, `cmd.exe` - instead. Profiles can run anything - `ssh web-prod`, `htop` - with their own directory, colors, and environment ([configuration](configuration.md#shell-and-directories), [profiles](configuration.md#profiles)).

**Why did my tab title change to "Terminal N"?**
A tab reads `Terminal N` until a plugin names it through `dropterm.tab_title`, or you rename it by hand. DropTerm sets no title of its own. A manual rename always wins ([script tab titles](tab-titles.md)). Caveat: a tab a plugin fills through `dropterm.tab_rows` shows the name its plugin chooses. The name is on the tab's hover either way ([the rename](tab-titles.md#the-rename-still-wins)).

**Why do the tabs scroll instead of all fitting?**
A row keeps the width its own title asks for, however many tabs stand beside it - opening a tab never re-sizes the ones already there. A title too long for its row lays on one line and ends with an `…`. A plugin can opt a tab into wrapping, or fill it with rows of its own in place of the title, through `dropterm.tab_rows` ([filling a tab](bands.md#filling-a-tab-droptermtab_rows)). Once the rows fill the strip the row area scrolls: a wheel or trackpad swipe over the tabs, the `+` and the gear fixed at the right corner. A tab you switch to, open, or restore at the far end scrolls into view by itself, never hidden at the edge ([how to](howto.md#tabs-profiles-and-directories)).

**I hid the tab bar. How do I get it back?**
`Ctrl+Shift+J` toggles it, as does **Toggle the tab bar** in the [command palette](command-palette.md) (`Ctrl+Shift+P`). The strip's own right-click menu can hide the whole band, settings gear included. Nothing else on the drop-down names it - the chord and the row are for that ([bands](bands.md)).

**Why don't autosuggestions work over ssh?**
Local-machine knowledge by design: history from this tab and the spawn-time shell, paths and command names from this machine's filesystem and `$PATH` - so a tab running ssh stays silent rather than suggesting your local directories on the remote host ([autosuggestions](autosuggestions.md)).

**Why is the suggestion cut off with an `…`? When there is no room, will it still accept?**
The ghost clips to what fits - the longest prefix plus a two-cell ellipsis, exactly fish's rule. Below three free columns nothing draws. The clip is display-only: pressing Right always accepts the *full* suggestion, never the truncated text ([autosuggestions](autosuggestions.md)).

**Can I turn the suggestions off?**
`input_ghost: false` is the kill switch. `input_mode: Native` (the default) shows no suggestions at all. Path, command-name, and flag completion each have their own key - history-only or any subset ([configuration](configuration.md#auto-complete)).

## Running two copies

**Can I run two instances at once?**
Not as the same identity: one running instance owns the surface. A second launch toggles it - the single-instance design. Development builds get their own `-dev` identity (separate config, bus name, launcher), so a dev copy and your installed DropTerm run side by side without seeing each other ([development](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md#development-launcher)).
