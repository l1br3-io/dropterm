local d = require('dropterm')

-- A loopback address, any port: the shape a dev server prints.
local function local_url(url)
  return url:match('^https?://localhost[:/]') or url:match('^https?://127%.0%.0%.1[:/]')
end

-- Claim the loopback links: the browser opens and the terminal stays
-- put, since you always come straight back to it. Every other link
-- passes to the core rules, which tuck the terminal away once the
-- open lands.
d.on('link-open', function(link)
  if local_url(link.url) then
    d.open_url(link.url)
    return { handled = true }
  end
end)
