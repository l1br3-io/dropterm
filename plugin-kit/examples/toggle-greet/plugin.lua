-- Settings rows that change behavior: a boolean toggle and an enum
-- choice strip, read back from the dispatch.
--
-- The manifest declares two rows - `loud` (a boolean, the Plugins
-- page renders a toggle) and `flavor` (an enum, the row carries the
-- closed `enum` list and the page renders a choice strip). Both
-- render with no interpreter alive; a save writes the store and
-- pushes the values to the host.
--
-- Every dispatch carries the dispatching plugin's settings: the
-- greet command reads them and greets accordingly. Flip the toggle or
-- the strip on Settings' Plugins page - no reload needed, the next
-- dispatch sees the new values.

local dropterm = require('dropterm')

-- One greeting per flavor; the settings value picks the line.
local GREETINGS = {
  formal = 'Good evening. The terminal awaits.',
  casual = "hey! what's up?",
  kernely = 'greetings, user. /proc/self reports all systems nominal.',
}

dropterm.command('greet', 'Greet the pane', function(p, s)
  local settings = s and s.settings or {}
  local flavor = settings['flavor'] or 'formal'
  local line = GREETINGS[flavor] or GREETINGS.formal
  -- The toggle: a boolean row arrives as true or false.
  if settings['loud'] then
    line = string.upper(line) .. '!'
  end
  dropterm.send_text(line .. '\n')
end)
