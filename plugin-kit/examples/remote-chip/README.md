# Remote chip

A chip in the chips band - beside the clock and the git branch - that
shows the ssh session the pane is in, and disappears when there is
none. Click it to copy the destination. It demonstrates the band view's
**ctx** - the status mirror the host already gathers (cwd, branch,
foreground process, ssh destination, clock, and more) - and the nil
answer that hides a chip when its fact is absent.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the remote-chip plugin's chip in the chips band: ⇅ somewhere, the pane's SSH destination, sitting between the last-command chip and the clock.">
</picture>

**What you should see:**

1. Summon the drop-down. No new chip - you are local.
2. Run `ssh somewhere` (any host that answers). The `⇅ somewhere` chip
   appears; click it to copy the destination.
3. Exit the session (`exit`). The chip is gone.

The chip paints in the same band as DropTerm's own chips, updates on
the band's ask cadence (at each show, once a second while shown), and
never changes the terminal's behavior.

## The files, one by one

**`plugin.json`** - the manifest carries `activation: ["on_startup"]`
on purpose: a lazy plugin with no commands never loads, and a view
nothing asks never paints.

**`plugin.lua`** - the script. A view seated in a band receives the
status mirror flattened into its ctx beside `settings`. The plugin reads
one key of it:

```lua
dropterm.panel_view('remote', { container = 'chips', title = 'Remote' }, function(ctx)
  local dest = ctx.ssh_destination
  if not dest or dest == '' then return nil end
  return { rows = {
    { chip = 'remote', text = '⇅ ' .. dest, copy = dest,
      tip = 'SSH destination. Click to copy' },
  } }
end)
```

- `ctx.ssh_destination` stands only while the pane's foreground command
  is ssh - the host parsed it from the command's own arguments. Absent
  facts are absent keys: the handler checks before it reads.
- Returning `nil` hides the view this round; the band keeps its height
  either way, so the terminal never gains or loses rows over a chip.
- The chip sets `copy`, so a click copies the value - the one-click
  verb every chip shares, needing no handler of your own.

## Surfaces this demonstrates

- the `activation` manifest key with `on_startup`
- `dropterm.panel_view` seated in the `chips` container
- the band view's ctx mirror - reading `ssh_destination`, and the nil
  answer that hides the chip
- the chip's `copy` click
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Read a different fact the same way: `ctx.branch` (the git branch),
  `ctx.foreground` (the running program), `ctx.frozen` (the last
  command's name and duration), `ctx.scrolled_back` (lines off the
  bottom). The full list is on the bands page.
- Take over one of DropTerm's own chips: register a view with the
  core chip's id (`clock`, `branch`, `cwd`, …) and your handler takes
  its seat.
- Use `spans` instead of `text` for a multi-colored label, or `badge`
  for a trailing count.

## Reading further

- [Bands and chips](../../../docs/docs/bands.md) - the band, the chip's keys, the ctx mirror
- [Typed answers](../../../docs/docs/plugins.md#typed-answers) - spans, classes, the style vocabulary
