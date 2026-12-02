-- Two commands that retype the current selection in a different case,
-- reached from the terminal's context menu (or a bound chord).
--
-- The manifest's `menu` rows put the commands on the context menu,
-- each with `when: 'selection'` so the rows show only when text is
-- selected. A menu run's handler receives `{ tab, selection, word,
-- cwd }` - here the selection is what matters.

local dropterm = require('dropterm')

-- A selection can span rows; send_text is raw input, so the newlines
-- are folded to spaces first - one typed line, one command.
local function flatten(text)
  return (text:gsub('[\r\n]+', ' '))
end

dropterm.command('selection-upper', 'Paste the selection in upper case', function(p)
  if p.selection and p.selection ~= '' then
    dropterm.send_text(flatten(p.selection):upper() .. '\n')
  end
end)

dropterm.command('selection-lower', 'Paste the selection in lower case', function(p)
  if p.selection and p.selection ~= '' then
    dropterm.send_text(flatten(p.selection):lower() .. '\n')
  end
end)
