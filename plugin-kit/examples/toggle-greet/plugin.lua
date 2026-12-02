-- Settings rows that change behavior: a boolean toggle, an enum
-- choice strip, an array and an object, read back from the dispatch.
--
-- The manifest declares four rows - `loud` (a boolean, the Plugins
-- page renders a toggle), `flavor` (an enum, the row carries the
-- closed `enum` list and the page renders a choice strip), `extras`
-- (an array, a JSON text area) and `signature` (an object, a JSON
-- text area). All render with no interpreter alive; a save writes the
-- store and pushes the values to the host.
--
-- Every dispatch carries the dispatching plugin's settings: the
-- greet command reads them and greets accordingly. Flip the toggle or
-- the strip, or edit the JSON areas, on Settings' Plugins page - no
-- reload needed, the next dispatch sees the new values.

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
  -- An array row arrives as a Lua sequence and an object row as a
  -- hash table: the JSON text areas, parsed.
  for _, extra in ipairs(settings['extras'] or {}) do
    dropterm.send_text(tostring(extra) .. '\n')
  end
  local signature = settings['signature']
  if type(signature) == 'table' and signature.name then
    dropterm.send_text((signature.prefix or '--') .. ' ' .. signature.name .. '\n')
  end
end)
