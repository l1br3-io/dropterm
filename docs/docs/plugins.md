---
title: Plugins
sidebar_label: Plugins
hide_title: true
description: "The plugin contract: your own Lua 5.4 scripts under `plugins/`, the `dropterm.on`/`emit` event bus, hot reload, timeouts, and the full-trust model stated plainly."
---
# Plugins

A DropTerm plugin is a directory under the config dir's `plugins/`
(`~/.config/io.github.l1br3_io.dropterm/plugins/` on an installed
build; on Windows, `%APPDATA%\io.github.l1br3_io.dropterm\plugins\`;
the dev identity uses its own dir) carrying one Lua script and
one optional manifest:

```
plugins/
  uptime-helpers/
    plugin.lua        # the script - what runs
    plugin.json       # the manifest - what the host advertises without running anything
```

The setup wizard's plugins page names this folder once, as a heads-up ([settings](settings.md)).

The directory's name is the plugin's id: a lowercase slug - letters,
digits, hyphens, up to 64 characters. It is the persistent key
everywhere the plugin is named: log lines, settings grouping, and the
id a command binds under. A manifest `"name"` changes the display
name only, never the id.

The layout is the format. A loose `.lua` file dropped directly in
`plugins/` is skipped with one log line - plugins are directories now.
A non-slug directory (say `Uptime` or `my_plugin`) is skipped the same
way. Deeper nesting is ignored. A directory with a script but no
manifest still loads as scripts always did - it just
advertises nothing, and the log names the manifest it could have
declared.

## What a plugin can do

The contract's whole surface, one row each: what you get, the example
to copy from the
[gallery](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/README.md),
and the reference section that pins it. An example is a working
plugin: copy its folder into `plugins/` and it runs. Rows marked
*manifest-only* need no script at all.

| Capability | What you get | Copy this example | Reference |
|---|---|---|---|
| Commands and chords | a verb on the keyboard and in the palette; `send_text` types into the pane | [paste-uptime](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/paste-uptime/README.md) | [commands and send_text](#commands-and-send_text) |
| Context-menu rows | the plugin's commands beside the selection | [selection-tools](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/selection-tools/README.md) | [menu rows](#menu-rows) |
| Button dialogs | a modal the user answers | [pomodoro](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/pomodoro/README.md) | [dialogs](#dialogs) |
| Input and pick dialogs | a text field or a one-of list | [deploy-where](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/deploy-where/README.md) | [input and pick kinds](#input-and-pick-kinds) |
| Chips in the chips band | a live chip the user can click | [remote-chip](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/remote-chip/README.md) | [the band view's ctx](bands.md#the-band-views-ctx) |
| Side-panel views | rows of live content in the rail | [clipboard-history](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/clipboard-history/README.md) | [panel views](#panel-views) |
| Panel fields | a text input in the rail | [tasks-panel](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tasks-panel/README.md) | [panel fields](#panel-fields) |
| Panels | a titled group the user summons, floats, docks | [deploy-panel](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/deploy-panel/README.md) | [panels](#panels) |
| Progress | a chip with a percentage and a cancel | [deploy-progress](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/deploy-progress/README.md) | [progress](#progress) |
| Output channels | the plugin's own visible log | [build-log](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/build-log/README.md) | [output channels](#output-channels) |
| Shell profiles *(manifest-only)* | offered profiles on the Plugins page; nothing runs until you add one | [ssh-profiles](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/ssh-profiles/README.md) | [profiles](#profiles) |
| Settings rows | typed rows on the Plugins page, values on every dispatch | [toggle-greet](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/toggle-greet/README.md) | [settings rows](#settings-rows) |
| Tab titles and chips | naming and decorating tabs | [tab-titles-by-dir](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-titles-by-dir/README.md) | [script tab titles](tab-titles.md) |
| Filling a tab | a tab's rows, wrap choice, and class in place of its title | [tab-rows](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-rows/README.md) | [filling a tab](bands.md#filling-a-tab-droptermtab_rows) |
| Acting on tabs | open, select, close, rename, move, pin | [tab-tools](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-tools/README.md) | [acting on tabs](bands.md#acting-on-tabs-droptermtabs) |
| Terminal events | bell, title, child-exit, exit, focus | [bell-notify](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/bell-notify/README.md) | [terminal events](#terminal-events) |
| State | memory that survives restarts | [pomodoro](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/pomodoro/README.md) | [state](#state) |
| Clipboard | read and write the clipboard and the primary selection | [clipboard-history](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/clipboard-history/README.md) | [clipboard](#clipboard) |
| Clipboard change | told on every text copy, by permission | [clipboard-history](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/clipboard-history/README.md) | [clipboard change](#clipboard-change) |
| Styles | restyle what the host and plugins paint - the manifest alone can | [accent-styles](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/accent-styles/README.md) | [the two sources](styling.md#the-two-sources) |
| A band of your own | a docked strip at an edge | [bottom-band](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/bottom-band/README.md) | [declaring a band](bands.md#declaring-a-band) |

Two facts cut across every row: edits under `plugins/` hot-reload in
place ([timeouts and reloads](#timeouts-and-reloads)), and none of
this is a sandbox - [the trust model](#the-trust-model-stated-plainly)
holds for every row.

One surface is absent from the table on purpose: suggestions. The
ghost text and the completions menu are not a plugin's to extend -
they stay built in, and completions for your own commands go in
`completions.toml` beside the config
([the completions data file](configuration.md#the-completions-data-file)).

A profile scopes the per-tab rows. Its `plugins` list names the
plugins whose tab-facing output reaches that profile's tabs: tab titles
and chips, terminal events, script commands, and context-menu rows
([profiles](configuration.md#profiles)). Unset, the profile runs every
plugin. The list is read at every dispatch, so an edit holds from the
next one, with no respawn. Whatever the list says, the app-wide
surfaces stay shared: panels, rail sections, bands, styles, dialogs,
output channels, and plugin settings. The keybind editor lists every
command; a chord bound to one the active tab's profile leaves out does
nothing.

## Authoring a plugin with the kit

Writing one from scratch - or handing the writing to an agent - starts
at the plugin kit,
[plugin-kit/](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/README.md)
in the repository. Its README is the entry point and walks the loop:
start from a whole
[example](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/README.md),
edit the manifest against the
[schema](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/plugin.schema.json)
and the runtime's names against the
[stub](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/dropterm.lua),
and drive `dropterm plugin validate <dir>` ([the CLI reference](cli.md#plugin-validate))
to its bar: exit `0` with `0 warning(s)`, nothing dropped on the way.
Installing is copying the dir into `plugins/`: that copy is the plugin's
first execution, as you and unsandboxed, so an agent hands you the one
command rather than running it; hot reload takes it from there. An agent
harness can load the loop as a skill:
`npx skills add https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/skills/dropterm-plugin-authoring -y`,
or copy that dir into the harness's skills dir. Both verbs the loop uses
are offline and work headless: no display server, no running instance,
which is where an authoring agent usually lives.

### Authoring with a chat model

The loop above assumes an agent harness - file tools, a shell, the
validator one command away. A chat-only model (DeepSeek Chat or any
assistant that reads what you paste and answers in text) writes the
same two files, with you as its hands. The loop survives the move;
only the carriage changes:

1. Paste the prompt below as your first message. It carries the whole
   contract: the two-file layout, the closed vocabularies, the
   smallest complete example, and the bar.
2. Say what you want the plugin to do. For an ask beyond a command
   that types into the pane, also paste the gallery example the
   prompt's index names - a chat model cannot fetch it itself.
3. The model answers with two files. Save them into one directory
   named after the plugin (a lowercase slug: `my-plugin`).
4. Run `dropterm plugin validate <dir>` ([the CLI
   reference](cli.md#plugin-validate)) and paste the whole output
   back. The bar is exit `0` with `0 warning(s)`.
5. Repeat. The prompt forbids the model to call the plugin done
   before you paste a green line - the validator, not the model, is
   the referee. If the model gropes for a name the prompt's lists do
   not carry, run `dropterm plugin docs` and paste the vocabulary
   reference it prints.

The model never installs anything: it hands you one copy command, and
[the trust model](#the-trust-model-stated-plainly) applies to its
output as to any plugin - read both files before you run it.

```text
You write DropTerm plugins. DropTerm is a terminal; a plugin is one
directory holding exactly two files, nothing else:

  <plugin-id>/            the directory name IS the plugin's id:
    plugin.json           a lowercase slug (letters, digits, hyphens,
    plugin.lua            at most 64 characters), e.g. paste-uptime

plugin.json is the manifest: what the host advertises about the
plugin without running it. plugin.lua is the script: what runs.

HOW TO ANSWER

- Output each file as its own fenced code block, preceded by one
  line naming its path, like: **plugin.json**. Never invent a third
  file.
- Never call the plugin done before the user has pasted the
  validator's green output (see THE LOOP).
- The vocabularies below are closed. Use no key or name outside
  them. If the user's ask cannot be expressed with them, say so
  plainly and ask the user to paste the matching example named in
  THE INDEX; do not invent.

THE MANIFEST VOCABULARY (the plugin.json keys)

- name: the display name (a string).
- commands: an array of { "id", "description" }. The id is a
  lowercase slug; the description is shown to the user. Declared
  commands show in the palette and on the Keybindings page, and
  each loads the plugin on its first use.
- settings: an array of { "key", "label", "type", "default" }.
  type is one of: boolean, string, number, enum (also give
  "enum": [the values]), array, object. The values reach the
  script on every dispatch.
- activation: an array; "on_startup" or "on_startup_finished", or
  [] for a plugin that only runs commands. A script that registers
  a listener (dropterm.on) MUST declare "activation":
  ["on_startup"] or nothing ever loads it.
- menu: an array of { "label", "command", "when" }; command names a
  declared command; when is "selection", "word", or omitted.
- profiles: an array of { "id", "name", "command" } (plus optional
  "cwd", "env", "color-scheme", "font-size", "scrollback-lines").
- permissions: an array; the only value today is "clipboard-watch".
- panels: an array of { "id", "title", "on_summon" }; on_summon is
  "reveal" (the default) or "float".
- bands: an array of { "id", "edge" }; edge is "top", "bottom", or
  "free".
- styles: an array of style rules - copy their shapes from the
  accent-styles example rather than writing your own.

Open the manifest with this line, exactly as in the example below:
"$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json"

THE SCRIPT VOCABULARY (the plugin.lua names)

The script starts with:
  local dropterm = require('dropterm')
The full Lua 5.4 standard library is available (io, os, string,
and the rest). The only DropTerm names are: on, emit, command,
send_text, dialog, panel_view, output, state, progress, clipboard,
panels, tabs, tab_title, tab_chips, tab_rows, styles. Nothing else. A
name outside this list raises when it runs.

FACTS THAT BREAK PLUGINS WHEN FORGOTTEN

- Every dispatch is capped at one second. Handlers stay quick; long
  work happens outside them.
- send_text types into the pane its dispatch carries a tab for. A
  command handler has one; handlers without one (slot-event
  handlers, clipboard-change) drop the text.
- A command ships unbound: the user binds it under Settings >
  Keybindings > Script commands, or picks it from the palette.
- A side-panel view paints only once the user shows the side panel.
- Editing anything in plugins/ rebuilds the interpreter: a reload
  clears a standing dialog and a progress chip; state and output
  lines stay.

THE BAR

The user runs:  dropterm plugin validate <dir>
Green means: exit code 0 and the summary line reads "0 warning(s)".
A [warning] line names exactly what was dropped; fix each at its
cause. A [fault] line (exit 1) means a file was skipped or does
not compile.

THE LOOP

1. If the user has not said what the plugin should do, ask.
2. Pick the closest example below and adapt it. For a bigger
   surface than the example shows, ask the user to paste the
   gallery example named in THE INDEX before writing anything.
3. Output both files.
4. Tell the user exactly: save these two files into one directory
   named <plugin-id>, then run dropterm plugin validate <dir>, and
   paste the whole output here.
5. Fix every warning at its cause; repeat from 3.
6. Only after the user pastes a green line, hand over the install:

     mkdir -p ~/.config/io.github.l1br3_io.dropterm/plugins
     cp -r <plugin-id> ~/.config/io.github.l1br3_io.dropterm/plugins/

   and say, with it: a plugin runs as the user, unsandboxed, with
   the full Lua io and os libraries - read both files before
   copying. DropTerm hot-reloads: the plugin appears the moment the
   copy lands.

THE SMALLEST COMPLETE EXAMPLE - paste-uptime
(one command that types the system uptime into the pane)

**plugin.json**
{
  "$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json",
  "name": "Paste uptime",
  "commands": [
    { "id": "paste-uptime", "description": "Paste the system uptime into the pane" }
  ],
  "activation": []
}

**plugin.lua**
-- The smallest useful plugin: one command that types the system
-- uptime into the pane the chord was pressed on.
local dropterm = require('dropterm')

-- A press dispatches with { tab } - the pane the chord landed on.
-- send_text writes there as if typed; the \n is part of the text.
dropterm.command('paste-uptime', 'Paste the system uptime into the pane', function(p)
  local handle = io.popen('uptime -p 2>/dev/null || uptime')
  local line = handle and handle:read('*l') or ''
  if handle then handle:close() end
  if line ~= '' then
    dropterm.send_text(line .. '\n')
  end
end)

THE INDEX (what the user wants -> which example to ask them to
paste; all live under
https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples )

- a chord that types into the pane -> paste-uptime (shown above)
- a context-menu row -> selection-tools
- a chip in the chips band -> remote-chip
- a chip with a click and a dialog -> pomodoro
- a side-panel view with rows -> clipboard-history
- a filter field and row presses -> tasks-panel
- a declared Panel that floats -> deploy-panel
- a progress item with a cancel -> deploy-progress
- the plugin's own visible log -> build-log
- a desktop notification per event -> bell-notify
- to know when a job or shell ends -> job-exit
- settings rows that steer a command -> toggle-greet
- tabs named after their directory -> tab-titles-by-dir
- to fill a tab with rows in place of its title -> tab-rows
- to act on tabs from the script -> tab-tools
- a band of your own -> bottom-band
- to restyle what DropTerm paints -> accent-styles
- a pick-one dialog -> deploy-where
- clipboard events and writes -> clipboard-history
- state that survives restarts -> pomodoro
- offered shell profiles, no code at all -> ssh-profiles

If unsure which applies, name the two closest and ask.
```

## The trust model, stated plainly

A plugin is your own config executing as you, with the complete Lua
5.4 standard library - `io`, `os`, everything. There is no sandbox and
none is claimed: a plugin can read and write your files, spawn
processes, and block. Treat a plugin the way you treat a shell rc
file. The timeout machinery below is an escape hatch for runaway
scripts, not a security boundary.

The same plainness applies to manifests and dialogs: a plugin can
advertise commands and dialogs that look exactly like DropTerm's own.
Read what asks before you answer.

## The manifest

`plugin.json` declares what the host can say about the plugin without
running its script:

```json
{
  "name": "Uptime helpers",
  "commands": [
    { "id": "paste-uptime", "description": "Paste system uptime into the pane" }
  ],
  "settings": [
    { "key": "uptime-format", "type": "enum", "label": "Format",
      "default": "pretty", "enum": ["pretty", "seconds"],
      "description": "How the uptime renders" },
    { "key": "prefix", "type": "string", "label": "Prefix", "default": "" }
  ],
  "activation": []
}
```

Keys are kebab-case, the vocabulary closed. A key outside the
vocabulary costs one log line and is ignored; malformed JSON skips the
plugin with one line. Duplicate command ids or setting keys inside one
manifest keep the first and log once; a default of the wrong type for
its row falls to that type's builtin default (`false`, `""`, `0`, the
first enum value, `[]`, `{}`) with one line.

### Commands

`commands[].id` is a command slug (the same rules the runtime port
enforces - lowercase letters, digits, hyphens, 64 max); `description`
is required and shown in rows. A declared command's row renders
bindable (`script/<id>` on the Keybindings page) and palette-searchable
from launch - with no interpreter alive, if the plugin's activation
has not fired. Declared and runtime registrations merge one seat per
slug: the manifest wins the row when both stand, the runtime handler
is what dispatch runs.

### Menu rows

`menu[]` puts a plugin's declared commands on the terminal's context
menu - where the pointer is and the selection stands. Each row names
one of the plugin's own commands:

```json
{
  "name": "Case helpers",
  "commands": [
    { "id": "upper", "description": "Paste the selection in upper case" }
  ],
  "menu": [
    { "label": "Upper case", "command": "upper", "when": "selection" }
  ]
}
```

The rows stand above "Settings…" behind a divider of their own, are
always enabled, and a pick runs its command as a palette pick does - a
lazy plugin loads for it the same way. Which of them show, and in what
order, is the user's say, through `context_menu_rows` on the
[configuration page](configuration.md#context-menu).

| Key | Required | Meaning |
|---|---|---|
| `label` | yes | the text the row shows; blank is refused |
| `command` | yes | the `id` of a command this manifest's `commands` declares; two rows may not share one |
| `when` | no | `selection` shows the row only with a selection, `word` only with a word under the click; absent or `null` is always |

`when` is judged each time the menu opens. A menu run's handler
receives the keys a chord run gives it and three more beside them,
each a string or nil:

```lua
local dropterm = require('dropterm')

-- a menu run: p.selection, p.word, and p.cwd stand beside p.tab
dropterm.command('upper', 'Paste the selection in upper case', function(p)
  dropterm.send_text((p.selection or ''):upper())
end)
```

`selection` is the selected text. `word` is the run of non-blank
characters around the clicked cell, on its row alone: punctuation
stays inside a word, and each wide character is its own. `cwd` is the
pane's working directory.

**The scan checks shape.** A wrong-shaped row costs one log line and
the row - never a sibling row, never the plugin - in the
`dropterm: plugins:` namespace, after `<plugin-id>: `. Each of these is
a whole `menu` array, each scanned against a manifest that declares
the commands `upper` and `lower`, and each costs exactly the line
beside it:

| A row like this | The log line says | The row |
|---|---|---|
| `[{ "command": "upper" }]` | `a menu row is missing its 'label'; skipping the row` | is skipped |
| `[{ "label": 5, "command": "upper" }]` | `a menu row has a 'label' that is not a string; skipping the row` | is skipped |
| `[{ "label": "  ", "command": "upper" }]` | `a menu row has a blank 'label'; skipping the row` | is skipped |
| `[{ "label": "Upper" }]` | `menu row 'Upper' is missing its 'command'; skipping the row` | is skipped |
| `[{ "label": "Upper", "command": 7 }]` | `menu row 'Upper' has a 'command' that is not a string; skipping the row` | is skipped |
| `[{ "label": "Upper", "command": "nope" }]` | `menu row 'Upper' names command 'nope' the manifest does not declare; skipping the row` | is skipped |
| `[{ "label": "Upper", "command": "upper" }, { "label": "Again", "command": "upper" }]` | `menu row 'Again' repeats command 'upper'; skipping the row` | the first stands |
| `[{ "label": "Upper", "command": "upper", "when": "selction" }]` | `menu row 'Upper' has a 'when' that is not 'selection' or 'word'; skipping the row` | is skipped |
| `[{ "label": "Upper", "command": "upper", "when": 1 }]` | `menu row 'Upper' has a 'when' that is not 'selection' or 'word'; skipping the row` | is skipped |
| `[{ "label": "Upper", "command": "upper", "icon": "x" }]` | `ignoring unknown menu-row key 'icon'` | stands |

A row carrying several faults costs the first line only, in the order
of the table. A plugin with no `menu` key is untouched: it scans as
before, at no line. A `menu` that is not an array, or an entry that is
not an object, fails the manifest's parse: the plugin is skipped with
one line, as any structural fault of a key does.

### Settings rows

`settings[]` declares one row each: `key` (unique per plugin - the
field name in the store and in `ctx.settings`), `label`, `type`, and
`default`. `type` is one of the six:

| Type | Default | Editor on the Plugins page |
|---|---|---|
| `boolean` | `false` | a toggle |
| `string` | `""` | a text field |
| `number` | `0` | a number field |
| `enum` | the first `enum` value | a choice strip - the `enum` list is required |
| `array` | `[]` | a JSON text area |
| `object` | `{}` | a JSON text area |

Rows render on Settings' Plugins page, grouped by plugin,
with no interpreter alive. A save writes the store and pushes the
values to the host; an invalid JSON edit or a wrong-typed value keeps
the prior value and shows the row's inline error. An enum default
outside its value list, or an enum row without the list, is a row
error - logged once, the row skipped.

### Profiles

`profiles[]` declares shell profiles the plugin offers - nothing more.
The host lists each one on Settings'
[Plugins page](settings.md#plugins-page) with the command it would run,
and nothing runs until you add it:

```json
{
  "name": "Ops helpers",
  "profiles": [
    {
      "id": "web-prod",
      "name": "web-prod",
      "command": "ssh web-prod",
      "env": { "TERM": "xterm-256color" }
    }
  ]
}
```

Keys are kebab-case. Each row carries the profile form's own fields:

| Key | Required | Meaning |
|---|---|---|
| `id` | yes | the declaration's slug (lowercase letters, digits, hyphens, 64 at most), unique in the plugin - it names the offer on the page and is never written to a profile |
| `name` | yes | the profile's name, which is its id everywhere: the tab's `+` folder, Switch Profile, the palette. Matched against your profiles exactly, case-sensitive |
| `command` | yes | the command line to run, split on whitespace with no quoting - the [profile form's](settings.md#the-edit-form) own rule, shown on the card in full |
| `cwd` | no | the working directory, verbatim - never checked to exist |
| `env` | no | an object whose values are all strings: extra environment variables for the profile's tabs, each a `KEY=VALUE` line on the card |
| `color-scheme` | no | a scheme the registry knows - a built-in, or one of your loaded schemes |
| `font-size` | no | a whole number; the form's band applies, 6 to 32 |
| `scrollback-lines` | no | a whole number: the scrollback capacity the profile's terminals start with |

There is no `input-mode` key - the profile form has no row for it
either - so an added profile follows the global pick.

**The scan checks shape.** A wrong-shaped row costs one log line and
the row - never a sibling row, never the plugin - in the
`dropterm: plugins:` namespace, after `<plugin-id>: `. Each of these is
a whole `profiles` array, and each costs exactly the line beside it:

| A row like this | The log line says | The row |
|---|---|---|
| `[{ "name": "a", "command": "true" }]` | `a declared profile is missing its 'id'; skipping the profile` | is skipped |
| `[{ "id": 7, "name": "a", "command": "true" }]` | `a declared profile has an 'id' that is not a string; skipping the profile` | is skipped |
| `[{ "id": "Web Prod", "name": "a", "command": "true" }]` | `profile 'Web Prod' has an id that would not register: names are lowercase slugs (letters, digits, hyphens) up to 64 characters; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": "a", "command": "true" }, { "id": "web-prod", "name": "b", "command": "true" }]` | `profile 'web-prod' declared twice; keeping the first` | the first stands |
| `[{ "id": "web-prod", "command": "true" }]` | `profile 'web-prod' has a blank 'name'; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": 5, "command": "true" }]` | `profile 'web-prod' has a 'name' that is not a string; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": "a" }]` | `profile 'web-prod' has a 'command' with no program to run; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": "a", "command": ["ssh", "web"] }]` | `profile 'web-prod' has a 'command' that is not a string; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": "a", "command": "true", "cwd": 5 }]` | `profile 'web-prod' has a 'cwd' that is not a string; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": "a", "command": "true", "env": [] }]` | `profile 'web-prod' has an 'env' that is not an object of strings; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": "a", "command": "true", "color-scheme": 5 }]` | `profile 'web-prod' has a 'color-scheme' that is not a string; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": "a", "command": "true", "font-size": "12" }]` | `profile 'web-prod' has a 'font-size' that is not a whole number from 0 to 65535; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": "a", "command": "true", "scrollback-lines": 1.5 }]` | `profile 'web-prod' has a 'scrollback-lines' that is not a whole number from 0 to 4294967295; skipping the profile` | is skipped |
| `[{ "id": "web-prod", "name": "a", "command": "true", "shell": "zsh" }]` | `ignoring unknown profile key 'shell'` | stands |

A row carrying several faults costs the first line only, in the order
of the table. An absent key, `null`, an empty `env`, and a blank `cwd`
all read as unset.

**The page checks everything else.** Whether the name is free, whether
the scheme is in your registry, whether the font size sits in its band,
and whether each env key is well-formed are judged by the profile
form's own planner when the Plugins page lists the offer - one
rulebook, the form's. A declaration the form would reject is listed
with the form's reason and no button. A `cwd` that is right on the
author's machine and wrong on yours passes both checks: it is on the
card before you add it.

Each offer's card stands in one of four states:

| The profile | The card shows |
|---|---|
| no profile of yours carries the name | **Add to profiles** |
| a profile of that name equals the declaration | **Added** |
| a profile of that name differs from the declaration | **Update**, with the hint `replaces your '<name>'` |
| the profile form would reject it | the form's reason, and no button |

**Adding is a snapshot.** **Add to profiles** copies the declared values
into your profiles through the same write the form's Save makes. From
then on the profile is yours: edit it, make it the default, remove the
plugin - it stays, and the plugin's later changes do not touch it.
Nothing records which declaration a profile came from beyond its name,
so a profile of that name you never added from this plugin reads as
**Added** or **Update** just the same: the page cannot tell the
plugin's change from your own edit to the same name. **Update**
replaces whatever profile carries the name, on the click only - rename
a profile you want to keep before accepting an update over it. An
update changes the declared fields alone.

A declared profile is an offer: the host lists it and runs nothing
until you add it; read the command - it runs as you.

### Activation

`activation` lists the extra events that load the script. Each
declared command implicitly derives `on_command:<id>` - pressing the
command loads the plugin first, then runs it (the first press pays the
load). Beyond that:

| Token | Load timing |
|---|---|
| *(none)* | lazy - nothing loads until a declared command's first press |
| `on_startup` | at host start, eagerly - today's behavior |
| `on_startup_finished` | at the first painted frame plus 50 ms - and if boot took longer than 50 ms to get there, at the first idle moment after (VS Code's measured rule) |

Unknown tokens log once and are ignored; a manifest resolving both
tokens takes the stronger (`on_startup`). Once a lazy plugin has
activated it stays active for the session - teardowns and reloads
recreate the interpreter with the current active set. A directory
without a manifest loads eagerly (the activation story predates it);
the log nudges toward declaring one.

### Permissions

`permissions[]` declares what a plugin asks to be told. It is a list of
slugs from a closed vocabulary; today one slug stands:

| Permission | What it grants |
|---|---|
| `clipboard-watch` | the [`clipboard-change`](#clipboard-change) event, once per text copy |

```json
{
  "name": "Clipboard echo",
  "permissions": ["clipboard-watch"],
  "activation": ["on_startup"]
}
```

A permission is a declaration the user sees, not a boundary. The
Settings' [Plugins page](settings.md#plugins-page) shows **Can
watch the clipboard** on the plugin's card, and a plugin that declares
only a permission still gets a card. It gates nothing a script can do:
the [trust model](#the-trust-model-stated-plainly) is the same with or
without one, and only the event is delivered by it.

**A watcher declares `on_startup`.** An event never activates a lazy
plugin - only a command press does - so a plugin that watches the
clipboard loads at host start, or its handler is not there to hear.

**The scan checks shape.** A wrong entry costs one log line and the
entry - never the plugin - in the `dropterm: plugins:` namespace,
after `<plugin-id>: `. Each of these is a whole `permissions` value,
and each costs exactly the line beside it:

| A `permissions` like this | The log line says | The permission |
|---|---|---|
| `["read-terminal"]` | `ignoring unknown permission 'read-terminal'` | is not granted |
| `[7]` | `ignoring a permission that is not a string` | is not granted |
| `["clipboard-watch", "clipboard-watch"]` | `permission 'clipboard-watch' declared twice; keeping the first` | the first stands |
| `["clipboard-watch", "read-terminal"]` | `ignoring unknown permission 'read-terminal'` | `clipboard-watch` stands |

A `permissions` that is not an array fails the manifest's parse, and
the plugin is skipped with one line, as any structural fault of a key
does. A manifest without the key declares no permission, at no line.

### Panels

`panels[]` declares the Panels a plugin groups its sections into - the
unit a user summons, one palette row each ([Panels](#panels)). A Panel
is a titled set of the plugin's panel views and output channels. Each
row has three keys:

```json
{
  "name": "Review kit",
  "panels": [
    { "id": "review", "title": "Review", "on_summon": "float" }
  ]
}
```

| Key | Required | Meaning |
|---|---|---|
| `id` | yes | the Panel's id, a slug - lowercase letters, digits, hyphens, up to 64 characters; its palette row binds under `panel/<id>` |
| `title` | yes | the text the floating window's header and the palette row show; blank is refused |
| `on_summon` | no | `float` pops the Panel out when its row is picked; `reveal` flashes its sections where they stand (the default; absent or `null` reads `reveal`) |

The id space is flat and shared: two plugins that declare one id
declare one Panel, and the lowest plugin id's title and `on_summon`
stand, at no line. A plugin may declare a Panel under its own id; a
view of its that names no Panel then joins that one. Declaring needs
no interpreter, so a Panel stands from the moment its plugin is
installed, and its palette row with it.

**The scan checks shape.** A wrong row costs one log line and the row
- never the plugin - in the `dropterm: plugins:` namespace, after
`<plugin-id>: `. Each of these is a whole `panels` value, and each
costs exactly the line beside it:

| A `panels` like this | The log line says | The row |
|---|---|---|
| `[{ "title": "Review" }]` | `a declared panel is missing its 'id'; skipping the panel` | is skipped |
| `[{ "id": 7, "title": "Review" }]` | `a declared panel has an 'id' that is not a string; skipping the panel` | is skipped |
| `[{ "id": "Web Prod", "title": "Review" }]` | `panel 'Web Prod' has an id that would not register: names are lowercase slugs (letters, digits, hyphens) up to 64 characters; skipping the panel` | is skipped |
| `[{ "id": "review" }]` | `panel 'review' is missing its 'title'; skipping the panel` | is skipped |
| `[{ "id": "review", "title": "" }]` | `panel 'review' has an empty 'title'; skipping the panel` | is skipped |
| `[{ "id": "review", "title": "Review", "on_summon": "hide" }]` | `panel 'review' has an 'on_summon' that is not 'reveal' or 'float'; skipping the panel` | is skipped |
| `["review", { "id": "inbox", "title": "Inbox" }]` | `a declared panel is not an object; skipping the panel` | the others stand |
| `[{ "id": "review", "title": "Review", "window": true }]` | `ignoring unknown panel key 'window'` | stands |
| `[{ "id": "review", "title": "Review" }, { "id": "review", "title": "Again" }]` | `panel 'review' declared twice; keeping the first` | the first stands |

An unknown key in a row is one line and ignored, so a later host may
add a field without breaking this one. A `panels` that is not an array
is one line - `ignoring the 'panels' key: it is not an array` - and the
plugin's other keys stand. A manifest without the key declares no
Panel, at no line.

## Settings in ctx

Every dispatch carries the dispatching plugin's current settings as a
Lua table on the ctx - command handlers, event handlers, segment
handlers, tab titles, panel views:

```lua
dropterm.command('paste-uptime', 'Paste system uptime', function(p)
  local prefix = p.settings.prefix       -- the declared row's name
  local fmt = p.settings['uptime-format']
  ...
end)
dropterm.on('x', function(payload, settings_ctx)
  print(settings_ctx.settings.prefix)
end)
```

Every declared row appears, filled with the stored value or the
row's default - never missing, an empty table for a plugin with no
rows. The event handler's payload stays exactly the documented shape;
the settings ride the second argument. Values persist across relaunch
in `plugins-settings.json` under the config dir - user config the
Plugins page writes (atomically), scripts never touch. Hand edits to
the file load at the next launch.

## The runtime

Inside a script, `require('dropterm')` yields the bus port:

```lua
local dropterm = require('dropterm')

dropterm.on('my-event', function(payload)
  print('saw my-event') -- a script's print lands in the dropterm log
end)

dropterm.emit('my-event', {}) -- reaches every registered handler
```

`on(event, handler)` registers; `emit(event, payload)` dispatches to
every handler registered for that event, in registration order, script
to script. Events nobody registered for dispatch to nobody, silently.
A handler that raises costs one log line and never stops its siblings.
One host event has an audience of its own: `clipboard-change` reaches
the plugins that declare the `clipboard-watch`
[permission](#permissions) alone.

Every observable step logs one line in the `dropterm: plugins:`
namespace - the host starting, each plugin activated or skipped with
its reason, each handler raise, each forwarded `print`.

### Terminal events

The terminal's own life reaches the bus. Seven event names deliver
from real sources - five from the engine's event stream, two from the
window's focus - each with a minimal payload:

| Event | Payload | Fires |
|---|---|---|
| `bell` | `{ tab }` | the terminal bell (`printf '\a'`) |
| `title` | `{ tab, title }` | an OSC 0/2 title report - change-gated: only when the title actually moves, so a shell re-reporting the same title on every prompt stays quiet |
| `title-reset` | `{ tab }` | the title cleared (an empty OSC 0/2 report) - only when one was set |
| `child-exit` | `{ tab, code }` | a command finished (the OSC 133;D report; `code` is its exit status) |
| `exit` | `{ tab }` | the tab's shell exited, as the pane tears down |
| `focus-gained` | `{ tab }` | the DropTerm window became keyboard-active - the active tab |
| `focus-lost` | `{ tab }` | it stopped being - the tab that lost |

`tab` is the pane's tab id as an opaque number: stable for the pane's
life and meaningful only to correlate events. Delivery is
fire-and-forget on the host thread. Terminal events flow only when the
`plugins/` dir stood at launch - a no-plugins session forwards
nothing, and its channel stays empty.

### Typed answers

Every slot's answer is one plain string, and a plain string stays
valid forever. The typed-answers contract adds one more shape: a
styled answer - an ordered list of flat spans, no nesting - which the
painters resolve through the style engine: each span's
classes, id, and inline declarations compete by the CSS cascade, the
glyph rides as an `icon` declaration:

```lua
dropterm.panel_view('net', { container = 'chips', title = 'Net' }, function()
  return { rows = {
    { chip = 'net', spans = {
      { text = ' 1.2 MB/s', class = 'net metric', id = 'rx',
        style = { ['font-weight'] = 'bold', color = 'accent', icon = '↓' } },
    } },
  } }
end)
```

The `icon` declaration's glyph is prepended like the chips band's
builtin sigils (`{icon} {text}` - the chips band's ⎇ ⊞ ◉ shapes, not an
icon font); a glyph works:

```lua
{ text = ' 1.2 MB/s', style = { color = 'green', icon = '↓' } }
```

The vocabulary is closed - every key it declares:

| Key | Where | Meaning |
|---|---|---|
| `kind` | the answer table | optional; when present it must be `'styled'` - anything else costs the answer its one log line |
| `spans` | the answer table | the ordered span list; required for a styled answer, 16 spans at most |
| `side` | the answer table | the side word - required for a text answer exactly as before; a styled answer may omit it and takes `left` |
| `text` | inside each span | the span's text - the part the chips band renders |
| `class` | inside each span | optional; space-separated class names, the rules' `.class` parts |
| `id` | inside each span | optional; the span's `#id` |
| `style` | inside each span | optional; the inline declarations table - one kebab-case property with one value, the engine's closed vocabulary (`color`, `background`, `font-weight`, `font-style`, `text-decoration`, `icon`) |
| `color` | (removed) | was a span key; one `dropterm:` line and ignored - `style = { color = ... }` or a rule now |
| `icon` | (removed) | was a span key; one `dropterm:` line and ignored - the `icon` declaration now |

The `style` table's words resolve against the chips band's palette:
`accent` (the scheme's BrightBlue), `attention` (the scheme's red),
`fg` (the pane's foreground), `bg` (the worn scheme's background),
and the ANSI words - `black`,
`red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, and
their `bright_black`, `bright_red`, `bright_green`,
`bright_yellow`, `bright_blue`, `bright_magenta`, `bright_cyan`,
`bright_white` forms. An unknown word costs one `dropterm:` log line
and renders unstyled (the span still paints its text, in the row's
own color); a `#rrggbb` literal paints directly. The chips band's
builtin looks are the host's own rules in the same layer
([styling a chip](bands.md#styling-a-chip)) - a plugin overriding
`color` there replaces one by ordinary cascade.
A plain-string answer renders exactly as it always did.

The evolution rule, stated plainly: the keyset grows additive-only -
a new key arrives as a release, an existing key never changes meaning.
Anything outside the vocabulary costs the answer exactly one log line
and the slot keeps its prior - never a raise into the terminal.

Interactive slots report back over the bus under one event name,
`slot-event`, with one payload shape - four keys, no others:
`surface`, `slot`, `element_id`, `kind`. The dialog surface, the
chips band's [progress chip](#progress), the panel views, and a chip
inside a tab row ([filling a tab](bands.md#filling-a-tab-droptermtab_rows))
produce them today. The shape is pinned by test on
both sides. On the tab surface `slot` is a number, the tab's id; on
every other it is a string. A dialog's answer can carry two more keys, `request_id`
and `value`, and only when it has them - [the input and pick
kinds](#input-and-pick-kinds) below; a panel field's two events carry
`value` too ([panel fields](#panel-fields)); every other event has
exactly the four.

## Dialogs

A script can open a modal dialog - the command palette's shape: a
full-surface scrim, a top-centered panel, the keyboard held while it
stands. One dialog at a time, one live seat: a second open replaces
the first, logged. An interpreter reload closes the standing dialog
on the next drain (its script died with its interpreter).

```lua
dropterm.dialog({
  title = 'Build finished',
  body  = { { text = 'release build done in 12.4s',
             style = { color = 'green' } } },
  buttons = {
    { id = 'restart', label = 'Restart', class = 'accent' },
    { id = 'dismiss', label = 'Dismiss' },
  },
})
dropterm.on('slot-event', function(p)
  if p.slot == 'dialog' and p.element_id == 'restart' then ... end
end)
```

The spec is closed - every key it declares:

| Key | Where | Meaning |
|---|---|---|
| `title` | the dialog table | the panel's title bar text |
| `body` | the dialog table | optional; the message, styled spans under the typed-answers rules |
| `buttons` | the dialog table | one to three, unique non-empty ids; a dialog with zero or four opens nothing |
| `id` | inside each button | the press event's `element_id`, and the button's `#id` for the cascade |
| `label` | inside each button | the visible label |
| `class` | inside each button | optional; the `accent` class marks the primary action - the host builtin rule on `dialog-button.accent` carries the look, and a plugin's own rule out-styling it replaces it by cascade |
| `accent` | (removed) | was a button flag; one `dropterm:` line and ignored - `class = 'accent'` now |

A wrong shape costs the call one `dropterm:` log line and opens
nothing. A button press emits `slot-event` with
`{ surface = 'dialog', slot = 'dialog', element_id = <the button's
id>, kind = 'press' }`; Escape, the scrim's press, and a focus escape
each emit `kind = 'dismiss'` with no element id. The dialog holds the
keyboard while it stands - Tab cycles the buttons, Enter presses the
focused one.

The trust model, stated as plainly as the plugins page's first: a
plugin dialog mimics app UI by design - read before binding. A
script's dialog can look exactly like DropTerm's own prompts, so read
what asks before you answer, the same way you read a shell rc before
you paste into it.

### Input and pick kinds

A dialog asks with buttons by default. Two more kinds ask for an
answer: `kind = 'input'` opens one text field, `kind = 'pick'` a
single-select list. No `kind` is the button dialog above, so every
script written before parses as it did. Each kind has its own closed
keyset: a key of another kind is an unknown key there, one
`dropterm:` line and nothing opens.

```lua
dropterm.dialog({
  kind = 'input',
  title = 'New branch',
  body = { { text = 'The branch will track origin/main.' } },
  placeholder = 'feature/…',
  request_id = 'new-branch',
})
dropterm.on('slot-event', function(p)
  if p.request_id == 'new-branch' and p.kind == 'input:submit' then
    print('creating branch ' .. p.value)
  end
end)
```

```lua
dropterm.dialog({
  kind = 'pick',
  title = 'Deploy where?',
  items = {
    { id = 'staging', label = 'Staging' },
    { id = 'prod', label = 'Production', class = 'danger' },
  },
  request_id = 'pick-target',
})
dropterm.on('slot-event', function(p)
  if p.kind == 'pick:select' and p.element_id == 'prod' then
    print('deploying to production')
  end
end)
```

The keys, per kind (`title`, `body`, and `request_id` are common to
all three):

| Key | Kind | Meaning |
|---|---|---|
| `kind` | input, pick | optional; `'input'` or `'pick'` - absent is the button dialog, and any other word costs one `dropterm:` line |
| `request_id` | all three | optional; a non-empty string of at most 64 characters, echoed in every event the dialog emits; absent from the payload when the script gave none |
| `placeholder` | input | optional; the field's hint text |
| `value` | input | optional; the text the field starts with |
| `items` | pick | one to fifty, in the order they list; zero or fifty-one opens nothing |
| `id` | inside each item | the select event's `element_id`, and the row's `#id` for the cascade; unique and non-empty |
| `label` | inside each item | the row's text |
| `class` | inside each item | optional; space-separated class names - the highlighted row also carries the `selected` class |
| `style` | inside each item | optional; the row's inline declarations table, under the typed-answers rules |

The input kind takes no `buttons`: Enter submits, and the host's own
OK and Cancel buttons serve the pointer. The field is single-line - a
pasted line break is dropped, and the rest of the paste joins. The pick
kind takes no `buttons` either: Up and Down move the highlight, Enter
or a click selects, and a list longer than the card scrolls with the
wheel (the highlight does not scroll it).

The answers arrive as `slot-event` under their own kind words, beside
the button dialog's `press` and `dismiss`:

| Word | Keys | Meaning |
|---|---|---|
| `input:submit` | the four, plus `value`, plus `request_id` when given | the user pressed Enter or OK; `value` is the field's text, whole |
| `input:dismiss` | the four, plus `request_id` when given | Escape, the scrim's press, Cancel, or a focus escape |
| `pick:select` | the four, plus `request_id` when given | the chosen row's id is the `element_id` |
| `pick:dismiss` | the four, plus `request_id` when given | Escape, the scrim's press, or a focus escape |

A pick addresses its choice through `element_id`; among these kinds
`value` rides `input:submit` only (a panel field's two words carry it
too - [panel fields](#panel-fields)). One live seat stands for the new
kinds too: a second open replaces the first - one `dropterm:` line,
and the replaced one emits nothing.

An input dialog can ask for anything, and what is typed there reaches
the script as plain text. That is the read-before-you-answer rule
above with more at stake: a plugin's dialog can look exactly like a
prompt you trust, and nothing marks it as the plugin's.

## Panel views

`dropterm.panel_view(view_id, config, handler)` docks a view into a
panel container - `panel_view` is the registration verb and the
`container` word names the target: `right-rail` or `left-rail`, the
two edge rails, each behind its own config gate; `tab-strip`, the tab
strip's band; or the id of a band a manifest
declares ([the panel containers' page](panel-containers.md) covers the
shell side, and [bands](bands.md) the bands). The host asks every
registered view in one batched interpreter trip: at each show of the
drop-down, at the standing cadence while it is shown (the
once-a-second interval, plus a script's status-refresh pull), and
whenever the set of registered views changes. The answer paints
as the view's titled section. One seat per view id: a replacement
takes it, logged. An interpreter reload clears the seats; the rail
keeps its last painted content across the gap (the stale-degrade
story, now for panels).

```lua
dropterm.panel_view('tasks', {
  container = 'right-rail',
  title = 'Tasks',
}, function(ctx)
  return { kind = 'panel', rows = {
    { text = 'ship the spec review' },
    { text = 'walk the dialog', class = 'task done',
      style = { color = 'green', icon = '◉' } },
  } }
end)
dropterm.on('slot-event', function(p)
  if p.slot == 'tasks' and p.element_id == '0' then ... end
end)
```

The answer's shapes are the typed-answers contract's, additive: a
flat answer (styled spans) paints as one row; the `rows`
shape paints one row per entry - either the spec example's span keys
directly on the row, or a `spans` array for many. Rows may carry an
optional numeric `id` key; presses carry it as the event's
`element_id`, the positional index (`0`, the first row) standing in
when it is absent.

A wrong shape costs the answer one `dropterm:` log line and the view
keeps its prior content - never a raise into the terminal. A `nil`
hides the view this round. The rail scrolls its own content; a long
view scrolls within it (no per-view scroll machinery in v1). The
rail is display + click only, except its text fields: the terminal
keeps the keyboard while the rail stands, and a field holds it while
it has focus ([panel fields](#panel-fields)). Which sections the rail
shows, and in what order, is the user's say: the `panel_rail_sections`
config key ([configuration](configuration.md#panel-rail)) lists them,
and a view the list leaves out stays registered and is still asked -
only not painted.

The `container` word decides the rail, and the user decides whether
that rail stands: `left_rail_enabled` stands the left rail, and
`left_rail_sections` lists its sections, the right pair's rules one
rail over ([configuration](configuration.md#the-left-rail)). One ask
covers the views of both rails, whichever gate is on, and an output
channel stays on the right. A left-rail view is the same view, painted
by the same painter, so its rows press and its fields take the keyboard
as a right-rail view's do:

```lua
dropterm.panel_view('notes', {
  container = 'left-rail',
  title = 'Notes',
}, function(ctx)
  return { kind = 'panel', rows = {
    { text = 'water the plant' },
    { text = 'call the bank', id = 8 },
  } }
end)
```

### Panel fields

A view's rows can hold text fields beside its text rows. A row table
with a `field` key is one: it paints as a single-line input in the
rail, in row order among the rows, and the text rows stay the buttons.
The example is a working filter - the field first, the rows that match
after it, and a handler that keeps each change and pulls a refresh so
the list narrows at once:

```lua
local items = { 'alpha', 'bravo', 'charlie' }
local query, set = '', 0
dropterm.panel_view('search', {
  container = 'right-rail',
  title = 'Search',
}, function()
  local rows = {
    { field = 'q', placeholder = 'Filter…', value = query, set = set },
  }
  for _, item in ipairs(items) do
    if item:sub(1, #query) == query then
      rows[#rows + 1] = { text = item }
    end
  end
  return { rows = rows }
end)
dropterm.on('slot-event', function(p)
  if p.slot == 'search' and p.kind == 'input:change' then
    query = p.value
    dropterm.emit('status-refresh')
  end
end)
```

A field row has its own closed keyset. A text row's keys are not a
field's, and the reverse: a key of the other kind is an unknown key,
and costs the answer its one `dropterm:` line while the view keeps its
prior content.

| Key | Meaning |
|---|---|
| `field` | the field's id - non-empty, unique inside its view; the event's `element_id` |
| `placeholder` | optional; the hint painted while the field is empty |
| `value` | optional; the text the script puts in the field - it travels with `set`, and one without the other costs the answer its line |
| `set` | optional; a non-negative whole number - `value` applies only when this changes |

A field takes a place in the positional press ids: with a field first,
the text rows after it number from `1`.

A field is no press target. Its events reach the owning plugin's
`slot-event` handlers alone, while a row's press stays on the bus for
every plugin:

| Word | Keys | Meaning |
|---|---|---|
| `input:change` | the four, plus `value` | the text changed; `value` is the field's text, whole |
| `input:submit` | the four, plus `value` | the user pressed Enter; `value` is the text, whole |

Neither carries `request_id`. A slow handler never sees a queue of
older changes: while one of a field's changes waits, a newer one
replaces it, and the handler sees the newest text once. A submit is
never held back, and always carries its own text.

The host keeps what the user typed. It asks the view every second and
each answer replaces the view's whole content, so the typed text would
be wiped each time if the script's answer decided it. A script sets or
clears the text with `value` and a changed `set`: an answer repeating
the same `set` never replaces the typed text, however its `value`
reads, and a set never comes back as an `input:change`. A field dies
with its view's content - a `nil` answer, or a view that leaves the
registry, drops the field and its text.

The keyboard: the terminal keeps it while the rail stands, except
while a field has focus. A click gives a field the keyboard; Enter
submits and the field keeps it; Escape, or a click on the terminal,
returns it to the terminal; Tab and Shift-Tab move among one view's
fields and never leave the rail. While a field has the keyboard the
terminal's own chords wait. A field whose view stops painting - the
rail switched off, or the section list hiding the view - hands the
keyboard back and keeps its text.

One style word restyles every field: `panel-input`
([styling](styling.md)), its `color` for the typed text (the hint
keeps the theme's color).

### Bands, chips, and tabs

A view seated in a band lays chips, and a plugin can declare its own
band, act on the tabs with `dropterm.tabs`, decorate them with
`dropterm.tab_chips`, and fill them with `dropterm.tab_rows` - [the
bands page](bands.md) covers the manifest key, the chip's keys and its
click, the ctx a band view receives, when it is asked, and [what a
filled tab shows](bands.md#filling-a-tab-droptermtab_rows).
`dropterm.status_segment` is retired: a chip
replaces it. `dropterm.tab_title` names a tab whenever a provider is
registered - [their own page](tab-titles.md) covers the provider
contract, the ask gating, and the stale ladder.

### Commands and send_text

`dropterm.command(name, description, handler)` puts a script's own
verbs on the keyboard - [their own page](script-commands.md) covers
the slug rules, fire-and-forget dispatch, and `dropterm.send_text`.
Declared commands (the manifest section above) advertise without
running; a runtime registration from the loaded script is what
dispatch runs. A manifest's [`menu` rows](#menu-rows) put a declared
command on the terminal's context menu too.

## Panels

A Panel is the unit a user summons: a titled group of a plugin's
sections, its panel views and its output channels, declared in the
manifest's `panels` list or assembled by the sections themselves.
Summoning shows that Panel alone, never a rail of other plugins'
sections.

**Membership.** A view joins a Panel by naming it, and so does a
channel:

```lua
dropterm.panel_view('tasks', {
  container = 'right-rail',
  title = 'Tasks',
  panel = 'review',
}, function(ctx)
  return { kind = 'panel', rows = { { text = 'ship the spec review' } } }
end)
local log = dropterm.output('review-log', { panel = 'review' })
log:line('review opened')
```

The view's `panel` key and the channel's `panel` option each take a
Panel's id, a slug; a bad value costs the call one `dropterm:` line -
the view takes no seat, the channel answers `nil`. A view or a channel
that names no Panel joins its own plugin's Panel, titled with the
plugin's display name: a plugin that declares nothing has one Panel all
the same. A Panel that sections name and no manifest declares stands
under its id as its title. Only a view in the right rail joins a Panel:
a view seated in a band or the tab strip is no member whatever its
`panel` key says, and the key costs one line saying so while the seat
stands. Two plugins that name one Panel id share one Panel, one
palette row, and one floating window.

A plugin that declares a Panel and has no member in it holds its row
from the moment it is installed. Summoning it wakes the plugin if it
is lazy, and the Panel shows once its sections are in.

**The rows.** Every standing Panel has one row in the
[command palette](command-palette.md) under **Plugin panels**, titled
with the Panel's title and listed by Panel id, unbound until the user
binds `panel/<id>` to a chord ([keybindings](keybindings.md)); the
Keybindings editor lists the rows under the same title.

**Summoning.** Picking the row, or pressing its chord, summons the
Panel alone, and picking it again is the other way round:

- `reveal` (the default): the members that stand in the rail flash
  where they are for about a second and a half. When the rail cannot
  show them - it is off, the user's `panel_rail_sections` list hides
  every member, or no member has content - the Panel floats instead,
  and nothing is written to the config.
- `float`: the Panel pops out of the rail into a window of its own
  inside the drop-down.

Both moves are always the user's, whatever the plugin declared: a
pop-out icon stands on any of the Panel's rail sections while the
pointer is over it, and a dock button on the floating window's header.
A floating Panel's row docks it back.

**The floating window.** A floated Panel is a titled window inside the
drop-down: dragged by its header, resized from its right and bottom
edges (never under 240 by 160 px), raised by a click, opened a step
down and left of the one before it, and never dismissed by a click
elsewhere. Its dock button returns the sections to the rail where they
stood. A floating Panel shows every member, whatever the section list
hides, keeps its place across the drop-down's hide and show, and stays
while a reload refreshes its content in place; a deleted plugin's
sections leave it. The terminal keeps the keyboard while a Panel
floats; only a text field inside takes it, under [panel
fields](#panel-fields)' rule. Each Panel's size and place are
remembered in `panels.ron` under the state directory, beside the
bands' arrangement ([the panel containers](panel-containers.md));
every Panel starts docked at launch.

**A plugin's own calls.** A plugin can put a Panel in front of the
user from its own code - a finished build, a selected item, a command
- wherever a handler runs: a command, an event, or a panel view's ask.

```lua
local dropterm = require('dropterm')

-- A command that shows the plugin's panel where the plugin first wants it.
dropterm.command('show-build', 'Show the build panel', function()
  dropterm.panels.float('dev', { x = 40, y = 48, width = 560, height = 320 })
end)
```

`panels` is the table's name on the port, and it has three calls:

| Call | On a docked Panel | On a floating Panel |
|---|---|---|
| `open` | performs the Panel's declared act: a `reveal` flashes its members where they stand, or floats the Panel where the rail cannot show them; a `float` pops it out | comes to the front, and stays floating |
| `float` | pops it out, whatever the declared act | comes to the front |
| `dock` | nothing | returns it to the rail, as the dock button does |

Each answers `true` or `false`: `true` when a Panel of that id stands
and the call was queued, `false` when none stands, at one `dropterm:`
line naming the call and the id. The id is a slug, the rule every
script id follows; an id that is not a string or not a slug costs one
line too. A call names any standing Panel, whoever declares it: the
Panel ids are one flat space, as the palette rows are. The row's chord
is a toggle, docking a floating Panel back into the rail; a call named
`open` never docks, so a handler can make it again and again. There is
no `close` call, because closing a Panel is docking it. A declared
Panel whose plugin is still asleep wakes on `open` and on `float`, as
its palette row does, and shows once its sections are in.

Every call works from every handler, a `slot-event` handler and a
panel view's included, where `send_text` has no tab to write to and
drops. Nothing is gated and nothing is asked: the calls are the
plugin's own, and the user's drag, resize, dock button, and palette
row keep their say. All three end in the moves the user's own controls
make, so the Panel lands exactly where they would put it.

`open` and `float` take a second argument, `bounds`: a suggestion for
where the Panel first opens, as a table of four pixel numbers - `x`,
`y`, `width`, and `height`, the example's shape. It is a first-open
default. It applies while `panels.ron` holds nothing for the Panel,
and is written there once, so the place lasts across restarts; from
then on the user's drag and resize win, and a later suggestion changes
neither the window nor the file. The bounds are clamped like any
geometry: never under 240 by 160 px, never off the drop-down. A
`bounds` that is not a table answers `false` at one line. A table that
is missing a field or holds something other than a number costs one
line, and the Panel still opens, where the cascade puts it. A
suggestion rides the opening alone: on a floating Panel the call only
brings it to the front, and a `reveal` that flashes writes nothing.

## Output channels

`dropterm.output(name)` gives a plugin its own visible log: one titled
section in the right rail, the right rail alone (a channel never
stands on the left, whatever `left_rail_enabled` says), below the
panel views unless the
`panel_rail_sections` config key orders the rail otherwise - `output`
is the factory verb, the rail's `panel_rail_enabled` container the
target. A
script's lines in the shared `dropterm:` log interleave with every
other plugin's; a channel is the plugin's own.

```lua
local build = dropterm.output('build')
build:line('compile started')
build:line('compile done in 12.4s')
build:clear()
```

| Method | Does |
|---|---|
| `line` | `handle:line(text)` appends one row: a string verbatim, a number as `tostring` renders it; anything else costs one `dropterm:` line and writes nothing |
| `clear` | `handle:clear()` empties the channel; its section stands |

The name is a slug - lowercase letters, digits, hyphens, up to 64
characters, the rule every script id follows. A bad name costs one
`dropterm:` line and returns `nil`.

A channel is scoped to its plugin: its identity is the pair (plugin,
name), so two plugins may both open `build` and each keeps its own
lines. The section's title is the name alone - two same-named channels
are two sections that style alike. Calling `dropterm.output` again
with the same name, from anywhere in the plugin, returns a handle to
the same channel.

A channel opened inside a handler belongs to the plugin that
registered the handler - even when another plugin's handler called it:

```lua
dropterm.command('build', 'Run the build', function()
  local log = dropterm.output('build')
  log:line('compile started')
end)
```

The caps: a channel keeps its newest 200 lines (the oldest leave
first), and a line its first 4,096 bytes (a longer line is cut on a
character boundary, one `dropterm:` line). Lines are plain wrapping
text, one `output-line` row each inside an `output-channel` section -
the [style engine's](styling.md#the-addressable-tree) names for them.

The rail's gate stands: `panel_rail_enabled` (default off) decides
whether the sections show, and a script never flips the key. Channels
fill host-side either way; the first channel to open while the rail is
off costs one `dropterm:` line saying so, once a session.

The content lives in the host, never in the interpreter: a hot reload
or a hard-cap teardown keeps every line. The script itself starts
over - its load-time lines append to what is already there, so a
script that wants a clean log calls `clear()` as it loads. Nothing
survives a restart - a channel is a view, not storage. Removing a
plugin's directory drops its channels.

A channel shows whatever a plugin writes, under a title the plugin
chooses. That is the full-trust model again, with nothing at stake
beyond the rail's space.

## State

`dropterm.state` is a plugin's own key-value store, kept by the host: a
script remembers something across dispatches, across reloads, and
across restarts without writing a file itself.

```lua
local dropterm = require('dropterm')
local runs = dropterm.state.get('runs') or 0
dropterm.state.set('runs', runs + 1)
dropterm.state.set('last-run', { at = os.time(), ok = true })
```

`state` is the store's name on the port, and it has two calls:

| Call | Does |
|---|---|
| `get` | `state.get(key)` returns the plugin's stored value for `key`, or `nil` when it never set one |
| `set` | `state.set(key, value)` stores `value` under `key`, replacing what stood |

`state.set(key, nil)` deletes the key, and so does a `set` with no
value; deleting a key that was never set costs nothing. A key is a
string - anything else costs one `dropterm:` line and reads or writes
nothing.

State is each plugin's own. A call inside a handler belongs to the
plugin that registered the handler, even when another plugin's handler
called it - the rule [output channels](#output-channels) follow. Two
plugins may both keep `runs`, and each counts its own.

A table `get` hands back is the plugin's own copy: changing it changes
nothing in the store. Change it, then `set` it back.

### What a value may be

A stored value is JSON, so the shapes are closed. These store:

| Lua value | Stored as | Reads back as |
|---|---|---|
| `true`, `false` | a JSON boolean | `true`, `false` |
| an integer (`7`, `os.time()`) | a JSON integer | an integer |
| a finite number (`2.5`, `3.0`) | a JSON number | a number - `3.0` reads back as `3.0`, not `3` |
| a UTF-8 string | a JSON string | the same string |
| `{}` | `{}` | an empty table |
| `{1, 2, 'x'}` | `[1, 2, "x"]` | an array |
| `{ a = 1, b = 'x' }` | `{"a": 1, "b": "x"}` | a table with string keys |
| tables nested in either shape | nested JSON | the same shape |

and these cost one `dropterm:` line each and store nothing:

| Lua value | The line says |
|---|---|
| a function, a coroutine | a value of type function (or thread) cannot be stored |
| a table mixing an array and keyed parts, as `{1, x = 2}` | a table must be an array (keys exactly 1..n) or an object (string keys only) |
| integer keys off `1..n`, as `{[0] = 'z'}` | the same |
| a key that is not a string, as `{[true] = 1}` | the same |
| `0/0`, `1/0`, `-1/0` | a number must be finite |
| a string that is not UTF-8 text | a string must be UTF-8 text |
| a table that contains itself | a table that contains itself cannot be stored |
| a value nested past 125 tables | a value may nest at most 125 tables deep |

Every refusal names the plugin and the key, and the handler runs on
past it.

### The caps

| Cap | Limit |
|---|---|
| keys per plugin | 256 |
| one key | 128 bytes |
| one value | 64 KiB of JSON |

Past a cap the `set` costs one `dropterm:` line and writes nothing. At
the key-count cap an overwrite passes; only a new key refuses.

### The file, and when a write lands

State lives in `plugins-state.json` under the config dir, beside
`plugins/` and `plugins-settings.json`:

```json
{
  "uptime-helpers": {
    "last-run": {
      "at": 1735000000,
      "ok": true
    },
    "runs": 4
  }
}
```

The host loads it once at startup and never watches it, so a hand edit
loads at the next launch. Only the host writes it, atomically (a
sibling temp file, then a rename).

A `set` lands in the host's memory at once and on disk when the
dispatch that made it ends - one write per dispatch, however many `set`
calls it made. The write comes before the host waits for its next
command, before it rebuilds the interpreter after a runaway script, and
when it shuts down, so a value survives a hot reload, a hard-cap
teardown, and a restart.

Two limits follow. A process killed mid-dispatch loses that dispatch's
writes, and only those. A script blocked inside a C call never ends its
dispatch, so its writes never land - the full-trust limit [the timeout
section](#timeouts-and-reloads) states.

Removing a plugin's directory leaves its block in the file: nothing
deletes stored data because a directory went missing. Delete the block
by hand to reclaim it. A plugin that deletes its own last key takes its
block with it.

### Settings and state

| | Settings | State |
|---|---|---|
| Who declares it | the manifest's `settings` rows | nothing - any key, any time |
| Who writes it | you, on the Plugins page | the plugin, through `state.set` |
| Who reads it | the plugin, on every dispatch's ctx | the plugin, through `state.get` |
| Its shape | typed rows with defaults | JSON under string keys |
| Its file | `plugins-settings.json` | `plugins-state.json` |

Settings are config the user owns; state is memory the plugin owns.

### Nothing here protects a secret

The file is plain JSON, readable by anything that runs as you. Do not
keep a token, a password, or a key in state - a plugin can already read
and write your files, and this is one of them.

## Progress

A plugin running a long job across dispatches can show it in the
[chips band](bands.md) and offer a way to stop it. `dropterm.progress`
is one seat: while an item is open, the chip leads the chips band -
`◐ Deploying 30%` with a total, `◐ Deploying …` without one.

```lua
local dropterm = require('dropterm')
dropterm.progress.open('deploy', { title = 'Deploying', total = 10, cancellable = true })
dropterm.progress.advance('deploy', 3)
dropterm.progress.finish('deploy')
dropterm.on('slot-event', function(p)
  if p.kind == 'cancel' and p.element_id == 'deploy' then
    -- the user clicked the chip: stop the work, then finish it
    dropterm.progress.finish('deploy')
  end
end)
```

The example shows each call's shape in turn. A real handler opens the
item once, advances it from each dispatch as the job moves, and
finishes it when the job ends, on its own or because the user clicked.

`progress` has three calls, and the id addresses the item across them:

| Call | Does |
|---|---|
| `open` | `progress.open(id, opts)` stands one item; the chip appears |
| `advance` | `progress.advance(id, by)` moves it forward. `by` is a positive whole number, 1 when left out, and the item stops at its total |
| `finish` | `progress.finish(id)` removes the item; the chip leaves |

The options are a closed set:

| Option | Holds |
|---|---|
| `title` | a string; the id when absent |
| `total` | a positive whole number; absent means the work cannot be measured, and the chip shows `…` |
| `cancellable` | `true` or `false`; `false` when absent |

The id is a slug - lowercase letters, digits, hyphens, up to 64
characters, the rule every script id follows. Anything else in a call
- an unknown option, an empty `title` or one that is not a string, a
zero or fractional `total`, a `by` that is not a positive whole
number - costs one `dropterm:` line and changes nothing; the handler
runs on.

One item is live at a time. An `open` naming the id already standing
costs one line and changes nothing. An `open` naming another id
replaces the standing item, at the cost of one line naming both. An
`advance` or `finish` naming an id nothing stands for costs one line.
Advancing an item with no total is quiet: no line, no change.

Reaching the total does not finish the item. The chip reads `100%`
until the script calls `finish`, because wrap-up work is still work.

**The cancel is an intent.** Clicking a cancellable chip emits
`slot-event` with `{ surface = 'band', slot = 'progress',
element_id = <the item's id>, kind = 'cancel' }` - exactly the four
keys. The chip stays where it is: the script decides what stopping
means, and calls `finish` once the work has stopped. A chip that is not
cancellable copies its text on click, like every other segment.

The chip never outlives its interpreter. A hot reload or a hard-cap
teardown clears it, at the cost of one `dropterm:` line naming the
item, and the reloaded script starts with an empty seat. Each call is
its own dispatch: the host holds the item between them, so nothing has
to keep running.

No key hides the chip: `Ctrl+Shift+B` hides and shows the whole
chips band, and the plugin's item stands meanwhile, so showing it
again shows whatever still stands.

## Clipboard

A plugin can read the clipboard's text and put text on it: a command
that reformats what you copied, or a selection you want to keep.
`dropterm.clipboard` has two plain calls, and each answers at once.

```lua
local dropterm = require('dropterm')

dropterm.command('upper-case', 'Upper-case what the clipboard holds', function()
  local text = dropterm.clipboard.read()  -- the text, or nil when the clipboard holds none
  if text then
    dropterm.clipboard.write(text:upper())  -- true, or false
  end
end)

-- the primary selection, either way
local selection = dropterm.clipboard.read({ primary = true })
dropterm.clipboard.write('chosen', { primary = true })
```

The command's handler reads the clipboard and puts its upper-cased text
back. The last two lines run when the script loads, so in a real plugin
they belong inside a handler.

`clipboard` is the table's name on the port, and it has two calls:

| Call | Does |
|---|---|
| `read` | `clipboard.read(opts)` returns the clipboard's text as a string, or `nil` when it holds none |
| `write` | `clipboard.write(text, opts)` puts `text` on the clipboard and returns `true`, or `false` when it did not land |

The options are one key:

| Option | Holds |
|---|---|
| `primary` | `true` or `false`; `false` when absent. `true` addresses the primary selection instead of the clipboard |

Text only, as UTF-8: an image is neither read nor written. An empty
clipboard, or one holding only an image, reads `nil` and costs no line,
because an empty clipboard is a state, not a failure. An empty string is
text - `write('')` returns `true`, and an empty offer reads back as
`''`, where `nil` means no text was offered.

One cap bounds both calls: 1 MiB, 1,048,576 bytes. A `write` over it is
refused before anything reaches the compositor and answers `false`. A
`read` stops one byte past it, so a larger offer never waits for the
rest, and answers `nil`. At exactly the cap both pass.

A wrong argument, a refused call, and a failed one each cost one
`dropterm:` line and answer `nil` or `false`. The handler runs on past
the call, and nothing raises into the terminal. No line carries
clipboard text: a line names a size or a reason.

| The call | The line says |
|---|---|
| `write()`, `write(nil)` | clipboard write rejected: the text is of type nil, not string |
| `write(7)` | clipboard write rejected: the text is of type integer, not string |
| `write('\xff')` | clipboard write rejected: the text is not UTF-8 text |
| `write('x', 'regular')` | clipboard write rejected: the options are a string, not a table |
| `write('x', { [1] = 'y' })` | clipboard write rejected: an option key is of type integer, not string |
| `write('x', { regular = true })` | clipboard write rejected: unknown option 'regular' (primary) |
| `write('x', { primary = 'yes' })` | clipboard write rejected: primary is of type string, not boolean |
| a `write` of 1,048,577 bytes | clipboard write refused: 1048577 bytes is over the 1048576-byte clipboard cap |
| `write('x', { primary = true })` where the compositor has no primary selection | clipboard write failed: The compositor does not support primary selection |
| `read('regular')` | clipboard read rejected: the options are a string, not a table |
| `read({ primary = 1 })` | clipboard read rejected: primary is of type integer, not boolean |
| `read()` where the compositor has no data-control | clipboard read failed: A required Wayland protocol (ext-data-control, or wlr-data-control version 1) is not supported by the compositor |
| a `read` past the cap | clipboard read refused: the offer is over the 1048576-byte clipboard cap |
| a `read` whose bytes are not UTF-8 | clipboard read failed: the offer is not UTF-8 text |

Three words sort the lines: `rejected` for an argument, `refused` for
the cap, `failed` for the compositor.

**A `write` is an ordinary copy.** A clipboard manager and other apps
see the text, as with any copy.

**Both calls run on the host thread, and every other plugin waits
behind them.** A `read` waits on the app that holds the clipboard: one
that never answers parks every plugin until it does, and [the timeout
machinery](#timeouts-and-reloads) cannot cut the call short. Keep the
calls in a command handler or an event handler. A segment or view
handler shares one 100 ms round trip with every other plugin's, and
one slow round drops them all.

**Where the compositor offers no data-control protocol, both calls
answer empty**: `nil` and `false`, at one line each, and nothing else
changes. The terminal's own paste still works there.

## Clipboard change

A plugin can ask to be told each time the clipboard's text changes - a
history, a reformatter that reacts to every copy, a note of what you
copied. It declares the `clipboard-watch` [permission](#permissions)
and registers for the event:

```lua
local dropterm = require('dropterm')

dropterm.on('clipboard-change', function(p)
  print('copied', #p.text) -- { text }: what the clipboard holds now
end)
```

The payload has one key. `p.text` is what `clipboard.read()` would
return: the clipboard's new text as a string, trailing newline
included, at most 1 MiB. The settings ctx rides the second argument as
on every event. The handler has no ctx tab, so a `send_text` inside it
drops with its standing line: an event nobody typed cannot type into a
pane.

**Text copies only.** An image, a change to the primary selection, a
cleared clipboard, and an empty copy fire nothing and cost no line.
Which types count as text is the clipboard's own choice, the same one
`clipboard.read()` makes.

**One event per change.** A copy DropTerm makes itself counts, and so
does a plugin's `clipboard.write`. Nothing is deduplicated, and each
change is its own dispatch, in order.

**Only a plugin that declares the permission hears it.** A plugin
without `clipboard-watch` gets no event and no line. A lazy plugin
that declares it hears nothing until its script has loaded, which is
why a watcher declares `on_startup`. The text that stood before the
watch began is never an event: a plugin that wants it calls
`clipboard.read()`.

**The cap binds.** An offer past 1 MiB, or one whose bytes are not
UTF-8, fires nothing and costs one line. The handler runs on the host
thread as every handler does, under the [timeout
machinery](#timeouts-and-reloads).

**Where the compositor offers no data-control protocol, one line and
no events.** Nothing else changes, and the terminal's own paste still
works there.

One thread of DropTerm's own watches the clipboard, and it stands only
while a plugin that declares the permission is in the scan. Every line
it and the event can cost is one of these, in the `dropterm: plugins:`
namespace, and none carries clipboard text:

| The moment | The line says |
|---|---|
| the watch starts | clipboard watch armed |
| the last permitted plugin goes | clipboard watch stopped |
| the watch could not start | clipboard watch unavailable: <the compositor's words> |
| the transport fails, or the watch's thread panics | clipboard watch failed: <the words> (a panic: `its thread panicked`) |
| the watch's thread cannot start | clipboard watch failed: its thread could not start: <the words> |
| an offer past the cap | clipboard change refused: the offer is over the 1048576-byte clipboard cap |
| bytes that are not UTF-8, or a transfer that fails | clipboard change failed: <the reason> (`the offer is not UTF-8 text`) |
| a handler raises | a handler for 'clipboard-change' raised: <the error> |
| `send_text` in the handler | send_text dropped: no ctx tab on this dispatch |

Three cautions:

- **A handler that writes back what it read loops.** Each `write`
  fires the event again.
- **A plugin with the permission hears every text copy made in any
  application** while it stands, a password manager's copy included.
  That is what the permission declares and what the card says.
- **A clipboard manager that takes ownership of each copy can make two
  events of one copy.** An applet that cares compares the text.

## Timeouts and reloads

Every unit of Lua work runs under a soft bound (100 ms) and a hard cap
(1 s), enforced by an instruction-counting debug hook. Past the soft
bound a dispatch is marked stale - one log line - and its result will
be discarded when result-carrying surfaces arrive. Past the hard cap
the whole interpreter is torn down and recreated: every registration
is lost by design and the scripts reload with the current active set
on the next work item. That reload is the runaway-script escape hatch;
a script that hangs itself on every load costs one interpreter cycle
per wake and never takes the terminal down with it.

The bounds cover Lua running on the host's main thread. A script
blocked inside a C call (say `io.read` on a pipe with no writer) or
spinning inside a coroutine it created executes no hook-checked
instructions and cannot be interrupted - full trust means exactly
that; close the app if you write one.

Editing anything in `plugins/` hot-reloads: the interpreter is
recreated whole (the only sound reload unit - a re-run file cannot
un-register its old handlers), all manifests and scripts rescanned at
once, and the advertising rows re-merge. Deleting a plugin's manifest
drops its declared rows on the next reload; deleting the directory
drops its registrations. Removing the directory itself leaves the host
idle and quiet.
