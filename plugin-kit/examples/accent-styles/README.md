# Accent styles

Restyling what DropTerm paints, from both sources a plugin has: rules
in the manifest that hold from launch with no interpreter alive, and a
runtime sheet a command installs at call.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the accent-styles plugin's two rules applied: the active tab's title bold in the scheme's accent blue, and the scrolled-back chip in bright yellow with an up arrow.">
</picture>

**What you should see:** copy the folder, and two restyles land at
once - the active tab's title turns the scheme's accent color and
bolds, and the scrolled-back chip (visible when the pane is scrolled
up) turns bright yellow with an ↑ icon. Bind or palette-pick
`style-red` and the active tab's title goes red; `style-restore` puts
the manifest look back. A theme or scheme flip re-resolves the tokens
live.

## The files, one by one

**`plugin.json`** - the manifest. The `styles` array carries two rule
objects, each exactly `selector` and `declarations`: `tab.active` (the
focused tab in the strip) wears `color: accent` and
`font-weight: bold`; `chip.scrolled` (the scrolled-back-lines chip)
wears `color: bright_yellow` and an `icon`. Manifest sheets rebuild on
every hot reload and need no interpreter. The manifest also declares
the two commands the script registers, `style-red` and `style-restore`,
under `activation: []`: the sheet holds from launch with no
interpreter, and the script loads lazily, on the first command press.

**`plugin.lua`** - the script. `MANIFEST_LOOK` spells the manifest's
two rules as a Lua sheet (the `font-weight` key needs the bracket
syntax in Lua). `style-red` calls `dropterm.styles` with one rule -
the call replaces this plugin's whole runtime sheet at once, repaints
the surfaces it touches, and dies with the interpreter on teardown.
`style-restore` calls it with the manifest look. The two sources
stack: the manifest's rules order before the runtime's, so restoring
is re-asserting, not erasing.

## Surfaces this demonstrates

- manifest `styles` - the flat array of rule objects
- the style-rule keys - `selector`, `declarations`
- the `styles` module - `dropterm.styles(rules)`, the runtime sheet's
  replacement discipline
- `dropterm.command` - `style-red` and `style-restore`, the commands the manifest declares
- the manifest's `name` key; `commands` - `style-red`, `style-restore`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [The two sources](../../../docs/docs/styling.md#the-two-sources) - manifest
  sheets and the runtime verb
- [Declarations](../../../docs/docs/styling.md#declarations) - the closed
  property vocabulary, the color tokens
- [The addressable tree](../../../docs/docs/styling.md#the-addressable-tree) -
  what `tab.active` and `chip.scrolled` name
