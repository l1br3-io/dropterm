# Pomodoro

Bind a chord, press it, and a `◐ 25:00` chip appears in the chips band,
counting down beside the clock. At zero a dialog tells you to take a
break. Click the chip to stop early, or bind **pomodoro-stop** for a
chord that stops it. It demonstrates seating a view in the **chips
band**, chip presses (`chip:press`), a dialog raised from a view
handler, `dropterm.state` as the timer's memory, and computing time
from the wall clock instead of ticking.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the pomodoro plugin's chip in the chips band: a red ◐ 24:59 counting down between the git branch chip and the clock.">
</picture>

**What you should see:**

1. Bind **pomodoro-start** (Keybindings page → Script commands) - or
   pick it from the palette.
2. The chip appears: `◐ 24:59`, ticking down while the drop-down is
   shown. Click it any time to stop - the chip disappears.
3. Let it run to zero. The dialog lands: **25 minutes are up.** Press
   **Take a break** (or Escape) - the session ends and the chip leaves.
4. Start a timer and quit DropTerm. Relaunch, summon, and the chip is
   still counting down the original 25 minutes - the start time is in
   `state`, the rest is arithmetic.

## The files, one by one

**`plugin.json`** - the manifest declares the two commands, `pomodoro-start`
and `pomodoro-stop`, both registered by the script.

**`plugin.lua`** - the script. No timers. Lua here has no background
threads, and the plugin never needs one: the chip's handler computes what
is left from `os.time()` minus the stored start. The chips band asks its
views at each show of the drop-down and once a second while it stands,
so the countdown repaints while you can see it - and the time-up dialog
fires at the first ask past zero, however long the terminal stayed
hidden.

The chip. One row carrying the `chip` key, seated in the `chips` band -
the band DropTerm's own clock and cwd chips live in:

```lua
dropterm.panel_view(VIEW_ID, { container = 'chips', title = 'Pomodoro' }, function()
  local left = remaining()
  if not left then return nil end   -- a nil answer hides the view this round
  return { rows = { { chip = 'pomodoro', text = '◐ 24:59',
                      tip = 'Focus timer. Click to stop' } } }
end)
```

A chip with neither `copy` nor `action` reports its click as a
`slot-event` of kind `chip:press` - to the owning plugin alone. That is
the stop button.

The latch. The band asks once a second; without a guard the dialog
would reopen every second past zero. `rang` in `state` is the latch:
set when the dialog opens, cleared when the session ends. The dialog's
events echo its `request_id`, so the handler answers this dialog and no
other plugin's.

The state. Two keys - `started-at` (an integer, `os.time()` at
start) and `rang`. Values are JSON, so integers store and read back
exactly; a restart mid-timer resumes from the wall clock.

## Surfaces this demonstrates

- the `commands` manifest key - `pomodoro-start` and `pomodoro-stop`,
  both registered by the script
- `dropterm.panel_view` seated in the `chips` container, answering a
  chip row
- the `chip:press` answer, arriving as a `slot-event`
- `dropterm.dialog` - the done dialog, its events echoing `request_id`
- `dropterm.state.get` and `dropterm.state.set` - the start time and the
  latch
- `dropterm.on` - the press and dialog listener
- the manifest's `name` key; `commands` - `pomodoro-start`, `pomodoro-stop`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Customize

- A break timer: on the dialog's press, start a 5-minute timer with a
  different chip id and a second state key.
- Read the length from a settings row (`settings[]` in the manifest)
  instead of the constant.
- Swap the countdown for `dropterm.progress`'s own leading chip -
  `progress.open('focus', { title = 'Focus', total = 25 })` - and see
  the [progress section](../../../docs/docs/plugins.md#progress) for the
  cancel intent.

## Reading further

- [Bands and chips](../../../docs/docs/bands.md) - the band, the chip's keys, its click
- [Dialogs](../../../docs/docs/plugins.md#dialogs) - the one live seat, presses and dismisses
- [State](../../../docs/docs/plugins.md#state) - what a value may be, when a write lands
