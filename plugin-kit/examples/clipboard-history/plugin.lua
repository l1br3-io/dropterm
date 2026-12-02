-- A clipboard history: every text copy lands in a right-rail panel,
-- and clicking a row puts that clip back on the clipboard.
--
-- The manifest declares the `clipboard-watch` permission (the
-- clipboard-change event reaches only plugins that declare it) and
-- `on_startup` (an event never activates a lazy plugin, so a watcher
-- loads at host start). One settings row, "Entries to keep", shows on
-- Settings' Plugins page and rides every dispatch as `settings`.

local dropterm = require('dropterm')

local MAX_CLIP = 1000   -- one clip is cut at this many characters
local VIEW_ID = 'clipboard-history'

-- The settings row's value, clamped to a sane band.
local function cap(settings)
  local keep = tonumber(settings and settings['keep']) or 10
  keep = math.floor(keep)
  if keep < 1 then keep = 1 end
  if keep > 50 then keep = 50 end
  return keep
end

-- The clips live in `state`, so they survive reloads and restarts.
-- State stores JSON, so the list is an array of strings.
local function load()
  return dropterm.state.get('clips') or {}
end

-- One event per text copy, from any application. The clip is cut to
-- its stored length first, so comparing against what is already kept
-- catches a repeated copy of the same long text. Writing back what
-- was just read would fire the event again, so a clip equal to the
-- newest one is ignored - that is also what makes a click-to-copy
-- back not re-store the same text.
dropterm.on('clipboard-change', function(p, s)
  local cut = p.text
  if #cut > MAX_CLIP then cut = cut:sub(1, MAX_CLIP) end
  local clips = load()
  if clips[1] == cut then return end
  -- A copy of an older clip moves it to the front instead of doubling.
  for i = 2, #clips do
    if clips[i] == cut then
      table.remove(clips, i)
      break
    end
  end
  table.insert(clips, 1, cut)
  while #clips > cap(s.settings) do table.remove(clips) end
  dropterm.state.set('clips', clips)
end)

-- The panel lists the newest clip first. The right rail stands behind
-- `panel_rail_enabled` in settings (off by default) - a view's handler
-- still runs with the rail hidden; only the painting waits.
dropterm.panel_view(VIEW_ID, {
  container = 'right-rail',
  title = 'Clipboard',
}, function(ctx)
  local clips = load()
  if #clips == 0 then
    return { kind = 'panel', rows = { { text = 'Nothing copied yet' } } }
  end
  local rows = {}
  for i, text in ipairs(clips) do
    local shown = (text:gsub('[\r\n]+', ' '))
    if #shown > 60 then shown = shown:sub(1, 60) .. '…' end
    rows[#rows + 1] = { text = shown, id = i }
  end
  return { kind = 'panel', rows = rows }
end)

-- A row press carries the row's numeric `id` as element_id (a string).
dropterm.on('slot-event', function(p)
  if p.slot == VIEW_ID and p.kind == 'press' then
    local clips = load()
    local text = clips[tonumber(p.element_id)]
    if text then
      dropterm.clipboard.write(text)
    end
  end
end)
