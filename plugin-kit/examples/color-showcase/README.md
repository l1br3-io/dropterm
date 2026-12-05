# Color showcase

It demonstrates every place a plugin can put color, all painted at
once: four swatch chips in the band, a tab strip classed round-robin
over the same fills, a rail view showing the palette and the fixed
specimens, and the rule sheet in the manifest that colors all of it
from launch. One palette, `candy`, carries the look; every element is
labeled by what paints it.

Copy the folder and it paints with nothing bound. The band and the
strip show in the drop-down; the rail view needs the right side panel,
which is off by default - Settings → Side Panel → **Show the right
side panel**.

**What you should see:**

1. Four swatch chips in the chips band, each labeled with the hex it
   wears; clicking one copies that hex. A fifth chip spells the
   palette's name, a letter per ink token.
2. Every tab in the strip wears one of the four fills, round-robin by
   position, its name and a ● in the ink measured for that fill. The
   focused tab keeps the app's highlight, and its label still reads:
   each ink was measured over the highlight too.
3. In the right side panel, a `Palette` view: the palette's name, one
   row per fill (the row's background the fill, its text the ink over
   it, naming the hex and the token that rides the slot), then six
   fixed specimens - bold, italic, underline, line-through, an inline
   color, an inline background with its color.
4. All of it colors from launch with nothing bound: the sheet is the
   manifest's, and the script paints from `state` (or candy when
   state is empty).

## The files, one by one

**`plugin.json`** - the manifest. The `styles` array is the candy
sheet, twelve rules, one per line: `.fill-N` paints a background,
`.on-N` the ink measured over that fill, `.ink-N` a theme token for
text the app grounds itself. A bare-class rule reaches any node
wearing the class, so one `.fill-1` rule colors the chip, the tab and
the rail row alike. `activation: ["on_startup"]` stands the views and
the tab rows up at launch. Two of the twelve rules:

```json
{ "selector": ".fill-2", "declarations": { "background": "#ffd93d" } },
{ "selector": ".on-2", "declarations": { "color": "#1b1f24" } }
```

**`plugin.lua`** - the script. `PALETTES` carries the palette: `fills`
(the fixed hexes), `ons` (the ink over each fill, each pair measured
past 4.5 to 1) and `inks` (theme tokens). `live()` reads the palette
from `state`, or candy. Three views read it.

The chips band. Four swatches and the name chip:

```lua
rows[i] = { chip = 'swatch-' .. i, text = fill,
            class = 'fill-' .. i .. ' on-' .. i,
            tip = 'Fill ' .. i .. ' of the ' .. palette.label
              .. ' palette. Click to copy',
            copy = fill }
```

The tab strip. Each tab classed by its position, round-robin over the
fills; the label is two spans in the matching ink:

```lua
out[tab.id] = { class = 'fill-' .. n .. ' on-' .. n, rows = {
  { spans = { { text = tab.name, class = 'on-' .. n },
              { text = '●', class = 'on-' .. n } } } } }
```

The rail view. One row per fill, then six fixed specimens, each one
span with an inline `style` - the cascade's last word, so no sheet can
move them:

```lua
rows[#rows + 1] = { class = 'fill-' .. i, spans = {
  { text = fill .. ' - ' .. palette.inks[i], class = 'on-' .. i } } }
```

## Surfaces this demonstrates

- the chips band - `dropterm.panel_view` seated in `container =
  'chips'`, answering chip rows; a chip's `class` paints it through
  the sheet
- the tab strip - `dropterm.tab_rows`; the tab's `class` fills it, and
  the label spans' `class` inks them
- the rail view - `dropterm.panel_view` in `container =
  'right-rail'`; the row's `class` is its background, the span's
  `class` its ink, and the specimens' inline `style` the last word
- manifest `styles` - the candy sheet, twelve rules standing from
  launch with no interpreter

## Reading further

- [Styling](../../../docs/docs/styling.md) - the two sources, the
  cascade, the addressable tree
- [Declarations](../../../docs/docs/styling.md#declarations) - the
  closed property vocabulary, the color tokens
- [Bands and chips](../../../docs/docs/bands.md) - the chip's keys,
  the band view's ctx
- [Filling a tab](../../../docs/docs/bands.md#filling-a-tab-droptermtab_rows) -
  the `tab_rows` contract
- [Panel views](../../../docs/docs/plugins.md#panel-views) - the rail
  view's rows
