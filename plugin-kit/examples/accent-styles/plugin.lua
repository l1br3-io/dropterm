-- Restyling what DropTerm paints, from both sources a plugin has.
--
-- The manifest's `styles` array carries two rules that hold from
-- launch, with no interpreter alive: the active tab wears the scheme's
-- accent and bold, and the scrolled-back chip is bright yellow with an
-- arrow. Manifest sheets rebuild on every hot reload.
--
-- The script adds the runtime verb: `dropterm.styles(...)` replaces
-- this plugin's whole runtime sheet at call, repaints what it touches,
-- and dies with the interpreter on teardown. It cannot see the
-- manifest sheet - the two stack, the manifest's rules ordered first -
-- so `style-red` changes only the runtime half, and `style-restore`
-- re-asserts the manifest's own two rules as the runtime sheet.

local dropterm = require('dropterm')

-- The manifest's two rules, spelled as a runtime sheet, so
-- `style-restore` can put the look back whatever `style-red` changed.
local MANIFEST_LOOK = {
  { selector = 'tab.active', declarations = { color = 'accent', ["font-weight"] = 'bold' } },
  { selector = 'chip.scrolled', declarations = { color = 'bright_yellow', icon = '↑' } },
}

-- A theme token or a #rrggbb both paint; `red` is the ANSI word.
dropterm.command('style-red', 'Restyle the active tab red from script', function()
  dropterm.styles({
    { selector = 'tab.active', declarations = { color = 'red' } },
  })
end)

dropterm.command('style-restore', 'Restore the manifest look', function()
  dropterm.styles(MANIFEST_LOOK)
end)
