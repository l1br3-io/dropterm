---
title: Documentation
---

# DropTerm

Bind `dropterm` to a key. The terminal drops down from the top (or bottom)
edge; press the key again and it rises - the shell session still running
behind it.

A true layer-shell overlay - not a minimize/restore window trick - so it
stays above other windows and is hidden from Alt-Tab and the dock. The
session persists: tabs and their directories save on change and restore on
launch, reboots included ([sessions](sessions.md)).

Runs on COSMIC and other Wayland desktops offering the layer-shell
protocol (sway, Hyprland, KDE Plasma). On GNOME, which does not, and on X11
sessions, DropTerm starts in an experimental window mode: the same shortcut
summons a normal window, without the drop-down's anchoring and always-on-top.
On GNOME, the tarball's GNOME Shell extension (experimental)
restores both, and slides the window in from its edge and back out.
macOS takes the one-command installer once a release carries the macOS
build - Apple-Silicon only; no release carries one yet, so the path today
is building from source
([README: On macOS](https://github.com/l1br3-io/dropterm#on-macos)). It follows the
desktop's theme preference, ships twelve built-in color schemes, and honors
the panel and dock unless told not to ([theming](theming.md)).

[Configuration](configuration.md) covers all 60 config keys, with profiles
and direct editing.

<!-- home-seam: the layout renders the screenshot slot, the cards, and the page lists here -->

The install walk, the shortcut setup, credits, and the roadmap live in the [README](https://github.com/l1br3-io/dropterm#installing) and [ROADMAP](https://github.com/l1br3-io/dropterm/blob/main/ROADMAP.md) on GitHub.
