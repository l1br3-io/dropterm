# Color showcase

It demonstrates every place a plugin can put color, all painted at
once: four swatch chips in the band, a tab strip classed round-robin
over the same fills, a rail view showing the palette and the fixed
specimens, a palette card, and a tinted log. Three palettes - candy,
ocean, sunset - are whole rule sheets; a chord or a card button flips
every classed element from one to another at once. Every element is
labeled by what paints it.

Copy the folder and it paints with nothing bound. The band and the
strip show in the drop-down; the rail view needs the right side panel,
which is off by default - Settings → Side Panel → **Show the right
side panel**.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the color-showcase plugin painting its candy palette everywhere: swatch chips in the band, classed tabs, the Palette rail view, and the palette card.">
</picture>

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
5. Bind **palette-ocean** (Keybindings page → Script commands) - or
   open **palette-card** and press the **Ocean** button - and every
   classed element flips at once: the chips, the tabs, the rail rows,
   the log's tint. The card's own body text rides the ink tokens, so
   it follows too. The log takes a line: `Ocean applied at 14:03:22`.
6. Flip to ocean, quit, relaunch: the flip survives. A reload drops a
   runtime sheet, so at load the script hands back whatever `state`
   remembers.

## The files, one by one

**`plugin.json`** - the manifest. The `styles` array is the candy
sheet, sixteen rules, one per line: `.fill-N` paints a background,
`.on-N` the ink measured over that fill, `.ink-N` a theme token for
text the app grounds itself, one rule per palette name for the card
buttons, and `output-channel#palette` the log's tint. A bare-class
rule reaches any node wearing the class, so one `.fill-1` rule colors
the chip, the tab and the rail row alike. The `commands` array
declares the four commands the script registers. `activation:
["on_startup"]` stands the views, the tab rows, the log and the
startup re-apply up at launch. Two of the sixteen rules:

```json
{ "selector": ".fill-2", "declarations": { "background": "#ffd93d" } },
{ "selector": ".on-2", "declarations": { "color": "#1b1f24" } }
```

**`plugin.lua`** - the script. `PALETTES` carries one row per palette:
`fills` (the fixed hexes), `ons` (the ink over each fill, each pair
measured past 4.5 to 1) and `inks` (theme tokens). `live()` reads the
palette from `state`, or candy. The log opens at load, its handle
kept.

The sheet. One function derives a palette's whole rule sheet from its
tables - the three class families, a rule per palette name, the log's
tint:

```lua
local function sheet(name)
  local palette = PALETTES[name]
  local rules = {}
  for i = 1, #palette.fills do
    rules[#rules + 1] = { selector = '.fill-' .. i,
                          declarations = { background = palette.fills[i] } }
  end
  ...
```

`sheet('candy')` is the manifest's sheet, rule for rule.

The flip. One call hands the runtime the sheet, remembers the
palette, logs the change, and pulls the repaint:

```lua
local function flip(name)
  dropterm.styles(sheet(name))
  dropterm.state.set('palette', name)
  LOG:line(PALETTES[name].label .. ' applied at ' .. os.date('%H:%M:%S'))
  dropterm.emit('status-refresh')
end
```

The pull matters: a view is re-asked when a script pulls, and the
pull is what makes every label follow the flip.

The views. The chips band, the tab strip and the rail view read
`live()`; the six specimens ride inline `style`, the cascade's last
word, so no sheet can move them:

```lua
rows[#rows + 1] = { class = 'fill-' .. i, spans = {
  { text = fill .. ' - ' .. palette.inks[i], class = 'on-' .. i } } }
```

The card. The button kind: a body of three classed spans, one rule of
thumb per line in the ink tokens, and one button per palette in the
fixed order candy, ocean, sunset:

```lua
buttons = {
  { id = 'palette-candy', label = PALETTES.candy.label, class = 'candy' },
  { id = 'palette-ocean', label = PALETTES.ocean.label, class = 'ocean' },
  { id = 'palette-sunset', label = PALETTES.sunset.label, class = 'sunset' },
},
```

A `slot-event` press whose `element_id` names a button flips to it;
the order walked is the fixed one, so no table order reaches the
user.

## Surfaces this demonstrates

- the chips band - `dropterm.panel_view` seated in `container =
  'chips'`, answering chip rows; a chip's `class` paints it through
  the sheet
- the tab strip - `dropterm.tab_rows`; the tab's `class` fills it, and
  the label spans' `class` inks them
- the rail view - `dropterm.panel_view` in `container =
  'right-rail'`; the row's `class` is its background, the span's
  `class` its ink, and the specimens' inline `style` the last word
- the palette card - `dropterm.dialog`, the button kind; a body
  span's `class` inks its line, a button's `class` dresses it
- the log - `dropterm.output` and the handle's `line`; the channel's
  tint is the `output-channel#palette` rule
- manifest `styles` - the candy sheet, sixteen rules standing from
  launch with no interpreter
- the `styles` module - `dropterm.styles(rules)`, the runtime sheet's
  replacement discipline, one whole sheet per flip
- `dropterm.command` - the four commands the manifest declares, each
  row an `id` and a `description`

## Customize

A palette is one row in `PALETTES`. Its `fills` are four fixed hexes -
edit that one table and its whole sheet follows:

```lua
moss = { label = 'Moss',
         fills = { '#a2d2a4', '#5a9e6f', '#2f6b3a', '#143d1f' },
         ons = { '#1b1f24', '#ffffff', '#ffffff', '#ffffff' },
         inks = { 'bright_green', 'green', 'fg', 'bright_white' } },
```

Add the slug to `ORDER` and the chords, the card and the re-apply
find it; give the manifest a `.moss` rule and the button dresses
before the first flip. The measured rule: a label over its own fill
past 4.5 to 1, an ink over the active tab's highlight past 3 to 1.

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
- [Dialogs](../../../docs/docs/plugins.md#dialogs) - the one live
  seat, presses and dismisses
- [Output channels](../../../docs/docs/plugins.md#output-channels) -
  the plugin's own log
