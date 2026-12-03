---
redirect_from:
  - /bands/
---

# Bands and chips

Bands are the slim strips at the top and bottom edges of the drop-down's column. They are panel containers, like the right rail, where a plugin's views lay **chips**: small labeled items that copy a value, run one host action, or report a press. DropTerm's own chips fill one band out of the box: the foreground process, the working directory, the git branch, the last command, the scrolled-back lines, the clock, and the missed-activity mark. They are one Lua plugin embedded in the binary (`core-chips`); everything it does is on this page. The tab strip is a band too: Lua can lay widgets beside the tabs, decorate them, and act on them.

The [plugins page](plugins.md) covers the runtime these scripts run on: the host, hot reload, timeouts, and the trust model. Every log line this page quotes follows the log's `dropterm: plugins: ` prefix. The Lua examples assume `local dropterm = require('dropterm')` at the top of the script ([the runtime](plugins.md#the-runtime)).

## Declaring a band

A plugin declares a band in its manifest with one key, `bands`, a list:

```json
{
  "bands": [
    { "id": "build", "edge": "top" }
  ]
}
```

| Key | Holds |
|---|---|
| `id` | a slug: lowercase letters, digits, hyphens, up to 64 characters |
| `edge` | the band's edge: `top`, `bottom`, or `free`. `free`, the default, is the edge opposite the screen anchor |

A band that breaks a rule is skipped and the plugin still loads. The checks run in the order a reader meets the keys, so a row carrying several faults costs one line, the first:

- The id: `<plugin>: a declared band is missing its 'id'; skipping the band`, `<plugin>: a declared band has an 'id' that is not a string; skipping the band`, or, for an id outside the slug shape, `<plugin>: band '<id>' has an id that would not register: names are lowercase slugs (letters, digits, hyphens) up to 64 characters; skipping the band`.
- `tab-strip` is reserved for the tab strip's own band: `<plugin>: band 'tab-strip' is the shell's own id; skipping the band`.
- The edge: `<plugin>: band '<id>' has an 'edge' that is not 'top', 'bottom', or 'free'; skipping the band`.

A key the band does not know is not a fault: one line each (`<plugin>: ignoring unknown band key '<key>'`), and the band still declares. A `bands` that is not an array is one line (`<plugin>: ignoring the 'bands' key: it is not an array`), and so is a row that is not an object (`<plugin>: a declared band is not an object; skipping the band`). An id declared twice in one manifest keeps the first: `<plugin>: band '<id>' declared twice; keeping the first`. Two plugins declaring one id: the scan runs in plugin id order, so the lowest plugin's declaration stands, at no line.

The id is the word a view seats under, and the user's controls address it. The palette carries one row per band, shown or hidden: `Toggle the chips band` on `Ctrl+Shift+B`, `Toggle the tab bar` on `Ctrl+Shift+J` (the way back once the tab strip's own menu hid it, gear and all), and every other band's row unbound until the user binds it. A right-click on a band opens its menu (Move to top, Move to bottom, Hide, New Tab, Pasted Images…, Settings…), and its handle drag-resizes it. What the user makes of a band (hide, move to the other edge, resize) is remembered across restarts in `panels.ron`. No config key governs a band.

## Seating a view in a band

`dropterm.panel_view(view_id, config, handler)` is the registration verb ([panel views](plugins.md#panel-views)), and its `container` word names the surface:

| `container` | The surface |
|---|---|
| `right-rail` | the right rail, the one container v1 had |
| `left-rail` | the left rail, the right rail's twin behind its own gate |
| `tab-strip` | the tab strip's band. The view's chips lay after the last tab row, inside the strip's scrolling row area |
| a declared band's id, as `chips` | that band |

Any other word costs one line and takes no seat: `panel_view 'x' rejected: the container 'nowhere' is not 'right-rail', 'left-rail', 'tab-strip', or a band a manifest declares`. A missing or empty `title` is refused the same way.

One id holds one seat across the four. Registering it again on another surface moves it, logged (`panel_view 'x' replaced (one live seat, moved from 'right-rail' to 'chips')`), and the new registration is the last of its band's views.

A band lays only while a view is seated in it. It stands as tall as its chips need: chips that do not fit one row wrap onto the next, up to half the column, and past the cap the longest chip on the row elides, then chips drop from the end. The height you drag a band to is its minimum. The band stays there when its view paints nothing, and shrinks back to it when its chips fit fewer rows. The terminal loses a row whenever the chips spill onto a new one, as they may when a command starts running or you scroll back, and gains it back when they fit again; to hold the room, drag the band a row taller. The `chips` band also lays while one of the shell's own chips stands, a plugin's progress item or a paste's refusal.

## Chips

A chip is a panel row carrying the key `chip`. It has seven keys, a closed set:

| Key | Holds |
|---|---|
| `chip` | the chip's id: a non-empty string, unique inside its view, and the press event's `element_id` |
| `text` or `spans` | the label: exactly one of the two. `text` is plain; `spans` is the [typed answers](plugins.md#typed-answers) span list, each span with its own class and style |
| `badge` | optional: a small trailing label (a count, a state word) |
| `tip` | optional: the hover tip |
| `class` | optional: the style hook, the chip's `chip.<class>` rule ([styling](styling.md#the-addressable-tree)) |
| `copy` | optional: clicking copies this value to the clipboard |
| `action` | optional: clicking runs one host action. The closed set holds one word today, `scroll_to_bottom` |

`copy` and `action` never stand together: a click does one thing. A wrong shape costs the answer one line and rejects it, so the view keeps its prior content: a key outside the seven, a key of the wrong type, `text` and `spans` both or neither, `copy` and `action` both, an `action` word outside the set, an empty `chip`, or two chips of one view sharing an id.

Two of the embedded plugin's views, the core clock with its copy value and the scrolled chip:

```lua
dropterm.panel_view('clock', { container = 'chips', title = 'Clock' }, function(ctx)
  return { rows = {
    { chip = 'clock', text = '◷ ' .. ctx.clock, copy = ctx.clock,
      tip = 'Click to copy' },
  } }
end)

