-- A chip in the chips band that shows the ssh session a pane is in -
-- and stays out of the way otherwise.
--
-- The whole plugin is one ctx fact: `ssh_destination`, from the same
-- status mirror the host already gathers for its own chips. A band
-- view's handler runs on that mirror; no engine state is read on the
-- script's behalf, and absent facts are absent keys.

local dropterm = require('dropterm')

-- The manifest carries `activation: ["on_startup"]`: a view the host
-- cannot ask never paints, and a lazy plugin with no commands never
-- loads. Eager is the safe default for chips.
dropterm.panel_view('remote', { container = 'chips', title = 'Remote' }, function(ctx)
  local dest = ctx.ssh_destination
  if not dest or dest == '' then return nil end   -- no ssh: no chip this round
  return { rows = {
    { chip = 'remote', text = '⇅ ' .. dest, copy = dest,
      tip = 'SSH destination. Click to copy' },
  } }
end)
