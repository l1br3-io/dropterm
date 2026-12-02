-- The plugin's own visible log: an output channel.
--
-- `dropterm.output('build')` opens a channel - a titled section in
-- the right rail that only this plugin writes to, so its lines never
-- interleave with the shared `dropterm:` log. `handle:line(text)`
-- appends a row; `handle:clear()` empties it.
--
-- The demo job streams a few honest facts about the machine. A real
-- plugin streams wherever its job reports: a build tool's output, a
-- poll of a log file. Keep targets quick - every dispatch runs under
-- the runtime's timeout machinery.
--
-- Where to look: Settings → Side Panel → Show the right side panel
-- (the rail's gate decides whether sections show; a script never
-- flips it). The channel fills host-side either way.

local dropterm = require('dropterm')

-- One handle per name: calling `output` again with the same name
-- returns the same channel. The name is a slug.
local log = dropterm.output('build')

-- The channel lives in the host, not the interpreter: a hot reload
-- keeps every line, and a script's load-time lines append to what is
-- already there - so a script that wants a clean log clears it as it
-- loads.
log:clear()

dropterm.command('log-run', 'Run the demo job and stream its log', function()
  log:line('job started ' .. os.date('%H:%M:%S'))
  local handle = io.popen('uname -s; uptime -p 2>/dev/null || uptime')
  if handle then
    for line in handle:lines() do
      log:line(line)
    end
    handle:close()
  end
  log:line('job done')
end)

dropterm.command('log-clear', 'Clear the log', function()
  log:clear()
end)