-- The scrolled chip: shown only off the bottom, its click the jump
dropterm.panel_view('scrolled', { container = 'chips', title = 'Scrolled' }, function(ctx)
  local lines = ctx.scrolled_back
  if not lines or lines == 0 then return nil end
  return { rows = {
    { chip = 'scrolled', text = '↑' .. lines, class = 'scrolled',
      tip = 'Scrolled back ' .. lines .. ' lines. Click to jump to bottom.',
      action = 'scroll_to_bottom' },
  } }
end)
```

### What a click does

| The chip carries | A click |
|---|---|
| `copy` | the shell writes the value to the clipboard, and the chip shows `✓` in place of its label for 800 ms. Nothing reaches Lua |
| `action` | the shell runs it: `scroll_to_bottom` jumps the active terminal to its bottom. Nothing reaches Lua |
| neither | the shell sends the owning plugin's handler a `slot-event` of kind `chip:press`, and nobody else's: exactly the four keys `{ surface = 'panel', slot = <the view id>, element_id = <the chip id>, kind = 'chip:press' }` |

A view docked in the strip band lays a widget beside the tabs the same way; this one's chip has no verb, so its click is the plugin's own:

```lua
local busy = false
dropterm.panel_view('build', {
  container = 'tab-strip',
  title = 'Build',
}, function()
  return { rows = {
    { chip = 'build', text = busy and 'building…' or 'ok',
      tip = 'The build widget' },
  } }
end)
```

## The band view's ctx

A view seated in a band, the `tab-strip` band too, receives the status mirror flattened into its ctx beside `settings`. A view in the right rail receives `settings` alone. The mirror is what the tick already gathered for the chips: no engine state is read on a script's behalf, and absent facts are absent keys:

`home`, `cwd`, `reported_cwd` (`{host, path}`, the shell's OSC 7 report), `hostname`, `shell`, `profile_name`, `zoom_adj`, `zoom_step_mul_100`, `foreground`, `branch`, `grid` (`{cols, rows}`), `spawn_grid`, `tab_position` (`{index, total}`), `clock`, `running_elapsed` (seconds), `frozen` (`{name, duration_seconds}`), `exit_status`, `scrolled_back`, `pasted`, `progress` (`{state, value}`), `program_status` (`{state, progress}`), `ssh_destination`, `missed_activity`.

`shell`, `zoom_adj`, `zoom_step_mul_100`, and `missed_activity` are always there; the rest stand only when the terminal has the fact. The core command chip reads three of them. On Windows the running fact is the shell's own `C` mark - the prompt zone - and the exit verdict comes from its `D` mark, PowerShell reporting both; a shell that reports nothing shows the chip without them, no elapsed and no verdict (cmd and Git Bash, [known issues](known-issues.md)):

```lua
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

-- The command chip (core-chips): the live elapsed, the frozen pair,
-- the failed exit in the attention class
local ATTENTION = { class = 'attention' }

