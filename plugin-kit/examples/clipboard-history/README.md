# clipboard-history - the clipboard as a panel

Every text copy, from any application, lands in a **Clipboard** section
in the right side panel. Click a row to put that clip back on the
clipboard. The history survives restarts.

**What it teaches:** a declared permission, the `clipboard-change`
event, `dropterm.state` persistence, a `panel_view` in the right rail
with clickable rows, a settings row, and `dropterm.clipboard.write`.

## Install

```sh
mkdir -p ~/.config/io.github.l1br3_io.dropterm/plugins
cp -r plugin-kit/examples/clipboard-history ~/.config/io.github.l1br3_io.dropterm/plugins/
```

## Try it

1. Turn on the right side panel: Settings → Side Panel → **Show the
   right side panel** (the `panel_rail_enabled` key, off by default).
   The **Clipboard** section appears.
2. Copy some text anywhere - this browser, an editor, another terminal.
   A row appears, newest first.
3. Copy two or three more things, then click an older row: its text is
   back on the clipboard, ready to paste.
4. Settings → Plugins → **Clipboard history** → set **Entries to
   keep**. The next copies obey it.

The panel needs the rail to paint, but the history is always recorded -
switch the rail off and back on and the clips are still there.

## How it works

**The permission.** `clipboard-change` reaches only plugins that
declare `clipboard-watch`:

```json
"permissions": ["clipboard-watch"],
"activation": ["on_startup"]
```

`on_startup` is required: an event never activates a lazy plugin, so a
watcher must be loaded at host start to hear anything. The permission
is a declaration you see on the plugin's card - it gates the event, not
the script; the trust model is the same either way.

**The event.** The handler receives `{ text }` - what the clipboard
holds now - with the plugin's settings riding the second argument:

```lua
dropterm.on('clipboard-change', function(p, s)
  ... table.insert(clips, 1, cut(p.text)) ...
  dropterm.state.set('clips', clips)
end)
```

One copy fires one event; a clipboard manager that grabs each copy can
make two events of one copy - this plugin ignores a text equal to the
newest clip, which also stops the write-back loop (clicking a row
writes to the clipboard, which fires the event again).

**The panel.** A right-rail view paints one row per clip:

```lua
dropterm.panel_view(VIEW_ID, { container = 'right-rail', title = 'Clipboard' },
  function(ctx)
    return { kind = 'panel', rows = ... }
  end)
```

The view is asked at each show of the drop-down and once a second while
it stands. A row's numeric `id` comes back on its press as the
`slot-event`'s `element_id`; the handler stores the clip back with
`dropterm.clipboard.write`.

**The memory.** `dropterm.state` is JSON under the plugin's own keys,
kept by the host in `plugins-state.json` - reloads and restarts keep it.
One clip is cut at 1,000 characters, so the store stays well under the
64 KiB per-value cap.

## Privacy, stated plainly

With this plugin standing, it hears every text copy made in any
application - a password manager's copy included. That is what the
permission declares, and what its settings card says. The clips sit in
plain JSON under your config dir; nothing here protects a secret.

## Details

- [Clipboard change](../../../docs/docs/plugins.md#clipboard-change) - the event and its caps
- [Panel views](../../../docs/docs/plugins.md#panel-views) - seats, rows, presses
- [State](../../../docs/docs/plugins.md#state) - the store, its shapes, its caps
- [Settings in ctx](../../../docs/docs/plugins.md#settings-in-ctx) - the settings rows on every dispatch
