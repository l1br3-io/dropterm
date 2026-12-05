-- The core links (clickable-text spec): the host's own floor,
-- restated in Lua, answered from the last seat of the link-open
-- chain. A user plugin that registers first takes any one rule over;
-- a user plugin dir named `core-links` replaces this plugin whole.

local d = require('dropterm')

-- The palette row id a `dropterm://dropterm.<name>` address names:
-- the text after the host's own namespace, cut at the arguments.
-- dropterm-scheme gives this the full parser once arguments exist.
local function name_of(url)
  local rest = string.match(url, '^dropterm://dropterm%.(.*)$')
  if not rest then
    return nil
  end
  return string.match(rest, '^([^?]*)')
end

-- True for a `file://` address naming another machine: the host part
-- is neither empty nor `localhost`.
local function foreign_file(url)
  local host = string.match(url, '^file://([^/]*)')
  return host ~= nil and host ~= '' and host ~= 'localhost'
end

d.on('link-open', function(link)
  local url = link.url
  local ns = string.match(url, '^dropterm://([%a%d%-]+)%.')
  if ns == 'dropterm' then
    d.run(name_of(url))
    return { handled = true }
  end
  -- Any other dropterm:// address, another namespace or a malformed
  -- one, passes: its owner answers, and where no owner does the
  -- host's own floor refuses it. The scheme never leaves for the
  -- desktop from here.
  if url:match('^dropterm://') then return end
  if foreign_file(url) then
    return { warn = 'That file is on another machine' }
  end
  d.open_url(url, { hide = true })
  return { handled = true }
end)
