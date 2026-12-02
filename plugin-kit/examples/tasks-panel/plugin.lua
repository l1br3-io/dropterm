-- A small task list in the right side panel: a filter field, one row
-- per task, click a row to mark it done or not done, an input dialog
-- to add. The list lives in `state`, so it survives reloads and
-- restarts.
--
-- Three surfaces in one plugin: a `panel_view` with a text field
-- (the filter), row presses (toggle done), and a `dropterm.dialog`
-- with `kind = 'input'` (add a task).

local dropterm = require('dropterm')

local VIEW_ID = 'tasks'
local MAX_TEXT = 200

-- The list is an array of { text, done } objects in state - JSON
-- shapes only. `query` and `set` are the filter field's memory; they
-- are view state, not store state, so they stay local. `set` never
-- moves: an answer repeating the same `set` never replaces the text
-- the user typed.
local function load()
  return dropterm.state.get('tasks') or {}
end

local query, set = '', 0

-- Pull a repaint now instead of waiting for the next second's ask.
local function refresh()
  dropterm.emit('status-refresh')
end

-- The view: the filter field first, the tasks that match after it.
-- With a field first, a row's own `id` (the task's index) is what its
-- press carries - the positional numbering never matters here.
dropterm.panel_view(VIEW_ID, {
  container = 'right-rail',
  title = 'Tasks',
}, function(ctx)
  local tasks = load()
  local rows = {
    { field = 'filter', placeholder = 'Filter…', value = query, set = set },
  }
  if #tasks == 0 then
    rows[#rows + 1] = { text = 'No tasks. Bind tasks-add, or pick it in the palette.' }
  end
  for i, task in ipairs(tasks) do
    if query == '' or task.text:sub(1, #query):lower() == query:lower() then
      if task.done then
        rows[#rows + 1] = { text = task.text, style = { color = 'green', icon = '◉' }, id = i }
      else
        rows[#rows + 1] = { text = task.text, style = { icon = '○' }, id = i }
      end
    end
  end
  return { kind = 'panel', rows = rows }
end)

-- Every answer a slot reports lands here: the field's changes, the
-- rows' presses, the add dialog's submit.
dropterm.on('slot-event', function(p)
  -- The filter field: its events carry the newest text in `value`.
  -- A change while an older one waits is folded into this one, so the
  -- handler always sees the latest.
  if p.slot == VIEW_ID and p.kind == 'input:change' then
    query = p.value
    refresh()
    return
  end

  -- A row press: the task's index rides as element_id (a string).
  if p.slot == VIEW_ID and p.kind == 'press' then
    local tasks = load()
    local i = tonumber(p.element_id)
    local task = i and tasks[i]
    if task then
      task.done = not task.done
      dropterm.state.set('tasks', tasks)
      refresh()
    end
    return
  end

  -- The add dialog. request_id (here 'tasks-add') is echoed on every
  -- event the dialog emits, so this branch answers this dialog alone;
  -- the panel field's input:submit carries no request_id and cannot
  -- land here.
  if p.surface == 'dialog' and p.request_id == 'tasks-add' then
    if p.kind == 'input:submit' and p.value and p.value ~= '' then
      local tasks = load()
      local text = p.value
      if #text > MAX_TEXT then text = text:sub(1, MAX_TEXT) end
      table.insert(tasks, { text = text, done = false })
      dropterm.state.set('tasks', tasks)
      refresh()
    end
    -- input:dismiss (Escape, the scrim, Cancel) adds nothing.
  end
end)

-- The add command opens the one live dialog seat.
dropterm.command('tasks-add', 'Add a task in a dialog', function()
  dropterm.dialog({
    kind = 'input',
    title = 'New task',
    placeholder = 'What needs doing?',
    request_id = 'tasks-add',
  })
end)

-- The clear command drops every done task.
dropterm.command('tasks-clear-done', 'Remove the done tasks', function()
  local tasks = load()
  local kept = {}
  for _, task in ipairs(tasks) do
    if not task.done then kept[#kept + 1] = task end
  end
  dropterm.state.set('tasks', kept)
  refresh()
end)
