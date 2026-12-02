-- A dialog that asks with a single-select list: the `pick` kind.
--
-- The command opens the dialog; the answer arrives as a `slot-event`
-- whose `element_id` carries the chosen row's `id`. This demo logs
-- the pick - the comment in the handler marks where a real plugin
-- acts. Escape, the scrim, or a focus escape answers `pick:dismiss`
-- instead, and this script adds nothing there.
--
-- One gotcha worth spelling out: the pane-writing verb, `send_text`,
-- drops inside a `slot-event` - the event carries no pane for it to
-- write to. A real plugin acts on the pick through surfaces that work
-- from every handler: `state`, a progress item, a channel.
--
-- `request_id` is echoed on every event the dialog emits, so this
-- branch answers this dialog alone - the same guard tasks-panel uses
-- for its input dialog.

local dropterm = require('dropterm')

dropterm.command('deploy-ask', 'Ask where to deploy, then type the line', function()
  dropterm.dialog({
    kind = 'pick',
    title = 'Deploy where?',
    items = {
      { id = 'staging', label = 'Staging' },
      { id = 'prod', label = 'Production', class = 'danger' },
    },
    request_id = 'deploy-where',
  })
end)

dropterm.on('slot-event', function(p)
  if p.request_id ~= 'deploy-where' then return end
  if p.kind == 'pick:select' then
    -- The chosen row's `id` is `element_id`. A real plugin acts here -
    -- through `state`, `progress`, or an output channel, which all
    -- work from every handler (`send_text` would drop).
    print('deploy-where: picked ' .. p.element_id)
  end
  -- `pick:dismiss` adds nothing: no pick, no line.
end)
