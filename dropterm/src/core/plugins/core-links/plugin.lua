-- The core links (clickable-text spec): the host's own floor,
-- restated in Lua, answered from the last seat of the link-open
-- chain. A user plugin that registers first takes any one rule over;
-- a user plugin dir named `core-links` replaces this plugin whole.

local d = require('dropterm')

-- The scheme's prefix (`ACTION_PREFIX` in `core/links.rs`), and the
-- caps: the most arguments a link may carry, and the most bytes one
-- argument's decoded value may hold (`MAX_LINK_ARGS` and
-- `MAX_LINK_ARG_BYTES` there).
local PREFIX = 'dropterm://'
local MAX_ARGS = 16
local MAX_ARG_BYTES = 256

-- True when `text` begins with `prefix`, byte for byte.
local function starts_with(text, prefix)
  return text:sub(1, #prefix) == prefix
end

-- True when `text` begins with `prefix`, the prefix's own letters in
-- any ASCII case (`has_scheme` in `core/links.rs`): a scheme reads the
-- same to the desktop in any case, so the floor tells the two it
-- decides by that way. The grammar past the scheme is unchanged and
-- lowercase only, and `parse_action` below still reads its prefix byte
-- for byte.
local function has_scheme(text, prefix)
  return text:sub(1, #prefix):lower() == prefix
end

-- `text` cut at its first `sep`: what stands before it, and the rest
-- after it, nil when `sep` never comes.
local function cut(text, sep)
  local at = text:find(sep, 1, true)
  if not at then
    return text, nil
  end
  return text:sub(1, at - 1), text:sub(at + 1)
end

-- Percent-decode a link's part (`Solarized%20(dark)` becomes `Solarized
-- (dark)`): an escape is exactly two hex digits, a decode that is not
-- UTF-8 refuses whole, and `+` is a plus, never a space. Nil when
-- refused.
local function percent_decode(text)
  local out = {}
  local at = 1
  while at <= #text do
    if text:byte(at) ~= 0x25 then
      out[#out + 1] = text:sub(at, at)
      at = at + 1
    else
      local hex = text:sub(at + 1, at + 2)
      if #hex ~= 2 or not hex:match('^%x%x$') then
        return nil
      end
      out[#out + 1] = string.char(tonumber(hex, 16))
      at = at + 3
    end
  end
  local decoded = table.concat(out)
  if not utf8.len(decoded) then
    return nil
  end
  return decoded
end

-- A `dropterm.` link's query, `key=value&key2=value2`, into the row's
-- arguments: each side decoded, a part without an `=` and an empty key
-- refused, sixteen seats and 256 bytes a decoded value at the most, a
-- key that comes again keeping its seat and taking the later value.
-- Nil when refused.
local function parse_query(query)
  local args = {}
  local seats = 0
  local rest = query
  while true do
    local part
    part, rest = cut(rest, '&')
    local key_text, value_text = cut(part, '=')
    if not value_text then
      return nil
    end
    local key = percent_decode(key_text)
    if not key or key == '' then
      return nil
    end
    local value = percent_decode(value_text)
    if not value or #value > MAX_ARG_BYTES then
      return nil
    end
    if args[key] == nil then
      if seats >= MAX_ARGS then
        return nil
      end
      seats = seats + 1
    end
    args[key] = value
    if not rest then
      return args
    end
  end
end

-- Take `dropterm://<namespace>.<rest>` apart, the grammar
-- `parse_action` in `core/links.rs` restates: the namespace ends at
-- the first dot, and only the `dropterm` namespace is looked inside,
-- its rest a palette row's name and an optional query. Answers the
-- name and its arguments, nil for anything else. A foreign namespace
-- and a malformed one answer alike here, since both pass to the
-- floor, which refuses them with one verdict.
local function parse_action(url)
  if not starts_with(url, PREFIX) then
    return nil
  end
  local namespace, rest = cut(url:sub(#PREFIX + 1), '.')
  if not rest or namespace ~= 'dropterm' then
    return nil
  end
  local name_text, query = cut(rest, '?')
  local name = percent_decode(name_text)
  if not name or name == '' then
    return nil
  end
  if query == nil then
    return name, {}
  end
  local args = parse_query(query)
  if not args then
    return nil
  end
  return name, args
end

-- True for a `file://` address, the scheme in any case, naming
-- another machine: the host part is neither empty nor `localhost`.
local function foreign_file(url)
  local host = string.match(url, '^[Ff][Ii][Ll][Ee]://([^/]*)')
  return host ~= nil and host ~= '' and host ~= 'localhost'
end

d.on('link-open', function(link)
  local url = link.url
  if has_scheme(url, PREFIX) then
    local name, args = parse_action(url)
    if name then
      d.run(name, { args = args })
      return { handled = true }
    end
    -- Any other dropterm:// address, another namespace, a malformed
    -- one, a query past the caps, the scheme written in another case,
    -- passes: nothing runs before the caps are met, its owner
    -- answers, and where no owner does the host's own floor refuses
    -- it. The scheme never leaves for the desktop from here.
    return
  end
  if foreign_file(url) then
    return { warn = 'That file is on another machine' }
  end
  d.open_url(url, { hide = true })
  return { handled = true }
end)
