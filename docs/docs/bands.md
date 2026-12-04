---
title: Bands and chips
sidebar_label: Bands and chips
hide_title: true
description: "The chips band and any band a plugin declares: the chip's keys and its click, the ctx a chip reads, `dropterm.tabs`, `dropterm.tab_chips`."
---
# Bands and chips

Bands are the slim strips at the drop-down column's top and bottom edges: panel containers, like the right rail, where a plugin's views lay **chips** - labeled items that copy a value, run one host action, or report a press. DropTerm's own chips (process, directory, branch, last command, scrolled-back lines, clock, missed-activity mark, pasted images) fill one band out of the box: one Lua plugin embedded in the binary, `core-chips`, all of it on this page. The tab strip is a band too: Lua lays widgets beside the tabs, decorates, fills, acts. [plugins](plugins.md) covers the runtime; quoted log lines follow `dropterm: plugins: `; examples assume `require('dropterm')` ([the runtime](plugins.md#the-runtime)).

## Declaring a band

A plugin declares a band in its manifest with one key, `bands`, a list:

```json
{ "bands": [ { "id": "build", "edge": "top" } ] }
```

| Key | Holds |
|---|---|
| `id` | a slug: lowercase letters, digits, hyphens, up to 64 characters |
| `edge` | the band's edge: `top`, `bottom`, or `free` - `free`, the default, is the edge opposite the screen anchor |

A rule-breaking band is skipped, the plugin still loads; several faults cost one line, the first:

| The fault | The line says |
|---|---|
| id missing, not a string, or outside the slug shape | `a declared band is missing its 'id'` / `not a string` / `band '<id>' has an id that would not register: names are lowercase slugs (letters, digits, hyphens) up to 64 characters; skipping the band` |
| the id `tab-strip` | `band 'tab-strip' is the shell's own id; skipping the band` |
| `edge` outside the three | `band '<id>' has an 'edge' that is not 'top', 'bottom', or 'free'; skipping the band` |
| an unknown key | `ignoring unknown band key '<key>'` - the band still declares |
| `bands` not an array / a row not an object | `ignoring the 'bands' key: it is not an array` / `a declared band is not an object; skipping the band` |
| an id declared twice in one manifest | keeps the first: `band '<id>' declared twice; keeping the first` |
| two plugins declaring one id | the scan runs in plugin id order, so the lowest plugin's declaration stands, at no line |

The id is the word a view seats under and the user's controls address: one palette row per band (`Toggle the chips band` on `Ctrl+Shift+B`; `Toggle the tab bar` on `Ctrl+Shift+J` - the way back once the strip's menu hid it; others unbound until bound), a right-click menu (Move to top/bottom, Hide, New Tab, Pasted Images…, Settings…), a drag-resizing handle. The user's arrangement persists in `panels.ron`; no config key governs a band.

## Seating a view in a band

