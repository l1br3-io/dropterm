-- Rings a desktop notification when a pane's terminal bell rings -
-- the classic "my long job is done" doorbell for a terminal that is
-- usually hidden.
--
-- The manifest carries `activation: ["on_startup"]` so the handler is
-- registered at host start: an event never activates a lazy plugin,
-- and a plugin that is not loaded hears nothing.

local dropterm = require('dropterm')

-- The bell event carries `{ tab }` - the pane that rang. Anything in
-- the pane can ring it: `printf '\a'`, a shell completion, a build.
dropterm.on('bell', function(p)
  -- notify-send is the usual desktop notification tool; where it is
  -- missing the call just fails quietly and nothing else changes.
  os.execute(string.format(
    "notify-send 'DropTerm' 'Tab %d rang the bell' 2>/dev/null",
    p.tab))
end)
