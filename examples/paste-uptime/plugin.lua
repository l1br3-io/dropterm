-- The smallest useful plugin: one command that types the system
-- uptime into the pane the chord was pressed on.
--
-- The manifest declares the command, so its row shows on the
-- Keybindings page and in the command palette before the script has
-- ever run; this registration is what the row dispatches to.

local dropterm = require('dropterm')

-- A press dispatches with `{ tab }` - the pane the chord landed on.
-- send_text writes there as if typed, so the line ends with \n to run.
-- io.popen returns as soon as uptime does; keep targets in a command
-- handler this quick (the timeout machinery bounds every dispatch).
dropterm.command('paste-uptime', 'Paste the system uptime into the pane', function(p)
  local handle = io.popen('uptime -p 2>/dev/null || uptime')
  local line = handle and handle:read('*l') or ''
  if handle then handle:close() end
  if line ~= '' then
    dropterm.send_text(line .. '\n')
  end
end)