`dropterm.panel_view` registers; `container` names the surface (full table: [panel views](plugins.md#panel-views)) - `right-rail`, `left-rail`, `tab-strip` (chips lay after the last tab row, inside the strip's scrolling row area), or a declared band's id. Another word: one line, no seat (`panel_view 'x' rejected: the container 'nowhere' is not 'right-rail', 'left-rail', 'tab-strip', or a band a manifest declares`); so a missing or empty `title`. One id, one seat across the four: re-registering moves it, logged; the new registration is the last of its band's views.

A band lays only while a view is seated in it, as tall as its chips need: chips wrap onto the next row up to half the column; past the cap the longest elides, then chips drop from the end. The dragged height is the minimum - kept when the view paints nothing, shrunk back when chips fit fewer rows. The terminal loses a row when chips spill onto a new one, regains it when they fit; to hold the room, drag a row taller. The `chips` band also lays while a shell chip stands - a progress item or paste refusal.

## Chips

A chip is a panel row carrying the key `chip` - seven keys, a closed set:

| Key | Holds |
|---|---|
| `chip` | the chip's id: non-empty, unique inside its view, the press event's `element_id` |
| `text` or `spans` | the label: exactly one - `text` plain, `spans` the [typed answers](plugins.md#typed-answers) span list |
| `badge` | optional: a small trailing label (a count, a state word) |
| `tip` | optional: the hover tip |
| `class` | optional: the style hook, the chip's `chip.<class>` rule ([styling](styling.md#the-addressable-tree)) |
| `copy` | optional: clicking copies this value to the clipboard |
| `action` | optional: clicking runs one host action - two words today, `scroll_to_bottom` and `open_images_panel` |

`copy` and `action` never stand together: a click does one thing. A wrong shape - foreign key, wrong type, `text`/`spans` both or neither, `copy`/`action` both, unknown `action`, empty `chip`, shared id - costs the answer one line, rejects it; the view keeps its prior content.

### What a click does

| The chip carries | A click |
|---|---|
| `copy` | the shell writes the value to the clipboard; the chip shows `✓` in place of its label for 800 ms. Nothing reaches Lua |
| `action` | the shell runs it - `scroll_to_bottom` jumps the active terminal to its bottom; `open_images_panel` opens the [pasted-images panel](images.md), over the active tab wherever the chip sits. Nothing reaches Lua |
| neither | the shell sends the owning plugin's handler a `slot-event` of kind `chip:press`, nobody else's: exactly `{ surface = 'panel', slot = <the view id>, element_id = <the chip id>, kind = 'chip:press' }` |

Two embedded views - the clock with its copy value, the scrolled chip:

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

A band-seated view - `tab-strip` too - receives the status mirror flattened into its ctx beside `settings`; a right-rail view gets `settings` alone. The mirror is what the tick gathered: no engine state read on a script's behalf; absent facts, absent keys.

`home`, `cwd`, `reported_cwd` (`{host, path}`, the shell's OSC 7 report), `hostname`, `shell`, `profile_name`, `zoom_adj`, `zoom_step_mul_100`, `foreground`, `branch`, `grid` (`{cols, rows}`), `spawn_grid`, `tab_position` (`{index, total}`), `clock`, `running_elapsed` (seconds), `frozen` (`{name, duration_seconds}`), `exit_status`, `scrolled_back`, `pasted`, `progress` (`{state, value}`), `program_status` (`{state, progress}`), `ssh_destination`, `missed_activity`.

`shell`, `zoom_adj`, `zoom_step_mul_100`, `missed_activity` always; the rest only when the terminal has the fact. On Windows the running fact is the shell's `C` mark (the prompt zone), the verdict its `D` mark - PowerShell reports both; a silent shell shows the chip without them, no elapsed, no verdict (cmd, Git Bash: [known issues](known-issues.md)):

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

All registered views, rail and bands, are asked together in one interpreter trip, which fires: on registry change (once at launch - the first summon paints chips; again whenever the registered set changes); at each show; while shown, when the mirror changed since the last trip, never sooner than 250 ms after the previous ask (only a registry with a band-seated view reads the mirror); while shown, once a second regardless (a self-polling view refreshes); while shown, on `dropterm.emit('status-refresh', {})`. Hidden, none of the last four fires: the bands keep what they show until the next summon. Trips run under the runtime's bounds ([timeouts and reloads](plugins.md#timeouts-and-reloads)): stale answers discarded, content kept; a raise or bad shape costs one line, content kept; `nil` hides the view until an answer returns.

## Styling a chip

Three names address a chip ([styling](styling.md#the-addressable-tree)): `chip`, and the core classes `chip.attention`, `chip.scrolled`. The builtin layer holds a rule each - failed-command and missed-activity paint `attention` (the scheme's red), scrolled-back `bright_black`. A plugin's `chip.<class>` rule restyles its chips, by cascade.

## The core chips

`core-chips`: embedded, never written to your plugins dir, no setting or profile (no Plugins-page card), loads before every dir plugin. Eight views in `chips`, one chip each: `process`, `cwd`, `branch`, `command`, `scrolled`, `clock`, `activity`, `pasted` - the last the tab's pasted-image count (`▦ 3 images`, singular at one), absent while the tab has none, its click the [images panel](images.md)'s door. Replace one: register a view with its id in `chips` - later registration takes the seat, any plugin order, one line names it. Replace the set: a dir named `core-chips` shadows the embedded one whole, one line, the embedded script never runs.

## Acting on tabs: `dropterm.tabs`

The `tabs` table, `dropterm.tabs`, holds seven verbs - act on the tabs, build your own tab UI anywhere, say the rail. Each is checked at the call against the last-pushed tab list: wrong-shaped argument, unknown id, out-of-list `move` index → `false`, one line naming verb and reason, nothing raises. A good call → `true`, applied as the strip's own controls do. None gated.

| Verb | Does |
|---|---|
| `new` | `new([profile])` opens a tab: the plain default spawn, or the named profile's |
| `select` | `select(id)` activates the tab |
| `close` | `close(id)` closes it through the close gate: a pinned tab refused, a running command may be asked about |
| `rename` | `rename(id, title)` is the user's rename, which wins over every plugin's title; empty clears it |
| `duplicate` | `duplicate(id)` opens a copy: a fresh plain shell in the tab's directory, landed after the active tab |
| `move` | `move(id, index)` moves to `index`, counted from 1; a pinned tab refuses |
| `pin` | `pin(id)` toggles the pin |

Three shell-side refusals cost one line, nothing moves: a tab closed since the push, a pinned move, a profile the config does not carry.

## Decorating tabs: `dropterm.tab_chips`

`dropterm.tab_chips(handler)` registers the strip's decoration source: one seat, replacement logged. The `tab_chips` handler gets the tab list, rows `{ id, title, cwd, profile }` - `title` the raw OSC 0/2 report, `cwd`/`profile` when present - returning per tab id `{ badge?, class?, tip? }`:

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

The label is always the tab's own title: a `text` or foreign key costs one line, the tab keeps its prior decoration; left out or empty, it wears nothing. One source strips-wide; no interaction rides it. A tab reads `Terminal N` until a provider names it; a manual rename wins on an app-drawn tab; on a [filled tab](#filling-a-tab-droptermtab_rows) the source is told the new name and trusted to show it. The provider is `dropterm.tab_title` ([script tab titles](tab-titles.md)); this is the whole recipe for the titles the old `Shell` mode gave:

```lua
-- A plugin that names tabs the way the old `Shell` mode did
dropterm.tab_title(function(tab)
  return (tab.title ~= '' and tab.title) or nil
end)
```

## Filling a tab: `dropterm.tab_rows`

`dropterm.tab_rows(handler)` registers the tab rows source, a third seat beside the two above: one seat, and a replacement is logged. The source decides what each tab shows inside the tab the app draws. The handler receives the tab list as an array, each row `{ id, title, name, cwd, profile }`: `title` is the tab's raw OSC 0/2 report, `name` is the title the strip shows on the tab (a manual rename first, without the pin and attention marks), and `cwd` and `profile` stand only when the tab has them. It returns, per tab id, a table of three keys:

| Key | Holds |
|---|---|
| `class` | a string: the tab's style class; a `tab.<class>` rule reaches that tab alone |
| `wrap` | a boolean, false when absent: the tab's text wraps onto the lines the row has room for |
| `rows` | an array: the tab's content, replacing the app's own title and badge |

A tab the answer leaves out, or whose entry is `nil` or empty, is the app's own tab as it stands, its `dropterm.tab_chips` decoration included. An entry with no `rows`, or an empty `rows`, is the app's own tab with `class` and `wrap` applied.

The rows are what a panel view's are ([panel views](plugins.md#panel-views)): a text row (`text` or `spans`, exactly one, with `class` and `style`), or a chip (`chip`, an id that is non-empty and unique inside the tab; `text` or `spans`; `badge`, `tip`, `class`, `copy`, `action`). A `field` row is refused: no text input goes inside a tab.

```lua
-- A tab's rows: two chips and the tab's name; a long name wraps
dropterm.tab_rows(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    local host = tab.title:match('^ssh ([%w%._%-]+)')
    if host then
      out[tab.id] = { class = 'remote', rows = {
        { chip = 'host', text = '⇄', tip = 'Copy the host', copy = host },
        { chip = 'dup',  text = '⧉', tip = 'Open a copy of this tab' },
        { text = tab.name },
      } }
    elseif #tab.name > 24 then
      out[tab.id] = { wrap = true }
    end
  end
  return out
end)

-- A chip with neither `copy` nor `action` reports its press to this
-- plugin alone, naming its tab. Read `surface` first: on this surface
-- `slot` is the tab's id, a number.
dropterm.on('slot-event', function(p)
  if p.surface == 'tab' and p.kind == 'chip:press' and p.element_id == 'dup' then
    dropterm.tabs.duplicate(p.slot)
  end
end)
```

The app keeps the tab itself, on every tab: the close button and its gated close, the pin and attention marks (drawn ahead of the content on a filled tab), the right-click menu, drag to reorder, click to select, and double-click to rename. A press on text inside a tab is a press on the tab: it selects, and it may start a drag. Only a chip takes its own click, and a tab chip's click is one of a band chip's three: `copy` writes the clipboard and flashes `✓` for 800 ms; `action` runs its host word — `scroll_to_bottom` on the chip's own tab, active or not, `open_images_panel` the [images panel](images.md) over the active tab; a chip with either sends nothing to Lua. Any other chip reports its press to the plugin holding the seat alone, under `slot-event`'s four keys:

```lua
{ surface = 'tab', slot = <the tab's id>, element_id = <the chip id>, kind = 'chip:press' }
```

Here `slot` is a number, the tab's id, where it is a string on every other surface: a handler reads `surface` before it indexes `slot`. No tab is set for that dispatch, so `send_text` in the handler keeps its [standing drop](plugins.md#commands-and-send_text). A chip may carry its own `tip`.

Refusals cost one line each and the tab keeps its prior answer. A malformed entry, an entry with another key, a `wrap` that is not a boolean, a `field` row, a chip with both `text` and `spans`, or an entry that is not a table, logs `the tab rows source's entry for tab {id} was refused: {verdict}`. A handler that raises logs one line and lands nothing, and so does an answer that is not a table. A `nil` answer returns every tab to the app's own.

Three facts belong to a filled tab:

- **The name on hover.** A filled tab may carry no title text, so its hover tip is the tab's `name`.
- **The rename.** The source receives `name`, so a rename is the plugin's to show; the promise that a manual rename always wins has this one caveat ([the rename](tab-titles.md#the-rename-still-wins)). While the rename box is open the app swaps it into the row in place of the content, and hands the row back after.
- **The width and the wrap.** The row stays 128 to 200 px by what it holds, never a plugin's width: text rows are the part that gives, a chip keeps its width, and what does not fit at the cap is clipped. `wrap = true` lays the text onto the lines the row has room for, the last ending in `...`. Two lines need the strip dragged to about 52 px or taller; its default is 32 px, and until then a wrapping tab shows one line.

Styling: `tab.<class>` may set `color` and `weight` as for any tab, and `background` besides. The fill shows on an inactive tab, and the active tab keeps its highlight ([the addressable tree](styling.md#the-addressable-tree)). Inside the content, a text row's `class` and `style` and a chip's `class` resolve as a view's do.

The life of an answer: nothing is saved in the session, and a fresh launch asks every tab once when the source appears. The source is asked again, over the whole list, when a tab's facts change (its report, its folder, its profile, or its name) and never per tick; a raise or a trip past the soft bound (100 ms) keeps every prior answer, one log line. A reload that registers the seat again is no arrival: nothing is cleared and nothing is asked. A reload that ends with no source returns every tab to the app's own.

One fact about older binaries: a plugin that calls `dropterm.tab_rows` at its top level is skipped whole, with one line, on a DropTerm without the name, so its other registrations in that script never run. Keep the call where an older binary losing it costs nothing else.

## Retired: `dropterm.status_segment`

`dropterm.status_segment` is retired: a plugin calling it costs one line naming the retirement and nothing renders - a status chip is a panel view in the `chips` band.
