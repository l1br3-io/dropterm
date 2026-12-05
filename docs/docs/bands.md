---
title: Bands and chips
sidebar_label: Bands and chips
hide_title: true
description: "The chips band and any band a plugin declares: the chip's keys and its click, the ctx a chip reads, `dropterm.tabs`, `dropterm.tab_chips`."
redirect_from:
  - /bands/
---

# Bands and chips

Bands are the slim strips at the top and bottom edges of the drop-down's column - panel containers, like the right rail, where a plugin's views lay **chips**: small labeled items that copy a value, run one host action, or report a press. DropTerm's own chips fill one band out of the box: the foreground process, the working directory, the git branch, the last command, the scrolled-back lines, the clock, the missed-activity mark, and the tab's pasted images - one Lua plugin embedded in the binary (`core-chips`), and everything it does is on this page. The tab strip is a band too ([the tab strip](tabs.md) is its page): Lua can lay widgets beside the tabs, decorate them, fill them, act on them.

The [plugins page](plugins.md) covers the runtime these scripts run on: the host, hot reload, timeouts, and the trust model. Every log line this page quotes carries the `dropterm: plugins: ` prefix. The Lua examples assume `local dropterm = require('dropterm')` at the top of the script ([the runtime](plugins.md#the-runtime)).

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

A band that breaks a rule is skipped and the plugin still loads. The checks run in the order a reader meets the keys, so a row with several faults costs one line, the first:

- The id: `<plugin>: a declared band is missing its 'id'; skipping the band`, `<plugin>: a declared band has an 'id' that is not a string; skipping the band`, or, for an id outside the slug shape, `<plugin>: band '<id>' has an id that would not register: names are lowercase slugs (letters, digits, hyphens) up to 64 characters; skipping the band`.
- `tab-strip` is reserved for the tab strip's own band: `<plugin>: band 'tab-strip' is the shell's own id; skipping the band`.
- The edge: `<plugin>: band '<id>' has an 'edge' that is not 'top', 'bottom', or 'free'; skipping the band`.

A key the band does not know is not a fault: one line each (`<plugin>: ignoring unknown band key '<key>'`), and the band still declares. A `bands` that is not an array is one line (`<plugin>: ignoring the 'bands' key: it is not an array`); so is a row that is not an object (`<plugin>: a declared band is not an object; skipping the band`). An id declared twice in one manifest keeps the first: `<plugin>: band '<id>' declared twice; keeping the first`. Two plugins declaring one id: the scan runs in plugin id order, the lowest plugin's declaration stands, at no line.

The id is the word a view seats under, and the user's controls address it. The palette carries one row per band, shown or hidden: `Toggle the chips band` on `Ctrl+Shift+B`; `Toggle the tab bar` on `Ctrl+Shift+J` (the way back once the tab strip's own menu hid it); every other band's row unbound until the user binds it. A right-click opens the band's menu (Move to top, Move to bottom, Hide, New Tab, Pasted Images…, Settings…), and its handle drag-resizes it. What the user makes of a band (hide, move to the other edge, resize) is remembered across restarts in `panels.ron`. No config key governs a band.

## Seating a view in a band

`dropterm.panel_view(view_id, config, handler)` is the registration verb ([panel views](plugins.md#panel-views)), and its `container` word names the surface:

| `container` | The surface |
|---|---|
| `right-rail` | the right rail, the one container v1 had |
| `left-rail` | the left rail, the right rail's twin behind its own gate |
| `tab-strip` | the tab strip's band. The view's chips lay after the last tab row, inside the strip's scrolling row area |
| a declared band's id, as `chips` | that band |

Any other word costs one line and takes no seat: `panel_view 'x' rejected: the container 'nowhere' is not 'right-rail', 'left-rail', 'tab-strip', or a band a manifest declares`. A missing or empty `title` is refused the same way.

One id holds one seat across the four; registering it again on another surface moves it, logged (`panel_view 'x' replaced (one live seat, moved from 'right-rail' to 'chips')`), and the new registration is the last of its band's views.

A band lays only while a view is seated in it. It stands as tall as its chips need: chips that do not fit one row wrap onto the next, up to half the column; past the cap the longest chip on the row elides, then chips drop from the end. The height you drag a band to is its minimum: it stays there when the view paints nothing, and shrinks back to it when chips fit fewer rows. The terminal loses a row whenever chips spill onto a new one (as when a command starts running or you scroll back) and gains it back when they fit again; to hold the room, drag the band a row taller. The `chips` band also lays while one of the shell's own chips stands, a plugin's progress item or a paste's refusal.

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
| `action` | optional: clicking runs one host action. The closed set holds two words today, `scroll_to_bottom` and `open_images_panel` |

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
| `action` | the shell runs it: `scroll_to_bottom` jumps the active terminal to its bottom; `open_images_panel` opens the [pasted-images panel](images.md), over the active tab wherever the chip sits. Nothing reaches Lua |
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

A view seated in a band, `tab-strip` too, receives the status mirror flattened into its ctx beside `settings`; a rail view receives `settings` alone. The mirror is what the tick already gathered for the chips: no engine state is read on a script's behalf, and absent facts are absent keys:

`home`, `cwd`, `reported_cwd` (`{host, path}`, the shell's OSC 7 report), `hostname`, `shell`, `profile_name`, `zoom_adj`, `zoom_step_mul_100`, `foreground`, `branch`, `grid` (`{cols, rows}`), `spawn_grid`, `tab_position` (`{index, total}`), `clock`, `running_elapsed` (seconds), `frozen` (`{name, duration_seconds}`), `exit_status`, `scrolled_back`, `pasted`, `progress` (`{state, value}`), `program_status` (`{state, progress}`), `ssh_destination`, `missed_activity`.

`shell`, `zoom_adj`, `zoom_step_mul_100`, and `missed_activity` are always there; the rest stand only when the terminal has the fact. The core command chip reads three of them. On Windows the running fact is the shell's own `C` mark - the prompt zone - and the exit verdict comes from its `D` mark, PowerShell reporting both; a shell that reports nothing shows the chip without them, no elapsed and no verdict (cmd and Git Bash, [known issues](known-issues.md)):

```lua
-- Durations read `0:04`, `2:41`, and `1:00:00` past the hour.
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
- while shown, when a script pulls: `dropterm.emit('status-refresh', {})`.

Hidden, none of the last four fires: the bands keep what they show until the next summon.

Each trip runs under the plugins runtime's soft bound (100 ms) and hard cap (1 s). Past the soft bound a trip is stale: its answers are discarded and every view keeps what it shows. Past the hard cap the interpreter reloads and registrations re-run; the bands keep their content across the gap. A handler that raises, or answers an unusable shape, costs one line and the view keeps its prior content. A `nil` answer is a fresh answer of nothing: the view hides until an answer comes back.

## Styling a chip

Three element names address a chip ([styling](styling.md#the-addressable-tree)): `chip` for every chip, and the two classes the core chips wear, `chip.attention` and `chip.scrolled`. The host's builtin layer holds a rule for each: the failed command's chip and the missed-activity mark paint in the `attention` token (the scheme's red), the scrolled-back chip in `bright_black`. A plugin's own `chip.<class>` rule restyles the chips carrying that class, by ordinary cascade.

## The core chips

`core-chips` is one plugin embedded in the binary: never written to your plugins dir, declares no setting and no profile (no card on the Plugins page), loads before every plugin in that dir. Its eight views sit in the band `chips`, one chip each: `process`, `cwd`, `branch`, `command`, `scrolled`, `clock`, `activity`, `pasted` - the last the tab's pasted-image count (`▦ 3 images`, singular at one), absent while the tab has none, its click the [images panel](images.md)'s door.

To replace one chip, register a view with its id in the `chips` band: the later registration takes the seat whatever the plugin ids' order, one line naming it (`panel_view 'clock' replaced (one live seat)`). To replace the whole set, put a plugin dir named `core-chips` in your plugins dir: it shadows the embedded one whole, at one line (`core-chips: shadowed whole by the user's plugin dir with its id`); the embedded script never runs.

## Acting on tabs: `dropterm.tabs`

The `tabs` table, `dropterm.tabs`, holds seven verbs: a plugin can act on the tabs and build its own tab UI anywhere, say in the rail. Each verb is checked at the call against the tab list the shell last pushed. A wrong-shaped argument, an id the list does not hold, or a `move` index outside the list answers `false` with one line naming the verb and the reason (`dropterm.tabs.select dropped: no tab has the id 9`); nothing raises. A good call answers `true`, and the shell applies it the way the tab strip's own controls do. None is gated.

| Verb | Does |
|---|---|
| `new` | `dropterm.tabs.new([profile])` opens a tab: the plain default spawn, or the named profile's |
| `select` | `dropterm.tabs.select(id)` activates the tab |
| `close` | `dropterm.tabs.close(id)` closes the tab through the close gate: a pinned tab is refused, and a running command may raise the still-running warning |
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

A tab reads `Terminal N` until a provider names it, and a manual rename always wins on a tab the app draws itself. On a tab that [a `dropterm.tab_rows` source fills](#filling-a-tab-droptermtab_rows) the source is told the new name and is trusted to show it. The provider is `dropterm.tab_title` ([script tab titles](tab-titles.md)); this is the whole recipe for the titles the old `Shell` mode gave:

```lua
-- A plugin that names tabs the way the old `Shell` mode did
dropterm.tab_title(function(tab)
  return (tab.title ~= '' and tab.title) or nil
end)
```

## Filling a tab: `dropterm.tab_rows`

`dropterm.tab_rows(handler)` registers the tab rows source, a third seat beside the two above: one seat, and a replacement is logged. The source decides what each tab shows inside the tab the app draws. The handler receives the tab list as an array, each row `{ id, title, name, cwd, profile }`: `title` is the tab's raw OSC 0/2 report, `name` the title the strip shows on the tab (a manual rename first, without the pin and attention marks), and `cwd` and `profile` stand only when the tab has them. It returns, per tab id, a table of three keys:

| Key | Holds |
|---|---|
| `class` | a string: the tab's style class; a `tab.<class>` rule reaches that tab alone |
| `wrap` | a boolean, false when absent: the tab's text wraps onto the lines the row has room for |
| `rows` | an array: the tab's content, replacing the app's own title and badge |

A tab the answer leaves out, or whose entry is `nil` or empty, is the app's own tab as it stands, its `dropterm.tab_chips` decoration included. An entry with no `rows`, or an empty `rows`, is the app's own tab with `class` and `wrap` applied.

The rows are what a panel view's are ([panel views](plugins.md#panel-views)): a text row (`text`, or `spans` for styled text; when both stand the spans are the ones laid; with `class` and `style`), or a chip (`chip`, an id that is non-empty and unique inside the tab; exactly one of `text` and `spans`; `badge`, `tip`, `class`, `copy`, `action`). A `field` row is refused: no text input goes inside a tab.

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

The app keeps the tab itself, on every tab: the close button and its gated close, the pin and attention marks (drawn ahead of the content on a filled tab), the right-click menu, drag to reorder, click to select, double-click to rename. A press on text inside a tab is a press on the tab: it selects, and it may start a drag. Only a chip takes its own click, and a tab chip's click is one of a band chip's three: `copy` writes the clipboard and flashes `✓` for 800 ms; `action` runs its host word - `scroll_to_bottom` on the chip's own tab, active or not, `open_images_panel` the [images panel](images.md) over the active tab; a chip with either sends nothing to Lua. Any other chip reports its press to the plugin holding the seat alone, under `slot-event`'s four keys:

```lua
{ surface = 'tab', slot = <the tab's id>, element_id = <the chip id>, kind = 'chip:press' }
```

Here `slot` is a number, the tab's id, where it is a string on every other surface: a handler reads `surface` before it indexes `slot`. No tab is set for that dispatch, so `send_text` in the handler keeps its [standing drop](plugins.md#commands-and-send_text). A chip may carry its own `tip`.

Refusals cost one line each and the tab keeps its prior answer. A malformed entry, an entry with another key, a `wrap` that is not a boolean, a `field` row, a chip with both `text` and `spans`, or an entry that is not a table, logs `the tab rows source's entry for tab {id} was refused: {verdict}`. A handler that raises logs one line and lands nothing, and so does an answer that is not a table. A `nil` answer returns every tab to the app's own.

Three facts belong to a filled tab:

- **The name on hover.** A filled tab may carry no title text, so its hover tip is the tab's `name`.
- **The rename.** The source receives `name`, so a rename is the plugin's to show; the promise that a manual rename always wins has this one caveat ([the rename](tab-titles.md#the-rename-still-wins)). While the rename box is open the app swaps it into the row in place of the content, and hands the row back after.
- **The width and the wrap.** The row stays 128 to 200 px by what it holds, never a plugin's width: text rows are the part that gives, a chip keeps its width, and what does not fit at the cap is clipped. `wrap = true` lays the text onto the lines the row has room for, the last ending in `...`; a text row of several styled spans wraps span by span. Two lines need the strip dragged to about 52 px or taller; its default is 32 px, and until then a wrapping tab shows one line.

Styling: `tab.<class>` may set `color` and `weight` as for any tab, and `background` besides. The fill shows on an inactive tab, and the active tab keeps its highlight ([the addressable tree](styling.md#the-addressable-tree)). Inside the content, a text row's `class` and `style` and a chip's `class` resolve as a view's do, and a span that sets no color or weight of its own paints in the tab's own, dimmed on an inactive tab as its siblings' titles are.

The life of an answer: nothing is saved in the session, and a fresh launch asks every tab once when the source appears. The source is asked again, over the whole list, when a tab's facts change (its report, its folder, its profile, or its name) and never per tick; a raise or a trip past the soft bound (100 ms) keeps every prior answer, one log line. A reload that registers the seat again is no arrival: nothing is cleared and nothing is asked. A reload that ends with no source returns every tab to the app's own.

One fact about older binaries: a plugin that calls `dropterm.tab_rows` at its top level is skipped whole, with one line, on a DropTerm without the name, so its other registrations in that script never run. Keep the call where an older binary losing it costs nothing else.

## Retired: `dropterm.status_segment`

`dropterm.status_segment` is retired: a plugin calling it costs one line naming the retirement and nothing renders, and a status chip is a panel view in the `chips` band.
