-- The core labels (tab-labels spec): the app's own label paint and its
-- door. The `tab_chips` hook paints each tab's label as a badge, its
-- class the label's palette word, and the manifest's `tab-badge.<word>`
-- rules color it. The `tab-label` command opens the door: a pick of the
-- labels used before, "New label…", and "Clear label" only when one
-- stands; a new label is typed, then colored from the seven-word pick.
-- Every set calls `dropterm.tabs.label`, and the recents live in the
-- plugin's `state`.
--
-- A user plugin dir named `core-labels` replaces this plugin whole, as
-- `core-chips`'s does.

local d = require('dropterm')

local RECENTS_CAP = 8
local PICK_REQUEST = 'tab-label-pick'
local NEW_REQUEST = 'tab-label-new'
local COLOR_REQUEST = 'tab-label-color'
local COLORS = { 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'accent' }

-- The tab the chain acts on, and the text waiting for its color. Both
-- are the plugin's own memory across the dialogs.
local target = nil
local pending_text = nil

-- The labels used before, newest first, as `{ text, color }` rows.
local function recents()
  local list = d.state.get('recent-labels')
  if type(list) ~= 'table' then return {} end
  return list
end

-- Move one label to the front of the recents, capped, the older rows
-- keeping their order.
local function remember(text, color)
  local out = { { text = text, color = color } }
  for _, each in ipairs(recents()) do
    if #out >= RECENTS_CAP then break end
    if not (each.text == text and each.color == color) then
      out[#out + 1] = { text = each.text, color = each.color }
    end
  end
  d.state.set('recent-labels', out)
end

-- The one write: the verb, then the recents. An empty text is the
-- clear, which is no label to remember.
local function set_label(text, color)
  if d.tabs.label(target, text, color) and text ~= '' then
    remember(text, color)
  end
end

-- The paint: one badge per labelled tab, its class the palette word
-- the manifest's rules color.
d.tab_chips(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    local label = tab.label
    if label then
      out[tab.id] = { badge = label.text, class = label.color }
    end
  end
  return out
end)

-- The door's first page: the recents, "New label…", and "Clear label"
-- only when the tab wears one. The title names the standing label.
local function open_label_pick(ctx)
  target = ctx.tab
  pending_text = nil
  local items = {}
  for at, each in ipairs(recents()) do
    items[#items + 1] = { id = 'recent-' .. at, label = each.text }
  end
  items[#items + 1] = { id = 'new', label = 'New label…' }
  if ctx.label then
    items[#items + 1] = { id = 'clear', label = 'Clear label' }
  end
  d.dialog({
    kind = 'pick',
    title = ctx.label and ('Label: ' .. ctx.label.text) or 'Label the tab',
    items = items,
    request_id = PICK_REQUEST,
  })
end

-- A palette row and bindable: a chord or palette run labels the active
-- tab, since every command run carries the tab it ran on.
d.command('tab-label', 'Label the tab, or clear its label', open_label_pick)

d.on('slot-event', function(p)
  if p.request_id == PICK_REQUEST and p.kind == 'pick:select' then
    local id = p.element_id
    if id == 'new' then
      d.dialog({
        kind = 'input',
        title = 'New label',
        placeholder = 'The label text (32 characters at most)',
        request_id = NEW_REQUEST,
      })
    elseif id == 'clear' then
      set_label('', nil)
    elseif id and string.sub(id, 1, 7) == 'recent-' then
      local at = tonumber(string.sub(id, 8))
      local each = at and recents()[at]
      if each then set_label(each.text, each.color) end
    end
  elseif p.request_id == NEW_REQUEST and p.kind == 'input:submit' then
    pending_text = p.value or ''
    if pending_text == '' then return end
    local items = {}
    for _, color in ipairs(COLORS) do
      items[#items + 1] = { id = color, label = color }
    end
    d.dialog({
      kind = 'pick',
      title = 'Color for ' .. pending_text,
      items = items,
      request_id = COLOR_REQUEST,
    })
  elseif p.request_id == COLOR_REQUEST and p.kind == 'pick:select' then
    if pending_text and pending_text ~= '' then
      set_label(pending_text, p.element_id)
    end
    pending_text = nil
  end
end)
