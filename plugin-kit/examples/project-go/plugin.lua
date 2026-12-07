-- Go to a project: the tab already working there, or a new one in it.
--
-- The command opens a pick dialog over the project list. The answer
-- arrives as a `slot-event`, and the handler matches the chosen
-- directory against `dropterm.tabs.list()` - the tabs' rows in strip
-- order, read at the call. A tab whose `cwd` is the directory is
-- selected; when none works there, `dropterm.tabs.new(nil, dir)`
-- opens a tab in it, through the `+`'s own spawn.
--
-- `request_id` is echoed on every event the dialog emits, so this
-- handler answers this dialog alone - the guard deploy-where uses.

local dropterm = require('dropterm')

-- The projects: absolute paths, one per row, with no trailing slash.
-- `tabs.new` refuses a relative path, and the label is the last path
-- segment.
local projects = {
  '/home/me/src/app',
  '/home/me/src/dropterm',
  '/home/me/notes',
}

local function go(dir)
  for _, tab in ipairs(dropterm.tabs.list()) do
    if tab.cwd == dir then
      -- A tab works there already: bring it to the front.
      dropterm.tabs.select(tab.id)
      return
    end
  end
  -- No tab works there: open one in the directory. No profile is
  -- named, so the `+`'s own spawn runs, in that directory.
  dropterm.tabs.new(nil, dir)
end

dropterm.command('project-go', 'Go to a project: its tab, or a new one', function()
  local items = {}
  for i, dir in ipairs(projects) do
    -- The row's `id` is the directory itself: it comes back as the
    -- answer's `element_id`.
    items[i] = { id = dir, label = dir:match('([^/]+)$') }
  end
  dropterm.dialog({
    kind = 'pick',
    title = 'Go to project',
    items = items,
    request_id = 'project-go',
  })
end)

dropterm.on('slot-event', function(p)
  if p.request_id ~= 'project-go' then return end
  if p.kind == 'pick:select' then
    go(p.element_id)
  end
  -- `pick:dismiss` adds nothing: no pick, no move.
end)
