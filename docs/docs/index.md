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
macOS and Windows are planned
([the portability plan](research/portability-plan.md)). It follows the
desktop's theme preference, ships twelve built-in color schemes, and honors
the panel and dock unless you tell it not to ([theming](theming.md)).

## Start here

- [Common tasks](howto.md) — the exact key or verb for what you want to do
- [Configuration](configuration.md) — all 55 config keys, profiles, and direct editing
- [Keybindings](keybindings.md) — every default chord, and how to rebind
- [CLI reference](cli.md) — script the running instance: new tabs, the tab verbs, `--is-visible`
- [FAQ](faq.md) — the recurring questions, answered directly
- [Known issues](known-issues.md) — the rough edges of running DropTerm, each with the upstream link where it is tracked

## Using DropTerm

- [Settings](settings.md) — the eleven pages, and when each edit applies
- [Command palette](command-palette.md) — `Ctrl+Shift+P` over every app verb: fuzzy search, every action one keystroke away
- [Rich input](rich-input.md) — the suggestions over your shell's own line behind `input_mode`
- [Autosuggestions](autosuggestions.md) — fish-style ghost text from the tab's own history
- [Shell integration](shell-integration.md) — DropTerm's own emitter scripts for bash, zsh, and fish, injected at spawn
- [Theming](theming.md) — the theme pin, the 12 built-in schemes, your own scheme files
- [Session persistence](sessions.md) — what is saved, and how restore behaves
- [Slide animation](animation.md) — the 150 ms slide, its reversal rules, and why GNOME goes without
- [Bell notifications](bell.md) — hidden-terminal bells, and the per-tab latch
- [Inline images](images.md) — `imgcat` and OSC 1337; images render in the terminal and scroll away with the output
- [Release notes](releases.md) — what each tagged release changed

## Plugins

- [Plugins](plugins.md) — the contract: your own Lua 5.4 scripts under `plugins/`, the event bus, hot reload, and the trust model stated plainly
- [Bands and chips](bands.md) — the chips band and any band a plugin declares: chips, what a click does, the tabs' verbs and decorations
- [Panel containers](panel-containers.md) — the shell side of the rails and bands a plugin's views seat into
- [Script commands](script-commands.md) — keybindable commands a plugin registers: `dropterm.command`, the dispatch, `send_text`
- [Script tab titles](tab-titles.md) — plugins deriving the tabs' names: `dropterm.tab_title`, the asks, the stale ladder
- [Styling](styling.md) — the CSS-convention style engine: declarations, compound selectors, the specificity cascade, the two sources

## Building and contributing

- [Development](development.md) — the dev loop, and running without a shortcut
- [Testing](testing.md) — the manual checklist every change answers to
- [Architecture](architecture.md) — the module map, and the load-bearing seams
- [Memory diagnostics](memory-diagnostics.md) — the always-on RAM log: where it lives, how to read the curve, and the capture ladder

## For integrators

- [The D-Bus contract](dbus.md) — drive or query a running DropTerm from another program without reading Rust: the address, the interfaces, and the stability promise

## Decisions

- [Research & decision log](research/README.md) — why each non-trivial feature looks the way it does, rejected alternatives and all

The install walk, the shortcut setup, credits, and the roadmap live in the [README](https://github.com/l1br3-io/dropterm#installing) and [ROADMAP](https://github.com/l1br3-io/dropterm/blob/main/ROADMAP.md) on GitHub.
