# The corpus: the whole gallery in one file

Every example's README and files in one document, generated from
the dirs under `plugin-kit/examples/`: the dirs are the source,
and this file is never hand-edited. Read it whole for one pass
over the plugin API, one surface per example, or route through
the index first. The links inside each example's README are
rewritten to this file's own depth.

### README.md (the index)

````markdown
# Plugin examples

A set of small, complete DropTerm plugins, each one folder, each
copy-paste runnable: drop it into your plugins dir and it works. Each
folder's README says what you should see, file by file, and which part
of the [plugin API](../../docs/docs/plugins.md) it is demonstrating. Scan
the index below by what you want; read the set and you have read the
API once, surface by surface - and
[color-showcase](color-showcase/README.md) paints every surface at
once.

The whole gallery in one shot: [corpus.md](corpus.md) is generated
from these dirs - every README and every file's text in one document.
The complete surface map - every closed name in the plugin contract,
each covered or explicitly waived - is [the coverage
map](../coverage.md).

Writing one over a plain chat model? The plugins page's
[Authoring with a chat model](../../docs/docs/plugins.md#authoring-with-a-chat-model)
carries the prompt to paste first; an example above, pasted whole, is
the brief that teaches the surface.

## The index

| I want | Example | The surface's docs |
|---|---|---|
| a chord that types into the pane | [paste-uptime](paste-uptime/README.md) | [commands and send_text](../../docs/docs/plugins.md#commands-and-send_text) |
| a context-menu row | [selection-tools](selection-tools/README.md) | [menu rows](../../docs/docs/plugins.md#menu-rows) |
| a chip in the chips band | [remote-chip](remote-chip/README.md) | [the band view's ctx](../../docs/docs/bands.md#the-band-views-ctx) |
| a chip with a click, and a dialog | [pomodoro](pomodoro/README.md) | [dialogs](../../docs/docs/plugins.md#dialogs) |
| a side-panel view with rows | [clipboard-history](clipboard-history/README.md) | [panel views](../../docs/docs/plugins.md#panel-views) |
| a filter field and row presses | [tasks-panel](tasks-panel/README.md) | [panel fields](../../docs/docs/plugins.md#panel-fields) |
| a declared Panel that floats | [deploy-panel](deploy-panel/README.md) | [panels](../../docs/docs/plugins.md#panels) |
| a progress item with a cancel | [deploy-progress](deploy-progress/README.md) | [progress](../../docs/docs/plugins.md#progress) |
| the plugin's own visible log | [build-log](build-log/README.md) | [output channels](../../docs/docs/plugins.md#output-channels) |
| a desktop notification per event | [bell-notify](bell-notify/README.md) | [terminal events](../../docs/docs/plugins.md#terminal-events) |
| to know when a job or shell ends | [job-exit](job-exit/README.md) | [terminal events](../../docs/docs/plugins.md#terminal-events) |
| to see that a command is running | [command-watch](command-watch/README.md) | [terminal events](../../docs/docs/plugin-runtime.md#terminal-events) |
| a step back to the directory a tab left | [dir-history](dir-history/README.md) | [terminal events](../../docs/docs/plugin-runtime.md#terminal-events) |
| a chip carrying what a pane last said | [pane-note](pane-note/README.md) | [a program's own variables](../../docs/docs/shell-integration.md#a-programs-own-variables-osc-1337-setuservar) |
| settings rows that steer a command | [toggle-greet](toggle-greet/README.md) | [settings rows](../../docs/docs/plugins.md#settings-rows) |
| tabs named after their directory | [tab-titles-by-dir](tab-titles-by-dir/README.md) | [script tab titles](../../docs/docs/tab-titles.md) |
| to act on tabs from script | [tab-tools](tab-tools/README.md) | [acting on tabs](../../docs/docs/bands.md#acting-on-tabs-droptermtabs) |
| to go to a project's tab, or open it there | [project-go](project-go/README.md) | [acting on tabs](../../docs/docs/bands.md#acting-on-tabs-droptermtabs) |
| a row on a tab's own right-click menu | [tab-menu](tab-menu/README.md) | [tab menu rows](../../docs/docs/plugin-manifest.md#tab-menu-rows) |
| to fill a tab with rows in place of its title | [tab-rows](tab-rows/README.md) | [filling a tab](../../docs/docs/bands.md#filling-a-tab-droptermtab_rows) |
| a band of your own | [bottom-band](bottom-band/README.md) | [declaring a band](../../docs/docs/bands.md#declaring-a-band) |
| to restyle what DropTerm paints | [accent-styles](accent-styles/README.md) | [the two sources](../../docs/docs/styling.md#the-two-sources) |
| every surface that takes color, all at once | [color-showcase](color-showcase/README.md) | [the two sources](../../docs/docs/styling.md#the-two-sources) |
| a pick-one dialog | [deploy-where](deploy-where/README.md) | [input and pick kinds](../../docs/docs/plugins.md#input-and-pick-kinds) |
| clipboard events and writes | [clipboard-history](clipboard-history/README.md) | [clipboard change](../../docs/docs/plugins.md#clipboard-change) |
| `state` that survives restarts | [pomodoro](pomodoro/README.md) | [state](../../docs/docs/plugins.md#state) |
| offered shell profiles | [ssh-profiles](ssh-profiles/README.md) | [profiles](../../docs/docs/plugins.md#profiles) |
| to refuse one action from a link | [link-guard](link-guard/README.md) | [link events](../../docs/docs/plugin-runtime.md#link-events) |
| to open a link yourself, the terminal staying put | [link-opener](link-opener/README.md) | [link events](../../docs/docs/plugin-runtime.md#link-events) |
| a command that runs off the plugin thread, its result back as an event | [job-spawn](job-spawn/README.md) | [background jobs](../../docs/docs/plugin-runtime.md#background-jobs) |

## Every example

| Folder | What you get | Surfaces it demonstrates |
|---|---|---|
| [paste-uptime](paste-uptime/README.md) | a chord that types the uptime | manifest commands, `dropterm.command`, `send_text` |
| [selection-tools](selection-tools/README.md) | Upper/Lower case on the context menu | `menu` rows, the `selection`/`word` ctx |
| [bell-notify](bell-notify/README.md) | a desktop notification per bell | terminal events, `activation` |
| [remote-chip](remote-chip/README.md) | a chip showing the pane's ssh host | the chips band, the ctx mirror, `copy` clicks |
| [clipboard-history](clipboard-history/README.md) | a clipboard history in the side panel | `clipboard-watch`, `clipboard-change`, `state`, a rail `panel_view`, a settings row |
| [tasks-panel](tasks-panel/README.md) | a task list in the side panel | panel fields, row presses, an input dialog, `state` |
| [pomodoro](pomodoro/README.md) | a 25-minute chip, a done-dialog | a chip with a click, dialogs, `state`, wall-clock time |
| [deploy-progress](deploy-progress/README.md) | a job chip with a percentage and cancel | `dropterm.progress`, the cancel intent |
| [tab-titles-by-dir](tab-titles-by-dir/README.md) | tabs named after their directory | `tab_title`, `tab_chips` |
| [ssh-profiles](ssh-profiles/README.md) | offered shell profiles, no code | manifest `profiles`, a manifest-only plugin |
| [deploy-panel](deploy-panel/README.md) | a declared Panel that floats and docks | manifest `panels`, the `panels` module, its three calls |
| [tab-tools](tab-tools/README.md) | every `tabs` verb from chords and a switcher | the `tabs` module, all seven `tabs.*` calls |
| [tab-menu](tab-menu/README.md) | two rows on a tab's own menu, setting and clearing its label | manifest `tab-menu` rows, `tabs.label`, the ctx `label`, the core labels badge |
| [tab-rows](tab-rows/README.md) | a remote shell's tab wearing two buttons, its name, and a color | `tab_rows`, a tab button's `copy` and its press, manifest `styles` on a `tab.<class>` rule |
| [build-log](build-log/README.md) | the plugin's own log in the rail | the `output` module, `output.line`, `output.clear` |
| [job-exit](job-exit/README.md) | a notification when a job or shell ends | the `child-exit` and `exit` terminal events |
| [command-watch](command-watch/README.md) | a chip while a command runs | the `command-started` and `child-exit` terminal events, a chips `panel_view` |
| [dir-history](dir-history/README.md) | a step back to the directory a tab left | the `cwd-changed` terminal event, `send_text` from a command, `state` |
| [pane-note](pane-note/README.md) | a chip carrying what a pane last said | the `user-var-changed` terminal event, the empty value as the clear, a chips `panel_view` |
| [accent-styles](accent-styles/README.md) | restyling from manifest and script | manifest `styles`, the style-rule keys, the `styles` module |
| [color-showcase](color-showcase/README.md) | every color-bearing surface painted at once, three palettes one chord away | manifest `styles`, `panel_view` in `chips` and `right-rail`, `tab_rows`, `command`, `dialog`, `output`, `state` |
| [bottom-band](bottom-band/README.md) | a band of your own at the bottom edge | manifest `bands`, the band keys, seating in a declared band |
| [toggle-greet](toggle-greet/README.md) | a toggle, a choice strip, a list and a JSON object that steer a command | the `boolean`, `enum`, `array` and `object` setting kinds, the `enum` row key |
| [deploy-where](deploy-where/README.md) | a pick-one dialog | the `pick` dialog kind, its select and dismiss |
| [link-guard](link-guard/README.md) | one action refused from a link | the `link-open` event, a `warn` answer, `activation` |
| [link-opener](link-opener/README.md) | a dev-server link opened with the terminal staying put | the `link-open` event, a `handled` answer, `open_url`, `activation` |
| [job-spawn](job-spawn/README.md) | a two-second job whose result lands in the plugin's log | `spawn`, the `output` module, `dropterm.command`, `activation` |

Start with paste-uptime - it is the whole loop (declare, register,
dispatch) at its smallest - then take the surfaces one at a time;
color-showcase shows them all in one window.

## Installing any example

A plugin lives in the config dir's `plugins/`, as its own folder:

```sh
dropterm plugin install plugin-kit/examples/paste-uptime
```

Install resolves that path against the directory you run the command
from, so run it from the checkout's root - or pass the folder's
absolute path from anywhere. The install checks the example the way
`plugin validate` does, says what it is about to run, and asks once.
The layout is
the format: a folder whose name is the plugin's id - a lowercase slug -
carrying `plugin.lua` (what runs) and `plugin.json` (what the host
advertises without running anything). DropTerm hot-reloads `plugins/`:
an example appears the moment it installs, and edits to it reload in
place. `dropterm plugin uninstall paste-uptime` removes it; your
settings for it stay, so a reinstall restores them.

The dev build uses its own config dir; the setup wizard's plugins page
prints the folder your build reads.

## What to expect after copying

- A plugin with **commands** ships them unbound: bind chords on
  Settings' Keybindings page under **Script commands**, or pick the
  commands from the palette (`Ctrl+Shift+P`).
- A plugin that seats a view in a **side panel** needs the rail:
  Settings → Side Panel → **Show the right side panel**. The history
  and the tasks record either way.
- A plugin that **hears events** declares `on_startup` for you - do
  not strip it from the manifest, or the script sleeps and hears
  nothing.
- A plugin that declares **profiles** runs nothing on install: its
  offers stand on Settings' Plugins page until you add them.

## The one rule, stated plainly

A plugin is your own config executing as you, with the complete Lua
5.4 standard library - `io`, `os`, everything. There is no sandbox and
none is claimed: a plugin can read and write your files, spawn
processes, and block. Treat a plugin the way you treat a shell rc file
- these examples included; read them before you paste them.

## Reading further

- [Plugins](../../docs/docs/plugins.md) - the runtime, the manifest, the trust model
- [Script commands](../../docs/docs/script-commands.md) - binding and dispatch
- [Bands and chips](../../docs/docs/bands.md) - the chip's keys, the ctx mirror, `dropterm.tabs`
- [Script tab titles](../../docs/docs/tab-titles.md) - the naming provider
- [Styling](../../docs/docs/styling.md) - restyling what plugins paint, from the manifest
````

## accent-styles

### README.md

```markdown
# Accent styles

Restyling what DropTerm paints, from both sources a plugin has: rules
in the manifest that hold from launch with no interpreter alive, and a
runtime sheet a command installs at call.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the accent-styles plugin's two rules applied: the active tab's title bold in the scheme's accent blue, and the scrolled-back chip in bright yellow with an up arrow.">
</picture>

**What you should see:** copy the folder, and two restyles land at
once - the active tab's title turns the scheme's accent color and
bolds, and the scrolled-back chip (visible when the pane is scrolled
up) turns bright yellow with an ↑ icon. Bind or palette-pick
`style-red` and the active tab's title goes red; `style-restore` puts
the manifest look back. A theme or scheme flip re-resolves the tokens
live.

## The files, one by one

**`plugin.json`** - the manifest. The `styles` array carries two rule
objects, each exactly `selector` and `declarations`: `tab.active` (the
focused tab in the strip) wears `color: accent` and
`font-weight: bold`; `chip.scrolled` (the scrolled-back-lines chip)
wears `color: bright_yellow` and an `icon`. Manifest sheets rebuild on
every hot reload and need no interpreter. The manifest also declares
the two commands the script registers, `style-red` and `style-restore`,
under `activation: []`: the sheet holds from launch with no
interpreter, and the script loads lazily, on the first command press.

**`plugin.lua`** - the script. `MANIFEST_LOOK` spells the manifest's
two rules as a Lua sheet (the `font-weight` key needs the bracket
syntax in Lua). `style-red` calls `dropterm.styles` with one rule -
the call replaces this plugin's whole runtime sheet at once, repaints
the surfaces it touches, and dies with the interpreter on teardown.
`style-restore` calls it with the manifest look. The two sources
stack: the manifest's rules order before the runtime's, so restoring
is re-asserting, not erasing.

## Surfaces this demonstrates

- manifest `styles` - the flat array of rule objects
- the style-rule keys - `selector`, `declarations`
- the `styles` module - `dropterm.styles(rules)`, the runtime sheet's
  replacement discipline
- `dropterm.command` - `style-red` and `style-restore`, the commands the manifest declares
- the manifest's `name` key; `commands` - `style-red`, `style-restore`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [The two sources](../../docs/docs/styling.md#the-two-sources) - manifest
  sheets and the runtime verb
- [Declarations](../../docs/docs/styling.md#declarations) - the closed
  property vocabulary, the color tokens
- [The addressable tree](../../docs/docs/styling.md#the-addressable-tree) -
  what `tab.active` and `chip.scrolled` name
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-acc">Terminal 1</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="350" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="370" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="370" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="390" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just build</text><text x="16" y="410" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">wrote target/site/build</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="38" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-yellow">↑12</text><rect x="398" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="407" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-acc">Terminal 1</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="350" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="370" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="370" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="390" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just build</text><text x="16" y="410" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">wrote target/site/build</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="38" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-yellow">↑12</text><rect x="398" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="407" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Accent styles",
  "styles": [
    { "selector": "tab.active", "declarations": { "color": "accent", "font-weight": "bold" } },
    { "selector": "chip.scrolled", "declarations": { "color": "bright_yellow", "icon": "↑" } }
  ],
  "commands": [
    { "id": "style-red", "description": "Restyle the active tab red from script" },
    { "id": "style-restore", "description": "Restore the manifest look" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- Restyling what DropTerm paints, from both sources a plugin has.
--
-- The manifest's `styles` array carries two rules that hold from
-- launch, with no interpreter alive: the active tab wears the scheme's
-- accent and bold, and the scrolled-back chip is bright yellow with an
-- arrow. Manifest sheets rebuild on every hot reload.
--
-- The script adds the runtime verb: `dropterm.styles(...)` replaces
-- this plugin's whole runtime sheet at call, repaints what it touches,
-- and dies with the interpreter on teardown. It cannot see the
-- manifest sheet - the two stack, the manifest's rules ordered first -
-- so `style-red` changes only the runtime half, and `style-restore`
-- re-asserts the manifest's own two rules as the runtime sheet.

local dropterm = require('dropterm')

-- The manifest's two rules, spelled as a runtime sheet, so
-- `style-restore` can put the look back whatever `style-red` changed.
local MANIFEST_LOOK = {
  { selector = 'tab.active', declarations = { color = 'accent', ["font-weight"] = 'bold' } },
  { selector = 'chip.scrolled', declarations = { color = 'bright_yellow', icon = '↑' } },
}

-- A theme token or a #rrggbb both paint; `red` is the ANSI word.
dropterm.command('style-red', 'Restyle the active tab red from script', function()
  dropterm.styles({
    { selector = 'tab.active', declarations = { color = 'red' } },
  })
end)

dropterm.command('style-restore', 'Restore the manifest look', function()
  dropterm.styles(MANIFEST_LOOK)
end)
```


## bell-notify

### README.md

````markdown
# Bell notify

When a pane rings the terminal bell, this plugin raises a desktop
notification. A long build that ends with `printf '\a'` reaches you even
when the drop-down is hidden - the doorbell pattern every terminal
notifier is built on. It demonstrates the manifest's `activation` list
and the terminal event bus, here the `bell` event.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window, and beside it the bell-notify plugin's desktop notification: a card titled DropTerm reading Tab 3 rang the bell.">
</picture>

**What you should see:** the plugin needs `notify-send` (libnotify) on
PATH, the usual desktop notification tool; without it the call fails
quietly and nothing else changes.

1. In any pane, run `printf '\a'`. A notification lands: **Tab 3 rang
   the bell** (your tab's id).
2. Make a real job ring it: `sleep 5; printf '\a'` - hide the terminal
   and the notification still arrives.
3. Many shells ring the bell on tab-completion failures; that shows up
   here too.

## The files, one by one

**`plugin.json`** - the manifest, and the one subtlety of this example:

```json
"activation": ["on_startup"]
```

An event never activates a lazy plugin - only a command press does - so
a plugin that wants to hear events declares `on_startup` and its script
loads at host start. Without it, no handler is registered when the bell
rings, and nothing happens, silently.

**`plugin.lua`** - the script registers for the event:

```lua
dropterm.on('bell', function(p)
  os.execute(string.format("notify-send 'DropTerm' 'Tab %d rang the bell' ...", p.tab))
end)
```

The payload is `{ tab }` - the ringing pane's tab id, the same opaque
number every terminal event carries. A handler that raises costs one
log line and never stops its siblings. `os.execute` runs as you - the
trust model applies, this is your own config executing.

## Surfaces this demonstrates

- the `activation` manifest key with `on_startup` - loading at host
  start so an event can be heard
- the `bell` terminal event and its `{ tab }` payload
- `dropterm.on` - registering a handler on the event bus
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Only want the notification while the terminal is hidden? Watch
  `focus-lost` and `focus-gained` to track that yourself.
- Swap `notify-send` for anything your desktop likes - a sound with
  `paplay`, a message over D-Bus, a webhook.
- Ring on `child-exit` instead (`{ tab, code }`) to be told of every
  finished command, not only bells.

## Reading further

- [Terminal events](../../docs/docs/plugins.md#terminal-events) - the seven events and their payloads
- [Activation](../../docs/docs/plugins.md#activation) - lazy, `on_startup`, `on_startup_finished`
- [Bell](../../docs/docs/bell.md) - the bell itself and the per-tab latch
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="984" height="480" viewBox="0 0 984 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/><g filter="url(#fig-shadow)"><rect x="764" y="60" width="200" height="84" rx="10" class="fl-card" /></g><text x="778" y="88" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-cardt">DropTerm</text><path class="iso-line s-cardt" stroke-width="1.3" fill="none" d="M945 79L951 85M945 85L951 79" data-free=""/><text x="778" y="112" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-cardt">Tab 3 rang the bell</text></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="984" height="480" viewBox="0 0 984 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/><g filter="url(#fig-shadow)"><rect x="764" y="60" width="200" height="84" rx="10" class="fl-card" /></g><text x="778" y="88" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-cardt">DropTerm</text><path class="iso-line s-cardt" stroke-width="1.3" fill="none" d="M945 79L951 85M945 85L951 79" data-free=""/><text x="778" y="112" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-cardt">Tab 3 rang the bell</text></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Bell notify",
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- Rings a desktop notification when a pane's terminal bell rings -
-- the classic "my long job is done" doorbell for a terminal that is
-- usually hidden.
--
-- The manifest carries `activation: ["on_startup"]` so the handler is
-- registered at host start: an event never activates a lazy plugin,
-- and a plugin that is not loaded hears nothing.

local dropterm = require('dropterm')

-- The bell event carries `{ tab }` - the pane that rang. Anything in
-- the pane can ring it: `printf '\a'`, a shell completion, a build.
dropterm.on('bell', function(p)
  -- notify-send is the usual desktop notification tool; where it is
  -- missing the call just fails quietly and nothing else changes.
  os.execute(string.format(
    "notify-send 'DropTerm' 'Tab %d rang the bell' 2>/dev/null",
    p.tab))
end)
```


## bottom-band

### README.md

```markdown
# Bottom band

Your own band: declare one at the bottom edge of the drop-down and
seat a chip in it - the same strip mechanics the shell's own chips
band uses, at the edge you pick.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the bottom-band plugin's own dock strip below the chips band at the bottom edge, carrying one accent chip: greater-than sign, dropterm4.">
</picture>

**What you should see:** copy the folder, and a slim strip appears at
the bottom edge of the drop-down - the band stands from install, no
interpreter required. It shows one chip: `❯ <dir>`, the pane's working
directory's last path segment. Scroll into a different directory and
the chip follows. Click it to copy the full path. Right-click the band
for the band menu (Move to top, Move to bottom, Hide) - the user's
arrangement is remembered across restarts.

## The files, one by one

**`plugin.json`** - the manifest. `bands` declares the band: `id`
`dock` (a slug, and `tab-strip` is off limits - it is the shell's own)
and `edge: bottom`. `activation: ["on_startup"]` because a view the
host cannot ask never paints: a band view must be registered at
launch. Declaring the band alone needs no interpreter; seating the
view does.

**`plugin.lua`** - the script. `panel_view('dock-cwd', …)` seats the
view by naming the band's id as its `container` - the same word a
chips-band view spells `chips` with. The handler answers one chip:
`chip` (the id, unique inside its view, and the press event's
`element_id`), `text` (the cwd's last segment, matched against a
trailing slash), and `copy` (the full path - a click copies instead of
pressing, since `action` is absent). The ctx is the status mirror
flattened in: `cwd` stands only when the terminal has the fact, and a
missing fact hides the chip for that round.

## Surfaces this demonstrates

- manifest `bands` - the declared band: `id`, `edge`
- the edge word `bottom` (`top` and `free` are the same key's other
  values)
- seating a view in a declared band - `container` names the band id
- `dropterm.panel_view` - the view seated in the declared band
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Reading further

- [Declaring a band](../../docs/docs/bands.md#declaring-a-band) - the
  manifest key, the checks, what the user controls
- [Seating a view in a band](../../docs/docs/bands.md#seating-a-view-in-a-band) -
  the container words
- [The band view's ctx](../../docs/docs/bands.md#the-band-views-ctx) - the
  status mirror's facts
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="352" rx="0" class="fl-bg" /><text x="16" y="334" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="354" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="354" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="378" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="366" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="378" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="404" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="408" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="408" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="408" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="408" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="408" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="0" y="434" width="720" height="26" rx="0" class="fl-band" /><rect x="10" y="437" width="91" height="20" rx="6" class="fl-chip" /><text x="19" y="451" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-acc">❯ dropterm4</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="352" rx="0" class="fl-bg" /><text x="16" y="334" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="354" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="354" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="378" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="366" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="378" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="404" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="408" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="408" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="408" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="408" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="408" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="423" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="0" y="434" width="720" height="26" rx="0" class="fl-band" /><rect x="10" y="437" width="91" height="20" rx="6" class="fl-chip" /><text x="19" y="451" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-acc">❯ dropterm4</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Bottom band",
  "bands": [
    { "id": "dock", "edge": "bottom" }
  ],
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- Your own band: a slim strip at the bottom edge of the drop-down,
-- with one chip of yours in it.
--
-- The manifest declares the band: id `dock`, edge `bottom` - the band
-- appears at the bottom edge the moment the plugin is installed,
-- before any interpreter runs. The script seats a view in it by
-- naming the band's id as the view's `container` (the way a view
-- names `chips`). A band lays only while a view is seated in it.
--
-- The chip shows the pane's working directory - one fact from the
-- status mirror every band view's ctx carries - and clicking copies
-- it. Where the user puts the band (move it to the top edge, hide it,
-- resize it) is theirs, and remembered across restarts.

local dropterm = require('dropterm')

-- The view's ctx is the status mirror flattened in beside `settings`:
-- absent facts are absent keys, so no cwd means no chip this round.
dropterm.panel_view('dock-cwd', {
  container = 'dock',
  title = 'Dock',
}, function(ctx)
  if not ctx.cwd or ctx.cwd == '' then return nil end
  local name = ctx.cwd:match('([^/]+)/?$') or ctx.cwd
  return { rows = {
    { chip = 'cwd', text = '❯ ' .. name, copy = ctx.cwd,
      tip = 'Working directory. Click to copy the full path' },
  } }
end)
```


## build-log

### README.md

```markdown
# Build log

The plugin's own visible log: an output channel. One titled section in
the right rail that only this plugin writes to, a command streams a
job's lines into it, another clears it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the build-log plugin's build section in the right rail: a start stamp, the machine's facts from uname and uptime, and the done line, one row per streamed line.">
</picture>

**What you should see:** Settings → Side Panel → **Show the right side
panel**, then bind or palette-pick `log-run` (`Ctrl+Shift+P`). A
**build** section appears below the rail's panel views, one row per
streamed line: a start stamp, the machine's facts, a done line.
`log-clear` empties it; the section itself stands until the plugin is
removed.

## The files, one by one

**`plugin.json`** - the manifest. Two commands, `activation: []` -
nothing loads until the first chord or palette pick.

**`plugin.lua`** - the script. `dropterm.output('build')` opens the
channel - the name is a slug, the identity is the pair (plugin, name),
and calling it again returns a handle to the same channel. The script
clears the channel as it loads, because a channel lives in the host:
lines survive a hot reload, and load-time lines would append to them.
`log-run` appends one `log:line` row per line `io.popen` yields, then
a done line; `log-clear` calls `log:clear()`, which empties the
channel but leaves its section standing. Two caps hold by design: the
newest 200 lines (the oldest leave first), 4,096 bytes per line.

## Surfaces this demonstrates

- the `output` module - `dropterm.output(name)`
- `output.line` - `handle:line(text)` appends one row
- `output.clear` - `handle:clear()` empties the channel
- `dropterm.command` - `log-run` and `log-clear`
- the manifest's `name` key; `commands` - `log-run`, `log-clear`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Output channels](../../docs/docs/plugins.md#output-channels) - the
  handle, the caps, what survives what
- [Panel views](../../docs/docs/plugins.md#panel-views) - the rail the
  channel stands in
- [Script commands](../../docs/docs/script-commands.md) - binding and
  dispatch
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">build</text><text x="534" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-dim">job started 14:03:22</text><text x="534" y="132" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Linux</text><text x="534" y="154" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">up 2 weeks, 3 days,</text><text x="534" y="176" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">4 hours, 51 minutes</text><text x="534" y="198" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-green">job done</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">build</text><text x="534" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-dim">job started 14:03:22</text><text x="534" y="132" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Linux</text><text x="534" y="154" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">up 2 weeks, 3 days,</text><text x="534" y="176" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">4 hours, 51 minutes</text><text x="534" y="198" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-green">job done</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Build log",
  "commands": [
    { "id": "log-run", "description": "Run the demo job and stream its log" },
    { "id": "log-clear", "description": "Clear the log" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- The plugin's own visible log: an output channel.
--
-- `dropterm.output('build')` opens a channel - a titled section in
-- the right rail that only this plugin writes to, so its lines never
-- interleave with the shared `dropterm:` log. `handle:line(text)`
-- appends a row; `handle:clear()` empties it.
--
-- The demo job streams a few honest facts about the machine. A real
-- plugin streams wherever its job reports: a build tool's output, a
-- poll of a log file. Keep targets quick - every dispatch runs under
-- the runtime's timeout machinery.
--
-- Where to look: Settings → Side Panel → Show the right side panel
-- (the rail's gate decides whether sections show; a script never
-- flips it). The channel fills host-side either way.

local dropterm = require('dropterm')

-- One handle per name: calling `output` again with the same name
-- returns the same channel. The name is a slug.
local log = dropterm.output('build')

-- The channel lives in the host, not the interpreter: a hot reload
-- keeps every line, and a script's load-time lines append to what is
-- already there - so a script that wants a clean log clears it as it
-- loads.
log:clear()

dropterm.command('log-run', 'Run the demo job and stream its log', function()
  log:line('job started ' .. os.date('%H:%M:%S'))
  local handle = io.popen('uname -s; uptime -p 2>/dev/null || uptime')
  if handle then
    for line in handle:lines() do
      log:line(line)
    end
    handle:close()
  end
  log:line('job done')
end)

dropterm.command('log-clear', 'Clear the log', function()
  log:clear()
end)
```


## clipboard-history

### README.md

````markdown
# Clipboard history

Every text copy, from any application, lands in a **Clipboard** section
in the right side panel. Click a row to put that clip back on the
clipboard. The history survives restarts. It demonstrates a declared
permission, the `clipboard-change` event, `dropterm.state` persistence,
a `panel_view` in the right rail with clickable rows, a settings row,
and `dropterm.clipboard.write`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the clipboard-history plugin's Clipboard section in the right rail: three copied lines, newest first, any of which a click puts back on the clipboard.">
</picture>

**What you should see:**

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

## The files, one by one

**`plugin.json`** - the manifest declares the permission that gates the
event, and the activation a watcher needs:

```json
"permissions": ["clipboard-watch"],
"activation": ["on_startup"]
```

`clipboard-change` reaches only plugins that declare `clipboard-watch`.
`on_startup` is required: an event never activates a lazy plugin, so a
watcher must be loaded at host start to hear anything. The permission is
a declaration you see on the plugin's card - it gates the event, not the
script; the trust model is the same either way. One `number` settings
row, **Entries to keep**, caps the list.

**`plugin.lua`** - the script. The handler receives `{ text }` - what
the clipboard holds now - with the plugin's settings riding the second
argument:

```lua
dropterm.on('clipboard-change', function(p, s)
  local cut = p.text
  ...
  table.insert(clips, 1, cut)
  while #clips > cap(s.settings) do table.remove(clips) end
  dropterm.state.set('clips', clips)
end)
```

One copy fires one event; a clipboard manager that grabs each copy can
make two events of one copy - this plugin ignores a text equal to the
newest clip, which also stops the write-back loop (clicking a row
writes to the clipboard, which fires the event again).

A right-rail view paints one row per clip:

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

`dropterm.state` is JSON under the plugin's own keys, kept by the host
in `plugins-state.json` - reloads and restarts keep it. One clip is cut
at 1,000 characters, so the store stays well under the 64 KiB per-value
cap.

## Surfaces this demonstrates

- the `permissions` manifest key with `clipboard-watch` - the slug that
  lets the event through
- the `activation` manifest key with `on_startup`
- a `settings` row of the `number` kind - `key`, `type`, `label`,
  `default`, `description`
- the `clipboard-change` bus event and its `{ text }` payload
- `dropterm.on`, `dropterm.state.get` and `dropterm.state.set`
- `dropterm.panel_view` seated in the `right-rail` container, with rows
  whose presses come back as `slot-event`
- `dropterm.clipboard.write`
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Privacy, stated plainly

With this plugin standing, it hears every text copy made in any
application - a password manager's copy included. That is what the
permission declares, and what its settings card says. The clips sit in
plain JSON under your config dir; nothing here protects a secret.

## Reading further

- [Clipboard change](../../docs/docs/plugins.md#clipboard-change) - the event and its caps
- [Panel views](../../docs/docs/plugins.md#panel-views) - seats, rows, presses
- [State](../../docs/docs/plugins.md#state) - the store, its shapes, its caps
- [Settings in ctx](../../docs/docs/plugins.md#settings-in-ctx) - the settings rows on every dispatch
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Clipboard</text><text x="534" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">git push origin main</text><text x="534" y="134" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">cargo watch -x check</text><text x="534" y="158" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">1753941287</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Clipboard</text><text x="534" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">git push origin main</text><text x="534" y="134" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">cargo watch -x check</text><text x="534" y="158" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">1753941287</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Clipboard history",
  "permissions": ["clipboard-watch"],
  "settings": [
    { "key": "keep", "type": "number", "label": "Entries to keep",
      "default": 10, "description": "How many clips the panel remembers" }
  ],
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- A clipboard history: every text copy lands in a right-rail panel,
-- and clicking a row puts that clip back on the clipboard.
--
-- The manifest declares the `clipboard-watch` permission (the
-- clipboard-change event reaches only plugins that declare it) and
-- `on_startup` (an event never activates a lazy plugin, so a watcher
-- loads at host start). One settings row, "Entries to keep", shows on
-- Settings' Plugins page and rides every dispatch as `settings`.

local dropterm = require('dropterm')

local MAX_CLIP = 1000   -- one clip is cut at this many characters
local VIEW_ID = 'clipboard-history'

-- The settings row's value, clamped to a sane band.
local function cap(settings)
  local keep = tonumber(settings and settings['keep']) or 10
  keep = math.floor(keep)
  if keep < 1 then keep = 1 end
  if keep > 50 then keep = 50 end
  return keep
end

-- The clips live in `state`, so they survive reloads and restarts.
-- State stores JSON, so the list is an array of strings.
local function load()
  return dropterm.state.get('clips') or {}
end

-- One event per text copy, from any application. The clip is cut to
-- its stored length first, so comparing against what is already kept
-- catches a repeated copy of the same long text. Writing back what
-- was just read would fire the event again, so a clip equal to the
-- newest one is ignored - that is also what makes a click-to-copy
-- back not re-store the same text.
dropterm.on('clipboard-change', function(p, s)
  local cut = p.text
  if #cut > MAX_CLIP then cut = cut:sub(1, MAX_CLIP) end
  local clips = load()
  if clips[1] == cut then return end
  -- A copy of an older clip moves it to the front instead of doubling.
  for i = 2, #clips do
    if clips[i] == cut then
      table.remove(clips, i)
      break
    end
  end
  table.insert(clips, 1, cut)
  while #clips > cap(s.settings) do table.remove(clips) end
  dropterm.state.set('clips', clips)
end)

-- The panel lists the newest clip first. The right rail stands behind
-- `panel_rail_enabled` in settings (off by default) - a view's handler
-- still runs with the rail hidden; only the painting waits.
dropterm.panel_view(VIEW_ID, {
  container = 'right-rail',
  title = 'Clipboard',
}, function(ctx)
  local clips = load()
  if #clips == 0 then
    return { kind = 'panel', rows = { { text = 'Nothing copied yet' } } }
  end
  local rows = {}
  for i, text in ipairs(clips) do
    local shown = (text:gsub('[\r\n]+', ' '))
    if #shown > 60 then shown = shown:sub(1, 60) .. '…' end
    rows[#rows + 1] = { text = shown, id = i }
  end
  return { kind = 'panel', rows = rows }
end)

-- A row press carries the row's numeric `id` as element_id (a string).
dropterm.on('slot-event', function(p)
  if p.slot == VIEW_ID and p.kind == 'press' then
    local clips = load()
    local text = clips[tonumber(p.element_id)]
    if text then
      dropterm.clipboard.write(text)
    end
  end
end)
```


## color-showcase

### README.md

````markdown
# Color showcase

It demonstrates every place a plugin can put color, all painted at
once: four swatch chips in the band, a tab strip classed round-robin
over the same fills, a rail view showing the palette and the fixed
specimens, a palette card, and a tinted log. Three palettes - candy,
ocean, sunset - are whole rule sheets; a chord or a card button flips
every classed element from one to another at once. Every element is
labeled by what paints it.

Copy the folder and it paints with nothing bound. The band and the
strip show in the drop-down; the rail view needs the right side panel,
which is off by default - Settings → Side Panel → **Show the right
side panel**.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the color-showcase plugin painting its candy palette everywhere: swatch chips in the band, classed tabs, the Palette rail view, and the palette card.">
</picture>

**What you should see:**

1. Four swatch chips in the chips band, each labeled with the hex it
   wears; clicking one copies that hex. A fifth chip spells the
   palette's name, a letter per ink token.
2. Every tab in the strip wears one of the four fills, round-robin by
   position, its name and a ● in the ink measured for that fill. The
   focused tab keeps the app's highlight, and its label still reads:
   each ink was measured over the highlight too.
3. In the right side panel, a `Palette` view: the palette's name, one
   row per fill (the row's background the fill, its text the ink over
   it, naming the hex and the token that rides the slot), then six
   fixed specimens - bold, italic, underline, line-through, an inline
   color, an inline background with its color.
4. All of it colors from launch with nothing bound: the sheet is the
   manifest's, and the script paints from `state` (or candy when
   state is empty).
5. Bind **palette-ocean** (Keybindings page → Script commands) - or
   open **palette-card** and press the **Ocean** button - and every
   classed element flips at once: the chips, the tabs, the rail rows,
   the log's tint. The card's own body text rides the ink tokens, so
   it follows too. The log takes a line: `Ocean applied at 14:03:22`.
6. Flip to ocean, quit, relaunch: the flip survives. A reload drops a
   runtime sheet, so at load the script hands back whatever `state`
   remembers.

## The files, one by one

**`plugin.json`** - the manifest. The `styles` array is the candy
sheet, sixteen rules, one per line: `.fill-N` paints a background,
`.on-N` the ink measured over that fill, `.ink-N` a theme token for
text the app grounds itself, one rule per palette name for the card
buttons, and `output-channel#palette` the log's tint. A bare-class
rule reaches any node wearing the class, so one `.fill-1` rule colors
the chip, the tab and the rail row alike. The `commands` array
declares the four commands the script registers. `activation:
["on_startup"]` stands the views, the tab rows, the log and the
startup re-apply up at launch. Two of the sixteen rules:

```json
{ "selector": ".fill-2", "declarations": { "background": "#ffd93d" } },
{ "selector": ".on-2", "declarations": { "color": "#1b1f24" } }
```

**`plugin.lua`** - the script. `PALETTES` carries one row per palette:
`fills` (the fixed hexes), `ons` (the ink over each fill, each pair
measured past 4.5 to 1) and `inks` (theme tokens). `live()` reads the
palette from `state`, or candy. The log opens at load, its handle
kept.

The sheet. One function derives a palette's whole rule sheet from its
tables - the three class families, a rule per palette name, the log's
tint:

```lua
local function sheet(name)
  local palette = PALETTES[name]
  local rules = {}
  for i = 1, #palette.fills do
    rules[#rules + 1] = { selector = '.fill-' .. i,
                          declarations = { background = palette.fills[i] } }
  end
  ...
```

`sheet('candy')` is the manifest's sheet, rule for rule.

The flip. One call hands the runtime the sheet, remembers the
palette, logs the change, and pulls the repaint:

```lua
local function flip(name)
  dropterm.styles(sheet(name))
  dropterm.state.set('palette', name)
  LOG:line(PALETTES[name].label .. ' applied at ' .. os.date('%H:%M:%S'))
  dropterm.emit('status-refresh')
end
```

The pull matters: a view is re-asked when a script pulls, and the
pull is what makes every label follow the flip.

The views. The chips band, the tab strip and the rail view read
`live()`; the six specimens ride inline `style`, the cascade's last
word, so no sheet can move them:

```lua
rows[#rows + 1] = { class = 'fill-' .. i, spans = {
  { text = fill .. ' - ' .. palette.inks[i], class = 'on-' .. i } } }
```

The card. The button kind: a body of three classed spans, one rule of
thumb per line in the ink tokens, and one button per palette in the
fixed order candy, ocean, sunset:

```lua
buttons = {
  { id = 'palette-candy', label = PALETTES.candy.label, class = 'candy' },
  { id = 'palette-ocean', label = PALETTES.ocean.label, class = 'ocean' },
  { id = 'palette-sunset', label = PALETTES.sunset.label, class = 'sunset' },
},
```

A `slot-event` press whose `element_id` names a button flips to it;
the order walked is the fixed one, so no table order reaches the
user.

## Surfaces this demonstrates

- the chips band - `dropterm.panel_view` seated in `container =
  'chips'`, answering chip rows; a chip's `class` paints it through
  the sheet
- the tab strip - `dropterm.tab_rows`; the tab's `class` fills it, and
  the label spans' `class` inks them
- the rail view - `dropterm.panel_view` in `container =
  'right-rail'`; the row's `class` is its background, the span's
  `class` its ink, and the specimens' inline `style` the last word
- the palette card - `dropterm.dialog`, the button kind; a body
  span's `class` inks its line, a button's `class` dresses it
- the log - `dropterm.output` and the handle's `line`; the channel's
  tint is the `output-channel#palette` rule
- manifest `styles` - the candy sheet, sixteen rules standing from
  launch with no interpreter
- the `styles` module - `dropterm.styles(rules)`, the runtime sheet's
  replacement discipline, one whole sheet per flip
- `dropterm.command` - the four commands the manifest declares, each
  row an `id` and a `description`

## Customize

A palette is one row in `PALETTES`. Its `fills` are four fixed hexes -
edit that one table and its whole sheet follows:

```lua
moss = { label = 'Moss',
         fills = { '#a2d2a4', '#5a9e6f', '#2f6b3a', '#143d1f' },
         ons = { '#1b1f24', '#ffffff', '#ffffff', '#ffffff' },
         inks = { 'bright_green', 'green', 'fg', 'bright_white' } },
```

Add the slug to `ORDER` and the chords, the card and the re-apply
find it; give the manifest a `.moss` rule and the button dresses
before the first flip. The measured rule: a label over its own fill
past 4.5 to 1, an ink over the active tab's highlight past 3 to 1.

## Reading further

- [Styling](../../docs/docs/styling.md) - the two sources, the
  cascade, the addressable tree
- [Declarations](../../docs/docs/styling.md#declarations) - the
  closed property vocabulary, the color tokens
- [Bands and chips](../../docs/docs/bands.md) - the chip's keys,
  the band view's ctx
- [Filling a tab](../../docs/docs/bands.md#filling-a-tab-droptermtab_rows) -
  the `tab_rows` contract
- [Panel views](../../docs/docs/plugins.md#panel-views) - the rail
  view's rows
- [Dialogs](../../docs/docs/plugins.md#dialogs) - the one live
  seat, presses and dismisses
- [Output channels](../../docs/docs/plugins.md#output-channels) -
  the plugin's own log
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;--fig-fill-1:#ff6b9d;--fig-fill-2:#ffd93d;--fig-fill-3:#3ddc97;--fig-fill-4:#7452f5;--fig-on-1:#1b1f24;--fig-on-2:#1b1f24;--fig-on-3:#1b1f24;--fig-on-4:#ffffff;--fig-ink-1:#A475F9;--fig-ink-2:#633C01;--fig-ink-3:#1A7F37;--fig-ink-4:#3192AA;--fig-spec:#0969da;--fig-specbg:#0969da;--fig-specfg:#ffffff;--fig-btn1:#ff6b9d;--fig-btn2:#7cc7ff;--fig-btn3:#ffd8a8;--fig-btnink:#1b1f24;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style>
.fl-fill-1{fill:var(--fig-fill-1)}.fl-fill-2{fill:var(--fig-fill-2)}.fl-fill-3{fill:var(--fig-fill-3)}.fl-fill-4{fill:var(--fig-fill-4)}
.c-on-1{fill:var(--fig-on-1)}.c-on-2{fill:var(--fig-on-2)}.c-on-3{fill:var(--fig-on-3)}.c-on-4{fill:var(--fig-on-4)}
.c-ink-1{fill:var(--fig-ink-1)}.c-ink-2{fill:var(--fig-ink-2)}.c-ink-3{fill:var(--fig-ink-3)}.c-ink-4{fill:var(--fig-ink-4)}
.c-spec1{fill:var(--fig-spec)}.fl-specbg{fill:var(--fig-specbg)}.c-specfg{fill:var(--fig-specfg)}
.fl-btn1{fill:var(--fig-btn1)}.fl-btn2{fill:var(--fig-btn2)}.fl-btn3{fill:var(--fig-btn3)}.c-btnink{fill:var(--fig-btnink)}
.s-mark{stroke:var(--fig-fg)}
</style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="123" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-on-1">Terminal 1 ●</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M115.8 32.8L122.2 39.2M115.8 39.2L122.2 32.8" data-free=""/><rect x="141" y="24" width="123" height="24" rx="6" class="fl-fill-2" /><text x="151" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-on-2">Terminal 2 ●</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M246.8 32.8L253.2 39.2M246.8 39.2L253.2 32.8" data-free=""/><rect x="272" y="24" width="123" height="24" rx="6" class="fl-fill-3" /><text x="282" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-on-3">Terminal 3 ●</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M377.8 32.8L384.2 39.2M377.8 39.2L384.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M413 36L421 36M417 32L417 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Palette</text><text x="534" y="104" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-fg">Candy</text><rect x="520" y="116" width="200" height="24" class="fl-fill-1"/><text x="532" y="132" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-1">#ff6b9d - bright_magenta</text><rect x="520" y="140" width="200" height="24" class="fl-fill-2"/><text x="532" y="156" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-2">#ffd93d - bright_yellow</text><rect x="520" y="164" width="200" height="24" class="fl-fill-3"/><text x="532" y="180" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-3">#3ddc97 - bright_green</text><rect x="520" y="188" width="200" height="24" class="fl-fill-4"/><text x="532" y="204" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-4">#7452f5 - bright_cyan</text><text x="534" y="278" font-size="12" text-anchor="start" xml:space="preserve" font-weight="bold" class="ft c-fg">Bold</text><text x="534" y="302" font-size="12" xml:space="preserve" font-style="italic" class="ft c-fg">Italic</text><text x="534" y="326" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Underline</text><line x1="534" y1="329" x2="598" y2="329" stroke-width="1" class="s-mark "/><text x="534" y="350" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Struck</text><line x1="534" y1="346" x2="577" y2="346" stroke-width="1" class="s-mark "/><text x="534" y="374" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-spec1">Inline color</text><rect x="529" y="386" width="101" height="18" rx="4" class="fl-specbg"/><text x="537" y="399" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-specfg">Inline badge</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-fill-1" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-1">#ff6b9d</text><rect x="424" y="434" width="64" height="22" rx="6" class="fl-fill-2" /><text x="433" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-2">#ffd93d</text><rect x="496" y="434" width="64" height="22" rx="6" class="fl-fill-3" /><text x="505" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-3">#3ddc97</text><rect x="568" y="434" width="64" height="22" rx="6" class="fl-fill-4" /><text x="577" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-4">#7452f5</text><rect x="640" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="649" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-1">C</text><text x="655.6" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-2">a</text><text x="662.2" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-3">n</text><text x="668.8000000000001" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-4">d</text><text x="675.4000000000001" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-1">y</text><rect x="0" y="52" width="520" height="378" rx="0" class="fl-scrim" /><g filter="url(#fig-shadow)"><rect x="70" y="72" width="380" height="150" rx="8" class="fl-strip" /></g><rect x="70.5" y="72.5" width="379" height="149" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="86" y="98" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Palette: Candy</text><text x="86" y="124" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-ink-1">One sheet recolors every classed element.</text><text x="86" y="146" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-ink-2">The fills and their inks are measured pairs.</text><text x="86" y="168" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-ink-3">A button flips the whole window at once.</text><rect x="86" y="184" width="109" height="26" rx="5" class="fl-btn1" /><text x="140.5" y="201" font-size="12" text-anchor="middle" xml:space="preserve" font-weight="600" class="ft c-btnink">Candy</text><rect x="205" y="184" width="109" height="26" rx="5" class="fl-btn2" /><text x="259.5" y="201" font-size="12" text-anchor="middle" xml:space="preserve" font-weight="600" class="ft c-btnink">Ocean</text><rect x="324" y="184" width="109" height="26" rx="5" class="fl-btn3" /><text x="378.5" y="201" font-size="12" text-anchor="middle" xml:space="preserve" font-weight="600" class="ft c-btnink">Sunset</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;--fig-fill-1:#ff6b9d;--fig-fill-2:#ffd93d;--fig-fill-3:#3ddc97;--fig-fill-4:#7452f5;--fig-on-1:#1b1f24;--fig-on-2:#1b1f24;--fig-on-3:#1b1f24;--fig-on-4:#ffffff;--fig-ink-1:#D2A8FF;--fig-ink-2:#E3B341;--fig-ink-3:#56D364;--fig-ink-4:#56D4DD;--fig-spec:#0969da;--fig-specbg:#0969da;--fig-specfg:#ffffff;--fig-btn1:#ff6b9d;--fig-btn2:#7cc7ff;--fig-btn3:#ffd8a8;--fig-btnink:#1b1f24;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style>
.fl-fill-1{fill:var(--fig-fill-1)}.fl-fill-2{fill:var(--fig-fill-2)}.fl-fill-3{fill:var(--fig-fill-3)}.fl-fill-4{fill:var(--fig-fill-4)}
.c-on-1{fill:var(--fig-on-1)}.c-on-2{fill:var(--fig-on-2)}.c-on-3{fill:var(--fig-on-3)}.c-on-4{fill:var(--fig-on-4)}
.c-ink-1{fill:var(--fig-ink-1)}.c-ink-2{fill:var(--fig-ink-2)}.c-ink-3{fill:var(--fig-ink-3)}.c-ink-4{fill:var(--fig-ink-4)}
.c-spec1{fill:var(--fig-spec)}.fl-specbg{fill:var(--fig-specbg)}.c-specfg{fill:var(--fig-specfg)}
.fl-btn1{fill:var(--fig-btn1)}.fl-btn2{fill:var(--fig-btn2)}.fl-btn3{fill:var(--fig-btn3)}.c-btnink{fill:var(--fig-btnink)}
.s-mark{stroke:var(--fig-fg)}
</style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="123" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-on-1">Terminal 1 ●</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M115.8 32.8L122.2 39.2M115.8 39.2L122.2 32.8" data-free=""/><rect x="141" y="24" width="123" height="24" rx="6" class="fl-fill-2" /><text x="151" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-on-2">Terminal 2 ●</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M246.8 32.8L253.2 39.2M246.8 39.2L253.2 32.8" data-free=""/><rect x="272" y="24" width="123" height="24" rx="6" class="fl-fill-3" /><text x="282" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-on-3">Terminal 3 ●</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M377.8 32.8L384.2 39.2M377.8 39.2L384.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M413 36L421 36M417 32L417 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Palette</text><text x="534" y="104" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-fg">Candy</text><rect x="520" y="116" width="200" height="24" class="fl-fill-1"/><text x="532" y="132" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-1">#ff6b9d - bright_magenta</text><rect x="520" y="140" width="200" height="24" class="fl-fill-2"/><text x="532" y="156" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-2">#ffd93d - bright_yellow</text><rect x="520" y="164" width="200" height="24" class="fl-fill-3"/><text x="532" y="180" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-3">#3ddc97 - bright_green</text><rect x="520" y="188" width="200" height="24" class="fl-fill-4"/><text x="532" y="204" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-4">#7452f5 - bright_cyan</text><text x="534" y="278" font-size="12" text-anchor="start" xml:space="preserve" font-weight="bold" class="ft c-fg">Bold</text><text x="534" y="302" font-size="12" xml:space="preserve" font-style="italic" class="ft c-fg">Italic</text><text x="534" y="326" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Underline</text><line x1="534" y1="329" x2="598" y2="329" stroke-width="1" class="s-mark "/><text x="534" y="350" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Struck</text><line x1="534" y1="346" x2="577" y2="346" stroke-width="1" class="s-mark "/><text x="534" y="374" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-spec1">Inline color</text><rect x="529" y="386" width="101" height="18" rx="4" class="fl-specbg"/><text x="537" y="399" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-specfg">Inline badge</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-fill-1" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-1">#ff6b9d</text><rect x="424" y="434" width="64" height="22" rx="6" class="fl-fill-2" /><text x="433" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-2">#ffd93d</text><rect x="496" y="434" width="64" height="22" rx="6" class="fl-fill-3" /><text x="505" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-3">#3ddc97</text><rect x="568" y="434" width="64" height="22" rx="6" class="fl-fill-4" /><text x="577" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-on-4">#7452f5</text><rect x="640" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="649" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-1">C</text><text x="655.6" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-2">a</text><text x="662.2" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-3">n</text><text x="668.8000000000001" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-4">d</text><text x="675.4000000000001" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-ink-1">y</text><rect x="0" y="52" width="520" height="378" rx="0" class="fl-scrim" /><g filter="url(#fig-shadow)"><rect x="70" y="72" width="380" height="150" rx="8" class="fl-strip" /></g><rect x="70.5" y="72.5" width="379" height="149" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="86" y="98" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Palette: Candy</text><text x="86" y="124" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-ink-1">One sheet recolors every classed element.</text><text x="86" y="146" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-ink-2">The fills and their inks are measured pairs.</text><text x="86" y="168" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-ink-3">A button flips the whole window at once.</text><rect x="86" y="184" width="109" height="26" rx="5" class="fl-btn1" /><text x="140.5" y="201" font-size="12" text-anchor="middle" xml:space="preserve" font-weight="600" class="ft c-btnink">Candy</text><rect x="205" y="184" width="109" height="26" rx="5" class="fl-btn2" /><text x="259.5" y="201" font-size="12" text-anchor="middle" xml:space="preserve" font-weight="600" class="ft c-btnink">Ocean</text><rect x="324" y="184" width="109" height="26" rx="5" class="fl-btn3" /><text x="378.5" y="201" font-size="12" text-anchor="middle" xml:space="preserve" font-weight="600" class="ft c-btnink">Sunset</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Color showcase",
  "styles": [
    { "selector": ".fill-1", "declarations": { "background": "#ff6b9d" } },
    { "selector": ".fill-2", "declarations": { "background": "#ffd93d" } },
    { "selector": ".fill-3", "declarations": { "background": "#3ddc97" } },
    { "selector": ".fill-4", "declarations": { "background": "#7452f5" } },
    { "selector": ".on-1", "declarations": { "color": "#1b1f24" } },
    { "selector": ".on-2", "declarations": { "color": "#1b1f24" } },
    { "selector": ".on-3", "declarations": { "color": "#1b1f24" } },
    { "selector": ".on-4", "declarations": { "color": "#ffffff" } },
    { "selector": ".ink-1", "declarations": { "color": "bright_magenta" } },
    { "selector": ".ink-2", "declarations": { "color": "bright_yellow" } },
    { "selector": ".ink-3", "declarations": { "color": "bright_green" } },
    { "selector": ".ink-4", "declarations": { "color": "bright_cyan" } },
    { "selector": ".candy", "declarations": { "background": "#ff6b9d", "color": "#1b1f24" } },
    { "selector": ".ocean", "declarations": { "background": "#7cc7ff", "color": "#1b1f24" } },
    { "selector": ".sunset", "declarations": { "background": "#ffd8a8", "color": "#1b1f24" } },
    { "selector": "output-channel#palette", "declarations": { "background": "#ff6b9d" } }
  ],
  "commands": [
    { "id": "palette-candy", "description": "Flip the look to the candy palette" },
    { "id": "palette-ocean", "description": "Flip the look to the ocean palette" },
    { "id": "palette-sunset", "description": "Flip the look to the sunset palette" },
    { "id": "palette-card", "description": "Open the palette card" }
  ],
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- The gallery's showpiece: every surface a plugin can color, painted
-- at once and labeled by what paints it. The manifest's candy sheet
-- stands from launch; this script paints the chips, the tab strip and
-- the rail view out of the live palette, and three chords, the card's
-- buttons and the card itself flip the whole look at once.

local dropterm = require('dropterm')

local VIEW_ID = 'color-showcase'
local RAIL_ID = 'color-showcase-rail'
local ORDER = { 'candy', 'ocean', 'sunset' }

-- The plugin's own log: the channel opened once at load, its handle
-- kept. The flip appends one line per change.
local LOG = dropterm.output('palette')

-- A palette is its fills (fixed hex), the ink over each fill (fixed
-- hex, each pair measured past 4.5 to 1, the ink measured over the
-- active tab's highlight too), and four theme tokens for text the app
-- grounds itself. The manifest's sheet is candy spelled as rules.
local PALETTES = {
  candy = { label = 'Candy',
            fills = { '#ff6b9d', '#ffd93d', '#3ddc97', '#7452f5' },
            ons = { '#1b1f24', '#1b1f24', '#1b1f24', '#ffffff' },
            inks = { 'bright_magenta', 'bright_yellow', 'bright_green',
                     'bright_cyan' } },
  ocean = { label = 'Ocean',
            fills = { '#7cc7ff', '#1f6feb', '#00c2d1', '#0b5c8f' },
            ons = { '#1b1f24', '#ffffff', '#1b1f24', '#ffffff' },
            inks = { 'bright_blue', 'bright_cyan', 'cyan',
                     'bright_white' } },
  sunset = { label = 'Sunset',
             fills = { '#ffd8a8', '#ff7b54', '#e8590c', '#c2255c' },
             ons = { '#1b1f24', '#1b1f24', '#1b1f24', '#ffffff' },
             inks = { 'bright_red', 'bright_yellow', 'bright_magenta',
                      'bright_white' } },
}

-- The palette to paint: the one state remembers, or candy.
local function live()
  return PALETTES[dropterm.state.get('palette') or 'candy']
end

-- One sheet per palette, derived whole from its tables: the three
-- class families, then a rule per palette name (each card button
-- dressed in its own look whatever is live), then the log's tint.
local function sheet(name)
  local palette = PALETTES[name]
  local rules = {}
  for i = 1, #palette.fills do
    rules[#rules + 1] = { selector = '.fill-' .. i,
                          declarations = { background = palette.fills[i] } }
  end
  for i = 1, #palette.ons do
    rules[#rules + 1] = { selector = '.on-' .. i,
                          declarations = { color = palette.ons[i] } }
  end
  for i = 1, #palette.inks do
    rules[#rules + 1] = { selector = '.ink-' .. i,
                          declarations = { color = palette.inks[i] } }
  end
  for _, each in ipairs(ORDER) do
    rules[#rules + 1] = { selector = '.' .. each,
                          declarations = { background = PALETTES[each].fills[1],
                                           color = PALETTES[each].ons[1] } }
  end
  rules[#rules + 1] = { selector = 'output-channel#palette',
                        declarations = { background = palette.fills[1] } }
  return rules
end

-- A flip is one call. The runtime sheet is replaced whole, the state
-- remembers the palette, the log takes a line, and the pull re-asks
-- every view so its labels follow.
local function flip(name)
  dropterm.styles(sheet(name))
  dropterm.state.set('palette', name)
  LOG:line(PALETTES[name].label .. ' applied at ' .. os.date('%H:%M:%S'))
  dropterm.emit('status-refresh')
end

-- The chips band: four swatches wearing a fill and the ink measured
-- for it, each labeled with the hex it paints and copied on click,
-- then one chip spelling the palette's name, a letter per ink.
dropterm.panel_view(VIEW_ID, { container = 'chips', title = 'Palette' }, function()
  local palette = live()
  local rows = {}
  for i, fill in ipairs(palette.fills) do
    rows[i] = { chip = 'swatch-' .. i, text = fill,
                class = 'fill-' .. i .. ' on-' .. i,
                tip = 'Fill ' .. i .. ' of the ' .. palette.label
                  .. ' palette. Click to copy',
                copy = fill }
  end
  local letters = {}
  for at = 1, #palette.label do
    local n = (at - 1) % #palette.inks + 1
    letters[at] = { text = palette.label:sub(at, at), class = 'ink-' .. n }
  end
  rows[#palette.fills + 1] = { chip = 'palette-name', spans = letters,
                               tip = 'The live palette, a letter per ink' }
  return { rows = rows }
end)

-- The tab strip: each tab classed by its position, round-robin over
-- the fills, its name and its dot in the ink measured over that fill
-- - and over the highlight too, since the focused tab keeps the
-- highlight and takes the rule's color.
dropterm.tab_rows(function(tabs)
  local count = #live().fills
  local out = {}
  for at, tab in ipairs(tabs) do
    local n = (at - 1) % count + 1
    out[tab.id] = { class = 'fill-' .. n .. ' on-' .. n, rows = {
      { spans = { { text = tab.name, class = 'on-' .. n },
                  { text = '●', class = 'on-' .. n } } } } }
  end
  return out
end)

-- The fixed specimens: the four text styles and two inline colors,
-- painted by inline style alone - the cascade's last word, so no
-- sheet can move them.
local SPECIMENS = {
  { text = 'Bold', style = { ['font-weight'] = 'bold' } },
  { text = 'Italic', style = { ['font-style'] = 'italic' } },
  { text = 'Underline', style = { ['text-decoration'] = 'underline' } },
  { text = 'Struck', style = { ['text-decoration'] = 'line-through' } },
  { text = 'Inline color', style = { color = '#0969da' } },
  { text = 'Inline badge', style = { background = '#0969da',
                                     color = '#ffffff' } },
}

-- The rail view: the palette's name, one row per fill (the row's
-- background the fill, its one span the ink over it, naming the hex
-- and the token that rides the slot), then the six specimens.
dropterm.panel_view(RAIL_ID, { container = 'right-rail', title = 'Palette' }, function()
  local palette = live()
  local rows = { { text = palette.label } }
  for i, fill in ipairs(palette.fills) do
    rows[#rows + 1] = { class = 'fill-' .. i, spans = {
      { text = fill .. ' - ' .. palette.inks[i], class = 'on-' .. i } } }
  end
  for _, specimen in ipairs(SPECIMENS) do
    rows[#rows + 1] = { spans = { specimen } }
  end
  return { kind = 'panel', rows = rows }
end)

-- Three chords, one per palette.
dropterm.command('palette-candy', 'Flip the look to the candy palette', function()
  flip('candy')
end)

dropterm.command('palette-ocean', 'Flip the look to the ocean palette', function()
  flip('ocean')
end)

dropterm.command('palette-sunset', 'Flip the look to the sunset palette', function()
  flip('sunset')
end)

-- The palette card: the button kind, one rule of thumb per line in
-- the ink tokens, and one button per palette, in the fixed order.
dropterm.command('palette-card', 'Open the palette card', function()
  dropterm.dialog({
    title = 'Palette: ' .. live().label,
    body = {
      { text = 'One sheet recolors every classed element.', class = 'ink-1' },
      { text = 'The fills and their inks are measured pairs.', class = 'ink-2' },
      { text = 'A button flips the whole window at once.', class = 'ink-3' },
    },
    buttons = {
      { id = 'palette-candy', label = PALETTES.candy.label, class = 'candy' },
      { id = 'palette-ocean', label = PALETTES.ocean.label, class = 'ocean' },
      { id = 'palette-sunset', label = PALETTES.sunset.label, class = 'sunset' },
    },
  })
end)

-- The card's buttons: a press whose element_id names a button flips
-- to it. The order walked is the fixed one, so no table order
-- reaches the user.
dropterm.on('slot-event', function(p)
  if p.kind ~= 'press' then return end
  for _, name in ipairs(ORDER) do
    if p.element_id == 'palette-' .. name then flip(name) end
  end
end)

-- A reload drops the runtime sheet and the manifest's candy sheet
-- then stands alone; whatever state remembers is handed back at load.
local remembered = dropterm.state.get('palette')
if remembered and remembered ~= 'candy' then flip(remembered) end
```


## command-watch

### README.md

```markdown
# Command watch

A chip in the chips band that stands while a command runs - in any
tab, shown or hidden - and clears the moment it ends. It demonstrates
the start half of the command lifecycle: `command-started` and
`child-exit` bracket every command the shell integration marks, so a
long build in a hidden tab is visible from the band the moment the
drop-down opens.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the command-watch plugin's ▶ running chip in the chips band while sleep 30 runs at the prompt.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the listeners stand from launch.
Start any command (`sleep 30`): the `▶ running` chip appears the
moment the command starts, whether or not the drop-down is open. When
the command ends, the chip is gone. Without shell integration no mark
arrives, nothing fires, and the chip stays silent - DropTerm guesses
nothing from a prompt.

## The files, one by one

**`plugin.json`** - the manifest. No command, no settings:
`activation: ["on_startup"]`, because an event never activates a lazy
plugin - the listeners have to stand before the first prompt.

**`plugin.lua`** - the script. `dropterm.on('command-started', …)`
raises one plugin-local flag and `dropterm.on('child-exit', …)`
clears it; the flag tracks one command at a time across the fleet -
every start raises it, every exit clears it. The band view answers a
chip while the flag stands and `nil` otherwise, so the chip's whole
life is the command's own: raised at the start mark, cleared at the
exit mark.

## Surfaces this demonstrates

- the terminal event `command-started` - a command started, `{ tab }`
- the terminal event `child-exit` - the same command's end, clearing the flag
- `dropterm.on` - registering the two listeners
- `dropterm.panel_view` seated in the `chips` container - the chip the flag raises
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Track one flag per tab instead: keep a table keyed by the payloads'
  `tab`, raise it on `command-started`, clear it on `child-exit`, and
  the chip can show how many tabs are running something.
- Name the command: the mark carries no command text, so read
  `ctx.foreground` in the view - the status mirror's fact for the
  pane's running program - or set `copy` on the chip so a click
  carries something away.

## Reading further

- [Terminal events](../../docs/docs/plugin-runtime.md#terminal-events) - the events and their payloads
- [Bands and chips](../../docs/docs/bands.md) - the band, the chip's keys, the ctx mirror
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><text x="31.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">sleep 30</text><rect x="94" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="424" y="434" width="77" height="22" rx="6" class="fl-chip" /><text x="433" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">▶ running</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><text x="31.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">sleep 30</text><rect x="94" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="424" y="434" width="77" height="22" rx="6" class="fl-chip" /><text x="433" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">▶ running</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Command watch",
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- A chip in the chips band that stands while a command runs - in any
-- tab, shown or hidden - and clears the moment it ends.
--
-- The whole plugin is two events and one view: `command-started`
-- raises a plugin-local flag, `child-exit` clears it, and a band view
-- answers a chip while the flag stands. One flag serves the fleet:
-- the chip says a command is running, not which one - the status
-- mirror's `foreground` fact names the program per pane.

local dropterm = require('dropterm')

-- The manifest carries `activation: ["on_startup"]`: an event
-- listener has to stand before the first prompt, and an event never
-- activates a lazy plugin.
local running = false

dropterm.on('command-started', function()
  running = true
end)

dropterm.on('child-exit', function()
  running = false
end)

dropterm.panel_view('command-watch', { container = 'chips', title = 'Running' }, function()
  if not running then return nil end   -- nothing running: no chip this round
  return { rows = {
    { chip = 'command-watch', text = '▶ running',
      tip = 'A command is running somewhere. It clears when the command ends' },
  } }
end)
```


## deploy-panel

### README.md

```markdown
# Deploy panel

A Panel you declare in the manifest and drive from your own code:
declare it, seat one view in it, then float, open, and dock it from
three commands - the same moves the palette row and the dock button
make, because the calls end in exactly those.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the deploy-panel plugin's panel floated: a titled window named Deploy inside the drop-down, reading Deploy target: this machine, with the note to bind deploy-float or pick the panel in the palette.">
</picture>

**What you should see:** a **Deploy** row under *Plugin panels* in the
command palette (`Ctrl+Shift+P`) the moment the plugin is copied -
declaring needs no interpreter. Bind `deploy-float`, or add the
panel's palette row to a chord, and the panel pops out as a titled
window inside the drop-down; `deploy-open` does the same (the declared
act is a float here); `deploy-dock` puts it back in the right rail.
The rail itself stands behind Settings → Side Panel → **Show the right
side panel**; a floating panel shows regardless.

## The files, one by one

**`plugin.json`** - the manifest. `panels` declares the Panel: `id`
`deploy` (its palette row binds under `panel/deploy`), `title`
"Deploy" (the floating window's header and the palette row), and
`on_summon: "float"` - picking the row pops the Panel out instead of
flashing it in the rail. `commands` declares the three chords. The
Panel stands from install; the commands need the script loaded once.

**`plugin.lua`** - the script. The `panel_view` call seats one view in
the right rail and names `panel = 'deploy'`, spelling out its
membership (a view that names no Panel joins its plugin's own Panel
anyway; only a view in the right rail joins a Panel at all). Its two
rows show the pane's ssh destination from the status mirror, absent
facts handled with `or`. The three commands call
`dropterm.panels.float` (with a first-open bounds suggestion, applied
once), `dropterm.panels.open` (the declared act - a float here; on a
floating panel it only raises it, so it can run again and again), and
`dropterm.panels.dock` (a no-op on a docked panel - there is no close,
because closing a panel is docking it).

## Surfaces this demonstrates

- manifest `panels` - the declared Panel: `id`, `title`, `on_summon`
- the `panels` module - `panels.open`, `panels.float`, `panels.dock`,
  each answering `true`/`false`
- the summon words - `float` declared; `reveal` is the same key's
  other value (the default when the key is absent)
- `dropterm.panel_view` - the view seated in the `right-rail` container that joins the Panel, so it has a member to float
- `dropterm.command` - `deploy-float`, `deploy-open` and `deploy-dock`
- the manifest's `name` key; `commands` - `deploy-float`, `deploy-open`, `deploy-dock`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Panels](../../docs/docs/plugins.md#panels) - membership, summoning, the
  floating window, the three calls
- [Panel views](../../docs/docs/plugins.md#panel-views) - the seating verb
- [Script commands](../../docs/docs/script-commands.md) - binding and
  dispatch
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><g filter="url(#fig-shadow)"><rect x="190" y="108" width="340" height="118" rx="8" class="fl-strip" /></g><rect x="190.5" y="108.5" width="339" height="117" rx="8" fill="none" stroke-width="1" class="s-border"/><rect x="191" y="109" width="338" height="30" rx="7" class="fl-chip" /><text x="204" y="129" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Deploy</text><rect x="478" y="114" width="42" height="20" rx="5" class="fl-bg" /><rect x="478" y="114" width="42" height="20" rx="5" fill="none" stroke-width="0.8" class="s-dim"/><text x="499" y="128" font-size="10" text-anchor="middle" xml:space="preserve" class="ft c-fg">Dock</text><text x="206" y="162" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-fg">Deploy target: this machine</text><text x="206" y="186" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Bind deploy-float, or pick the</text><text x="206" y="205" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-dim">panel in the palette.</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><g filter="url(#fig-shadow)"><rect x="190" y="108" width="340" height="118" rx="8" class="fl-strip" /></g><rect x="190.5" y="108.5" width="339" height="117" rx="8" fill="none" stroke-width="1" class="s-border"/><rect x="191" y="109" width="338" height="30" rx="7" class="fl-chip" /><text x="204" y="129" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Deploy</text><rect x="478" y="114" width="42" height="20" rx="5" class="fl-bg" /><rect x="478" y="114" width="42" height="20" rx="5" fill="none" stroke-width="0.8" class="s-dim"/><text x="499" y="128" font-size="10" text-anchor="middle" xml:space="preserve" class="ft c-fg">Dock</text><text x="206" y="162" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-fg">Deploy target: this machine</text><text x="206" y="186" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Bind deploy-float, or pick the</text><text x="206" y="205" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-dim">panel in the palette.</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Deploy panel",
  "panels": [
    { "id": "deploy", "title": "Deploy", "on_summon": "float" }
  ],
  "commands": [
    { "id": "deploy-float", "description": "Float the Deploy panel" },
    { "id": "deploy-open", "description": "Open the Deploy panel (its declared act)" },
    { "id": "deploy-dock", "description": "Dock the Deploy panel back into the rail" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- A Panel you declare in the manifest and drive from your own code.
--
-- The manifest declares the Panel: one row, `deploy`, titled
-- "Deploy", whose palette row (under `panel/deploy`) pops it out when
-- picked, because `on_summon` names `float`. Declaring needs no
-- interpreter, so the palette row stands the moment the plugin is
-- installed.
--
-- The script adds the Panel's one member - a right-rail view. Only a
-- view in the right rail joins a Panel; naming `panel = 'deploy'`
-- spells the membership out (a view that names no Panel joins its
-- plugin's own Panel anyway).
--
-- Three commands drive the three calls the `dropterm.panels` table
-- carries: `float` pops it out wherever it was, `open` performs its
-- declared act (here a float, since that is what the manifest
-- declared), and `dock` returns it to the rail. Each answers true or
-- false; the user's own drag, dock button, and palette row keep their
-- say the whole time.

local dropterm = require('dropterm')

-- The Panel's one member: a right-rail view that joins `deploy`.
-- The rail stands behind `panel_rail_enabled` in settings (off by
-- default); summoning a Panel floats it even with the rail hidden.
dropterm.panel_view('deploy-panel', {
  container = 'right-rail',
  title = 'Deploy',
  panel = 'deploy',
}, function(ctx)
  return { kind = 'panel', rows = {
    { text = 'Deploy target: ' .. (ctx.ssh_destination or 'this machine') },
    { text = 'Bind deploy-float, or pick the panel in the palette.' },
  } }
end)

-- `float` pops the Panel out whatever it declared; the second
-- argument is the first-open suggestion, in pixels. It applies once -
-- `panels.ron` records the window from then on, and the user's drag
-- and resize win after that.
dropterm.command('deploy-float', 'Float the Deploy panel', function()
  dropterm.panels.float('deploy', { x = 40, y = 48, width = 560, height = 320 })
end)

-- `open` performs the declared act: a `reveal` Panel flashes where it
-- stands, this one (declared `float`) pops out. On an already
-- floating Panel every call only brings it to the front, so this can
-- run again and again.
dropterm.command('deploy-open', 'Open the Deploy panel (its declared act)', function()
  dropterm.panels.open('deploy')
end)

-- `dock` returns a floating Panel to the rail; on a docked one it
-- does nothing. There is no close call, because closing is docking.
dropterm.command('deploy-dock', 'Dock the Deploy panel back into the rail', function()
  dropterm.panels.dock('deploy')
end)
```


## deploy-progress

### README.md

````markdown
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

- [Progress](../../docs/docs/plugins.md#progress) - the three calls, the chip, the cancel intent
- [Panel views](../../docs/docs/plugins.md#panel-views) - the ask cadence that drives this demo
- [State](../../docs/docs/plugins.md#state) - the latch and the counters
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Deploy</text><text x="534" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Step 3 of 10. Click</text><text x="534" y="130" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">the chip to cancel.</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="117" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◐ Deploying 30%</text><rect x="135" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="144" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="194" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="203" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="306" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="315" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="372" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="381" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="477" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="486" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Deploy</text><text x="534" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Step 3 of 10. Click</text><text x="534" y="130" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">the chip to cancel.</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="117" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◐ Deploying 30%</text><rect x="135" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="144" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="194" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="203" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="306" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="315" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="372" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="381" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="477" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="486" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Deploy progress",
  "commands": [
    { "id": "deploy-run", "description": "Start a 10-step demo deploy" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- A demo deploy that reports progress: a command starts it, a chip
-- leads the chips band counting the steps, a small rail section names
-- the current step, and clicking the chip cancels.
--
-- The demo's clock is honest about the platform: the rail view is
-- asked at each show of the drop-down and once a second while it
-- stands, and each ask advances one step. A real plugin advances from
-- wherever its job reports instead - a build tool's output, a poll of
-- a log file, each step's completion - and the chip follows whatever
-- the script reports.

local dropterm = require('dropterm')

local TOTAL = 10
local ID = 'deploy'
local VIEW_ID = 'deploy'

local function running()
  return dropterm.state.get('open') == true
end

-- Forget the job's counters. state.set with nil deletes the key.
local function forget()
  dropterm.state.set('open', nil)
  dropterm.state.set('step', nil)
  dropterm.state.set('finished', nil)
end

-- The rail section: the step list while the job runs, the done line
-- for one round after it. Each ask is one dispatch, so the handler is
-- also what moves the job forward.
dropterm.panel_view(VIEW_ID, { container = 'right-rail', title = 'Deploy' }, function()
  if not running() then return nil end

  local step = dropterm.state.get('step') or 0
  if step < TOTAL then
    step = step + 1
    dropterm.state.set('step', step)
    dropterm.progress.advance(ID)   -- one step per ask; `by` defaults to 1
    return { kind = 'panel', rows = {
      { text = 'Step ' .. step .. ' of ' .. TOTAL .. '. Click the chip to cancel.' } } }
  end

  -- Reaching the total does not finish the item - wrap-up work is
  -- still work - so the script finishes it once (the latch keeps the
  -- next ask from finishing again), shows the done line, and forgets.
  if not dropterm.state.get('finished') then
    dropterm.state.set('finished', true)
    dropterm.progress.finish(ID)
    forget()
    return { kind = 'panel', rows = { { text = 'Deployed. ' .. TOTAL .. ' of '
      .. TOTAL .. ' steps.', style = { color = 'green', icon = '◉' } } } }
  end
  return nil
end)

-- One progress item is live at a time. Its chip leads the chips band
-- while it stands - `◐ Deploying 30%` - and `cancellable` makes the
-- click an intent instead of a copy.
dropterm.command('deploy-run', 'Start a 10-step demo deploy', function()
  if running() then return end
  dropterm.state.set('open', true)
  dropterm.state.set('step', 0)
  dropterm.progress.open(ID, { title = 'Deploying', total = TOTAL, cancellable = true })
end)

-- The cancel is an intent: the chip stays until the script calls
-- finish, which this does at once - there is nothing to wind down.
dropterm.on('slot-event', function(p)
  if p.kind == 'cancel' and p.element_id == ID and running() then
    dropterm.progress.finish(ID)
    forget()
  end
end)
```


## deploy-where

### README.md

```markdown
# Deploy where

A dialog that asks with a single-select list: the `pick` kind - items
to choose from, keyboard or click, the chosen row's `id` arriving as
the answer.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the deploy-where plugin's pick dialog over the pane: the title Deploy where? above two rows, Staging highlighted in the accent color and Production in red.">
</picture>

**What you should see:** bind or palette-pick `deploy-ask`
(`Ctrl+Shift+P`). A **Deploy where?** dialog opens with two rows:
Staging, and Production in the danger class. Up/Down move the
highlight, Enter or a click picks; the pick closes and the shared
`dropterm:` log gains one line - `deploy-where: picked staging` (or
`prod`). Escape or the scrim dismisses it and logs nothing.

## The files, one by one

**`plugin.json`** - the manifest. One command, `activation: []`.

**`plugin.lua`** - the script. The command calls `dropterm.dialog`
with `kind = 'pick'`, a `title`, and `items` - one to fifty rows, each
`id` (non-empty, unique; it becomes the answer's `element_id`) and
`label`, here plus `class = 'danger'` on Production, the style hook
the dialog-item rules address. `request_id` is echoed on every event
the dialog emits, so the `slot-event` branch answers this dialog
alone. `pick:select` carries the chosen row's `id` as `element_id`;
the demo logs it - with the comment marking where a real plugin acts
(`state`, `progress`, an output channel: surfaces that work from every
handler, where `send_text` would drop, since a `slot-event` carries no
pane to write to). `pick:dismiss` adds nothing.

## Surfaces this demonstrates

- the `pick` dialog kind - `kind = 'pick'`, the `items` list
- the pick's answers - `pick:select` (the row's `id` as
  `element_id`) and `pick:dismiss`
- `dropterm.command` - `deploy-ask` opens the pick
- `dropterm.dialog` - raising the pick dialog
- `dropterm.on` and the `slot-event` answer - the pick's select or dismiss arrives as a `slot-event`
- the manifest's `name` key; `commands` - `deploy-ask`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Input and pick kinds](../../docs/docs/plugins.md#input-and-pick-kinds) -
  both asking kinds, the per-kind keysets, the answer words
- [Dialogs](../../docs/docs/plugins.md#dialogs) - the one live seat,
  `request_id`, presses and dismisses
- [Script commands](../../docs/docs/script-commands.md) - binding and
  dispatch
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="0" y="52" width="720" height="378" rx="0" class="fl-scrim" /><g filter="url(#fig-shadow)"><rect x="190" y="72" width="340" height="132" rx="8" class="fl-strip" /></g><rect x="190.5" y="72.5" width="339" height="131" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="206" y="99" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Deploy where?</text><rect x="200" y="114" width="320" height="34" rx="5" class="fl-chip" /><rect x="200" y="114" width="320" height="34" rx="5" fill="none" stroke-width="1.4" class="s-acc"/><text x="210" y="135" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-acc">Staging</text><text x="210" y="173" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-red">Production</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="0" y="52" width="720" height="378" rx="0" class="fl-scrim" /><g filter="url(#fig-shadow)"><rect x="190" y="72" width="340" height="132" rx="8" class="fl-strip" /></g><rect x="190.5" y="72.5" width="339" height="131" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="206" y="99" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Deploy where?</text><rect x="200" y="114" width="320" height="34" rx="5" class="fl-chip" /><rect x="200" y="114" width="320" height="34" rx="5" fill="none" stroke-width="1.4" class="s-acc"/><text x="210" y="135" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-acc">Staging</text><text x="210" y="173" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-red">Production</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Deploy where",
  "commands": [
    { "id": "deploy-ask", "description": "Ask where to deploy, then type the line" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- A dialog that asks with a single-select list: the `pick` kind.
--
-- The command opens the dialog; the answer arrives as a `slot-event`
-- whose `element_id` carries the chosen row's `id`. This demo logs
-- the pick - the comment in the handler marks where a real plugin
-- acts. Escape, the scrim, or a focus escape answers `pick:dismiss`
-- instead, and this script adds nothing there.
--
-- One gotcha worth spelling out: the pane-writing verb, `send_text`,
-- drops inside a `slot-event` - the event carries no pane for it to
-- write to. A real plugin acts on the pick through surfaces that work
-- from every handler: `state`, a progress item, a channel.
--
-- `request_id` is echoed on every event the dialog emits, so this
-- branch answers this dialog alone - the same guard tasks-panel uses
-- for its input dialog.

local dropterm = require('dropterm')

dropterm.command('deploy-ask', 'Ask where to deploy, then type the line', function()
  dropterm.dialog({
    kind = 'pick',
    title = 'Deploy where?',
    items = {
      { id = 'staging', label = 'Staging' },
      { id = 'prod', label = 'Production', class = 'danger' },
    },
    request_id = 'deploy-where',
  })
end)

dropterm.on('slot-event', function(p)
  if p.request_id ~= 'deploy-where' then return end
  if p.kind == 'pick:select' then
    -- The chosen row's `id` is `element_id`. A real plugin acts here -
    -- through `state`, `progress`, or an output channel, which all
    -- work from every handler (`send_text` would drop).
    print('deploy-where: picked ' .. p.element_id)
  end
  -- `pick:dismiss` adds nothing: no pick, no line.
end)
```


## dir-history

### README.md

```markdown
# Dir history

A step back: the directory a tab left, one command away. Each tab
remembers where it came from, and one command returns it there, the way
`cd -` does.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with dir-history's return trip: cd '/tmp' typed at the prompt, back to the directory the tab left.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the listener stands from launch. In
any tab, `cd` somewhere (`cd /tmp`), then run **Return this tab to the
directory it left** from the command palette or a chord you bound: the
tab receives `cd` with the directory you left, and you are back where
you started. Run it once more and you return the other way, because the
step back was itself a move. A tab that never moved types nothing. Run
the command at a prompt: `send_text` writes as if typed, so a running
command receives the line when it ends.

## The files, one by one

**`plugin.json`** - the manifest. One command, `dir-back`, and
`activation: ["on_startup"]`: the listener has to stand before the
first `cd`, and an event never activates a lazy plugin.

**`plugin.lua`** - the script. `dropterm.on('cwd-changed', …)` receives
`{ tab, cwd }` each time a tab's working directory moves, in a hidden
tab as in the active one, and keeps the tab's last two directories in
`dropterm.state`. `dropterm.command` registers the return trip:
`send_text` writes the `cd` into the tab the command ran on, with the
path quoted so a space or an apostrophe in it stays one argument. The
command sends from its own run because that is the handler with a
pane; `send_text` writes nowhere inside a `slot-event`.

## Surfaces this demonstrates

- the terminal event `cwd-changed` - a tab's working directory moved, `{ tab, cwd }`
- `dropterm.on` - registering the listener
- `dropterm.command` and `dropterm.send_text` - the return trip, from the handler that has a pane
- `dropterm.state` - the plugin's own store, holding each tab's pair
- the manifest's `name` and `commands` keys; `activation: ["on_startup"]`, loading at host start

## Customize

- Keep the whole history per tab, and step back several directories.
- A panel view listing the directories a tab visited, newest first.

## Reading further

- [Terminal events](../../docs/docs/plugin-runtime.md#terminal-events) - the events and their payloads
- [State](../../docs/docs/plugin-state.md) - the plugin's own store
- [Script commands](../../docs/docs/script-commands.md) - binding and dispatch
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><text x="31.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">cd '/tmp'</text><rect x="101.80000000000001" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><text x="31.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">cd '/tmp'</text><rect x="101.80000000000001" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Dir history",
  "commands": [
    { "id": "dir-back", "description": "Return this tab to the directory it left" }
  ],
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- A step back: the directory a tab left, one command away. Each tab
-- remembers where it came from, and one command `cd`s it back there,
-- the way `cd -` does.
--
-- `cwd-changed` is what makes this work with nothing on screen: the
-- tick that polls each pane reports every move, in a hidden tab as in
-- the active one, so the history grows while no surface is shown. The
-- manifest carries `activation: ["on_startup"]` for that reason - an
-- event never activates a lazy plugin.

local dropterm = require('dropterm')

-- The history lives in the plugin's own store, one pair per tab:
-- `last:<tab>` is where the tab works now, `prev:<tab>` where it was
-- before its last move.
local function remember(tab, cwd)
  local history = dropterm.state.get('history') or {}
  local last = history['last:' .. tab]
  if last and last ~= cwd then
    history['prev:' .. tab] = last
  end
  history['last:' .. tab] = cwd
  dropterm.state.set('history', history)
end

dropterm.on('cwd-changed', function(p)
  remember(p.tab, p.cwd)
end)

-- A directory may hold a space or an apostrophe; quoted this way the
-- shell reads it as one argument.
local function quoted(path)
  return "'" .. path:gsub("'", "'\"'\"'") .. "'"
end

-- A press dispatches with `{ tab }` - the pane the command ran on.
-- send_text writes there as if typed, so the line ends with \n to run.
-- A tab that never moved has nothing to go back to, and nothing types.
dropterm.command('dir-back', 'Return this tab to the directory it left', function(p)
  local history = dropterm.state.get('history') or {}
  local prev = history['prev:' .. p.tab]
  if prev then
    dropterm.send_text('cd ' .. quoted(prev) .. '\n')
  end
end)
```


## job-exit

### README.md

```markdown
# Job exit

The job-done doorbell's other half: a desktop notification when a
pane's work ends. `child-exit` fires per finished command; `exit`
fires as the pane's shell tears down.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window, and beside it the job-exit plugin's desktop notification: a card titled DropTerm reading Tab 3: job finished (exit 0).">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the listeners stand from launch. In
any pane, run a quick job (`sleep 2`) and watch the desktop
notification land when it wraps up, with its exit status in the text.
Close the pane, and a second notification announces the shell itself
exiting. (No `notify-send` on the machine, nothing shows; nothing else
changes.)

## The files, one by one

**`plugin.json`** - the manifest. No commands and no views - two event
listeners only. `activation: ["on_startup"]` is what makes them work:
an event never activates a lazy plugin, so a plugin that only hears
events must load at host start. Strip the key and the script sleeps
and hears nothing.

**`plugin.lua`** - the script. `dropterm.on('child-exit', …)` receives
`{ tab, code }` - the pane and the job's exit status - and raises one
`notify-send` naming both. `dropterm.on('exit', …)` receives
`{ tab }`, the pane whose shell is tearing down, and announces it. The
 payloads are minimal on purpose: `tab` is an opaque id, meaningful
only to correlate events.

## Surfaces this demonstrates

- the terminal event `child-exit` - a command finished, `{ tab, code }`
- the terminal event `exit` - the shell exited, `{ tab }`
- `dropterm.on` - registering both handlers
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Reading further

- [Terminal events](../../docs/docs/plugins.md#terminal-events) - the seven
  events and their payloads
- [Activation](../../docs/docs/plugins.md#activation) - lazy, `on_startup`,
  `on_startup_finished`
- [Bell](../../docs/docs/bell.md) - the doorbell's first half
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="1022" height="480" viewBox="0 0 1022 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/><g filter="url(#fig-shadow)"><rect x="764" y="60" width="238" height="84" rx="10" class="fl-card" /></g><text x="778" y="88" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-cardt">DropTerm</text><path class="iso-line s-cardt" stroke-width="1.3" fill="none" d="M983 79L989 85M983 85L989 79" data-free=""/><text x="778" y="112" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-cardt">Tab 3: job finished (exit 0)</text></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="1022" height="480" viewBox="0 0 1022 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/><g filter="url(#fig-shadow)"><rect x="764" y="60" width="238" height="84" rx="10" class="fl-card" /></g><text x="778" y="88" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-cardt">DropTerm</text><path class="iso-line s-cardt" stroke-width="1.3" fill="none" d="M983 79L989 85M983 85L989 79" data-free=""/><text x="778" y="112" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-cardt">Tab 3: job finished (exit 0)</text></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Job exit",
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- The job-done doorbell's other half: a desktop notification when a
-- pane's work ends, not just when it rings.
--
-- Two events cover the ending of things:
--
--   `child-exit` fires per finished command (the OSC 133;D report the
--   shell emits when a job wraps up), carrying `{ tab, code }`.
--
--   `exit` fires once, as the tab's whole shell tears down, carrying
--   `{ tab }`.
--
-- The manifest carries `activation: ["on_startup"]` for the same
-- reason bell-notify does: an event never activates a lazy plugin, so
-- a listener loads at host start or hears nothing.
--
-- notify-send is the usual desktop notification tool; where it is
-- missing the call just fails quietly and nothing else changes.

local dropterm = require('dropterm')

-- A command wrapped up. `code` is its exit status - the number every
-- script knows: zero was success.
dropterm.on('child-exit', function(p)
  os.execute(string.format(
    "notify-send 'DropTerm' 'Tab %d: job finished (exit %d)' 2>/dev/null",
    p.tab, p.code))
end)

-- The pane's shell itself is gone, as the pane tears down. One last
-- word from the plugin before the tab disappears.
dropterm.on('exit', function(p)
  os.execute(string.format(
    "notify-send 'DropTerm' 'Tab %d: shell exited' 2>/dev/null",
    p.tab))
end)
```


## job-spawn

### README.md

```markdown
# Job spawn

A command that runs off the plugin thread and reports back as an
event. `job-spawn` starts `sleep 2; echo done`, answers at once, and
about two seconds later the result lands in the plugin's own output
channel: the exit code and what the command wrote.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the job-spawn plugin's job section in the right rail: job 1 started, then job 1 exited 0, wrote: done.">
</picture>

**What you should see:** copy the folder into your plugins dir, then
open Settings → Side Panel → **Show the right side panel** and bind or
palette-pick `job-spawn` (`Ctrl+Shift+P`). A **job** section appears
below the rail's panel views, and the press costs no wait: its row,
`job 1 started`, is there at once while the command still runs. About
two seconds later the result row lands: `job 1 exited 0, wrote: done`.
Ids count up from 1 for as long as DropTerm runs, so a second press
adds `job 2 started` and its result below the first pair.

The two seconds are the point: nothing waits on them. DropTerm keeps
ticking, and another plugin's command still answers at once.

## The files, one by one

**`plugin.json`** - the manifest. One command, `job-spawn`, and
`activation: ["on_startup"]`. The key loads the script at host start,
so the result handler stands registered before any job starts. An
event never activates a lazy plugin: a handler that is not loaded when
its result lands never hears it.

**`plugin.lua`** - the script. `dropterm.output('job')` opens the
channel, the way `build-log` opens its own, and the script clears it
as it loads. The `job-spawn` handler calls
`dropterm.spawn('sleep 2; echo done', { event = 'job-spawn-done' })`,
which starts the command on a thread of its own and answers the job's
id at once; the handler writes the start row and returns. When the
command ends, its result arrives as an ordinary event under
`job-spawn-done`, and the handler that `dropterm.on` registered writes
it: `p.id`, `p.exit_code`, `p.stdout` with its trailing newline
dropped, and `p.timed_out`. No `timeout` is given, so the default of
30 seconds holds.

Three things to know when you write your own:

- The event name is yours and nothing reserves it. Every handler under
  the name, in every loaded plugin, hears the result, so this one
  carries the plugin's own id.
- A refused call answers `nil` and says why in one `dropterm:` log
  line: a command that is not a string, an option the call does not
  know, or the seventeenth job at once. The script tests for `nil`, so
  a refusal writes no start row.
- A job runs in DropTerm's own directory and environment, never the
  pane's, and it gets nothing on stdin. It suits work that does not
  depend on the pane: a build, a poll, a fetch.

## Surfaces this demonstrates

- `dropterm.spawn` - `dropterm.spawn(command, { event })` starts a job
  and answers its id
- the `output` module - `dropterm.output('job')` opens the channel
- `output.line` - `log:line(text)` appends one row
- `output.clear` - `log:clear()` empties the channel as the script
  loads
- `dropterm.on` - the result handler, under the event the job was
  given
- `dropterm.command` - `job-spawn`
- the manifest's `commands` key - one row, its `id` and its
  `description`; `activation: ["on_startup"]`, loading at host start

## Reading further

- [Background jobs](../../docs/docs/plugin-runtime.md#background-jobs) - the
  call, its guards, and how a result is delivered
- [Output channels](../../docs/docs/plugins.md#output-channels) - the
  handle, the caps, what survives what
- [Activation](../../docs/docs/plugins.md#activation) - lazy, `on_startup`,
  `on_startup_finished`
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">job</text><text x="534" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-dim">job 1 started</text><text x="534" y="132" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">job 1 exited 0,</text><text x="534" y="154" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">wrote: done</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">job</text><text x="534" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-dim">job 1 started</text><text x="534" y="132" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">job 1 exited 0,</text><text x="534" y="154" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">wrote: done</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Job spawn",
  "commands": [
    { "id": "job-spawn", "description": "Start a two-second job and report when it ends" }
  ],
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- A command that runs off the plugin thread, and reports back as an
-- event.
--
-- `dropterm.spawn(command, { event = '...' })` starts the command
-- through the system shell on a thread of its own and answers the
-- job's id at once. The handler that called it is over long before
-- the command ends. When it ends, the result arrives as an ordinary
-- event under the name `spawn` was given: the job's id, its exit
-- code, what it wrote to each stream, and whether the timeout ended
-- it.
--
-- Nothing reserves the event name: every handler under it, in every
-- loaded plugin, hears the result. This one carries the plugin's own
-- id, so it crosses no other plugin's.
--
-- Where to look: Settings → Side Panel → Show the right side panel
-- (the rail's gate decides whether sections show; a script never
-- flips it). The channel fills host-side either way.

local dropterm = require('dropterm')

-- One handle per name: calling `output` again with the same name
-- returns the same channel. The name is a slug.
local log = dropterm.output('job')

-- The channel lives in the host, not the interpreter: a hot reload
-- keeps every line, and a script's load-time lines append to what is
-- already there - so a script that wants a clean log clears it as it
-- loads.
log:clear()

-- No `timeout` is given, so the default 30 seconds holds. A refused
-- call answers nil and says why in the shared log, so there is no
-- start row to write.
dropterm.command('job-spawn', 'Start a two-second job and report when it ends', function()
  local id = dropterm.spawn('sleep 2; echo done', { event = 'job-spawn-done' })
  if id then
    log:line('job ' .. id .. ' started')
  end
end)

-- The result handler. The manifest's `on_startup` has the script
-- loaded before any job starts, so the handler stands when the result
-- lands; a job that outlives a reload reports to the reloaded script
-- just the same.
dropterm.on('job-spawn-done', function(p)
  -- A channel row is one line: the command's trailing newline goes.
  local wrote = (p.stdout:gsub('%s+$', ''))
  local how = p.timed_out and 'timed out' or ('exited ' .. p.exit_code)
  log:line(string.format('job %d %s, wrote: %s', p.id, how, wrote))
end)
```


## link-guard

### README.md

````markdown
# Link guard

One plugin, one rule: a `dropterm://dropterm.quit` link does not quit
DropTerm. The `link-open` hook asks the plugins before anything opens,
and a handler that returns `{ warn = 'text' }` refuses the link and
puts `text` on screen. Every other link falls through to the core
rules untouched.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with link-guard refusing a quit link: the red verdict chip quit is refused from a link leading the band over the pane's dropterm://dropterm.quit.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the handler stands from launch.
Print the link in any pane and Ctrl+click it:

```sh
printf 'dropterm://dropterm.quit\n'
```

The verdict **quit is refused from a link** shows in the pane and
DropTerm stays open. Remove the plugin and the same click runs the
`quit` action.

## The files, one by one

**`plugin.json`** - the manifest. No commands and no views - one event
listener only. `activation: ["on_startup"]` is what makes it work: an
event never activates a lazy plugin, so a plugin that only hears events
must load at host start. Strip the key and the script sleeps and hears
nothing.

**`plugin.lua`** - the script. `d.on('link-open', …)` receives the link
- `{ tab, url, text, kind, via }` - and answers for one address only:

```lua
if link.url == 'dropterm://dropterm.quit' then
  return { warn = 'quit is refused from a link' }
end
```

Any other address gets no answer, which passes the link on to the next
handler and then the core rules. A handler may also take a link for
its own with `{ handled = true }`.

## Surfaces this demonstrates

- the `link-open` link event and its `{ tab, url, text, kind, via }` payload
- a handler's answer - `{ warn = 'text' }` refuses the link, no return passes it on
- `dropterm.on` - registering the handler
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Reading further

- [Link events](../../docs/docs/plugin-runtime.md#link-events) - both events,
  their payloads, the three answers
- [Links](../../docs/docs/links.md) - what a link is, and what a plugin can change
- [Activation](../../docs/docs/plugins.md#activation) - lazy, `on_startup`,
  `on_startup_finished`
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="340" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">dropterm://dropterm.quit</text><rect x="16" y="383.5" width="187.2" height="1" class="fl-fg"/><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="196" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-red">quit is refused from a link</text><rect x="214" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="223" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="273" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="282" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="385" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="394" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="451" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="460" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="556" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="565" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="340" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">dropterm://dropterm.quit</text><rect x="16" y="383.5" width="187.2" height="1" class="fl-fg"/><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="196" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-red">quit is refused from a link</text><rect x="214" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="223" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="273" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="282" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="385" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="394" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="451" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="460" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="556" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="565" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Link guard",
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
local d = require('dropterm')

-- Refuse one action from links, and let the core rules cover the rest.
d.on('link-open', function(link)
  if link.url == 'dropterm://dropterm.quit' then
    return { warn = 'quit is refused from a link' }
  end
end)
```


## link-opener

### README.md

````markdown
# Link opener

One plugin, one habit: a dev server's link opens without the terminal
stepping aside. The `link-open` hook asks the plugins before anything
opens; this handler claims the loopback addresses - `localhost` and
`127.0.0.1`, any port - and hands them to the system's app itself with
`dropterm.open_url`, no options, so the terminal stays in view. The
core rules, asked last, would have opened the same browser and hidden
the terminal once the open landed. Every other link passes through
untouched.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with link-opener claiming a loopback link: http://localhost:3000 underlined in the pane, the window staying put while the browser opens.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the handler stands from launch.
Print a loopback address in any pane and Ctrl+click it:

```sh
printf 'http://localhost:3000\n'
```

The address opens in the system's browser and **the DropTerm window
stays put**. Print any other address - `https://example.com` - and
Ctrl+click: the browser opens and the terminal tucks away, the core
rules answering as always; summon it back with your chord. Remove the
plugin and the loopback click hides the terminal like every other.

## The files, one by one

**`plugin.json`** - the manifest. No commands and no views - one event
listener only. `activation: ["on_startup"]` is what makes it work: an
event never activates a lazy plugin, so a plugin that only hears events
must load at host start. Strip the key and the script sleeps and hears
nothing.

**`plugin.lua`** - the script. `d.on('link-open', …)` receives the link
- `{ tab, url, text, kind, via }` - and claims one family of addresses:

```lua
if local_url(link.url) then
  d.open_url(link.url)
  return { handled = true }
end
```

`open_url` is the same door the core rules use: the address goes to
whatever the system opens it with. Its options table takes one key,
`hide`; an absent table hides nothing, and that absence is the whole
point here. The `{ handled = true }` answer is what makes the open the
plugin's: the walk stops, the core rules are never asked. Any other
address gets no answer, which passes the link on to the next handler
and then the core rules - the three answers are `handled`, `warn`, and
passing.

## Surfaces this demonstrates

- the `link-open` link event and its `{ tab, url, text, kind, via }` payload
- a handler's answer - `{ handled = true }` claims the link, no return passes it on
- `dropterm.open_url` - opening an address the way the core rules do, its one-key options table
- `dropterm.on` - registering the handler
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Claim one port only: `url:match('^http://localhost:3000/')` - the
  rest of the loopback goes through the core rules as before.
- The other lever: `d.open_url(link.url, { hide = true })` claims the
  open and still tucks the terminal away, or a different address
  entirely can stand in the one that was clicked.
- The payload's `via` tells you where the open came from - `click`,
  `menu`, `picker` or `outside` - so the behavior can differ per door.

## Reading further

- [Link events](../../docs/docs/plugin-runtime.md#link-events) - both events,
  their payloads, the three answers
- [Opening a link](../../docs/docs/links.md#opening-a-link) - the chord, the
  core rules, the verdicts
- [Activation](../../docs/docs/plugins.md#activation) - lazy, `on_startup`,
  `on_startup_finished`
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="340" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">http://localhost:3000</text><rect x="16" y="383.5" width="163.79999999999998" height="1" class="fl-fg"/><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="340" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">http://localhost:3000</text><rect x="16" y="383.5" width="163.79999999999998" height="1" class="fl-fg"/><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Link opener",
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
local d = require('dropterm')

-- A loopback address, any port: the shape a dev server prints.
local function local_url(url)
  return url:match('^https?://localhost[:/]') or url:match('^https?://127%.0%.0%.1[:/]')
end

-- Claim the loopback links: the browser opens and the terminal stays
-- put, since you always come straight back to it. Every other link
-- passes to the core rules, which tuck the terminal away once the
-- open lands.
d.on('link-open', function(link)
  if local_url(link.url) then
    d.open_url(link.url)
    return { handled = true }
  end
end)
```


## pane-note

### README.md

````markdown
# Pane note

A chip in the chips band carrying what a pane last said. Any program
or prompt inside a pane sets it with one escape sequence, OSC 1337
`SetUserVar` - the channel iTerm2 and WezTerm read too - and the empty
value clears it. It demonstrates the `user-var-changed` terminal event:
a payload a program writes on purpose, a name and a value the plugin
reads.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the pane-note plugin's deploying chip in the chips band, set by the printf at the prompt.">
</picture>

**What you should see:** copy the folder into your plugins dir - the
manifest carries `on_startup`, so the listener stands from launch. Set
the `NOTE` variable in any pane:

```sh
printf '\033]1337;SetUserVar=NOTE=%s\007' "$(printf 'deploying' | base64)"
```

The `deploying` chip appears in the chips band. Set it again with
another value and the chip follows; set it empty and the chip is gone:

```sh
printf '\033]1337;SetUserVar=NOTE=\007'
```

A report that breaks the rule - a name with a space in it, a value
that is not base64 - forwards nothing and costs one line in the log.

## The files, one by one

**`plugin.json`** - the manifest. No command, no settings:
`activation: ["on_startup"]`, because an event never activates a lazy
plugin - the listener has to stand before the first prompt.

**`plugin.lua`** - the script. `dropterm.on('user-var-changed', …)`
receives `{ tab, name, value }` for every variable any pane declares,
and keeps one of them, the newest `NOTE`:

```lua
if p.name ~= 'NOTE' then return end   -- another variable: not ours
if p.value == '' then
  note = nil   -- the empty value clears: there is no unset
else
  note = p.value
end
```

The note is one plugin-local variable, not a table keyed by `tab`, so
it does not say which pane sent it: whichever pane declared the newest
value, that is the note. The band view answers a chip while a note
stands and `nil` otherwise, so the chip's whole life is the value's
own. The chip sets `copy`, so a click copies the note.

## Surfaces this demonstrates

- the terminal event `user-var-changed` - a pane's program declared a variable, `{ tab, name, value }`
- the empty value as the clear - there is no unset
- `dropterm.on` - registering the listener
- `dropterm.panel_view` seated in the `chips` container - the chip the note raises, with a `copy` click
- the manifest's `name` key; `activation: ["on_startup"]`, loading at host start

## Customize

- Keep another variable: change the name the handler keeps, or keep a
  table keyed by `name` and answer one chip per variable.
- The payload is program-declared text, the trust class of a tab's
  title: whatever runs in the pane can set it, so read it as a label,
  never as a command.
- A long value makes a wide chip. The band fits what it can - chips
  wrap, then elide, then drop - so cut the value in the view if the
  chip should stay short.

## Reading further

- [Terminal events](../../docs/docs/plugin-runtime.md#terminal-events) - the events and their payloads
- [A program's own variables: OSC 1337 SetUserVar](../../docs/docs/shell-integration.md#a-programs-own-variables-osc-1337-setuservar) - the sequence, DropTerm's five rules, the refusal line
- [Bands and chips](../../docs/docs/bands.md) - the band, the chip's keys, the ctx mirror
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><text x="31.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">printf '\033]1337;SetUserVar=NOTE=%s\007' &quot;$(printf 'deploying' | base64)&quot;</text><rect x="608.8" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="424" y="434" width="77" height="22" rx="6" class="fl-chip" /><text x="433" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">deploying</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><text x="31.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">printf '\033]1337;SetUserVar=NOTE=%s\007' &quot;$(printf 'deploying' | base64)&quot;</text><rect x="608.8" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="424" y="434" width="77" height="22" rx="6" class="fl-chip" /><text x="433" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">deploying</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Pane note",
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- A chip in the chips band carrying what a pane last said - any
-- program or prompt inside a pane can set it, and the empty value
-- clears it.
--
-- The whole plugin is one event and one view: `user-var-changed`
-- carries a variable a pane's program declared (the OSC 1337
-- SetUserVar report), the handler keeps the newest `NOTE`, and a band
-- view answers a chip while one stands. One note serves the fleet: the
-- chip says what a pane last said, not which pane said it.

local dropterm = require('dropterm')

-- The manifest carries `activation: ["on_startup"]`: an event
-- listener has to stand before the first prompt, and an event never
-- activates a lazy plugin.
local note = nil

dropterm.on('user-var-changed', function(p)
  if p.name ~= 'NOTE' then return end   -- another variable: not ours
  if p.value == '' then
    note = nil   -- the empty value clears: there is no unset
  else
    note = p.value
  end
end)

dropterm.panel_view('pane-note', { container = 'chips', title = 'Note' }, function()
  if not note then return nil end   -- no note: no chip this round
  return { rows = {
    { chip = 'pane-note', text = note, copy = note,
      tip = 'What a pane last said. Click to copy' },
  } }
end)
```


## paste-uptime

### README.md

````markdown
# Paste uptime

One command that types the system uptime into the pane. Copy this folder
into your plugins dir and it works, no other steps required. It
demonstrates the plugin API's smallest complete loop: a manifest
declaring a command, a runtime command registration, and
`dropterm.send_text`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with paste-uptime's chord result: the system uptime typed at the prompt as if entered by hand, up 2 weeks, 3 days, 4 hours, 51 minutes.">
</picture>

**What you should see:** the command ships unbound - only you bind it.

1. Open Settings → Keybindings, find **paste-uptime** under **Script
   commands**, and bind it to a chord.
2. Press the chord anywhere in the terminal. The uptime lands in the pane
   as if you typed it, and the command runs.
3. Or press `Ctrl+Shift+P` and pick **paste-uptime** from the palette's
   Script commands section.

## The files, one by one

**`plugin.json`** - the manifest declares the command, so its row shows
on the Keybindings page and in the command palette before the script has
ever run:

```json
"commands": [
  { "id": "paste-uptime", "description": "Paste the system uptime into the pane" }
]
```

**`plugin.lua`** - the script registers the handler that a press
dispatches to:

```lua
dropterm.command('paste-uptime', 'Paste the system uptime into the pane', function(p)
  ...
  dropterm.send_text(line .. '\n')
end)
```

The handler receives `{ tab }` - the pane the chord landed on - and
`send_text` writes there as raw input, exactly the typed-key path: the
`\n` is part of the text, not added for you.

## Surfaces this demonstrates

- the `commands` manifest key - a row's `id` and `description`
- `dropterm.command` - the registration a declared row dispatches to
- `dropterm.send_text` - typing into the pane the chord ran on
- the manifest's `name` key; `commands` - `paste-uptime`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Customize

- Replace `uptime -p` with any quick command whose first line is worth
  typing: `git rev-parse --abbrev-ref HEAD` (the branch), `date`,
  `wl-copy`-style pipelines.
- Declare a [menu row](../../docs/docs/plugins.md#menu-rows) to reach the same
  command from the terminal's context menu.

## Reading further

- [Plugins](../../docs/docs/plugins.md) - the runtime, the manifest, the trust model
- [Script commands](../../docs/docs/script-commands.md) - binding, dispatch, `send_text`
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><text x="31.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">up 2 weeks, 3 days, 4 hours, 51 minutes</text><rect x="335.8" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><text x="31.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">up 2 weeks, 3 days, 4 hours, 51 minutes</text><rect x="335.8" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Paste uptime",
  "commands": [
    { "id": "paste-uptime", "description": "Paste the system uptime into the pane" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- The smallest useful plugin: one command that types the system
-- uptime into the pane the chord was pressed on.
--
-- The manifest declares the command, so its row shows on the
-- Keybindings page and in the command palette before the script has
-- ever run; this registration is what the row dispatches to.

local dropterm = require('dropterm')

-- A press dispatches with `{ tab }` - the pane the chord landed on.
-- send_text writes there as if typed, so the line ends with \n to run.
-- io.popen returns as soon as uptime does; keep targets in a command
-- handler this quick (the timeout machinery bounds every dispatch).
dropterm.command('paste-uptime', 'Paste the system uptime into the pane', function(p)
  local handle = io.popen('uptime -p 2>/dev/null || uptime')
  local line = handle and handle:read('*l') or ''
  if handle then handle:close() end
  if line ~= '' then
    dropterm.send_text(line .. '\n')
  end
end)
```


## pomodoro

### README.md

````markdown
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
  the [progress section](../../docs/docs/plugins.md#progress) for the
  cancel intent.

## Reading further

- [Bands and chips](../../docs/docs/bands.md) - the band, the chip's keys, its click
- [Dialogs](../../docs/docs/plugins.md#dialogs) - the one live seat, presses and dismisses
- [State](../../docs/docs/plugins.md#state) - what a value may be, when a write lands
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-red">◐ 24:59</text><rect x="424" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="433" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-red">◐ 24:59</text><rect x="424" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="433" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Pomodoro",
  "commands": [
    { "id": "pomodoro-start", "description": "Start a 25-minute focus timer" },
    { "id": "pomodoro-stop", "description": "Stop the focus timer" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- A 25-minute focus timer that lives in the chips band: a command
-- starts it, a chip counts down beside the clock, a dialog tells you
-- when the time is up, and clicking the chip (or a second command)
-- stops it.
--
-- The timer is two numbers in `state`, so it survives a restart: the
-- chip computes what is left from the wall clock, not from ticks.

local dropterm = require('dropterm')

local DURATION = 25 * 60          -- seconds of focus
local VIEW_ID = 'pomodoro'
local REQUEST_ID = 'pomodoro-done'

local function started_at()
  return dropterm.state.get('started-at')
end

-- End the session: clear the latch and the clock. state.set with nil
-- deletes the key.
local function stop()
  dropterm.state.set('started-at', nil)
  dropterm.state.set('rang', nil)
end

-- Seconds left, or nil with no timer running.
local function remaining()
  local started = started_at()
  if not started then return nil end
  local left = DURATION - (os.time() - started)
  if left < 0 then left = 0 end
  return left
end

-- The chip. The band asks at each show of the drop-down and once a
-- second while it stands, so the countdown repaints while you see it;
-- the time-up dialog fires at the first ask past zero.
dropterm.panel_view(VIEW_ID, { container = 'chips', title = 'Pomodoro' }, function()
  local left = remaining()
  if not left then return nil end   -- no timer: the chip hides this round

  if left == 0 and not dropterm.state.get('rang') then
    dropterm.state.set('rang', true)   -- the latch: one dialog, not one per ask
    dropterm.dialog({
      title = 'Focus done',
      body = { { text = DURATION // 60 .. ' minutes are up. Take a break.',
                 style = { color = 'green' } } },
      buttons = { { id = 'break', label = 'Take a break', class = 'accent' } },
      request_id = REQUEST_ID,
    })
  end

  return { rows = {
    { chip = 'pomodoro',
      text = string.format('◐ %d:%02d', math.floor(left / 60), left % 60),
      tip = 'Focus timer. Click to stop' },
  } }
end)

-- The chip has neither `copy` nor `action`, so its click lands here as
-- chip:press - the owning plugin alone hears it.
dropterm.on('slot-event', function(p)
  if p.slot == VIEW_ID and p.kind == 'chip:press' then
    stop()
    return
  end
  -- The dialog's press and dismiss both end the session: the timer is
  -- over either way. request_id keeps this branch away from any other
  -- plugin's dialogs.
  if p.surface == 'dialog' and p.request_id == REQUEST_ID then
    if p.kind == 'press' or p.kind == 'dismiss' then
      stop()
    end
  end
end)

-- Starting over a running timer just resets the clock - simple and
-- predictable.
dropterm.command('pomodoro-start', 'Start a 25-minute focus timer', function()
  dropterm.state.set('started-at', os.time())
  dropterm.state.set('rang', nil)
end)

dropterm.command('pomodoro-stop', 'Stop the focus timer', function()
  stop()
end)
```


## project-go

### README.md

````markdown
# Project go

A palette command that jumps to a project. A pick dialog lists your
projects; the one you pick either selects the tab already working
there or opens a new tab in it. It demonstrates `dropterm.tabs.list()`,
which reads the tabs' rows from script, and `dropterm.tabs.new` with a
directory.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the project-go plugin's Go to project pick dialog over the pane: app focused in accent, dropterm and notes below.">
</picture>

**What you should see:** the list at the top of `plugin.lua` holds
three placeholder paths - put your own there first
([Customize](#customize)). Copy the folder into your plugins dir and
palette-pick `project-go` (`Ctrl+Shift+P`). A **Go to project**
dialog opens with one row per project, named by its last path segment.
Pick one with Enter or a click: a tab already working in that
directory comes to the front, and when none is there a new tab opens
in it. Pick the same project again and the tab comes to the front this
time. Escape or the scrim dismisses the dialog and nothing moves.

## The files, one by one

**`plugin.json`** - the manifest. One command, `project-go`, and
`activation: []`: the plugin loads on its first press.

**`plugin.lua`** - the script, in three parts.

The project list is a table of absolute paths at the top of the
script, the one place to edit:

```lua
local projects = {
  '/home/me/src/app',
  '/home/me/src/dropterm',
  '/home/me/notes',
}
```

The command builds one row per project for the pick dialog - `id` is
the directory itself and `label` its last path segment - and opens it
through `dropterm.dialog` with `kind = 'pick'` and a `request_id`.

The handler is the trip's second half. `dropterm.on('slot-event', …)`
answers that `request_id` alone, and `pick:select` alone; the chosen
row's `id` comes back as `element_id`, here the directory:

```lua
for _, tab in ipairs(dropterm.tabs.list()) do
  if tab.cwd == dir then
    dropterm.tabs.select(tab.id)
    return
  end
end
dropterm.tabs.new(nil, dir)
```

`dropterm.tabs.list()` answers the tabs in strip order, each row
`{ id, title, name, cwd, profile, label }`, as the shell last pushed
them; `cwd` stands only when the tab has one, so a tab without it is
skipped. The match is a plain string comparison. `tabs.new` gets no
profile, so the `+`'s own spawn opens the tab, in that directory in
place of the spawn's own. Both verbs work from a `slot-event` handler,
where a pane-writing verb such as `send_text` would drop.

## Surfaces this demonstrates

- `dropterm.tabs.list()` - the tabs' rows in strip order, read at the call
- `dropterm.tabs.new` with a directory - `tabs.new(nil, dir)` opens a tab there, through the `+`'s spawn
- `dropterm.tabs.select` - the tab already working there, brought to the front
- the `pick` dialog kind - one row per project, the chosen row's `id` arriving as `element_id`
- `dropterm.command` - `project-go` opens the pick
- `dropterm.dialog` - raising the pick dialog
- `dropterm.on` and the `slot-event` answer - the pick's select, behind its `request_id` guard
- the manifest's `name` key; `commands` - `project-go`, its `id` and `description`; `activation: []`, a plugin that loads on its first press

## Customize

- **Your projects:** put them in the list: absolute paths, one per
  row, with no trailing slash (the label is the last path segment). A
  path that is not a directory is refused at one log line, and nothing
  opens.
- **The same last segment:** two projects that end in the same name
  show the same label. The rows keep the list's order, and each still
  goes to its own directory.
- **A symbolic link:** a tab reports the directory the shell stands
  in, which is the link's target. List the path `pwd` prints inside
  the project, or every pick opens a new tab.
- **A profile's command:** `dropterm.tabs.new('work', dir)` opens the
  directory through that profile instead.
- **A long list:** a pick carries one to fifty rows.

## Reading further

- [Acting on tabs](../../docs/docs/bands.md#acting-on-tabs-droptermtabs) - the nine verbs, `tabs.list()`'s rows, and `tabs.new`'s directory
- [Input and pick kinds](../../docs/docs/plugins.md#input-and-pick-kinds) - both asking kinds, the per-kind keysets, the answer words
- [Dialogs](../../docs/docs/plugins.md#dialogs) - the one live seat, `request_id`, presses and dismisses
- [Script commands](../../docs/docs/script-commands.md) - binding and dispatch
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="0" y="52" width="720" height="378" rx="0" class="fl-scrim" /><g filter="url(#fig-shadow)"><rect x="190" y="72" width="340" height="182" rx="8" class="fl-strip" /></g><rect x="190.5" y="72.5" width="339" height="181" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="206" y="99" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Go to project</text><rect x="200" y="114" width="320" height="34" rx="5" class="fl-chip" /><rect x="200" y="114" width="320" height="34" rx="5" fill="none" stroke-width="1.4" class="s-acc"/><text x="210" y="135" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-acc">app</text><rect x="200" y="154" width="320" height="34" rx="5" class="fl-chip" /><text x="210" y="175" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-fg">dropterm</text><rect x="200" y="194" width="320" height="34" rx="5" class="fl-chip" /><text x="210" y="215" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-fg">notes</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="0" y="52" width="720" height="378" rx="0" class="fl-scrim" /><g filter="url(#fig-shadow)"><rect x="190" y="72" width="340" height="182" rx="8" class="fl-strip" /></g><rect x="190.5" y="72.5" width="339" height="181" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="206" y="99" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Go to project</text><rect x="200" y="114" width="320" height="34" rx="5" class="fl-chip" /><rect x="200" y="114" width="320" height="34" rx="5" fill="none" stroke-width="1.4" class="s-acc"/><text x="210" y="135" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-acc">app</text><rect x="200" y="154" width="320" height="34" rx="5" class="fl-chip" /><text x="210" y="175" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-fg">dropterm</text><rect x="200" y="194" width="320" height="34" rx="5" class="fl-chip" /><text x="210" y="215" font-size="12.5" text-anchor="start" xml:space="preserve" class="ft c-fg">notes</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Project go",
  "commands": [
    { "id": "project-go", "description": "Go to a project: its tab, or a new one" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- Go to a project: the tab already working there, or a new one in it.
--
-- The command opens a pick dialog over the project list. The answer
-- arrives as a `slot-event`, and the handler matches the chosen
-- directory against `dropterm.tabs.list()` - the tabs' rows in strip
-- order, read at the call. A tab whose `cwd` is the directory is
-- selected; when none works there, `dropterm.tabs.new(nil, dir)`
-- opens a tab in it, through the `+`'s own spawn.
--
-- `request_id` is echoed on every event the dialog emits, so this
-- handler answers this dialog alone - the guard deploy-where uses.

local dropterm = require('dropterm')

-- The projects: absolute paths, one per row, with no trailing slash.
-- `tabs.new` refuses a relative path, and the label is the last path
-- segment.
local projects = {
  '/home/me/src/app',
  '/home/me/src/dropterm',
  '/home/me/notes',
}

local function go(dir)
  for _, tab in ipairs(dropterm.tabs.list()) do
    if tab.cwd == dir then
      -- A tab works there already: bring it to the front.
      dropterm.tabs.select(tab.id)
      return
    end
  end
  -- No tab works there: open one in the directory. No profile is
  -- named, so the `+`'s own spawn runs, in that directory.
  dropterm.tabs.new(nil, dir)
end

dropterm.command('project-go', 'Go to a project: its tab, or a new one', function()
  local items = {}
  for i, dir in ipairs(projects) do
    -- The row's `id` is the directory itself: it comes back as the
    -- answer's `element_id`.
    items[i] = { id = dir, label = dir:match('([^/]+)$') }
  end
  dropterm.dialog({
    kind = 'pick',
    title = 'Go to project',
    items = items,
    request_id = 'project-go',
  })
end)

dropterm.on('slot-event', function(p)
  if p.request_id ~= 'project-go' then return end
  if p.kind == 'pick:select' then
    go(p.element_id)
  end
  -- `pick:dismiss` adds nothing: no pick, no move.
end)
```


## remote-chip

### README.md

````markdown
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

- [Bands and chips](../../docs/docs/bands.md) - the band, the chip's keys, the ctx mirror
- [Typed answers](../../docs/docs/plugins.md#typed-answers) - spans, classes, the style vocabulary
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="91" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⇅ somewhere</text><rect x="451" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="460" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="91" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⇅ somewhere</text><rect x="451" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="460" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Remote chip",
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- A chip in the chips band that shows the ssh session a pane is in -
-- and stays out of the way otherwise.
--
-- The whole plugin is one ctx fact: `ssh_destination`, from the same
-- status mirror the host already gathers for its own chips. A band
-- view's handler runs on that mirror; no engine state is read on the
-- script's behalf, and absent facts are absent keys.

local dropterm = require('dropterm')

-- The manifest carries `activation: ["on_startup"]`: a view the host
-- cannot ask never paints, and a lazy plugin with no commands never
-- loads. Eager is the safe default for chips.
dropterm.panel_view('remote', { container = 'chips', title = 'Remote' }, function(ctx)
  local dest = ctx.ssh_destination
  if not dest or dest == '' then return nil end   -- no ssh: no chip this round
  return { rows = {
    { chip = 'remote', text = '⇅ ' .. dest, copy = dest,
      tip = 'SSH destination. Click to copy' },
  } }
end)
```


## selection-tools

### README.md

````markdown
# Selection tools

Select text in the terminal, right-click, and two rows - **Upper case**
and **Lower case** - retype it in the pane in that case. It demonstrates
a manifest's `menu` rows, the `when: 'selection'` gating, and the extra
handler keys a menu run carries.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the selection-tools plugin's context menu open over a selected line: the rows Upper case and Lower case standing above Settings… behind their own divider.">
</picture>

**What you should see:**

1. Select some text in the terminal - a path, an identifier, anything.
2. Right-click the selection. The two rows stand above **Settings…**
   behind their own divider.
3. Pick **Upper case**. The selection lands in the pane, upper-cased,
   as if typed, and runs.

Both commands are bindable too - they show under **Script commands** on
the Keybindings page like any plugin command. On a chord press the
handler still runs; it just has no selection to work on and does
nothing.

## The files, one by one

**`plugin.json`** - the manifest does the advertising - two commands, two
menu rows naming them, each gated with `when: 'selection'`:

```json
"menu": [
  { "label": "Upper case", "command": "selection-upper", "when": "selection" }
]
```

`when` takes `selection` (only with a selection), `word` (only with a
word under the click), or nothing (always). The menu rows' shape is
checked at the manifest scan; a wrong row costs one log line and the
row, never the plugin.

**`plugin.lua`** - the script registers the handlers. A menu run's handler
receives the keys a chord run gives it (`{ tab }`) and three more beside
them:

```lua
dropterm.command('selection-upper', '...', function(p)
  if p.selection and p.selection ~= '' then
    dropterm.send_text(flatten(p.selection):upper() .. '\n')
  end
end)
```

- `p.selection` - the selected text
- `p.word` - the run of non-blank characters under the clicked cell
- `p.cwd` - the pane's working directory

## Surfaces this demonstrates

- the `commands` manifest key - `selection-upper` and `selection-lower`
- the `menu` manifest key - a row's `label`, `command` and `when`, with
  the `selection` word
- `dropterm.command` and `dropterm.send_text`
- the manifest's `name` key; `commands` - `selection-upper`, `selection-lower`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Customize

- Add a **Title case** row, or one that wraps the selection in quotes.
- Use `when: 'word'` for a row that works on the word under the pointer
  - an "open this path" row, for instance.
- Which of a plugin's menu rows show, and in what order, is the user's
  say, through `context_menu_rows` in the configuration.

## Reading further

- [Menu rows](../../docs/docs/plugins.md#menu-rows) - the row keys and the shape checks
- [Script commands](../../docs/docs/script-commands.md) - the dispatch both surfaces share
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ echo </text><text x="70.6" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">~/src/oss/l1br3/dropterm4</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">~/src/oss/l1br3/dropterm4</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="12" y="367" width="204" height="17" rx="3" class="fl-acc" opacity="0.35"/><g filter="url(#fig-shadow)"><rect x="280" y="320" width="158" height="94" rx="8" class="fl-strip" /></g><rect x="280.5" y="320.5" width="157" height="93" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="294" y="344" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Upper case</text><text x="294" y="370" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Lower case</text><rect x="290" y="382" width="138" height="1" rx="0" class="fl-border" /><text x="294" y="408" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Settings…</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ echo </text><text x="70.6" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">~/src/oss/l1br3/dropterm4</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">~/src/oss/l1br3/dropterm4</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><rect x="12" y="367" width="204" height="17" rx="3" class="fl-acc" opacity="0.35"/><g filter="url(#fig-shadow)"><rect x="280" y="320" width="158" height="94" rx="8" class="fl-strip" /></g><rect x="280.5" y="320.5" width="157" height="93" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="294" y="344" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Upper case</text><text x="294" y="370" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Lower case</text><rect x="290" y="382" width="138" height="1" rx="0" class="fl-border" /><text x="294" y="408" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Settings…</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Selection tools",
  "commands": [
    { "id": "selection-upper", "description": "Paste the selection in upper case" },
    { "id": "selection-lower", "description": "Paste the selection in lower case" }
  ],
  "menu": [
    { "label": "Upper case", "command": "selection-upper", "when": "selection" },
    { "label": "Lower case", "command": "selection-lower", "when": "selection" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- Two commands that retype the current selection in a different case,
-- reached from the terminal's context menu (or a bound chord).
--
-- The manifest's `menu` rows put the commands on the context menu,
-- each with `when: 'selection'` so the rows show only when text is
-- selected. A menu run's handler receives `{ tab, selection, word,
-- cwd }` - here the selection is what matters.

local dropterm = require('dropterm')

-- A selection can span rows; send_text is raw input, so the newlines
-- are folded to spaces first - one typed line, one command.
local function flatten(text)
  return (text:gsub('[\r\n]+', ' '))
end

dropterm.command('selection-upper', 'Paste the selection in upper case', function(p)
  if p.selection and p.selection ~= '' then
    dropterm.send_text(flatten(p.selection):upper() .. '\n')
  end
end)

dropterm.command('selection-lower', 'Paste the selection in lower case', function(p)
  if p.selection and p.selection ~= '' then
    dropterm.send_text(flatten(p.selection):lower() .. '\n')
  end
end)
```


## ssh-profiles

### README.md

````markdown
# SSH profiles

A plugin does not need a script. This folder is one `plugin.json` that
offers three shell profiles - hosts to ssh into - and DropTerm lists
the offers on Settings' Plugins page. Nothing runs until you add a
profile to your own; after that the hosts sit in every tab folder,
palette, and profile switcher, like profiles you made by hand. It
demonstrates the manifest's `profiles` list - an offer-only, zero-Lua
surface - and what a manifest-only plugin directory is.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the ssh-profiles plugin's offered profiles in the tab strip's plus folder: web-prod, db-staging and build-box, ready to open as profiles.">
</picture>

**What you should see:**

1. Open Settings → Plugins. Three cards stand under **SSH hosts**,
   each showing the command it would run - read it; it runs as you.
2. Pick **Add to profiles** on `web-prod`. The card reads **Added**.
3. The profile is yours now: it shows in the tab strip's `+` folder,
   the palette's **Switch Profile**, and the Profiles page - editable,
   removable, makeable default, like any profile of your own.
4. Edit `plugin.json` (say, change the host) and the card flips to
   **Update**, offering to replace your copy. Decline and nothing
   touches it - your profile went its own way the moment it was added.

## The files, one by one

**`plugin.json`** - the whole plugin, and the only file. Each row of
`profiles[]` is one offer:

```json
{
  "id": "web-prod",
  "name": "web-prod",
  "command": "ssh web-prod.example.com",
  "env": { "TERM": "xterm-256color" }
}
```

| Key | Meaning |
|---|---|
| `id` | the offer's slug on the Plugins page; never written to your profiles |
| `name` | the profile's name once added - its identity in the `+` folder, the palette, the switcher |
| `command` | the command line, split on whitespace, no quoting |
| `env`, `cwd`, `color-scheme`, `font-size`, `scrollback-lines` | optional extras, applied as the profile form's own fields |

The host checks shape at the scan (a wrong row costs one log line and
the row) and everything else - whether the name is free, whether the
scheme exists - when it lists the offer, with the profile form's own
reasons. **Adding is a snapshot**: the declared values copy into your
profiles through the same write the form's Save makes, and the plugin's
later changes never touch them.

There is no `plugin.lua` here, and none is needed: a manifest advertises
without running anything, and a directory with a manifest but no
`plugin.lua` loads all the same. The trust model still applies - read
the command on the card before you add it.

## Surfaces this demonstrates

- the `profiles` manifest key - the `id`, `name`, `command`, `env`,
  `cwd` and `scrollback-lines` row keys
- a manifest-only plugin: no `plugin.lua`, nothing to load but the offers
- the manifest's `name` key

## Customize

- Replace the hosts with your own; the `-J bastion` row shows the
  ProxyJump shape, the `env` row shows extra environment.
- Keep the folder as your private "profile library" across machines:
  copy it into `plugins/` anywhere, add selectively.
- Pair it with a script - one command per host calling
  `dropterm.tabs.new('<profile>')` opens a host in a new tab - and you
  have the full tour. That is [script commands](../../docs/docs/script-commands.md)
  territory.

## Reading further

- [Profiles](../../docs/docs/plugins.md#profiles) - the row keys, the card states, the snapshot rule
- [The Plugins page](../../docs/docs/settings.md#plugins-page) - where offers and settings live
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><g filter="url(#fig-shadow)"><rect x="246" y="58" width="158" height="114" rx="8" class="fl-strip" /></g><rect x="246.5" y="58.5" width="157" height="113" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="260" y="82" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-dim">New tab</text><rect x="256" y="91" width="138" height="1" rx="0" class="fl-border" /><text x="260" y="108" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">web-prod</text><text x="260" y="134" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">db-staging</text><text x="260" y="160" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">build-box</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><g filter="url(#fig-shadow)"><rect x="246" y="58" width="158" height="114" rx="8" class="fl-strip" /></g><rect x="246.5" y="58.5" width="157" height="113" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="260" y="82" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-dim">New tab</text><rect x="256" y="91" width="138" height="1" rx="0" class="fl-border" /><text x="260" y="108" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">web-prod</text><text x="260" y="134" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">db-staging</text><text x="260" y="160" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">build-box</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "SSH hosts",
  "profiles": [
    {
      "id": "web-prod",
      "name": "web-prod",
      "command": "ssh web-prod.example.com",
      "env": { "TERM": "xterm-256color" }
    },
    {
      "id": "db-staging",
      "name": "db-staging",
      "command": "ssh -J bastion.example.com db-staging.example.com",
      "cwd": "/var/log"
    },
    {
      "id": "build-box",
      "name": "build-box",
      "command": "ssh build@buildbox.example.com",
      "scrollback-lines": 50000
    }
  ]
}
```


## tab-menu

### README.md

```markdown
# Tab menu

Two rows on a tab's own right-click menu, each acting on the clicked
tab: **Mark for review** sets a label, **Clear label** removes it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the tab-menu example's Plugins submenu open on a tab's right-click menu - Mark for review and Clear label - beside a tab wearing its review badge.">
</picture>

**What you should see:** right-click a tab and open **Plugins ▸** on
its menu: the example's **Mark for review** and **Clear label** stand
there, whatever tab you clicked and whether or not it is focused.
Pick **Mark for review** and the tab wears a yellow *review* badge
beside its title; its title is untouched, and nothing activates the
tab. Pick **Clear label** and the badge leaves. The badge itself is
the core labels plugin's paint (the `core-labels` plugin embedded in
the binary); this example only sets and clears the label.

## The files, one by one

**`plugin.json`** - the manifest. Two commands, `mark` and `unmark`,
and two `tab-menu` rows naming them. `activation: []` - nothing loads
until the first pick, then the registrations exist for the session.
The rows stand on every tab, with no condition.

**`plugin.lua`** - the script. `mark` calls
`dropterm.tabs.label(p.tab, 'review', 'yellow')`, skipped when the tab
already wears the `review` label; `unmark` calls
`dropterm.tabs.label(p.tab, '')`, an empty text being the clear.
`p.tab` is the clicked tab's id on a `tab-menu` pick, active or not;
a chord or palette run reaches the same key with the active tab.

## Surfaces this demonstrates

- the manifest's `tab-menu` rows - each a `label` and a `command` this
  manifest declares
- `dropterm.tabs.label` - the eighth tab verb, setting and clearing
  the clicked tab's label
- the `label` key on a command run's ctx - `p.label`, the clicked
  tab's standing label, here read to skip a repeat
- the core labels plugin's `tab_chips` paint and its manifest
  `tab-badge.<word>` rules - what draws the badge this example sets

## Reading further

- [Acting on tabs](../../docs/docs/bands.md#acting-on-tabs-droptermtabs) -
  the eight verbs, the checks, the refusals
- [Tab menu rows](../../docs/docs/plugin-manifest.md#tab-menu-rows) -
  the manifest key and its rows
- [Styling](../../docs/docs/styling.md) - the addressable tree,
  `tab-badge` among it
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="155" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><rect x="223.8" y="28" width="42" height="16" rx="4" class="fl-chip" /><text x="227.8" y="39.5" font-size="9.5" text-anchor="start" xml:space="preserve" class="ft c-dim">review</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M264.8 32.8L271.2 39.2M264.8 39.2L271.2 32.8" data-free=""/><rect x="290" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="300" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 3</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M381.8 32.8L388.2 39.2M381.8 39.2L388.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M417 36L425 36M421 32L421 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><g filter="url(#fig-shadow)"><rect x="530" y="60" width="176" height="220" rx="8" class="fl-strip" /></g><rect x="530.5" y="60.5" width="175" height="219" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="544" y="84" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Pin Tab</text><text x="544" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Duplicate Tab</text><text x="544" y="136" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Move to top</text><text x="544" y="162" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Move to bottom</text><path class="iso-line s-border" stroke-width="1" d="M540 188L696 188"/><rect x="536" y="182" width="164" height="24" rx="5" class="fl-acc" /><text x="544" y="198" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-onacc">Plugins ›</text><path class="iso-line s-border" stroke-width="1" d="M540 224L696 224"/><text x="544" y="234" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Close Tab</text><g filter="url(#fig-shadow)"><rect x="356" y="182" width="168" height="64" rx="8" class="fl-strip" /></g><rect x="356.5" y="182.5" width="167" height="63" rx="8" fill="none" stroke-width="1" class="s-border"/><rect x="362" y="188" width="156" height="24" rx="5" class="fl-chip" /><rect x="362" y="188" width="156" height="24" rx="5" fill="none" stroke-width="1.2" class="s-acc"/><text x="370" y="204" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-acc">Mark for review</text><text x="370" y="230" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Clear label</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="155" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><rect x="223.8" y="28" width="42" height="16" rx="4" class="fl-chip" /><text x="227.8" y="39.5" font-size="9.5" text-anchor="start" xml:space="preserve" class="ft c-dim">review</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M264.8 32.8L271.2 39.2M264.8 39.2L271.2 32.8" data-free=""/><rect x="290" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="300" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 3</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M381.8 32.8L388.2 39.2M381.8 39.2L388.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M417 36L425 36M421 32L421 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text><g filter="url(#fig-shadow)"><rect x="530" y="60" width="176" height="220" rx="8" class="fl-strip" /></g><rect x="530.5" y="60.5" width="175" height="219" rx="8" fill="none" stroke-width="1" class="s-border"/><text x="544" y="84" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Pin Tab</text><text x="544" y="110" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Duplicate Tab</text><text x="544" y="136" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Move to top</text><text x="544" y="162" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Move to bottom</text><path class="iso-line s-border" stroke-width="1" d="M540 188L696 188"/><rect x="536" y="182" width="164" height="24" rx="5" class="fl-acc" /><text x="544" y="198" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-onacc">Plugins ›</text><path class="iso-line s-border" stroke-width="1" d="M540 224L696 224"/><text x="544" y="234" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Close Tab</text><g filter="url(#fig-shadow)"><rect x="356" y="182" width="168" height="64" rx="8" class="fl-strip" /></g><rect x="356.5" y="182.5" width="167" height="63" rx="8" fill="none" stroke-width="1" class="s-border"/><rect x="362" y="188" width="156" height="24" rx="5" class="fl-chip" /><rect x="362" y="188" width="156" height="24" rx="5" fill="none" stroke-width="1.2" class="s-acc"/><text x="370" y="204" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-acc">Mark for review</text><text x="370" y="230" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Clear label</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Tab menu",
  "commands": [
    { "id": "mark", "description": "Mark the clicked tab for review" },
    { "id": "unmark", "description": "Clear the clicked tab's label" }
  ],
  "tab-menu": [
    { "label": "Mark for review", "command": "mark" },
    { "label": "Clear label", "command": "unmark" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- The tab-menu example: two rows on a tab's own right-click menu, each
-- acting on the clicked tab. The badge is the core labels plugin's
-- paint; this example only sets and clears the label.
--
-- A `tab-menu` row runs its command with the clicked tab's id in ctx,
-- active or not, so `p.tab` is the tab the menu opened on. A command
-- also runs from a chord or the palette, where the active tab's id
-- stands in the same key.

local dropterm = require('dropterm')

-- Mark the clicked tab, unless it already says `review`: one set is
-- enough, and a second press is a no-op.
dropterm.command('mark', 'Mark the clicked tab for review', function(p)
  if p.label and p.label.text == 'review' then return end
  dropterm.tabs.label(p.tab, 'review', 'yellow')
end)

-- Clear the clicked tab's label. An empty text is the clear.
dropterm.command('unmark', "Clear the clicked tab's label", function(p)
  dropterm.tabs.label(p.tab, '')
end)
```


## tab-rows

### README.md

````markdown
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

- [Filling a tab](../../docs/docs/bands.md#filling-a-tab-droptermtab_rows) - the contract: the ask, the answer, the clicks, the wrap
- [The addressable tree](../../docs/docs/styling.md#the-addressable-tree) - the tab strip's selectors
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;--fig-rbg:#331122;--fig-rt:#ff9999;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="143" height="24" rx="6" class="fl-rbg" /><rect x="137" y="29" width="18" height="14" rx="4" fill="none" stroke-width="0.9" class="s-rt"/><text x="146" y="39.5" font-size="10.5" text-anchor="middle" xml:space="preserve" class="ft c-rt">⧉</text><rect x="159" y="29" width="18" height="14" rx="4" fill="none" stroke-width="0.9" class="s-rt"/><text x="168" y="39.5" font-size="10.5" text-anchor="middle" xml:space="preserve" class="ft c-rt">⇄</text><text x="181" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-rt">web-prod</text><path class="iso-line s-rt" stroke-width="1.3" fill="none" d="M252.8 32.8L259.2 39.2M252.8 39.2L259.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M288 36L296 36M292 32L292 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;--fig-rbg:#331122;--fig-rt:#ff9999;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="143" height="24" rx="6" class="fl-rbg" /><rect x="137" y="29" width="18" height="14" rx="4" fill="none" stroke-width="0.9" class="s-rt"/><text x="146" y="39.5" font-size="10.5" text-anchor="middle" xml:space="preserve" class="ft c-rt">⧉</text><rect x="159" y="29" width="18" height="14" rx="4" fill="none" stroke-width="0.9" class="s-rt"/><text x="168" y="39.5" font-size="10.5" text-anchor="middle" xml:space="preserve" class="ft c-rt">⇄</text><text x="181" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-rt">web-prod</text><path class="iso-line s-rt" stroke-width="1.3" fill="none" d="M252.8 32.8L259.2 39.2M252.8 39.2L259.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M288 36L296 36M292 32L292 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Tab rows",
  "activation": ["on_startup"],
  "styles": [
    { "selector": "tab.remote", "declarations": { "background": "#331122", "color": "#ff9999" } }
  ]
}
```

### plugin.lua

```lua
-- Fills a tab: a remote shell's tab wears two buttons and its name
-- and takes a color; a long name wraps. One seat: the last
-- registration wins, and a tab left out is the app's own.
--
-- The manifest carries `activation: ["on_startup"]` so the seat and the
-- event handler exist at launch: that arrival is what asks every tab
-- once.

local dropterm = require('dropterm')

-- The source receives the whole tab list, each row
-- `{ id, title, name, cwd, profile }`: the tab id, the raw OSC title
-- report, the name the strip shows, and the folder and the profile
-- when the tab has them. It answers per tab id `{ class?, wrap?, rows? }`.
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

-- A button with neither `copy` nor `action` reports its press to this
-- plugin alone, naming its tab: on the `tab` surface `slot` is the tab
-- id, a number.
dropterm.on('slot-event', function(p)
  if p.surface == 'tab' and p.kind == 'chip:press' and p.element_id == 'copy-tab' then
    dropterm.tabs.duplicate(p.slot)
  end
end)
```


## tab-titles-by-dir

### README.md

````markdown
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

- [Script tab titles](../../docs/docs/tab-titles.md) - the provider contract, the asks, the stale ladder
- [Decorating tabs](../../docs/docs/bands.md#decorating-tabs-droptermtab_chips) - the badge, class, tip keys
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="102" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">dropterm4</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M94.8 32.8L101.2 39.2M94.8 39.2L101.2 32.8" data-free=""/><rect x="120" y="24" width="68" height="24" rx="6" class="fl-chip" /><text x="130" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">docs</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M170.8 32.8L177.2 39.2M170.8 39.2L177.2 32.8" data-free=""/><rect x="196" y="24" width="127" height="24" rx="6" class="fl-chip" /><text x="206" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">deploy</text><rect x="264.8" y="28" width="42" height="16" rx="4" class="fl-chip" /><text x="268.8" y="39.5" font-size="9.5" text-anchor="start" xml:space="preserve" class="ft c-dim">remote</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M305.8 32.8L312.2 39.2M305.8 39.2L312.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M341 36L349 36M345 32L345 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="102" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">dropterm4</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M94.8 32.8L101.2 39.2M94.8 39.2L101.2 32.8" data-free=""/><rect x="120" y="24" width="68" height="24" rx="6" class="fl-chip" /><text x="130" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">docs</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M170.8 32.8L177.2 39.2M170.8 39.2L177.2 32.8" data-free=""/><rect x="196" y="24" width="127" height="24" rx="6" class="fl-chip" /><text x="206" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">deploy</text><rect x="264.8" y="28" width="42" height="16" rx="4" class="fl-chip" /><text x="268.8" y="39.5" font-size="9.5" text-anchor="start" xml:space="preserve" class="ft c-dim">remote</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M305.8 32.8L312.2 39.2M305.8 39.2L312.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M341 36L349 36M345 32L345 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Tab titles by directory",
  "activation": ["on_startup"]
}
```

### plugin.lua

```lua
-- Names every tab after the directory it works in, and badges the
-- tabs that run under a profile.
--
-- Two registrations, one strip: `tab_title` is the naming provider -
-- one seat, asked per tab when the tab's facts change - and
-- `tab_chips` is the decoration source, answering a badge per tab id.
-- Neither can rename over you: a manual rename always wins.
--
-- The manifest carries `activation: ["on_startup"]` so both
-- registrations exist at launch - that arrival is what asks every tab
-- once.

local dropterm = require('dropterm')

-- The provider receives `{ tab, title, cwd, profile }` - the tab id,
-- the raw OSC title report (empty when the tab has none), the working
-- directory and the profile when the tab has them. A string names the
-- tab; nil means no opinion and the tab keeps its Terminal N default.
dropterm.tab_title(function(tab)
  if tab.cwd and tab.cwd ~= '' then
    local name = tab.cwd:match('([^/]+)/?$')
    if name and name ~= '' then
      return name
    end
  end
  return nil
end)

-- The decoration source receives the whole tab list, each row
-- `{ id, title, cwd, profile }`, and answers per tab id a table of
-- `{ badge, class, tip }` - any of the three optional. The label is
-- always the tab's own title; a badge never changes it.
dropterm.tab_chips(function(tabs)
  local out = {}
  for _, tab in ipairs(tabs) do
    if tab.profile and tab.profile ~= '' then
      out[tab.id] = { badge = tab.profile, tip = 'Running the '
        .. tab.profile .. ' profile' }
    end
  end
  return out
end)
```


## tab-tools

### README.md

```markdown
# Tab tools

Every verb the `dropterm.tabs` table carries, reached from a chord or
a click: open, close, pin, duplicate, move, rename, and select.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the tab-tools plugin's Tabs section in the right rail: one row per tab, a press on which selects it.">
</picture>

**What you should see:** bind the six `tab-*` chords (Settings →
Keybindings, under **Script commands**). `tab-new` opens a tab;
`tab-pin-this`, `tab-duplicate-this`, and `tab-move-first` act on the
tab the chord ran on; `tab-close-this` closes that tab through the
usual close gate; `tab-rename` asks in a dialog and renames it. The
right rail gains a **Tabs** view listing every tab - pressing a row
selects it. The rail stands behind Settings → Side Panel → **Show the
right side panel**.

## The files, one by one

**`plugin.json`** - the manifest. Six commands, `activation: []` -
nothing loads until the first chord is pressed, then the registrations
exist for the session.

**`plugin.lua`** - the script. The whole tab list reaches a script
only as the `tab_chips` decoration hook's argument, so the example
registers a decoration handler that only reads the list into
`tab_list` and answers no badges - it changes nothing the strip
paints. The switcher's `panel_view` lays one row per tab, the row's
`id` carrying the tab id; a `slot-event` press calls
`dropterm.tabs.select` with it. Each command dispatch carries
`{ tab }` - the pane the chord ran on - so `tabs.close`, `tabs.pin`
(a toggle; a pinned tab refuses `move` and `close`), `tabs.duplicate`,
and `tabs.move` (to index 1, Lua counting) aim there. `tab-rename`
opens an input dialog, and its `input:submit` calls `tabs.rename` with
the name - an empty submit clears the rename. Every verb is checked
against the tab list the shell last pushed: a stale id answers `false`
at one log line, nothing raises.

## Surfaces this demonstrates

- the `tabs` module - `dropterm.tabs`
- all seven calls - `tabs.new`, `tabs.select`, `tabs.close`,
  `tabs.rename`, `tabs.duplicate`, `tabs.move`, `tabs.pin`
- `dropterm.tab_chips` - the switcher's badge on the current tab
- `dropterm.panel_view` seated in the `right-rail` container - the
  switcher view listing the tabs
- `dropterm.dialog` - the input dialog `tab-rename` opens, its
  `input:submit` carrying the name
- `dropterm.command` - the six chords
- the `slot-event` answer - the rename dialog's `input:submit`
- the manifest's `name` key; `commands` - `tab-new`, `tab-close-this`, `tab-pin-this`, `tab-duplicate-this`, `tab-move-first`, `tab-rename`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Acting on tabs](../../docs/docs/bands.md#acting-on-tabs-droptermtabs) -
  the seven verbs, the checks, the refusals
- [Decorating tabs](../../docs/docs/bands.md#decorating-tabs-droptermtab_chips) -
  the hook this example borrows its list from
- [Panel views](../../docs/docs/plugins.md#panel-views) - the seating verb
- [Input and pick kinds](../../docs/docs/plugins.md#input-and-pick-kinds) -
  the rename dialog
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Tabs</text><rect x="530" y="96" width="180" height="24" rx="5" class="fl-chip" /><rect x="530" y="96" width="180" height="24" rx="5" fill="none" stroke-width="1.2" class="s-acc"/><text x="538" y="112" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Terminal 1</text><text x="538" y="142" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Tabs</text><rect x="530" y="96" width="180" height="24" rx="5" class="fl-chip" /><rect x="530" y="96" width="180" height="24" rx="5" fill="none" stroke-width="1.2" class="s-acc"/><text x="538" y="112" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">Terminal 1</text><text x="538" y="142" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Tab tools",
  "commands": [
    { "id": "tab-new", "description": "Open a new tab" },
    { "id": "tab-close-this", "description": "Close the tab the chord ran on" },
    { "id": "tab-pin-this", "description": "Pin or unpin the tab the chord ran on" },
    { "id": "tab-duplicate-this", "description": "Duplicate the tab the chord ran on" },
    { "id": "tab-move-first", "description": "Move the tab the chord ran on to first" },
    { "id": "tab-rename", "description": "Rename the tab the chord ran on" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- Script-driven tab control: every verb the `dropterm.tabs` table
-- carries, each reached from a chord or a click.
--
-- A script never enumerates tabs on its own: the whole tab list
-- reaches a script only as the `tab_chips` decoration hook's
-- argument, so this example borrows that list (it answers no badges -
-- it only reads it). A switcher view in the right rail lays one row
-- per tab; pressing a row calls `tabs.select` with the row's id. The
-- six commands act on the tab their chord ran on - every command
-- dispatch carries `{ tab }` - covering `new`, `close`, `pin`,
-- `duplicate`, `move`, and, through a small input dialog, `rename`.

local dropterm = require('dropterm')

-- The tab list as the strip last saw it. The decoration hook is the
-- one place the list reaches a script; this example answers no
-- badges, so it changes nothing the strip paints.
local tab_list = {}

-- The tab the rename command named, read back by the dialog's submit.
local rename_target = nil

dropterm.tab_chips(function(tabs)
  tab_list = tabs
  return {}
end)

-- The switcher: one row per tab, the row's `id` carrying the tab id
-- its press will select.
dropterm.panel_view('tab-tools', {
  container = 'right-rail',
  title = 'Tabs',
}, function(ctx)
  local rows = {}
  for _, tab in ipairs(tab_list) do
    rows[#rows + 1] = { text = tab.title, id = tab.id }
  end
  if #rows == 0 then
    rows[#rows + 1] = { text = 'No tabs seen yet - the list rides the strip.' }
  end
  return { kind = 'panel', rows = rows }
end)

-- A press on a switcher row selects that tab.
dropterm.on('slot-event', function(p)
  if p.slot == 'tab-tools' and p.kind == 'press' then
    local id = tonumber(p.element_id)
    if id then dropterm.tabs.select(id) end
    return
  end

  -- The rename dialog's submit renames the tab the chord named. An
  -- empty submit clears the rename.
  if p.request_id == 'tab-rename' and p.kind == 'input:submit' then
    dropterm.tabs.rename(rename_target, p.value or '')
  end
end)

-- Every command below dispatches with `{ tab }`: the pane the chord
-- ran on. The verbs are checked against the tab list the shell last
-- pushed - a wrong id answers false at one line, nothing raises.

dropterm.command('tab-new', 'Open a new tab', function()
  dropterm.tabs.new()
end)

dropterm.command('tab-close-this', 'Close the tab the chord ran on', function(p)
  dropterm.tabs.close(p.tab)
end)

-- `pin` toggles: a pinned tab refuses `move` and `close`.
dropterm.command('tab-pin-this', 'Pin or unpin the tab the chord ran on', function(p)
  dropterm.tabs.pin(p.tab)
end)

dropterm.command('tab-duplicate-this', 'Duplicate the tab the chord ran on', function(p)
  dropterm.tabs.duplicate(p.tab)
end)

dropterm.command('tab-move-first', 'Move the tab the chord ran on to first', function(p)
  dropterm.tabs.move(p.tab, 1)
end)

-- The rename: an input dialog asks for the name, the submit renames.
dropterm.command('tab-rename', 'Rename the tab the chord ran on', function(p)
  rename_target = p.tab
  dropterm.dialog({
    kind = 'input',
    title = 'Rename tab',
    placeholder = 'The new name; empty clears the rename',
    request_id = 'tab-rename',
  })
end)
```


## tasks-panel

### README.md

````markdown
# Tasks panel

A small task list in the right side panel: type in the filter field to
narrow the list, click a task to mark it done (or reopen it), add tasks
from a dialog, clear the done ones with a command. The list survives
reloads and restarts. It demonstrates a `panel_view` with a text
**field** (the filter), row presses that carry an id back to the
script, an input **dialog** with a `request_id`, two commands, and
`dropterm.state` as the store behind all of it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the tasks-panel plugin's Tasks section in the right rail: a Filter field, one open task with an open-circle icon, and one done task in green with a filled-circle icon.">
</picture>

**What you should see:**

1. Turn on the right side panel if it is not on: Settings → Side Panel
   → **Show the right side panel**.
2. Press `Ctrl+Shift+P`, pick **Add a task in a dialog**, type
   `ship the examples`, Enter. The task appears in the panel.
3. Click the task once - it turns green with a ◉. Click again to
   reopen it.
4. Add two more tasks, type in the **Filter…** field, and watch the
   list narrow as you type - no Enter needed.
5. Run **Remove the done tasks** from the palette.

Both commands show on the Keybindings page under **Script commands**,
so `tasks-add` can live on a chord.

## The files, one by one

**`plugin.json`** - the manifest declares the two commands, `tasks-add`
and `tasks-clear-done`, both registered by the script.

**`plugin.lua`** - the script. The view. The answer paints a field row
first, then one row per task. The field is a real single-line input in
the rail: a click gives it the keyboard, Enter submits, Escape returns
it to the terminal.

```lua
dropterm.panel_view(VIEW_ID, { container = 'right-rail', title = 'Tasks' },
  function(ctx)
    local rows = { { field = 'filter', placeholder = 'Filter…',
                     value = query, set = set } }
    ...
    return { kind = 'panel', rows = rows }
  end)
```

The host keeps what the user typed - each ask would otherwise wipe it.
The script only sets the text with `value` and a **changed** `set`; this
plugin never does, so the typed filter stays. Done tasks carry their
own `style` (`color = 'green'`, an `icon`) under the typed-answers
rules.

The events. Every slot answer arrives as one `slot-event`, and the
handler sorts by what it is:

| Event | The keys that matter | What the script does |
|---|---|---|
| `input:change` | `slot`, `value` | keeps the filter text, pulls a repaint |
| `press` | `slot`, `element_id` | toggles the task at that index |
| `input:submit` | `surface = 'dialog'`, `request_id`, `value` | adds the task |

Pulling a repaint is the one `emit` in the gallery:
`dropterm.emit('status-refresh')`, the reserved word the host turns
into a fresh ask of the views.

Two details worth copying:

- While one field change waits, a newer one replaces it - the handler
  sees the newest text once, never a queue of keystrokes.
- The dialog's events echo its `request_id` (`tasks-add`), so the
  branch answers this dialog alone; the panel field's own
  `input:submit` carries no `request_id` and cannot land there.

The store. The list is an array of `{ text, done }` objects under
one `state` key - one of the JSON shapes state accepts. The host keeps
it in `plugins-state.json`, so tasks outlive a hot reload and a
restart.

## Surfaces this demonstrates

- the `commands` manifest key - `tasks-add` and `tasks-clear-done`
- `dropterm.panel_view` seated in the `right-rail` container, with a
  field row and pressable task rows
- the `slot-event` answer - `input:change`, `press` and `input:submit`
- `dropterm.dialog` - the input dialog, its events echoing `request_id`
- `dropterm.emit` with the reserved `status-refresh` word
- `dropterm.state.get` and `dropterm.state.set` - the task list
- `dropterm.on` - the slot-event listener
- the manifest's `name` key; `commands` - `tasks-add`, `tasks-clear-done`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Customize

- Sort undone tasks first, or show a `{ text = '3 of 5 done' }` line.
- Add a **Break down** button row that opens a `kind = 'pick'` dialog
  to choose a task and then an input to rename it.
- Move the view to `container = 'left-rail'` - the same view, the left
  gate's rules.

## Reading further

- [Panel views](../../docs/docs/plugins.md#panel-views) - seats, asks, rows, presses
- [Panel fields](../../docs/docs/plugins.md#panel-fields) - the field keys, the `value`/`set` dance, the keyboard
- [Input and pick kinds](../../docs/docs/plugins.md#input-and-pick-kinds) - the dialog that asks
- [State](../../docs/docs/plugins.md#state) - what a value may be, the caps
````

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Tasks</text><rect x="532" y="96" width="176" height="26" rx="5" class="fl-chip" /><rect x="532" y="96" width="176" height="26" rx="5" fill="none" stroke-width="1" class="s-border"/><text x="540" y="113" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Filter…</text><text x="534" y="148" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">○ ship the examples</text><text x="534" y="174" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-green">◉ update the docs</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ just check</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">ok</text><text x="31.6" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">  fmt · clippy · test · docs-check</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><text x="42.6" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-dim">just check</text><rect x="520" y="52" width="200" height="378" rx="0" class="fl-strip" /><rect x="520" y="52" width="1" height="378" rx="0" class="fl-border" /><text x="534" y="80" font-size="12.5" text-anchor="start" xml:space="preserve" font-weight="600" class="ft c-fg">Tasks</text><rect x="532" y="96" width="176" height="26" rx="5" class="fl-chip" /><rect x="532" y="96" width="176" height="26" rx="5" fill="none" stroke-width="1" class="s-border"/><text x="540" y="113" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Filter…</text><text x="534" y="148" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-fg">○ ship the examples</text><text x="534" y="174" font-size="12" text-anchor="start" xml:space="preserve" class="ft c-green">◉ update the docs</text><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Tasks",
  "commands": [
    { "id": "tasks-add", "description": "Add a task in a dialog" },
    { "id": "tasks-clear-done", "description": "Remove the done tasks" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- A small task list in the right side panel: a filter field, one row
-- per task, click a row to mark it done or not done, an input dialog
-- to add. The list lives in `state`, so it survives reloads and
-- restarts.
--
-- Three surfaces in one plugin: a `panel_view` with a text field
-- (the filter), row presses (toggle done), and a `dropterm.dialog`
-- with `kind = 'input'` (add a task).

local dropterm = require('dropterm')

local VIEW_ID = 'tasks'
local MAX_TEXT = 200

-- The list is an array of { text, done } objects in state - JSON
-- shapes only. `query` and `set` are the filter field's memory; they
-- are view state, not store state, so they stay local. `set` never
-- moves: an answer repeating the same `set` never replaces the text
-- the user typed.
local function load()
  return dropterm.state.get('tasks') or {}
end

local query, set = '', 0

-- Pull a repaint now instead of waiting for the next second's ask.
local function refresh()
  dropterm.emit('status-refresh')
end

-- The view: the filter field first, the tasks that match after it.
-- With a field first, a row's own `id` (the task's index) is what its
-- press carries - the positional numbering never matters here.
dropterm.panel_view(VIEW_ID, {
  container = 'right-rail',
  title = 'Tasks',
}, function(ctx)
  local tasks = load()
  local rows = {
    { field = 'filter', placeholder = 'Filter…', value = query, set = set },
  }
  if #tasks == 0 then
    rows[#rows + 1] = { text = 'No tasks. Bind tasks-add, or pick it in the palette.' }
  end
  for i, task in ipairs(tasks) do
    if query == '' or task.text:sub(1, #query):lower() == query:lower() then
      if task.done then
        rows[#rows + 1] = { text = task.text, style = { color = 'green', icon = '◉' }, id = i }
      else
        rows[#rows + 1] = { text = task.text, style = { icon = '○' }, id = i }
      end
    end
  end
  return { kind = 'panel', rows = rows }
end)

-- Every answer a slot reports lands here: the field's changes, the
-- rows' presses, the add dialog's submit.
dropterm.on('slot-event', function(p)
  -- The filter field: its events carry the newest text in `value`.
  -- A change while an older one waits is folded into this one, so the
  -- handler always sees the latest.
  if p.slot == VIEW_ID and p.kind == 'input:change' then
    query = p.value
    refresh()
    return
  end

  -- A row press: the task's index rides as element_id (a string).
  if p.slot == VIEW_ID and p.kind == 'press' then
    local tasks = load()
    local i = tonumber(p.element_id)
    local task = i and tasks[i]
    if task then
      task.done = not task.done
      dropterm.state.set('tasks', tasks)
      refresh()
    end
    return
  end

  -- The add dialog. request_id (here 'tasks-add') is echoed on every
  -- event the dialog emits, so this branch answers this dialog alone;
  -- the panel field's input:submit carries no request_id and cannot
  -- land here.
  if p.surface == 'dialog' and p.request_id == 'tasks-add' then
    if p.kind == 'input:submit' and p.value and p.value ~= '' then
      local tasks = load()
      local text = p.value
      if #text > MAX_TEXT then text = text:sub(1, MAX_TEXT) end
      table.insert(tasks, { text = text, done = false })
      dropterm.state.set('tasks', tasks)
      refresh()
    end
    -- input:dismiss (Escape, the scrim, Cancel) adds nothing.
  end
end)

-- The add command opens the one live dialog seat.
dropterm.command('tasks-add', 'Add a task in a dialog', function()
  dropterm.dialog({
    kind = 'input',
    title = 'New task',
    placeholder = 'What needs doing?',
    request_id = 'tasks-add',
  })
end)

-- The clear command drops every done task.
dropterm.command('tasks-clear-done', 'Remove the done tasks', function()
  local tasks = load()
  local kept = {}
  for _, task in ipairs(tasks) do
    if not task.done then kept[#kept + 1] = task end
  end
  dropterm.state.set('tasks', kept)
  refresh()
end)
```


## toggle-greet

### README.md

```markdown
# Toggle greet

Settings rows that change behavior: a boolean toggle, an enum choice
strip, an array and an object, all rendering on Settings' Plugins page,
all read back by the dispatch that uses them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the toggle-greet plugin's greeting typed into the pane: the formal greeting, the extra line Have a good one., and the sign-off -- you.">
</picture>

**What you should see:** Settings → Plugins shows the plugin's group
with four rows - **Loud greetings** (a toggle), **Flavor** (a choice
strip: formal, casual, kernely), **Extra lines** (a JSON text area
holding a list) and **Signature** (a JSON text area holding an object)
- standing the moment the plugin is copied, no interpreter needed.
Bind or palette-pick `greet` and the pane types the formal greeting,
then each extra line, then the sign-off. Flip **Loud** on and `greet`
SHOUTS. Pick **kernely** and the greeting dawns in kernel-speak. Add a
line to **Extra lines** or change the name in **Signature** and the
next `greet` types it. No reload: the next dispatch reads the saved
values.

## The files, one by one

**`plugin.json`** - the manifest. Four settings rows. `loud`, `type`
`boolean`, default `false` - the page renders a toggle. `flavor`,
`type` `enum`, whose required `enum` list carries the three words and
whose `default` names one of them. `extras`, `type` `array`, whose
`default` is a list - the page renders a JSON text area. `signature`,
`type` `object`, whose `default` is an object with two keys - the same
editor. Each row also carries the shape clipboard-history's number row
has: `key`, `label`, `description`. The rows render grouped by plugin,
with no interpreter alive; a default outside its row's kind would be
a row error - logged once, the row skipped. The manifest closes with
the one command the script registers, `greet`, under `activation: []`:
a lazy plugin that loads on its first press.

**`plugin.lua`** - the script. The command's handler takes the second
argument, `s`, whose `settings` field is the plugin's saved values as
they ride every dispatch. The `flavor` value picks a line from the
`GREETINGS` table (with a fallback if the key is somehow absent); the
`loud` boolean, read as a plain `true`/`false`, upper-cases it and
adds the exclamation. The `extras` array arrives as a Lua sequence and
is typed one line per entry; the `signature` object arrives as a hash
table and is typed as its prefix and name. `send_text` types each
line into the pane the chord ran on.

## Surfaces this demonstrates

- the `boolean` setting kind - a toggle row driving behavior
- the `enum` setting kind - a choose-one row, its `enum` list required
- the `array` setting kind - a JSON list, arriving as a Lua sequence
- the `object` setting kind - a JSON object, arriving as a Lua table
- the setting-row `enum` key - the choices list itself
- a settings row's `key`, `type`, `label`, `default` and `description`
- `dropterm.command` and `dropterm.send_text` - `greet` types the lines
- the manifest's `name` key; `commands` - `greet`, each row an `id` and a `description`; `activation: []`, a plugin that loads on its first press

## Reading further

- [Settings rows](../../docs/docs/plugins.md#settings-rows) - the six
  kinds, the editors, the row errors
- [Settings in ctx](../../docs/docs/plugins.md#settings-in-ctx) - how the
  values ride the dispatch
- [Script commands](../../docs/docs/script-commands.md) - binding and
  dispatch
```

### figure-light.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="light"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="light"]{--fig-fg:#1f2328;--fig-border:#e4e4e7;--fig-bg:#ffffff;--fig-strip:#f4f4f5;--fig-band:#f4f4f5;--fig-chip:#e4e4e7;--fig-dim:#52525b;--fig-acc:#0969da;--fig-onacc:#ffffff;--fig-red:#cf222e;--fig-green:#116329;--fig-yellow:#633c01;--fig-scrim:rgba(0, 0, 0, 0.22);--fig-card:#18181b;--fig-cardt:#f4f4f5;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="320" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ greet</text><text x="16" y="340" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">Good evening. The terminal awaits.</text><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">Have a good one.</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">-- you</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### figure.svg

```
<svg xmlns="http://www.w3.org/2000/svg" width="760" height="480" viewBox="0 0 760 480" role="img" class="iso" data-theme="dark"><style>.iso{--anatomy-mono:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}text{font-family:ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}<style>.iso[data-theme="dark"]{--fig-fg:#e6edf3;--fig-border:#27272a;--fig-bg:#0d1117;--fig-strip:#161b22;--fig-band:#0d0d0f;--fig-chip:#1b1f24;--fig-dim:#6e7681;--fig-acc:#2f81f7;--fig-onacc:#0d1117;--fig-red:#ff7b72;--fig-green:#3fb950;--fig-yellow:#e3b341;--fig-scrim:rgba(0, 0, 0, 0.42);--fig-card:#f4f4f5;--fig-cardt:#18181b;}.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}</style></style><defs><clipPath id="fig-win"><rect x="0" y="20" width="720" height="440" rx="10"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs><g clip-path="url(#fig-win)"><rect x="0" y="20" width="720" height="440" rx="10" class="fl-strip" /><rect x="0" y="20" width="720" height="32" rx="0" class="fl-strip" /><rect x="10" y="24" width="109" height="24" rx="6" class="fl-acc" /><text x="20" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-onacc">Terminal 1</text><path class="iso-line s-onacc" stroke-width="1.3" fill="none" d="M101.8 32.8L108.2 39.2M101.8 39.2L108.2 32.8" data-free=""/><rect x="127" y="24" width="109" height="24" rx="6" class="fl-chip" /><text x="137" y="40" font-size="11.5" text-anchor="start" xml:space="preserve" class="ft c-dim">Terminal 2</text><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M218.8 32.8L225.2 39.2M218.8 39.2L225.2 32.8" data-free=""/><path class="iso-line s-dim" stroke-width="1.3" fill="none" d="M254 36L262 36M258 32L258 40" data-free=""/><rect x="0" y="52" width="720" height="378" rx="0" class="fl-bg" /><text x="16" y="320" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">$ greet</text><text x="16" y="340" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">Good evening. The terminal awaits.</text><text x="16" y="360" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">Have a good one.</text><text x="16" y="380" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-fg">-- you</text><text x="16" y="404" font-size="13" text-anchor="start" xml:space="preserve" class="ft c-green">$</text><rect x="31.6" y="392" width="7.8" height="15" rx="1.5" class="fl-fg" /><rect x="0" y="430" width="720" height="30" rx="0" class="fl-band" /><rect x="10" y="434" width="51" height="22" rx="6" class="fl-chip" /><text x="19" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-dim">○ zsh</text><rect x="69" y="434" width="104" height="22" rx="6" class="fl-chip" /><text x="78" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⌂ ~/dropterm4</text><rect x="181" y="434" width="58" height="22" rx="6" class="fl-chip" /><text x="190" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⎇ main</text><rect x="247" y="434" width="97" height="22" rx="6" class="fl-chip" /><text x="256" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">⧗ build 2:41</text><rect x="352" y="434" width="64" height="22" rx="6" class="fl-chip" /><text x="361" y="449" font-size="11" text-anchor="start" xml:space="preserve" class="ft c-fg">◷ 12:34</text></g><rect x="0.5" y="20.5" width="719" height="439" rx="10" fill="none" stroke-width="1" class="s-border"/></svg>
```

### plugin.json

```json
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Toggle greet",
  "settings": [
    { "key": "loud", "type": "boolean", "label": "Loud greetings", "default": false,
      "description": "SHOUT the greeting" },
    { "key": "flavor", "type": "enum", "label": "Flavor", "default": "formal",
      "enum": ["formal", "casual", "kernely"],
      "description": "How the greeting greets" },
    { "key": "extras", "type": "array", "label": "Extra lines", "default": ["Have a good one."],
      "description": "One line typed per entry, after the greeting" },
    { "key": "signature", "type": "object", "label": "Signature", "default": { "prefix": "--", "name": "you" },
      "description": "The sign-off: a prefix and a name" }
  ],
  "commands": [
    { "id": "greet", "description": "Greet the pane" }
  ],
  "activation": []
}
```

### plugin.lua

```lua
-- Settings rows that change behavior: a boolean toggle, an enum
-- choice strip, an array and an object, read back from the dispatch.
--
-- The manifest declares four rows - `loud` (a boolean, the Plugins
-- page renders a toggle), `flavor` (an enum, the row carries the
-- closed `enum` list and the page renders a choice strip), `extras`
-- (an array, a JSON text area) and `signature` (an object, a JSON
-- text area). All render with no interpreter alive; a save writes the
-- store and pushes the values to the host.
--
-- Every dispatch carries the dispatching plugin's settings: the
-- greet command reads them and greets accordingly. Flip the toggle or
-- the strip, or edit the JSON areas, on Settings' Plugins page - no
-- reload needed, the next dispatch sees the new values.

local dropterm = require('dropterm')

-- One greeting per flavor; the settings value picks the line.
local GREETINGS = {
  formal = 'Good evening. The terminal awaits.',
  casual = "hey! what's up?",
  kernely = 'greetings, user. /proc/self reports all systems nominal.',
}

dropterm.command('greet', 'Greet the pane', function(p, s)
  local settings = s and s.settings or {}
  local flavor = settings['flavor'] or 'formal'
  local line = GREETINGS[flavor] or GREETINGS.formal
  -- The toggle: a boolean row arrives as true or false.
  if settings['loud'] then
    line = string.upper(line) .. '!'
  end
  dropterm.send_text(line .. '\n')
  -- An array row arrives as a Lua sequence and an object row as a
  -- hash table: the JSON text areas, parsed.
  for _, extra in ipairs(settings['extras'] or {}) do
    dropterm.send_text(tostring(extra) .. '\n')
  end
  local signature = settings['signature']
  if type(signature) == 'table' and signature.name then
    dropterm.send_text((signature.prefix or '--') .. ' ' .. signature.name .. '\n')
  end
end)
```

