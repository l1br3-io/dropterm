local d = require('dropterm')

-- Refuse one action from links, and let the core rules cover the rest.
d.on('link-open', function(link)
  if link.url == 'dropterm://dropterm.quit' then
    return { warn = 'quit is refused from a link' }
  end
end)
