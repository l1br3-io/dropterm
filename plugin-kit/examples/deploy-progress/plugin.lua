-- A demo deploy that reports progress: a command starts it, a chip
-- leads the chips band counting the steps, a small rail section names
-- the current step, and clicking the chip cancels.
--
-- The demo's clock is honest about the platform: the rail view is
-- asked at each show of the drop-down and once a second while it
-- stands, and each ask advances one step. A real plugin advances from
-- wherever its job reports instead - a build tool's output, a poll of
-- a log file, each step's completion - and the chip follows whatever
-- the script reports.

local dropterm = require('dropterm')

local TOTAL = 10
local ID = 'deploy'
local VIEW_ID = 'deploy'

local function running()
  return dropterm.state.get('open') == true
end

-- Forget the job's counters. state.set with nil deletes the key.
local function forget()
  dropterm.state.set('open', nil)
  dropterm.state.set('step', nil)
  dropterm.state.set('finished', nil)
end

-- The rail section: the step list while the job runs, the done line
-- for one round after it. Each ask is one dispatch, so the handler is
-- also what moves the job forward.
dropterm.panel_view(VIEW_ID, { container = 'right-rail', title = 'Deploy' }, function()
  if not running() then return nil end

  local step = dropterm.state.get('step') or 0
  if step < TOTAL then
    step = step + 1
    dropterm.state.set('step', step)
    dropterm.progress.advance(ID)   -- one step per ask; `by` defaults to 1
    return { kind = 'panel', rows = {
      { text = 'Step ' .. step .. ' of ' .. TOTAL .. '. Click the chip to cancel.' } } }
  end

  -- Reaching the total does not finish the item - wrap-up work is
  -- still work - so the script finishes it once (the latch keeps the
  -- next ask from finishing again), shows the done line, and forgets.
  if not dropterm.state.get('finished') then
    dropterm.state.set('finished', true)
    dropterm.progress.finish(ID)
    forget()
    return { kind = 'panel', rows = { { text = 'Deployed. ' .. TOTAL .. ' of '
      .. TOTAL .. ' steps.', style = { color = 'green', icon = '◉' } } } }
  end
  return nil
end)

-- One progress item is live at a time. Its chip leads the chips band
-- while it stands - `◐ Deploying 30%` - and `cancellable` makes the
-- click an intent instead of a copy.
dropterm.command('deploy-run', 'Start a 10-step demo deploy', function()
  if running() then return end
  dropterm.state.set('open', true)
  dropterm.state.set('step', 0)
  dropterm.progress.open(ID, { title = 'Deploying', total = TOTAL, cancellable = true })
end)

-- The cancel is an intent: the chip stays until the script calls
-- finish, which this does at once - there is nothing to wind down.
dropterm.on('slot-event', function(p)
  if p.kind == 'cancel' and p.element_id == ID and running() then
    dropterm.progress.finish(ID)
    forget()
  end
end)
