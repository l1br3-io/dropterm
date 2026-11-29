# Panel containers

The host-owned panel containers are shell-side chrome the plugins
dock into - never a plugin surface themselves. Four kinds:

- The **right edge rail** (`panel_rail_enabled`, default off): the
  declared container plugin views dock into through
  `dropterm.panel_view` - [panel views](plugins.md#panel-views) is
  the plugin-facing contract. The output channels stand there too,
  one titled section per `dropterm.output` channel -
  [output channels](plugins.md#output-channels). Which sections show,
  and in what order, is the user's say through
  `panel_rail_sections` ([configuration](configuration.md#panel-rail)):
  unset, the views stand in registration order and the channels below
  them; set, exactly the listed sections stand, in list order. Off,
  nothing in the composition changes; on, the rail stands beside the
  drawer's column at its remembered width (280 px; nothing resizes it
  until a tenant needs to). The rail is display + click only, except
  its text fields - the terminal keeps the keyboard, and a field holds
  it while it has focus ([panel fields](plugins.md#panel-fields)).
- **Bands** (the top and bottom edges of the drawer's column): slim
  strips a plugin's views lay chips into, behind the same container
  model (`src/panels.rs`). A band is declared by the shell (the tab
  strip's own, `tab-strip`, a reserved id) or by a plugin's manifest
  (`bands`, one row per band), and a view seats in one with
  `container = '<band id>'` - [bands](bands.md) is the author's page.
  A band hides, shows, moves between the edges, and drag-resizes; the
  user's arrangement is remembered in `panels.ron`, and no config key
  governs a band.
- **Overlay panels** (the images panel's genus): shell chrome behind
  the same container model (`src/panels.rs`), no plugin surface.
- **Floating Panels**: a Panel a user pops out of the right rail, or
  summons while the rail cannot show it, stands as a titled window
  inside the drop-down, over the column -
  [panels](plugins.md#panels) is the author's page. The shell draws the
  window and owns its moves (float, dock, drag, resize, raise); a plugin
  only asks for three of them through `dropterm.panels`, and no config
  key governs them; the sections inside are the rail's own, painted by
  the same painters (`src/app_shell.rs`), so a view paints alike in
  either. The terminal keeps the keyboard around a floating Panel, and
  a field inside holds it as a rail field does.

The container model's maintainer note lives in
[development.md](development.md); the walk rows in
[testing.md](testing.md).
