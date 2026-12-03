-- The core chips (panel-bands spec): the app's own chrome as a plugin.
-- Seven views, one chip each, seated in the band `chips` this
-- plugin's manifest declares. Every chip reads the status mirror the
-- host flattens into a band view's ctx, beside `settings`.
--
-- A user plugin may take any one chip's seat by registering a view
-- with its id, and a user plugin dir named `core-chips` replaces
-- this plugin whole.

local d = require('dropterm')

-- A duration as the old band wrote it: `0:04`, `2:41`, and `1:00:00`
-- past the hour.
local function format(seconds)
  seconds = math.floor(seconds)
  local hours = math.floor(seconds / 3600)
  local minutes = math.floor((seconds % 3600) / 60)
  local secs = seconds % 60
  if hours > 0 then
    return string.format('%d:%02d:%02d', hours, minutes, secs)
  end
  return string.format('%d:%02d', minutes, secs)
end

-- The process chip: the foreground program with a filled disc, or the
-- idle shell with a ring.
d.panel_view('process', { container = 'chips', title = 'Process' }, function(ctx)
  local name = ctx.foreground
  if not name or name == '' then
    local shell = ctx.shell or ''
    return { rows = {
      { chip = 'process', text = '○ ' .. (string.match(shell, '([^/]+)$') or shell),
        copy = shell, tip = 'The shell. Click to copy its name' },
    } }
  end
  return { rows = {
    { chip = 'process', text = '● ' .. name, copy = name,
      tip = 'Foreground process: ' .. name .. '. Click to copy' },
  } }
end)

-- The directory chip: the shell's own OSC 7 report outranks the
-- guessed cwd, and reads `host:path` on another host. The copy is
-- always the whole path.
d.panel_view('cwd', { container = 'chips', title = 'Directory' }, function(ctx)
  local path = ctx.cwd
  local report = ctx.reported_cwd
  if report and report.path and report.path ~= '' then
    path = report.path
    if report.host and report.host ~= '' and report.host ~= ctx.hostname then
      path = report.host .. ':' .. path
    end
  end
  if not path or path == '' then return nil end
  local home = ctx.home
  local shown = path
  if home and home ~= '' and path:sub(1, #home) == home then
    shown = '~' .. path:sub(#home + 1)
  end
  return { rows = {
    { chip = 'cwd', text = '⌂ ' .. shown, copy = path,
      tip = 'Working directory. Click to copy the full path' },
  } }
end)

-- The branch chip: the cwd's git branch, absent outside a repository.
d.panel_view('branch', { container = 'chips', title = 'Branch' }, function(ctx)
  local branch = ctx.branch
  if not branch or branch == '' then return nil end
  return { rows = {
    { chip = 'branch', text = '⎇ ' .. branch, copy = branch,
      tip = 'Git branch: ' .. branch .. '. Click to copy' },
  } }
end)

-- The command chip (core-chips): the live elapsed, the frozen pair,
-- the failed exit in the attention class.
d.panel_view('command', { container = 'chips', title = 'Command' }, function(ctx)
  local name, seconds
  if ctx.running_elapsed then
    name, seconds = ctx.foreground, ctx.running_elapsed
  elseif ctx.frozen then
    name, seconds = ctx.frozen.name, ctx.frozen.duration_seconds
  else
    return nil
  end
  local failed = ctx.exit_status ~= nil and ctx.exit_status ~= 0
  return { rows = {
    { chip = 'command', text = '⧗ ' .. name .. ' ' .. format(seconds),
      class = failed and 'attention' or nil,
      copy = failed and tostring(ctx.exit_status) or name,
      tip = failed and 'Last command failed. Click to copy the code.'
        or 'Click to copy the name' },
  } }
end)

-- The scrolled chip: shown only off the bottom, its click the jump.
d.panel_view('scrolled', { container = 'chips', title = 'Scrolled' }, function(ctx)
  local lines = ctx.scrolled_back
  if not lines or lines == 0 then return nil end
  return { rows = {
    { chip = 'scrolled', text = '↑' .. lines, class = 'scrolled',
      tip = 'Scrolled back ' .. lines .. ' lines. Click to jump to bottom.',
      action = 'scroll_to_bottom' },
  } }
end)

-- The clock chip.
d.panel_view('clock', { container = 'chips', title = 'Clock' }, function(ctx)
  if not ctx.clock then return nil end
  return { rows = {
    { chip = 'clock', text = '◷ ' .. ctx.clock, copy = ctx.clock,
      tip = 'Click to copy' },
  } }
end)

-- The activity chip: the mark that output landed while the terminal
-- was hidden, in the attention class. It clears when the user touches
-- the terminal.
d.panel_view('activity', { container = 'chips', title = 'Activity' }, function(ctx)
  if not ctx.missed_activity then return nil end
  return { rows = {
    { chip = 'activity', text = '●', class = 'attention',
      tip = 'Output landed while the terminal was hidden' },
  } }
end)

-- The pasted chip (py-6 revival): the tab's paste ledger count,
-- pluralized, absent at zero — the visibility is the conditionality.
-- Its click is the images panel's door.
d.panel_view('pasted', { container = 'chips', title = 'Pasted images' }, function(ctx)
  local count = ctx.pasted
  if not count or count == 0 then return nil end
  local noun = count == 1 and 'image' or 'images'
  return { rows = {
    { chip = 'pasted', text = '▦ ' .. count .. ' ' .. noun,
      tip = count .. ' pasted ' .. noun .. '. Click to open the images panel.',
      action = 'open_images_panel' },
  } }
end)
