-- Your own band: a slim strip at the bottom edge of the drop-down,
-- with one chip of yours in it.
--
-- The manifest declares the band: id `dock`, edge `bottom` - the band
-- appears at the bottom edge the moment the plugin is installed,
-- before any interpreter runs. The script seats a view in it by
-- naming the band's id as the view's `container` (the way a view
-- names `chips`). A band lays only while a view is seated in it.
--
-- The chip shows the pane's working directory - one fact from the
-- status mirror every band view's ctx carries - and clicking copies
-- it. Where the user puts the band (move it to the top edge, hide it,
-- resize it) is theirs, and remembered across restarts.

local dropterm = require('dropterm')

-- The view's ctx is the status mirror flattened in beside `settings`:
-- absent facts are absent keys, so no cwd means no chip this round.
dropterm.panel_view('dock-cwd', {
  container = 'dock',
  title = 'Dock',
}, function(ctx)
  if not ctx.cwd or ctx.cwd == '' then return nil end
  local name = ctx.cwd:match('([^/]+)/?$') or ctx.cwd
  return { rows = {
    { chip = 'cwd', text = '❯ ' .. name, copy = ctx.cwd,
      tip = 'Working directory. Click to copy the full path' },
  } }
end)
