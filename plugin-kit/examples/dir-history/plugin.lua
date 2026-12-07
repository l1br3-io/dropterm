-- A step back: the directory a tab left, one command away. Each tab
-- remembers where it came from, and one command `cd`s it back there,
-- the way `cd -` does.
--
-- `cwd-changed` is what makes this work with nothing on screen: the
-- tick that polls each pane reports every move, in a hidden tab as in
-- the active one, so the history grows while no surface is shown. The
-- manifest carries `activation: ["on_startup"]` for that reason - an
-- event never activates a lazy plugin.

local dropterm = require('dropterm')

-- The history lives in the plugin's own store, one pair per tab:
-- `last:<tab>` is where the tab works now, `prev:<tab>` where it was
-- before its last move.
local function remember(tab, cwd)
  local history = dropterm.state.get('history') or {}
  local last = history['last:' .. tab]
  if last and last ~= cwd then
    history['prev:' .. tab] = last
  end
  history['last:' .. tab] = cwd
  dropterm.state.set('history', history)
end

dropterm.on('cwd-changed', function(p)
  remember(p.tab, p.cwd)
end)

-- A directory may hold a space or an apostrophe; quoted this way the
-- shell reads it as one argument.
local function quoted(path)
  return "'" .. path:gsub("'", "'\"'\"'") .. "'"
end

-- A press dispatches with `{ tab }` - the pane the command ran on.
-- send_text writes there as if typed, so the line ends with \n to run.
-- A tab that never moved has nothing to go back to, and nothing types.
dropterm.command('dir-back', 'Return this tab to the directory it left', function(p)
  local history = dropterm.state.get('history') or {}
  local prev = history['prev:' .. p.tab]
  if prev then
    dropterm.send_text('cd ' .. quoted(prev) .. '\n')
  end
end)
