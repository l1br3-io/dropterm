---
title: Plugins
sidebar_label: Plugins
hide_title: true
description: "The plugin contract: your own Lua 5.4 scripts under `plugins/`, what a plugin can do, the trust model stated plainly, and the reference pages' one-sentence map."
redirect_from:
  - /plugins/
---
# Plugins

A DropTerm plugin is a directory under the config dir's `plugins/`,
carrying one Lua script and one optional manifest. An installed
build's dir is `~/.config/io.github.l1br3_io.dropterm/plugins/` on
Linux and `%APPDATA%\io.github.l1br3_io.dropterm\plugins\` on Windows.
A `dev-identity` build shares no files with it:
`~/.config/io.github.l1br3_io.dropterm.Dev/plugins/` on Linux, or
`%APPDATA%\io.github.l1br3_io.dropterm.Dev\plugins\` on Windows. Both
share one layout:

```
plugins/
  uptime-helpers/
    plugin.lua        # the script - what runs
    plugin.json       # the manifest - what the host advertises without running anything
```

The setup wizard's plugins page names it ([settings](settings.md)).

The directory's name is the plugin's id: a lowercase slug - letters,
digits, hyphens, up to 64 characters. It is the persistent key
everywhere the plugin is named: log lines, settings grouping, and the
id a command binds under. A manifest `"name"` changes the display
name only, never the id.

The layout is the format: a loose `.lua` file dropped directly in
`plugins/` is skipped with one log line - plugins are directories - and
a non-slug directory (say `Uptime` or `my_plugin`) is skipped the same
way. Deeper nesting is ignored. A directory with a script but no
manifest still loads as scripts always did: it
advertises nothing, and the log names the manifest it could have
declared.

:::info
You don't have to write the two files yourself: describe the plugin you
want to an AI assistant, and use the kit as described in
[Authoring with the kit](plugin-authoring.md).
:::

## A plugin's life

From folder to running script:

```mermaid
---
title: A plugin's life in DropTerm
---
flowchart TD
    A(["You drop a directory into plugins/"]) --> B{"Directory name is a lowercase slug?<br/>letters, digits, hyphens, up to 64 characters"}
    B -- "no: Uptime, my_plugin" --> Skip["Skipped with one log line.<br/>A loose .lua file and deeper nesting are skipped the same way"]
    B -- "yes" --> C["The scan reads the script and,<br/>if present, plugin.json"]
    C -- "no manifest" --> NoManifest["Loads anyway, as scripts always did:<br/>it advertises nothing, and the log names<br/>the manifest it could have declared"]
    C -- "manifest present" --> D["The host advertises what it declares:<br/>commands, settings rows, panels, bands,<br/>profiles, permissions"]
    D --> E{"How does the script load?"}
    E -- "activation: on_startup" --> Startup["Loaded at startup"]
    E -- "activation: on_startup_finished" --> Finished["Loaded once startup completes"]
    E -- "no activation, and the script<br/>only registers commands" --> FirstUse["Loaded on the command's first use"]
    E -- "registers a listener (dropterm.on)<br/>with no activation declared" --> Trap["Nothing ever loads it.<br/>Declare on_startup"]
    Startup --> Loop["Dispatch: your handler runs<br/>under a one-second cap"]
    Finished --> Loop
    FirstUse --> Loop
    Loop --> Edit{"You edit anything under plugins/?"}
    Edit -- "yes" --> Reload["Hot reload: the interpreter rebuilds.<br/>A standing dialog and a progress chip clear;<br/>state and output lines stay"]
    Reload --> Loop
    Edit -- "no" --> Loop
    Loop -.-> Trust["A plugin runs as you, unsandboxed,<br/>with the full Lua standard library -<br/>treat it like a shell rc file"]
