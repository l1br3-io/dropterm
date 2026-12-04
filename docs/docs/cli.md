---
title: CLI reference
sidebar_label: CLI reference
hide_title: true
description: "Every verb and flag, with full semantics — including the offline `plugin validate` and `plugin docs` verbs."
---
# CLI reference

One binary, one running instance: every action below rides DropTerm's single-instance D-Bus seam ([the D-Bus contract](dbus.md)) - a second launch tells the first instance what to do and exits. The plugin verbs at the bottom are the exception: they work offline, against the filesystem alone.

```sh
dropterm [toggle]              # default: toggle the overlay
dropterm show | hide           # dedicated show/hide keys
dropterm new-tab [--cwd DIR] [--cmd COMMAND] [--profile NAME]
dropterm close-tab [--tab-index N]
dropterm rename-tab TITLE [--tab-index N]
dropterm duplicate-tab [--tab-index N]
dropterm switch-profile-tab --profile NAME [--tab-index N]
dropterm select-tab N          # strict: no wrap, no 9 = last
dropterm --is-visible          # query only, never shows the overlay
dropterm plugin validate [DIR] # offline plugin check (see below)
dropterm plugin docs           # the plugin vocabulary reference
```

## new-tab

Script new tabs with `dropterm new-tab [--cwd DIR] [--cmd COMMAND] [--profile NAME]`:

```sh
dropterm new-tab                 # a shell in the active tab's cwd
dropterm new-tab --cwd ~/src     # a shell in an explicit directory
dropterm new-tab --cmd htop      # a tab running htop
dropterm new-tab --profile web-prod  # a tab running a configured profile
```

A `new-tab` sent while the app runs opens the tab in the running instance and shows the overlay; sent while it is not running, the app starts with that tab. `--cmd` runs the command *instead of* the shell (cosmic-term `-e` semantics): whitespace-split with no quoting support, the tab closes when the command exits, and the tab is *not* part of the saved session - the session never resumes a program. `--profile NAME` runs that configured profile's command line in its `cwd` instead of the shell, identically remote and at first launch; it cannot be combined with `--cmd`, an explicit `--cwd` wins over the profile's own `cwd`, and - unlike `--cmd` - the tab is part of the saved session. A name the config doesn't carry logs a `warn` and opens a plain shell tab: the request is fire-and-forget, so no error can be reported back. `--cwd` beats inheritance; a nonexistent directory is ignored with a warning and the tab opens in the fallback directory. Where the tab lands follows `new_tab_after_current` (default `true`: directly after the active tab; `false`: at the end of the tab list).

Profiles themselves - the RON list, `default_profile`, and their launch paths - are documented in [Configuration](configuration.md).

## Tab verbs

The tab verbs script tab management over the same seam. All indices are 1-based (`0` is rejected at the CLI edge; out-of-range targets warn and no-op):

```sh
dropterm close-tab                       # close the active tab
dropterm close-tab --tab-index 2         # close the second tab
dropterm rename-tab "work"               # pin a title on the active tab
dropterm rename-tab ""                   # clear the override; shell titles resume
dropterm rename-tab "logs" --tab-index 3
dropterm duplicate-tab                   # fresh shell in the active tab's cwd
dropterm switch-profile-tab --profile web-prod  # respawn the active tab under the profile
dropterm select-tab 2                    # activate the second tab, strictly
```

`close-tab` and `rename-tab` are quiet state edits for scripts - they never show the overlay. `duplicate-tab`, `switch-profile-tab`, and `select-tab` are tab-facing: like `new-tab`, they show the overlay, and a request arriving mid-slide-out reverses it instead of finishing the hide. A rename pins a title that no shell OSC title change can overwrite; the empty string is the documented reset (shell titles resume), and a pending inline rename on that tab is discarded when the remote title lands. `duplicate-tab` opens a *fresh shell* in the target tab's cwd - the running command is never copied - lands after the active tab (always, whatever `new_tab_after_current` says), and becomes active; the target's rename pin carries over (duplicating a tab renamed "work" opens the duplicate already named "work"), while an unrenamed tab's title resolves from its own shell; with an unresolvable target it degrades to the active tab's cwd and pin. The `Ctrl+Shift+D` keybind and the context menu's "Duplicate Tab" row are the same verb on the active tab; the per-tab context menu's row (right-click a tab button) is the same verb on the clicked tab. `switch-profile-tab --profile NAME` respawns the target tab *in place* under the profile: its terminal is replaced by a fresh one running the profile's command in its `cwd` - the running command and scrollback are lost, the same cost as closing and reopening the tab - while the tab keeps its slot in the row, its activation state, and a pinned rename; from then on the tab saves to the session as a profile tab, and a restart restores it as that profile. The spawn `cwd` composes like a profile launch's: the profile's own live `cwd`, else the tab's current working directory. An unrenamed tab's default title renumbers after the switch (`Terminal N` follows the fresh terminal); a renamed tab keeps its rename. An unknown `--profile` name or out-of-range `--tab-index` warns and changes nothing - unlike `duplicate-tab` there is no sensible fallback, so it never degrades to a spawn. The context menu's Switch Profile folder (present exactly when ≥1 profile is configured) is the same verb on the active tab, and the per-tab context menu's Switch Profile section the same verb on the clicked tab. `select-tab N` is strict: no wrap, no `9 = last`. Sent while the app is not running, all five verbs start the app plain - only `new-tab` carries startup meaning.

