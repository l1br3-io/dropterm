---
title: Panel containers
sidebar_label: Panel containers
hide_title: true
description: "The shell side of the rails and bands a plugin's views seat into."
redirect_from:
  - /panel-containers/
---

# Panel containers

Host-owned panel containers are shell-side chrome the plugins
dock into - never a plugin surface themselves. Four kinds:

- **The edge rails** (`panel_rail_enabled` and `left_rail_enabled`,
  both default off): the declared containers plugin views dock into
  through `dropterm.panel_view`; the author's `container` word names
  the rail, `right-rail` or `left-rail` - [panel
  views](plugins.md#panel-views) is the plugin-facing contract. The
  output channels stand on the right rail alone, one titled section per
  `dropterm.output` channel - [output
  channels](plugins.md#output-channels). Each rail has its own section
  list, `panel_rail_sections` and `left_rail_sections`
  ([configuration](configuration.md#panel-rail)): unset, the views
  stand in registration order and, on the right, the channels below
  them; set, only the listed sections show, in list
  order. Gate off changes nothing in the composition; on, that rail
  stands beside the drawer's column at 280 px - the right rail after the
  column, the left before it; both may stand at once, the column
  between them. Each rail is display + click only, except its text
  fields - the terminal keeps the keyboard, and a field holds it while
  it has focus ([panel fields](plugins.md#panel-fields)).
- **Bands** (the top and bottom edges of the drawer's column): slim
  strips a plugin's views lay chips into, behind the same container
  model (`src/panels.rs`). A band is declared by the shell (the tab
  strip's own, `tab-strip`, a reserved id) or by a plugin's manifest
  (`bands`, one row per band); a view seats in one with
  `container = '<band id>'` - [bands](bands.md) is the author's page.
  A band hides, shows, moves between the edges, and drag-resizes; the
  user's arrangement is remembered in `panels.ron`, and no config key
  governs a band.
- **Overlay panels** (the images panel's genus): shell chrome behind
  the same container model (`src/panels.rs`), no plugin surface.
- **Floating Panels**: a Panel a user pops out of a rail, or summons
  while no rail can show it, stands as a titled window
  inside the drop-down, over the column -
  [panels](plugins.md#panels) is the author's page. The shell draws the
  window and owns its moves (float, dock, drag, resize, raise); a plugin
  asks for three of them through `dropterm.panels`, and no config
  key governs them. The sections inside are the rail's own, painted by
  the same painters (`src/app_shell.rs`), so a view paints alike in
  either. The terminal keeps the keyboard around a floating Panel, and
  a field inside holds it as a rail field does.

The container model's maintainer note: [development.md(](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md);
walk rows: [testing.md(](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/testing.md).
