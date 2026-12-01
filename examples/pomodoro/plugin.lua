-- A 25-minute focus timer that lives in the chips band: a command
-- starts it, a chip counts down beside the clock, a dialog tells you
-- when the time is up, and clicking the chip (or a second command)
-- stops it.
--
-- The timer is two numbers in `state`, so it survives a restart: the
-- chip computes what is left from the wall clock, not from ticks.

local dropterm = require('dropterm')

local DURATION = 25 * 60          -- seconds of focus
local VIEW_ID = 'pomodoro'
local REQUEST_ID = 'pomodoro-done'

local function started_at()
  return dropterm.state.get('started-at')
end

-- End the session: clear the latch and the clock. state.set with nil
-- deletes the key.
local function stop()
  dropterm.state.set('started-at', nil)
  dropterm.state.set('rang', nil)
end

-- Seconds left, or nil with no timer running.
local function remaining()
  local started = started_at()
  if not started then return nil end
  local left = DURATION - (os.time() - started)
  if left < 0 then left = 0 end
  return left
end

-- The chip. The band asks at each show of the drop-down and once a
-- second while it stands, so the countdown repaints while you see it;
-- the time-up dialog fires at the first ask past zero.
dropterm.panel_view(VIEW_ID, { container = 'chips', title = 'Pomodoro' }, function()
  local left = remaining()
  if not left then return nil end   -- no timer: the chip hides this round

  if left == 0 and not dropterm.state.get('rang') then
    dropterm.state.set('rang', true)   -- the latch: one dialog, not one per ask
    dropterm.dialog({
      title = 'Focus done',
      body = { { text = DURATION // 60 .. ' minutes are up. Take a break.',
                 style = { color = 'green' } } },
      buttons = { { id = 'break', label = 'Take a break', class = 'accent' } },
      request_id = REQUEST_ID,
    })
  end

  return { rows = {
    { chip = 'pomodoro',
      text = string.format('◐ %d:%02d', math.floor(left / 60), left % 60),
      tip = 'Focus timer. Click to stop' },
  } }
end)

-- The chip has neither `copy` nor `action`, so its click lands here as
-- chip:press - the owning plugin alone hears it.
dropterm.on('slot-event', function(p)
  if p.slot == VIEW_ID and p.kind == 'chip:press' then
    stop()
    return
  end
  -- The dialog's press and dismiss both end the session: the timer is
  -- over either way. request_id keeps this branch away from any other
  -- plugin's dialogs.
  if p.surface == 'dialog' and p.request_id == REQUEST_ID then
    if p.kind == 'press' or p.kind == 'dismiss' then
      stop()
    end
  end
end)

-- Starting over a running timer just resets the clock - simple and
-- predictable.
dropterm.command('pomodoro-start', 'Start a 25-minute focus timer', function()
  dropterm.state.set('started-at', os.time())
  dropterm.state.set('rang', nil)
end)

dropterm.command('pomodoro-stop', 'Stop the focus timer', function()
  stop()
end)
