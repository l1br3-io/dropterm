-- Fills a tab: a remote shell's tab wears two buttons and its name
-- and takes a color; a long name wraps. One seat: the last
-- registration wins, and a tab left out is the app's own.
--
-- The manifest carries `activation: ["on_startup"]` so the seat and the
-- event handler exist at launch: that arrival is what asks every tab
-- once.

local dropterm = require('dropterm')

-- The source receives the whole tab list, each row
-- `{ id, title, name, cwd, profile }`: the tab id, the raw OSC title
-- report, the name the strip shows, and the folder and the profile
-- when the tab has them. It answers per tab id `{ class?, wrap?, rows? }`.
dropterm.tab_rows(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    local host = tab.title:match('^ssh ([%w%._%-]+)')
    if host then
      out[tab.id] = { class = 'remote', rows = {
        { chip = 'copy-tab', text = '⧉', tip = 'Open a copy of this tab' },
        { chip = 'host', text = '⇄', tip = 'Copy ' .. host, copy = host },
        { text = tab.name },
      } }
    elseif #tab.name > 24 then
      out[tab.id] = { wrap = true }
    end
  end
  return out
end)

-- A button with neither `copy` nor `action` reports its press to this
-- plugin alone, naming its tab: on the `tab` surface `slot` is the tab
-- id, a number.
dropterm.on('slot-event', function(p)
  if p.surface == 'tab' and p.kind == 'chip:press' and p.element_id == 'copy-tab' then
    dropterm.tabs.duplicate(p.slot)
  end
end)