```

## What a plugin can do

The table is the contract's whole surface, one row each: what you get,
an example to copy from the
[gallery](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/README.md),
and the reference that pins it. Each example is a working plugin:
copy its folder into `plugins/` and it runs, or let
[`plugin install`](cli.md#plugin-install) do the copying, checking the
plugin first and saying what it will run. Rows marked
*manifest-only* need no script; drawn portraits of the first examples
live in the [gallery](plugin-gallery.md) on this site.

| Capability | What you get | Copy this example | Reference |
|---|---|---|---|
| Commands and chords | a verb on the keyboard and in the palette; `send_text` types into the pane | [paste-uptime](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/paste-uptime/README.md) | [commands and send_text](plugin-panels.md#commands-and-send_text) |
| Context-menu rows | the plugin's commands beside the selection | [selection-tools](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/selection-tools/README.md) | [menu rows](#menu-rows) |
| Tab menu rows | the plugin's commands on a tab's own menu, under one `Plugins` entry; a pick acts on the clicked tab | none yet | [tab menu rows](#tab-menu-rows) |
| Button dialogs | a modal the user answers | [pomodoro](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/pomodoro/README.md) | [dialogs](#dialogs) |
| Input and pick dialogs | a text field or a one-of list | [deploy-where](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/deploy-where/README.md) | [input and pick kinds](#input-and-pick-kinds) |
| Chips in the chips band | a live chip the user can click | [remote-chip](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/remote-chip/README.md) | [the band view's ctx](bands.md#the-band-views-ctx) |
| Side-panel views | rows of live content in the rail | [clipboard-history](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/clipboard-history/README.md) | [panel views](plugin-panels.md#panel-views) |
| Panel fields | a text input in the rail | [tasks-panel](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tasks-panel/README.md) | [panel fields](plugin-panels.md#panel-fields) |
| Panels | a titled group the user summons, floats, docks | [deploy-panel](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/deploy-panel/README.md) | [panels](#panels) |
| Progress | a chip with a percentage and a cancel | [deploy-progress](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/deploy-progress/README.md) | [progress](plugin-output.md#progress) |
| Output channels | the plugin's own visible log | [build-log](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/build-log/README.md) | [output channels](plugin-output.md#output-channels) |
| Shell profiles *(manifest-only)* | offered profiles on the Plugins page; nothing runs until you add one | [ssh-profiles](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/ssh-profiles/README.md) | [profiles](#profiles) |
| Settings rows | typed rows on the Plugins page, values on every dispatch | [toggle-greet](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/toggle-greet/README.md) | [settings rows](#settings-rows) |
| Tab titles and chips | naming and decorating tabs | [tab-titles-by-dir](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-titles-by-dir/README.md) | [script tab titles](tab-titles.md) |
| Filling a tab | a tab's rows, wrap choice, and class in place of its title | [tab-rows](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-rows/README.md) | [filling a tab](bands.md#filling-a-tab-droptermtab_rows) |
| Acting on tabs | open, select, close, rename, move, pin | [tab-tools](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-tools/README.md) | [acting on tabs](bands.md#acting-on-tabs-droptermtabs) |
| Terminal events | bell, title, child-exit, exit, focus | [bell-notify](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/bell-notify/README.md) | [terminal events](#terminal-events) |
| State | memory that survives restarts | [pomodoro](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/pomodoro/README.md) | [state](plugin-state.md#state) |
| Clipboard | read and write the clipboard and the primary selection | [clipboard-history](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/clipboard-history/README.md) | [clipboard](plugin-state.md#clipboard) |
| Clipboard change | told on every text copy, by permission | [clipboard-history](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/clipboard-history/README.md) | [clipboard change](plugin-state.md#clipboard-change) |
| Link hooks | first say on a link opening: claim it, or refuse it with a verdict | [link-guard](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/link-guard/README.md) | [link events](plugin-runtime.md#link-events) |
| Watching hovered links | the address under the pointer, by permission | none yet | [link events](plugin-runtime.md#link-events) |
| Background jobs | a command that runs off the plugin thread, its result back as a bus event | [job-spawn](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/job-spawn/README.md) | [background jobs](plugin-runtime.md#background-jobs) |
| Styles | restyle what the host and plugins paint - the manifest alone can | [accent-styles](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/accent-styles/README.md) | [the two sources](styling.md#the-two-sources) |
| A band of your own | a docked strip at an edge | [bottom-band](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/bottom-band/README.md) | [declaring a band](bands.md#declaring-a-band) |

Two facts cut across every row: edits under `plugins/` hot-reload in
place ([timeouts and reloads](plugin-runtime.md#timeouts-and-reloads)), and none of
this is a sandbox ([the trust model](#the-trust-model-stated-plainly)).

One surface is absent on purpose: suggestions. The ghost text and the
completions menu stay built in, and completions for your own commands
go in `completions.toml` beside the config
([the completions data file](configuration.md#the-completions-data-file)).

A profile scopes the per-tab rows: its `plugins` list names the
plugins whose tab-facing output reaches that profile's tabs: tab titles
and chips, terminal events, script commands, context-menu rows, and
tab-menu rows
([profiles](configuration.md#profiles)). With the list unset, the
profile runs every plugin. The list is read at every dispatch, so an edit holds from the
next one, with no respawn. Whatever the list says, the app-wide
surfaces stay shared: panels, rail sections, bands, styles, dialogs,
output channels, and plugin settings. The keybind editor lists every
command; a chord bound to a command the active tab's profile leaves
out does nothing.

## Authoring a plugin with the kit

Writing one from scratch - or handing it to an agent - starts at the plugin kit: the loop, the offline verbs, and the validator's bar are on [Authoring with the kit](plugin-authoring.md).

### Authoring with a chat model

A chat-only model writes the same two files with you as its hands; the prompt carrying the whole contract is on
[Authoring with a chat model](plugin-authoring.md#authoring-with-a-chat-model).

## The trust model, stated plainly

A plugin is your own config executing as you, with the complete Lua
5.4 standard library - `io`, `os`, everything. There is no sandbox and
none is claimed: it can read and write your files, spawn processes,
and block. Treat a plugin like a shell rc file. The timeout machinery
is an escape hatch for runaway scripts, not a security boundary.

The same plainness applies to manifests and dialogs: a plugin can
advertise commands and dialogs that look exactly like DropTerm's own -
read what asks before you answer.

## The manifest

`plugin.json` declares what the host can say about the plugin without running its script: [The manifest](plugin-manifest.md).

### Menu rows

The plugin's declared commands on the terminal's context menu, above "Settings…": [Menu rows](plugin-manifest.md#menu-rows).

### Tab menu rows

The plugin's declared commands on a tab's own right-click menu, under one `Plugins` entry: [Tab menu rows](plugin-manifest.md#tab-menu-rows).

### Settings rows

Typed rows on Settings' Plugins page, their values on every dispatch: [Settings rows](plugin-manifest.md#settings-rows).

### Profiles

Shell profiles the plugin offers - listed on the Plugins page, and nothing runs until you add one: [Profiles](plugin-manifest.md#profiles).

### Activation

The events that load the script, from lazy to `on_startup`: [Activation](plugin-manifest.md#activation).

### Permissions

What a plugin asks to be told - the clipboard, and the links you
hover: [Permissions](plugin-manifest.md#permissions).

### Panels

The Panel a plugin groups its sections into, one palette row each: [Panels](plugin-manifest.md#panels).

## Settings in ctx

Every dispatch carries the plugin's current settings as a Lua table on the ctx: [Settings in ctx](plugin-runtime.md#settings-in-ctx).

## The runtime

Inside a script, `require('dropterm')` yields the bus port: `on`, `emit`, and the log namespace: [The runtime](plugin-runtime.md#the-runtime).

### Terminal events

The terminal's own life reaches the bus in ten events, bell to focus: [Terminal events](plugin-runtime.md#terminal-events).

### Typed answers

Every slot's answer is one plain string; the typed-answers contract
adds styled spans, additive-only:
[Typed answers](plugin-runtime.md#typed-answers).

### Timeouts and reloads

Every unit of Lua work runs under a soft bound and a hard cap, and editing `plugins/` hot-reloads: [Timeouts and reloads](plugin-runtime.md#timeouts-and-reloads).

## Dialogs

A script can open a modal dialog - the command palette's shape, one live seat: [Dialogs](plugin-dialogs.md).

### Input and pick kinds

The two kinds that ask for an answer, a text field or a single-select list: [Input and pick kinds](plugin-dialogs.md#input-and-pick-kinds).

## Panel views

Rows of live content docked into the side rails, updated on every refresh: [Panel views](plugin-panels.md).

### Panel fields

A text input in the rail, its value back on the plugin's bus with every change: [Panel fields](plugin-panels.md#panel-fields).

### Commands and send_text

The plugin verbs' calling conventions - what a handler's dispatch carries, and where `send_text` lands: [Commands and send_text](plugin-panels.md#commands-and-send_text).

## Output channels

The plugin's own visible log, below the views: [Output channels](plugin-output.md).

## Progress

A chip with a percentage and a cancel, for the plugin's own jobs: [Progress](plugin-output.md#progress).

## State

A plugin's own key-value store, surviving reloads and restarts: [State](plugin-state.md).

## Clipboard change

Told on every text copy, to the plugins that declare the permission: [Clipboard change](plugin-state.md#clipboard-change).
