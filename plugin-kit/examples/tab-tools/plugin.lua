-- Script-driven tab control: every verb the `dropterm.tabs` table
-- carries, each reached from a chord or a click.
--
-- A script never enumerates tabs on its own: the whole tab list
-- reaches a script only as the `tab_chips` decoration hook's
-- argument, so this example borrows that list (it answers no badges -
-- it only reads it). A switcher view in the right rail lays one row
-- per tab; pressing a row calls `tabs.select` with the row's id. The
-- six commands act on the tab their chord ran on - every command
-- dispatch carries `{ tab }` - covering `new`, `close`, `pin`,
-- `duplicate`, `move`, and, through a small input dialog, `rename`.

local dropterm = require('dropterm')

-- The tab list as the strip last saw it. The decoration hook is the
-- one place the list reaches a script; this example answers no
-- badges, so it changes nothing the strip paints.
local tab_list = {}

-- The tab the rename command named, read back by the dialog's submit.
local rename_target = nil

dropterm.tab_chips(function(tabs)
  tab_list = tabs
  return {}
end)

-- The switcher: one row per tab, the row's `id` carrying the tab id
-- its press will select.
dropterm.panel_view('tab-tools', {
  container = 'right-rail',
  title = 'Tabs',
}, function(ctx)
  local rows = {}
  for _, tab in ipairs(tab_list) do
    rows[#rows + 1] = { text = tab.title, id = tab.id }
  end
  if #rows == 0 then
    rows[#rows + 1] = { text = 'No tabs seen yet - the list rides the strip.' }
  end
  return { kind = 'panel', rows = rows }
end)

-- A press on a switcher row selects that tab.
dropterm.on('slot-event', function(p)
  if p.slot == 'tab-tools' and p.kind == 'press' then
    local id = tonumber(p.element_id)
    if id then dropterm.tabs.select(id) end
    return
  end

  -- The rename dialog's submit renames the tab the chord named. An
  -- empty submit clears the rename.
  if p.request_id == 'tab-rename' and p.kind == 'input:submit' then
    dropterm.tabs.rename(rename_target, p.value or '')
  end
end)

-- Every command below dispatches with `{ tab }`: the pane the chord
-- ran on. The verbs are checked against the tab list the shell last
-- pushed - a wrong id answers false at one line, nothing raises.

dropterm.command('tab-new', 'Open a new tab', function()
  dropterm.tabs.new()
end)

dropterm.command('tab-close-this', 'Close the tab the chord ran on', function(p)
  dropterm.tabs.close(p.tab)
end)

-- `pin` toggles: a pinned tab refuses `move` and `close`.
dropterm.command('tab-pin-this', 'Pin or unpin the tab the chord ran on', function(p)
  dropterm.tabs.pin(p.tab)
end)

dropterm.command('tab-duplicate-this', 'Duplicate the tab the chord ran on', function(p)
  dropterm.tabs.duplicate(p.tab)
end)

dropterm.command('tab-move-first', 'Move the tab the chord ran on to first', function(p)
  dropterm.tabs.move(p.tab, 1)
end)

-- The rename: an input dialog asks for the name, the submit renames.
dropterm.command('tab-rename', 'Rename the tab the chord ran on', function(p)
  rename_target = p.tab
  dropterm.dialog({
    kind = 'input',
    title = 'Rename tab',
    placeholder = 'The new name; empty clears the rename',
    request_id = 'tab-rename',
  })
end)
