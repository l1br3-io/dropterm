-- The gallery's showpiece: every surface a plugin can color, painted
-- at once and labeled by what paints it. The manifest's candy sheet
-- stands from launch; this script paints the chips, the tab strip and
-- the rail view out of the same palette, and reads the live palette
-- from state.

local dropterm = require('dropterm')

local VIEW_ID = 'color-showcase'
local RAIL_ID = 'color-showcase-rail'

-- A palette is its fills (fixed hex), the ink over each fill (fixed
-- hex, each pair measured past 4.5 to 1, the ink measured over the
-- active tab's highlight too), and four theme tokens for text the app
-- grounds itself. The manifest's sheet is this table spelled as
-- rules.
local PALETTES = {
  candy = { label = 'Candy',
            fills = { '#ff6b9d', '#ffd93d', '#3ddc97', '#7452f5' },
            ons = { '#1b1f24', '#1b1f24', '#1b1f24', '#ffffff' },
            inks = { 'bright_magenta', 'bright_yellow', 'bright_green',
                     'bright_cyan' } },
}

-- The palette to paint: the one state remembers, or candy.
local function live()
  return PALETTES[dropterm.state.get('palette') or 'candy']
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
