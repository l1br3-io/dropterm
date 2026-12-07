-- A command that runs off the plugin thread, and reports back as an
-- event.
--
-- `dropterm.spawn(command, { event = '...' })` starts the command
-- through the system shell on a thread of its own and answers the
-- job's id at once. The handler that called it is over long before
-- the command ends. When it ends, the result arrives as an ordinary
-- event under the name `spawn` was given: the job's id, its exit
-- code, what it wrote to each stream, and whether the timeout ended
-- it.
--
-- Nothing reserves the event name: every handler under it, in every
-- loaded plugin, hears the result. This one carries the plugin's own
-- id, so it crosses no other plugin's.
--
-- Where to look: Settings → Side Panel → Show the right side panel
-- (the rail's gate decides whether sections show; a script never
-- flips it). The channel fills host-side either way.

local dropterm = require('dropterm')

-- One handle per name: calling `output` again with the same name
-- returns the same channel. The name is a slug.
local log = dropterm.output('job')

-- The channel lives in the host, not the interpreter: a hot reload
-- keeps every line, and a script's load-time lines append to what is
-- already there - so a script that wants a clean log clears it as it
-- loads.
log:clear()

-- No `timeout` is given, so the default 30 seconds holds. A refused
-- call answers nil and says why in the shared log, so there is no
-- start row to write.
dropterm.command('job-spawn', 'Start a two-second job and report when it ends', function()
  local id = dropterm.spawn('sleep 2; echo done', { event = 'job-spawn-done' })
  if id then
    log:line('job ' .. id .. ' started')
  end
end)

-- The result handler. The manifest's `on_startup` has the script
-- loaded before any job starts, so the handler stands when the result
-- lands; a job that outlives a reload reports to the reloaded script
-- just the same.
dropterm.on('job-spawn-done', function(p)
  -- A channel row is one line: the command's trailing newline goes.
  local wrote = (p.stdout:gsub('%s+$', ''))
  local how = p.timed_out and 'timed out' or ('exited ' .. p.exit_code)
  log:line(string.format('job %d %s, wrote: %s', p.id, how, wrote))
end)
