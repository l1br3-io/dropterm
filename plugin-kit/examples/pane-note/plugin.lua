-- A chip in the chips band carrying what a pane last said - any
-- program or prompt inside a pane can set it, and the empty value
-- clears it.
--
-- The whole plugin is one event and one view: `user-var-changed`
-- carries a variable a pane's program declared (the OSC 1337
-- SetUserVar report), the handler keeps the newest `NOTE`, and a band
-- view answers a chip while one stands. One note serves the fleet: the
-- chip says what a pane last said, not which pane said it.

local dropterm = require('dropterm')

-- The manifest carries `activation: ["on_startup"]`: an event
-- listener has to stand before the first prompt, and an event never
-- activates a lazy plugin.
local note = nil

dropterm.on('user-var-changed', function(p)
  if p.name ~= 'NOTE' then return end   -- another variable: not ours
  if p.value == '' then
    note = nil   -- the empty value clears: there is no unset
  else
    note = p.value
  end
end)

dropterm.panel_view('pane-note', { container = 'chips', title = 'Note' }, function()
  if not note then return nil end   -- no note: no chip this round
  return { rows = {
    { chip = 'pane-note', text = note, copy = note,
      tip = 'What a pane last said. Click to copy' },
  } }
end)
