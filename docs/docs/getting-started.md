---
title: Getting started
sidebar_label: Getting started
hide_title: true
description: "Install DropTerm, press a key, and the terminal drops down from the screen's edge with your shell running; press again and it rises."
---

# Getting started

DropTerm is a drop-down terminal: press its key and the terminal drops down
from the screen's edge with your shell running. Press the key again and it
rises.

## Install

Prebuilt packages and the checksums to verify them are on the
[download page](https://l1br3-io.github.io/dropterm/download/). On Linux and an
Apple-Silicon Mac, one command installs the latest release into `~/.local` -
no sudo:

```sh
curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh | sh
```

The command resolves the latest release, verifies it against its signed
checksums, and lays down the `usr/` tree. You can inspect the install script
before running it, or download a tarball and verify it by hand from the download
page.

On Windows, take the installer or the zip from the
[releases page](https://github.com/l1br3-io/dropterm/releases) - a per-user
install with a Start-menu entry and no password. The files are unsigned, so the
first run meets Windows' "Windows protected your PC" warning - **More info**,
then **Run anyway**.

If your desktop is GNOME, log out and back in once after installing - GNOME's
Shell reads its extension directory once per session, and the first DropTerm
start after that login offers to turn the extension on.

## First launch

Open DropTerm from your app library (the Start menu on Windows) - a click with
nothing running starts the app and drops the terminal down - or run `dropterm`
from any terminal. One instance runs: every further launch shows or hides the
overlay and then exits. No key configured yet? A local run still opens and
dismisses the overlay - [Common tasks](howto.md) has the recipe.

## The summon key

On macOS and Windows there is nothing to bind: DropTerm registers its own
summon key - `Alt+Space` on macOS, `` Ctrl+` `` on Windows - and you can change
it in [Settings](settings.md)' **Summon hotkey** field. On Linux you set the
binding yourself: COSMIC has no XDG `GlobalShortcuts` portal, so DropTerm
cannot register its own hotkey there. On COSMIC: Settings → Keyboard →
Keyboard Shortcuts → Custom Shortcuts → Add shortcut, command `dropterm`, key
`F12`. Or let DropTerm do it: open DropTerm's Settings and, in the Keybindings tab's
**Global** group (or answer the setup wizard's summon page), press **Configure
for me**, then **Use F12** - or choose your own chord. DropTerm writes the
custom shortcut itself (COSMIC Settings lists it as "DropTerm"), and the Global
row's **Remove the key DropTerm set** undoes exactly that entry later.

The other desktops bind the same command through their own settings:

- **sway**: `bindsym F12 exec dropterm` in `~/.config/sway/config`
- **Hyprland**: `bind = , F12, exec, dropterm` in `~/.config/hypr/hyprland.conf`
- **KDE Plasma**: System Settings → Keyboard → Shortcuts → Add New → Command or
  Script, command `dropterm`, then assign it a key
- **GNOME**: Settings → Keyboard → View and Customize Shortcuts → Custom
  Shortcuts → Add Shortcut, command `dropterm toggle`. GNOME has no
  layer-shell, so this summons a normal window instead of a drop-down.
- **Xfce**: Settings → Keyboard → Application Shortcuts → Add, command
  `dropterm toggle`, then press the key. An X11 session has no layer-shell
  either, so this summons the experimental window mode too.

Prefer an unshifted key like `F12` over combinations like
`Ctrl+Shift+<digit>` - [Known issues](known-issues.md) says why. You can also
bind separate shortcuts to `dropterm show` and `dropterm hide` if you want
dedicated show/hide keys instead of a toggle.

## Where to go next

[Common tasks](howto.md) is the recipe index; [Configuration](configuration.md)
lists every key with its default, [Keybindings](keybindings.md) every chord,
and [Plugins](plugins.md) shows how to extend the terminal with Lua. When
something behaves oddly, [Known issues](known-issues.md) collects the
workarounds.
