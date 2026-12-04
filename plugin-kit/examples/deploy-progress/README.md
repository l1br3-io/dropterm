# Deploy progress

Run **deploy-run** and a chip takes the lead of the chips band:
`◐ Deploying 30%`. A small **Deploy** section in the right panel names
the current step. At step 10 the chip leaves and the section reports
**Deployed**. Click the chip mid-run to cancel. It demonstrates
`dropterm.progress` - the open/advance/finish calls, the chip they
paint, the cancel intent - and the honest answer to "how does a plugin
without threads know time passed?"

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the deploy-progress plugin running: the chip ◐ Deploying 30% leading the chips band, and the rail's Deploy section counting Step 3 of 10 with a note that clicking the chip cancels.">
</picture>

**What you should see:** the rail section needs the right side panel on
(Settings → Side Panel → **Show the right side panel**); the chip works
either way.

1. Run **Start a 10-step demo deploy** from the palette (or bind
   `deploy-run` to a chord). The `◐ Deploying 10%` chip leads the
   chips band.
2. Keep the drop-down open and watch: the percentage climbs once a
   second, and the rail section counts the steps.
3. Click the chip mid-run. The chip leaves - the cancel is an intent,
   and this plugin's answer is to stop immediately.
4. Run it again for the full run: at ten steps the chip leaves and the
   section flashes **Deployed. 10 of 10 steps.**

The deploy is simulated - nothing runs but a counter. Its clock is the
host's ask of the rail view: once a second while the drop-down stands.
Hide the terminal mid-run and the job pauses with it, one step at the
next show, then one a second again - each ask advances exactly one step.

## The files, one by one

**`plugin.json`** - the manifest declares the one command, `deploy-run`,
the script wakes on.

**`plugin.lua`** - the script. Three calls, one id: the id (`deploy`)
addresses one live item across all of them.

```lua
dropterm.progress.open('deploy', { title = 'Deploying', total = 10, cancellable = true })
dropterm.progress.advance('deploy')     -- one step; `by` defaults to 1
dropterm.progress.finish('deploy')      -- the chip leaves
```

The chip leads the whole band while an item stands. Advancing needs no
title or total - the open set them. Reaching the total does **not**
finish the item (wrap-up work is still work); the script finishes it,
which is why the done line and the chip's exit are deliberate moments.

The clock. A panel view's handler is asked at each show and once a
second while shown, and each ask is a dispatch - so the rail section
doubles as the driver: every ask advances one step. A real plugin
advances from wherever its job reports instead: each line of a build's
output, a poll of a log, each step's `child-exit`. The chip follows
whatever the script reports, wherever that comes from.

The cancel. `cancellable = true` makes the chip's click emit a
`slot-event` - `{ kind = 'cancel', element_id = 'deploy' }` - and the
chip stays put: the script decides what stopping means and calls
`finish` when the work has stopped. This demo has nothing to wind down,
so it finishes at once. A chip without `cancellable` would copy its
text on click, like every other segment.

One item at a time. A second `open` naming the standing id costs a
log line and changes nothing, so `deploy-run` checks its own `open`
latch first. The latch lives in `state` alongside the step counter,
cleared on finish.

## Surfaces this demonstrates

- the `commands` manifest key - `deploy-run`, registered by the script
- `dropterm.progress.open`, `dropterm.progress.advance` and
  `dropterm.progress.finish`
- the progress chip's cancel intent, arriving as a `slot-event` of kind
  `cancel`
- `dropterm.panel_view` seated in the `right-rail` container, its ask
  cadence driving the job
- `dropterm.state.get` and `dropterm.state.set` - the open latch and
  the step counter
- `dropterm.on` - the cancel listener
- the manifest's `name` key; `commands` - `deploy-run`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Customize

- Drive the steps from real work: start `make` with `os.execute`, watch
  its log from the rail handler, and advance per finished line.
- Show an unmeasured job: open without `total`, and the chip reads
  `◐ Deploying …` until you finish it.
- Give the job a second command that pauses it - `state` is where the
  pause latch lives.

## Reading further

- [Progress](../../../docs/docs/plugins.md#progress) - the three calls, the chip, the cancel intent
- [Panel views](../../../docs/docs/plugins.md#panel-views) - the ask cadence that drives this demo
- [State](../../../docs/docs/plugins.md#state) - the latch and the counters
