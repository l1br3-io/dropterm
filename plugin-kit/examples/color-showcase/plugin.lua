-- The gallery's showpiece: every surface a plugin can color, painted
-- at once and labeled by what paints it. The manifest's candy sheet
-- stands from launch; this script paints the chips, the tab strip and
-- the rail view out of the live palette, and three chords, the card's
-- buttons and the card itself flip the whole look at once.

local dropterm = require('dropterm')

local VIEW_ID = 'color-showcase'
local RAIL_ID = 'color-showcase-rail'
local ORDER = { 'candy', 'ocean', 'sunset' }

-- The plugin's own log: the channel opened once at load, its handle
-- kept. The flip appends one line per change.
local LOG = dropterm.output('palette')

-- A palette is its fills (fixed hex), the ink over each fill (fixed
-- hex, each pair measured past 4.5 to 1, the ink measured over the
-- active tab's highlight too), and four theme tokens for text the app
-- grounds itself. The manifest's sheet is candy spelled as rules.
local PALETTES = {
  candy = { label = 'Candy',
            fills = { '#ff6b9d', '#ffd93d', '#3ddc97', '#7452f5' },
            ons = { '#1b1f24', '#1b1f24', '#1b1f24', '#ffffff' },
            inks = { 'bright_magenta', 'bright_yellow', 'bright_green',
                     'bright_cyan' } },
  ocean = { label = 'Ocean',
            fills = { '#7cc7ff', '#1f6feb', '#00c2d1', '#0b5c8f' },
            ons = { '#1b1f24', '#ffffff', '#1b1f24', '#ffffff' },
            inks = { 'bright_blue', 'bright_cyan', 'cyan',
                     'bright_white' } },
  sunset = { label = 'Sunset',
             fills = { '#ffd8a8', '#ff7b54', '#e8590c', '#c2255c' },
             ons = { '#1b1f24', '#1b1f24', '#1b1f24', '#ffffff' },
             inks = { 'bright_red', 'bright_yellow', 'bright_magenta',
                      'bright_white' } },
}

-- The palette to paint: the one state remembers, or candy.
local function live()
  return PALETTES[dropterm.state.get('palette') or 'candy']
end

-- One sheet per palette, derived whole from its tables: the three
-- class families, then a rule per palette name (each card button
-- dressed in its own look whatever is live), then the log's tint.
local function sheet(name)
  local palette = PALETTES[name]
  local rules = {}
  for i = 1, #palette.fills do
    rules[#rules + 1] = { selector = '.fill-' .. i,
                          declarations = { background = palette.fills[i] } }
  end
  for i = 1, #palette.ons do
    rules[#rules + 1] = { selector = '.on-' .. i,
                          declarations = { color = palette.ons[i] } }
  end
  for i = 1, #palette.inks do
    rules[#rules + 1] = { selector = '.ink-' .. i,
                          declarations = { color = palette.inks[i] } }
  end
  for _, each in ipairs(ORDER) do
    rules[#rules + 1] = { selector = '.' .. each,
                          declarations = { background = PALETTES[each].fills[1],
                                           color = PALETTES[each].ons[1] } }
  end
  rules[#rules + 1] = { selector = 'output-channel#palette',
                        declarations = { background = palette.fills[1] } }
  return rules
end

-- A flip is one call. The runtime sheet is replaced whole, the state
-- remembers the palette, the log takes a line, and the pull re-asks
-- every view so its labels follow.
local function flip(name)
  dropterm.styles(sheet(name))
  dropterm.state.set('palette', name)
  LOG:line(PALETTES[name].label .. ' applied at ' .. os.date('%H:%M:%S'))
  dropterm.emit('status-refresh')
end

-- The chips band: four swatches wearing a fill and the ink measured
-- for it, each labeled with the hex it paints and copied on click,
-- then one chip spelling the palette's name, a letter per ink.
dropterm.panel_view(VIEW_ID, { container = 'chips', title = 'Palette' }, function()
  local palette = live()
  local rows = {}
  for i, fill in ipairs(palette.fills) do
    rows[i] = { chip = 'swatch-' .. i, text = fill,
                class = 'fill-' .. i .. ' on-' .. i,
                tip = 'Fill ' .. i .. ' of the ' .. palette.label
                  .. ' palette. Click to copy',
                copy = fill }
  end
  local letters = {}
  for at = 1, #palette.label do
    local n = (at - 1) % #palette.inks + 1
    letters[at] = { text = palette.label:sub(at, at), class = 'ink-' .. n }
  end
  rows[#palette.fills + 1] = { chip = 'palette-name', spans = letters,
                               tip = 'The live palette, a letter per ink' }
  return { rows = rows }
end)

-- The tab strip: each tab classed by its position, round-robin over
-- the fills, its name and its dot in the ink measured over that fill
-- - and over the highlight too, since the focused tab keeps the
-- highlight and takes the rule's color.
dropterm.tab_rows(function(tabs)
  local count = #live().fills
  local out = {}
  for at, tab in ipairs(tabs) do
    local n = (at - 1) % count + 1
    out[tab.id] = { class = 'fill-' .. n .. ' on-' .. n, rows = {
      { spans = { { text = tab.name, class = 'on-' .. n },
                  { text = '●', class = 'on-' .. n } } } } }
  end
  return out
end)

-- The fixed specimens: the four text styles and two inline colors,
-- painted by inline style alone - the cascade's last word, so no
-- sheet can move them.
local SPECIMENS = {
  { text = 'Bold', style = { ['font-weight'] = 'bold' } },
  { text = 'Italic', style = { ['font-style'] = 'italic' } },
  { text = 'Underline', style = { ['text-decoration'] = 'underline' } },
  { text = 'Struck', style = { ['text-decoration'] = 'line-through' } },
  { text = 'Inline color', style = { color = '#0969da' } },
  { text = 'Inline badge', style = { background = '#0969da',
                                     color = '#ffffff' } },
}

-- The rail view: the palette's name, one row per fill (the row's
-- background the fill, its one span the ink over it, naming the hex
-- and the token that rides the slot), then the six specimens.
dropterm.panel_view(RAIL_ID, { container = 'right-rail', title = 'Palette' }, function()
  local palette = live()
  local rows = { { text = palette.label } }
  for i, fill in ipairs(palette.fills) do
    rows[#rows + 1] = { class = 'fill-' .. i, spans = {
      { text = fill .. ' - ' .. palette.inks[i], class = 'on-' .. i } } }
  end
  for _, specimen in ipairs(SPECIMENS) do
    rows[#rows + 1] = { spans = { specimen } }
  end
  return { kind = 'panel', rows = rows }
end)