## Querying visibility

Scripts can also *ask* instead of act: `dropterm --is-visible` prints `true`/`false` and exits with a matching code (0 visible, 1 hidden or not running), without summoning the terminal. It cannot be combined with the action subcommands:

```sh
dropterm --is-visible && echo "the terminal is up"
if dropterm --is-visible; then ...; fi   # exit code branch
```

On Windows in a release build, `dropterm.exe` is a GUI program: cmd.exe does not wait for it, so a script there writes `start /wait dropterm.exe --is-visible`; PowerShell waits when it captures the output.

The running instance serves the answer over D-Bus (a read-only `Visible` property on the bus name it already owns), so the query is cheap and works from any process.

## Plugin verbs

Two verbs author plugins against, and they never touch the display server or the bus: no running instance is needed, no overlay is shown, and they work in any session - including a headless one, which is where an authoring agent usually lives. [Plugins](plugins.md) is the contract itself; the verbs check work against it.

### plugin validate

`dropterm plugin validate [DIR]` checks plugin dirs the way the terminal loads them: the manifest scan (the same scan the host runs at load, whose log lines print verbatim), a byte-compile of every `plugin.lua` with the shipped Lua 5.4 (compile only - nothing a plugin declares is executed by the verb), and the vocabulary lint (advisory names are noted, never fail).

`DIR` is either a plugins root (many plugin dirs - the `examples/` shape) or a single plugin dir (one that carries `plugin.json` or `plugin.lua` itself), detected by content. Without `DIR` the config dir's `plugins/` is checked - what the running instance loads. A dir that does not exist checks as the empty first run: green, zero plugins.

Findings come in three classes:

| Class | What it names | Effect |
|---|---|---|
| **fault** | a plugin skipped (a manifest that does not parse, an id that would not register), or a script that does not compile | any fault exits 1 |
| **warning** | something the plugin wrote was dropped: an unknown key, a wrong-typed row the scan skips; each line names what was dropped | exit stays 0 |
| **advisory** | an advisory vocabulary word was used - the word is legal and nothing was dropped | the note is information |

The script-side lints read `plugin.lua` itself, once it byte-compiles. Comments and string literals are dropped first, so a name inside either is never read as code, and names are read in the `dropterm.` spelling and behind every alias the script binds with `local NAME = require('dropterm')`.

| Lint | What it catches |
|---|---|
| **unknown name** | the script names `dropterm.X`, and `X` is neither a module the runtime installs nor, under its module, a call it carries, so the call raises the first time it runs |
| **command cross-check** | a command `plugin.json` declares that the script never registers with `dropterm.command('id', ...)` dispatches to nobody; a command the script registers that the manifest never declares can be neither bound nor shown - each side warns once by its id |
| **listener nothing can wake** | the script registers a `dropterm.on` listener while the manifest declares neither `on_startup` nor `on_startup_finished` nor any command - nothing loads the script; a lazy plugin with a command loads on its first press, so its listener is left alone |

These lints read literal spellings. A name built at run time is invisible to them, a registration whose name is built at run time hides the declared side of the cross-check, and a field the plugin itself adds to the `dropterm` table reads as unknown.

The bar is exit 0 with `0 warning(s)`: every dir scans as a plugin, every script byte-compiles, and nothing was dropped. Warnings and advisory notes both leave the exit code at 0, so the exit code alone is the pass/fail line and the warning count says whether anything was lost.

```sh
$ dropterm plugin validate ~/.config/io.github.l1br3_io.dropterm/plugins
dropterm: plugins: [fault] broken: plugin.json: invalid type: integer `42`, expected a sequence at line 1 column 16
dropterm: plugins: [fault] halves: plugin.lua does not compile: syntax error: [string "halves"]:1: <name> or '...' expected near 'end'
dropterm: plugins: checked 1 plugin(s) over /home/you/.config/io.github.l1br3_io.dropterm/plugins: 2 fault(s), 0 warning(s), 0 advisory note(s)
$ echo $?
1
```

Iterate against it: edit the manifest or script, run `plugin validate`, and read the summary line - the findings are the fix list, and the bar is exit 0 with `0 warning(s)`.

### plugin docs

`dropterm plugin docs` prints the contract's closed vocabulary - every manifest key, setting kind, event name, and runtime call, each marked pinned (mechanically enforced) or advisory (noted, never fails). It is rendered from the same table the scan, the lint, and the kit's schema and stub pin to, so the names cannot drift between docs and behavior.

```sh
$ dropterm plugin docs
dropterm plugin vocabulary - the contract's closed names
docs/plugins.md is the contract; advisory names are noted, never fail

manifest keys (10):
  name - pinned - display only - the dir name stays the plugin's id; also a profile key
  commands - pinned
  ...
```

That is the whole surface: the verbs ride [the D-Bus contract](dbus.md), the plugin verbs serve [Plugins](plugins.md), and the profile fields behind `--profile` live in [Configuration](configuration.md).

