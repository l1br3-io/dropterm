---
title: Documentation
---

# DropTerm

Bind `dropterm` to a key. The terminal drops down from the top (or bottom)
edge of the screen; press the key again and it rises — your shell session
still running behind it.

It is a true layer-shell overlay — not a minimize/restore window trick — so
it stays above other windows and is hidden from Alt-Tab and the dock. Your
session persists: tabs and their directories save on change and restore on
launch, reboots included ([sessions](sessions.md)).

It runs on COSMIC and other Wayland desktops that offer the layer-shell
protocol (sway, Hyprland, KDE Plasma). On GNOME, which does not, and on X11
sessions, DropTerm starts in an experimental window mode: the same shortcut
summons a normal window, without the drop-down's anchoring and always-on-top.
On GNOME, the tarball's GNOME Shell extension (experimental)
gives that window both back, and slides it in from its edge and back out.
macOS installs from a release with the one-command installer
([README: On macOS](https://github.com/l1br3-io/dropterm#on-macos)). It follows the
desktop's theme preference, ships twelve built-in color schemes, and honors
the panel and dock unless you tell it not to ([theming](theming.md)).

## Start here

- [Common tasks](howto.md) — the exact key or verb for what you want to do
- [Configuration](configuration.md) — all 57 config keys, profiles, and direct editing
- [Keybindings](keybindings.md) — every default chord, and how to rebind
- [CLI reference](cli.md) — script the running instance: new tabs, the tab verbs, `--is-visible`
- [FAQ](faq.md) — the recurring questions, answered directly
- [Known issues](known-issues.md) — the current rough edges, each with the upstream link where it is tracked

## Using DropTerm

- [Settings](settings.md) — the eleven pages, and when each edit applies
- [Command palette](command-palette.md) — one search box over every app verb, `Ctrl+Shift+P`
- [Rich input](rich-input.md) — ghost text and a completion menu over the shell's own line, behind `input_mode`
- [Autosuggestions](autosuggestions.md) — the rest of the most recent matching command from the tab's own history, finished as you type
- [Shell integration](shell-integration.md) — the shell reports the prompt, the exit code, and the working directory; nothing lands in your rc files
- [Theming](theming.md) — the theme pin, the 12 built-in schemes, your own scheme files
- [Status bar](status-bar.md) — retired: the chips band took its place, and each of its jobs lives on there or a neighbouring page
- [Session persistence](sessions.md) — what is saved, and how restore behaves
- [Slide animation](animation.md) — the 150 ms slide, its reversal rules, and why GNOME goes without
- [Bell notifications](bell.md) — hidden-terminal bells, and the per-tab latch
- [Inline images](images.md) — `imgcat` and OSC 1337; images render in the terminal and scroll away with the output
- [Memory diagnostics](memory-diagnostics.md) — the always-on RAM log: where it lives, how to read the curve, and the capture ladder
- [Release notes](releases.md) — what each tagged release changed

## Plugins

- [Plugins](plugins.md) — the plugin contract: the manifest, the Lua runtime, dialogs, panels, output channels, and the trust model
- [Bands and chips](bands.md) — the chips band and any band a plugin declares: chips, what a click does, the tabs' verbs and decorations
- [Panel containers](panel-containers.md) — the edge rails, the tab strip, and the bands: the shell-side chrome a plugin's views dock into

## Scripting

- [Script commands](script-commands.md) — keybindable commands a plugin registers, dispatched at a press
- [Tab titles](tab-titles.md) — names a plugin derives for the tabs
- [Status segments](status-segments.md) — retired: a chip in the chips band replaces `dropterm.status_segment`
- [Styling](styling.md) — the CSS-like cascade a plugin styles the surface with

## Building and contributing

- [Development](development.md) — the dev loop, and running without a shortcut
- [Testing](testing.md) — the manual checklist every change answers to
- [Architecture](architecture.md) — the module map, and the load-bearing seams

## For integrators

- [The D-Bus contract](dbus.md) — drive or query a running DropTerm from another program without reading Rust: the address, the interfaces, and the stability promise

The install walk, the shortcut setup, credits, and the roadmap live in the [README](https://github.com/l1br3-io/dropterm#installing) and [ROADMAP](https://github.com/l1br3-io/dropterm/blob/main/ROADMAP.md) on GitHub.
