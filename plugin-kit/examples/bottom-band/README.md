# Bottom band

Your own band: declare one at the bottom edge of the drop-down and
seat a chip in it - the same strip mechanics the shell's own chips
band uses, at the edge you pick.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the bottom-band plugin's own dock strip below the chips band at the bottom edge, carrying one accent chip: greater-than sign, dropterm4.">
</picture>

**What you should see:** copy the folder, and a slim strip appears at
the bottom edge of the drop-down - the band stands from install, no
interpreter required. It shows one chip: `❯ <dir>`, the pane's working
directory's last path segment. Scroll into a different directory and
the chip follows. Click it to copy the full path. Right-click the band
for the band menu (Move to top, Move to bottom, Hide) - the user's
arrangement is remembered across restarts.

## The files, one by one

**`plugin.json`** - the manifest. `bands` declares the band: `id`
`dock` (a slug, and `tab-strip` is off limits - it is the shell's own)
and `edge: bottom`. `activation: ["on_startup"]` because a view the
host cannot ask never paints: a band view must be registered at
launch. Declaring the band alone needs no interpreter; seating the
view does.

**`plugin.lua`** - the script. `panel_view('dock-cwd', …)` seats the
view by naming the band's id as its `container` - the same word a
chips-band view spells `chips` with. The handler answers one chip:
`chip` (the id, unique inside its view, and the press event's
`element_id`), `text` (the cwd's last segment, matched against a
trailing slash), and `copy` (the full path - a click copies instead of
pressing, since `action` is absent). The ctx is the status mirror
flattened in: `cwd` stands only when the terminal has the fact, and a
missing fact hides the chip for that round.

## Surfaces this demonstrates

- manifest `bands` - the declared band: `id`, `edge`
- the edge word `bottom` (`top` and `free` are the same key's other
  values)
- seating a view in a declared band - `container` names the band id
- `dropterm.panel_view` - the view seated in the declared band
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Reading further

- [Declaring a band](../../../docs/docs/bands.md#declaring-a-band) - the
  manifest key, the checks, what the user controls
- [Seating a view in a band](../../../docs/docs/bands.md#seating-a-view-in-a-band) -
  the container words
- [The band view's ctx](../../../docs/docs/bands.md#the-band-views-ctx) - the
  status mirror's facts
