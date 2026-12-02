-- Names every tab after the directory it works in, and badges the
-- tabs that run under a profile.
--
-- Two registrations, one strip: `tab_title` is the naming provider -
-- one seat, asked per tab when the tab's facts change - and
-- `tab_chips` is the decoration source, answering a badge per tab id.
-- Neither can rename over you: a manual rename always wins.
--
-- The manifest carries `activation: ["on_startup"]` so both
-- registrations exist at launch - that arrival is what asks every tab
-- once.

local dropterm = require('dropterm')

-- The provider receives `{ tab, title, cwd, profile }` - the tab id,
-- the raw OSC title report (empty when the tab has none), the working
-- directory and the profile when the tab has them. A string names the
-- tab; nil means no opinion and the tab keeps its Terminal N default.
dropterm.tab_title(function(tab)
  if tab.cwd and tab.cwd ~= '' then
    local name = tab.cwd:match('([^/]+)/?$')
    if name and name ~= '' then
      return name
    end
  end
  return nil
end)

-- The decoration source receives the whole tab list, each row
-- `{ id, title, cwd, profile }`, and answers per tab id a table of
-- `{ badge, class, tip }` - any of the three optional. The label is
-- always the tab's own title; a badge never changes it.
dropterm.tab_chips(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    if tab.profile and tab.profile ~= '' then
      out[tab.id] = { badge = tab.profile, tip = 'Running the '
        .. tab.profile .. ' profile' }
    end
  end
  return out
end)
