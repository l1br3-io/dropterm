-- A chip in the chips band that stands while a command runs - in any
-- tab, shown or hidden - and clears the moment it ends.
--
-- The whole plugin is two events and one view: `command-started`
-- raises a plugin-local flag, `child-exit` clears it, and a band view
-- answers a chip while the flag stands. One flag serves the fleet:
-- the chip says a command is running, not which one - the status
-- mirror's `foreground` fact names the program per pane.

local dropterm = require('dropterm')

-- The manifest carries `activation: ["on_startup"]`: an event
-- listener has to stand before the first prompt, and an event never
-- activates a lazy plugin.
local running = false

dropterm.on('command-started', function()
  running = true
end)

dropterm.on('child-exit', function()
  running = false
end)

dropterm.panel_view('command-watch', { container = 'chips', title = 'Running' }, function()
  if not running then return nil end   -- nothing running: no chip this round
  return { rows = {
    { chip = 'command-watch', text = '▶ running',
      tip = 'A command is running somewhere. It clears when the command ends' },
  } }
end)
