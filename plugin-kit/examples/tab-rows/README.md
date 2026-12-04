# Tab rows

A tab for a remote shell stops showing a bare title: it wears two small
buttons and its own name, and it takes a color the manifest sets. A tab
whose name runs long wraps onto two lines once the strip is dragged
taller. Every other tab is the app's own. It demonstrates the tab
strip's third plugin seat, `tab_rows`, and the press a button inside a
tab reports.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the tab-rows plugin's remote tab in the strip: a dark maroon tab named web-prod wearing the manifest's colors, with two small buttons ahead of its name.">
</picture>

**What you should see:**

1. Open a tab on a remote shell (`ssh web-prod`). Its tab shows two
   buttons ahead of its name, `⧉` and `⇄`, its text in the manifest's
   color; open or switch to another tab, and the remote tab takes the
   manifest's fill.
2. Click the `⇄` button. The host is on the clipboard, and the button
   flashes `✓`. Nothing is sent to the script.
3. Click the `⧉` button. A copy of the tab opens: the script heard
   the press, named with the tab's id. The tab you clicked is not
   selected by it.
4. Rename a tab with more than twenty-four letters in its name. Drag
   the strip's handle until the strip is about twice as tall: the name
   wraps onto two lines. At the default height it stays on one line,
   cut with `...`.

The close button, the right-click menu, drag to reorder, and a
double-click rename all still work on a filled tab, and hovering it
shows the tab's name.

## The files, one by one

**`plugin.json`** - the manifest sets `on_startup`, so the seat and the
event handler exist at launch (a lazy plugin with no commands never
loads otherwise), and it carries one style rule: `tab.remote` fills an
inactive remote tab and colors its text. The active tab keeps its own
highlight.

**`plugin.lua`** - the script takes the `tab_rows` seat and derives
each tab's content from what the tab offers it:

```lua
dropterm.tab_rows(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    local host = tab.title:match('^ssh ([%w%._%-]+)')
    if host then
      out[tab.id] = { class = 'remote', rows = {
        { chip = 'copy-tab', text = '⧉', tip = 'Open a copy of this tab' },
        { chip = 'host', text = '⇄', tip = 'Copy ' .. host, copy = host },
        { text = tab.name },
      } }
    elseif #tab.name > 24 then
      out[tab.id] = { wrap = true }
    end
  end
  return out
end)
```

Each row of the list is `{ id, title, name, cwd, profile }`; the answer
is per tab id `{ class?, wrap?, rows? }`. A tab the answer leaves out is
the app's own. The `copy` key makes a button copy; any other button
reports its press to this plugin alone, under `slot-event`:

```lua
dropterm.on('slot-event', function(p)
  if p.surface == 'tab' and p.kind == 'chip:press' and p.element_id == 'copy-tab' then
    dropterm.tabs.duplicate(p.slot)
  end
end)
```

On the `tab` surface `slot` is a number, the tab's id, so the handler
reads `surface` first.

## Surfaces this demonstrates

- `dropterm.tab_rows` - a filled tab's rows, its class, and its wrap choice
- a button's click inside a tab - `copy`, and a press reported as `chip:press`
- the manifest's `styles` key - a `tab.<class>` rule's `background` and `color`
- `dropterm.on` with `slot-event`; `dropterm.tabs.duplicate`
- the `activation` manifest key with `on_startup`

## Reading further

- [Filling a tab](../../../docs/docs/bands.md#filling-a-tab-droptermtab_rows) - the contract: the ask, the answer, the clicks, the wrap
- [The addressable tree](../../../docs/docs/styling.md#the-addressable-tree) - the tab strip's selectors
