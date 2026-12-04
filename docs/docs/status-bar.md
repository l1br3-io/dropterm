---
title: Status bar
sidebar_label: Status bar (retired)
hide_title: true
description: "The strip beside the tabs."
---
# Status bar

The status bar this page described is gone: the [chips band](bands.md) took its place, and each of its jobs lives on there or on a neighbouring page. Its segments are the core chips, eight views of one Lua plugin embedded in the binary, and a plugin can replace any of them with a view of its own ([the core chips](bands.md#the-core-chips)); what a chip can carry and what its click does is on [the bands page](bands.md), what each chip reads is [the status mirror a band view receives](bands.md#the-band-views-ctx), and what governs the band is under [configuration](configuration.md#bands). The recipes for reporting these facts from your own shell moved to [shell integration](shell-integration.md#by-your-own-rc-files).

## The segments

The core chips, in registration order, each a view of the embedded plugin: [the core chips](bands.md#the-core-chips).

## Command time

The command chip: the live elapsed while a command runs, the frozen pair after it finishes, and a failed exit in the attention class - [the command chip's example](bands.md#the-band-views-ctx).

## Reading and copying

A chip with `copy` writes its value to the clipboard and shows `✓`; the drag-selection and the middle-click paste of the old bar went with it: [what a click does](bands.md#what-a-click-does).

## The scrolled-back chip

The scrolled chip, shown only off the bottom, its click the jump to the bottom: [the scrolled chip](bands.md).

## Toggling and tailoring

`Ctrl+Shift+B` hides and shows the whole chips band, and no key tailors a single chip: replace it with a plugin instead ([the core chips](bands.md#the-core-chips)).