-- Three chords, one per palette.
dropterm.command('palette-candy', 'Flip the look to the candy palette', function()
  flip('candy')
end)

dropterm.command('palette-ocean', 'Flip the look to the ocean palette', function()
  flip('ocean')
end)

dropterm.command('palette-sunset', 'Flip the look to the sunset palette', function()
  flip('sunset')
end)

-- The palette card: the button kind, one rule of thumb per line in
-- the ink tokens, and one button per palette, in the fixed order.
dropterm.command('palette-card', 'Open the palette card', function()
  dropterm.dialog({
    title = 'Palette: ' .. live().label,
    body = {
      { text = 'One sheet recolors every classed element.', class = 'ink-1' },
      { text = 'The fills and their inks are measured pairs.', class = 'ink-2' },
      { text = 'A button flips the whole window at once.', class = 'ink-3' },
    },
    buttons = {
      { id = 'palette-candy', label = PALETTES.candy.label, class = 'candy' },
      { id = 'palette-ocean', label = PALETTES.ocean.label, class = 'ocean' },
      { id = 'palette-sunset', label = PALETTES.sunset.label, class = 'sunset' },
    },
  })
end)

-- The card's buttons: a press whose element_id names a button flips
-- to it. The order walked is the fixed one, so no table order
-- reaches the user.
dropterm.on('slot-event', function(p)
  if p.kind ~= 'press' then return end
  for _, name in ipairs(ORDER) do
    if p.element_id == 'palette-' .. name then flip(name) end
  end
end)

-- A reload drops the runtime sheet and the manifest's candy sheet
-- then stands alone; whatever state remembers is handed back at load.
local remembered = dropterm.state.get('palette')
if remembered and remembered ~= 'candy' then flip(remembered) end