dropterm.panel_view('command', { container = 'chips', title = 'Command' }, function(ctx)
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
```

## When a band view is asked

Every registered view, in the rail and in the bands, is asked together in one interpreter trip. A trip fires:

- when the registry changes: once at launch, so the first summon paints chips, and again whenever the set of registered views changes, shown or hidden;
- at each show: one ask lands when a hidden drop-down is shown;
- while shown, when the status mirror changed since the last trip, and never sooner than 250 ms after the previous ask. Only a registry holding a view seated in a band reads the mirror, since a rail view does not;
- while shown, once a second regardless, so a view that polls its own state (`io.popen`, a file) refreshes with no input change;
- while shown, when a script pulls: `dropterm.emit('status-refresh', {}).

Hidden, none of the last four fires: the bands keep what they show until the next summon.

Each trip runs under the plugins runtime's soft bound (100 ms) and hard cap (1 s). A trip past the soft bound is stale: its answers are discarded and every view keeps what it shows. Past the hard cap the interpreter reloads and registrations re-run, and the bands keep their content across the gap. A handler that raises, or answers an unusable shape, costs one line and the view keeps its prior content. A `nil` answer is a fresh answer of nothing: the view hides until an answer comes back.

## Styling a chip

Three element names address a chip ([styling](styling.md#the-addressable-tree)): `chip` for every chip, and the two classes the core chips wear, `chip.attention` and `chip.scrolled`. The host's builtin layer holds a rule for each: the failed command's chip and the missed-activity mark paint in the `attention` token (the scheme's red), the scrolled-back chip in `bright_black`. A plugin's own `chip.<class>` rule restyles the chips carrying that class, by ordinary cascade.

## The core chips

`core-chips` is one plugin embedded in the binary. It is never written to your plugins dir, it declares no setting and no profile (so it has no card on the Plugins page), and it loads before every plugin in that dir. Its seven views sit in the band `chips`, one chip each: `process`, `cwd`, `branch`, `command`, `scrolled`, `clock`, and `activity`.

To replace one chip, register a view with its id in the `chips` band. The later registration takes the seat whatever the plugin ids' order, and one line names it: `panel_view 'clock' replaced (one live seat)`. To replace the whole set, put a plugin dir named `core-chips` in your plugins dir: it shadows the embedded one whole, at one line (`core-chips: shadowed whole by the user's plugin dir with its id`), and the embedded script never runs.

## Acting on tabs: `dropterm.tabs`

The `tabs` table, `dropterm.tabs`, holds seven verbs, so a plugin can act on the tabs and build its own tab UI anywhere, say in the rail. Each verb is checked at the call against the tab list the shell last pushed. A wrong-shaped argument, an id the list does not hold, or a `move` index outside the list answers `false` with one line naming the verb and the reason (`dropterm.tabs.select dropped: no tab has the id 9`); nothing raises. A good call answers `true`, and the shell applies it the way the tab strip's own controls do. None is gated.

| Verb | Does |
|---|---|
| `new` | `dropterm.tabs.new([profile])` opens a tab: the plain default spawn, or the named profile's |
| `select` | `dropterm.tabs.select(id)` activates the tab |
| `close` | `dropterm.tabs.close(id)` closes the tab through the close gate: a pinned tab is refused, and a running command may be asked about |
| `rename` | `dropterm.tabs.rename(id, title)` is the user's rename, which wins over every plugin's title. An empty title clears it |
| `duplicate` | `dropterm.tabs.duplicate(id)` opens a copy: a fresh plain shell in the tab's directory, landed after the active tab |
| `move` | `dropterm.tabs.move(id, index)` moves the tab to `index`, counted from 1 as Lua counts. A pinned tab refuses |
| `pin` | `dropterm.tabs.pin(id)` toggles the tab's pin |

Three refusals only the shell can know cost one line there, and nothing moves: a tab closed since the list was pushed (`tabs select dropped: tab 9 is gone`), a pinned tab's move (`tabs move dropped: tab 3 is pinned`), or a profile the config does not carry (`tabs new dropped: no profile named web`).

## Decorating tabs: `dropterm.tab_chips`

`dropterm.tab_chips(handler)` registers the tab strip's decoration source: one seat, and a replacement is logged. The `tab_chips` handler receives the tab list as an array, each row `{ id, title, cwd, profile }`, where `title` is the tab's raw OSC 0/2 report and `cwd` and `profile` stand only when the tab has them. It returns, per tab id, a table of `{ badge?, class?, tip? }`:

```lua
-- The strip's decoration source: a badge, a class, a tip; never the label
dropterm.tab_chips(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    if tab.title == 'ssh' or tab.title:match('^ssh ') then
      out[tab.id] = { badge = 'remote', tip = 'A remote shell' }
    end
  end
  return out
end)
```

The label is always the tab's own title. A `text` key in an entry, or any other key, costs one line and that tab keeps its prior decoration. A tab the answer leaves out, or gives an empty entry, wears nothing. One source decorates the whole strip, and no interaction rides it.

A tab reads `Terminal N` until a provider names it, and a manual rename always wins. The provider is `dropterm.tab_title` ([script tab titles](tab-titles.md)); this is the whole recipe for the titles the old `Shell` mode gave:

```lua
-- A plugin that names tabs the way the old `Shell` mode did
dropterm.tab_title(function(tab)
  return (tab.title ~= '' and tab.title) or nil
end)
```

## Retired: `dropterm.status_segment`

`dropterm.status_segment` is retired: a plugin calling it costs one line naming the retirement and nothing renders, and a status chip is a panel view in the `chips` band.
