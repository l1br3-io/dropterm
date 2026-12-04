# Tab titles by directory

Tabs stop reading `Terminal 1` and take the name of the directory they
work in - `ced`, `docs`, `deploy` - and any tab running under a profile
wears the profile's name as a badge. Rename a tab by hand and your name
wins until you clear it. It demonstrates the tab strip's two plugin
seats - `tab_title`, the one naming provider, and `tab_chips`, the
decoration source - and how the asks are gated.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the tab-titles-by-dir plugin's tabs in the strip: tabs named after their directories - dropterm4, docs and deploy - with one tab wearing its profile's name as a badge.">
</picture>

**What you should see:**

1. Open a few tabs and `cd` around. Each tab's name follows the
   directory: `projects`, `deploy`, `tmp`.
2. Start a shell profile (the tab strip's `+` folder, or the palette's
   **Switch Profile**). The tab wears the profile's name as a badge.
3. Double-click a tab and rename it. Your name sticks - no script
   answer clobbers it. Clear the rename and the directory's name is
   back at once.
4. The strip keeps its titles across the drop-down's hide and show,
   and a `cd` in a hidden tab renames it in the background too.

## The files, one by one

**`plugin.json`** - the manifest says `on_startup`, and that is the
point: the provider's arrival is what asks every tab once, in one
batched dispatch - and a lazy plugin with no commands never loads.
`activation: ["on_startup"]` puts both registrations in place at launch.

**`plugin.lua`** - the script takes both seats. The naming provider: one
seat, globally; the handler derives every tab's title from what the tab
offers it.

```lua
dropterm.tab_title(function(tab)
  if tab.cwd and tab.cwd ~= '' then
    return tab.cwd:match('([^/]+)/?$')
  end
  return nil   -- no opinion: the tab keeps its Terminal N default
end)
```

The ctx is `{ tab, title, cwd, profile }`: the raw OSC title report
(empty when the shell set none), the working directory, and the
profile, each standing only when the tab has it. Asks are change-gated
- a tab is asked when its title report, directory, or profile moves, or
when it spawns - never per tick. A raise or a slow answer costs one log
line and the tab keeps the title it had: the strip never blocks on a
script.

The decoration source: `tab_chips` receives the whole tab list and
answers a badge, a class, and a tip per tab id - the label is never
its to change:

```lua
dropterm.tab_chips(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    if tab.profile and tab.profile ~= '' then
      out[tab.id] = { badge = tab.profile, tip = '...' }
    end
  end
  return out
end)
```

## Surfaces this demonstrates

- the `activation` manifest key with `on_startup`
- `dropterm.tab_title` - the naming provider, its ctx and its nil answer
- `dropterm.tab_chips` - the decoration source, a badge and a tip per
  tab
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Prefix the profile into the title (`profile: directory`), or fall
  back to `tab.title` (the shell's own OSC report) when there is no
  cwd - the old `Shell` title mode was one line of exactly that.
- Badge on content instead: a `⚠` when the cwd ends in `prod`, a class
  to dim finished tabs.
- Pin titles per directory in `dropterm.state` and the names follow
  the folder, not the tab.

## Reading further

- [Script tab titles](../../../docs/docs/tab-titles.md) - the provider contract, the asks, the stale ladder
- [Decorating tabs](../../../docs/docs/bands.md#decorating-tabs-droptermtab_chips) - the badge, class, tip keys
