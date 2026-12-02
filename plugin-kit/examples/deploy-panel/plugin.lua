-- A Panel you declare in the manifest and drive from your own code.
--
-- The manifest declares the Panel: one row, `deploy`, titled
-- "Deploy", whose palette row (under `panel/deploy`) pops it out when
-- picked, because `on_summon` names `float`. Declaring needs no
-- interpreter, so the palette row stands the moment the plugin is
-- installed.
--
-- The script adds the Panel's one member - a right-rail view. Only a
-- view in the right rail joins a Panel; naming `panel = 'deploy'`
-- spells the membership out (a view that names no Panel joins its
-- plugin's own Panel anyway).
--
-- Three commands drive the three calls the `dropterm.panels` table
-- carries: `float` pops it out wherever it was, `open` performs its
-- declared act (here a float, since that is what the manifest
-- declared), and `dock` returns it to the rail. Each answers true or
-- false; the user's own drag, dock button, and palette row keep their
-- say the whole time.

local dropterm = require('dropterm')

-- The Panel's one member: a right-rail view that joins `deploy`.
-- The rail stands behind `panel_rail_enabled` in settings (off by
-- default); summoning a Panel floats it even with the rail hidden.
dropterm.panel_view('deploy-panel', {
  container = 'right-rail',
  title = 'Deploy',
  panel = 'deploy',
}, function(ctx)
  return { kind = 'panel', rows = {
    { text = 'Deploy target: ' .. (ctx.ssh_destination or 'this machine') },
    { text = 'Bind deploy-float, or pick the panel in the palette.' },
  } }
end)

-- `float` pops the Panel out whatever it declared; the second
-- argument is the first-open suggestion, in pixels. It applies once -
-- `panels.ron` records the window from then on, and the user's drag
-- and resize win after that.
dropterm.command('deploy-float', 'Float the Deploy panel', function()
  dropterm.panels.float('deploy', { x = 40, y = 48, width = 560, height = 320 })
end)

-- `open` performs the declared act: a `reveal` Panel flashes where it
-- stands, this one (declared `float`) pops out. On an already
-- floating Panel every call only brings it to the front, so this can
-- run again and again.
dropterm.command('deploy-open', 'Open the Deploy panel (its declared act)', function()
  dropterm.panels.open('deploy')
end)

-- `dock` returns a floating Panel to the rail; on a docked one it
-- does nothing. There is no close call, because closing is docking.
dropterm.command('deploy-dock', 'Dock the Deploy panel back into the rail', function()
  dropterm.panels.dock('deploy')
end)
