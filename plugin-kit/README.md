# The DropTerm plugin kit

The one path to point an authoring agent at. Everything below runs
offline: no display server, no running DropTerm, no bus.

## What is in the kit

| Path | What it is |
|---|---|
| `README.md` | this file: the loop, the bar, what green does not cover |
| `plugin.schema.json` | the manifest's JSON Schema: the shape every legal `plugin.json` follows |
| `dropterm.lua` | the LuaCATS stub: every name the runtime installs, annotated for editor diagnostics before any run |
| `examples/README.md` | the index: "I want a chip" to the example that shows it |
| `examples/` | the gallery: one concept per dir, each README walking its files |
| `examples/corpus.md` | the whole gallery in one file, generated from the dirs |
| `coverage.md` | every name in the plugin contract, mapped to the example that demonstrates it, or the reason none does |
| `skills/dropterm-plugin-authoring/SKILL.md` | the same loop as a skill an agent harness loads on its own |

## The loop

1. **Route.** Open the [index](examples/README.md) and find the row
   for what you want. If no row fits, read
   [corpus.md](examples/corpus.md) once for the whole gallery, then
   the surface's row in [coverage.md](coverage.md): a waived surface
   has no example, and its docs section is the teacher.

2. **Write.** Copy the example and edit it. The manifest
   (`plugin.json`) declares; the script (`plugin.lua`) runs. Take
   every manifest key from [plugin.schema.json](plugin.schema.json)
   and every runtime name from [dropterm.lua](dropterm.lua): the
   vocabulary is closed, and a name outside it costs a warning and a
   dropped row in the manifest, or a call that raises when it runs.
   Done when the manifest matches the schema and every
   `dropterm.` name in the script is one the stub lists. Every
   example's `plugin.json` opens with `$schema`, so a copied manifest
   carries its editor diagnostics; for the script, add the
   stub's folder to `workspace.library` in a `.luarc.json` at your
   workspace root (`{ "workspace.library": ["<the kit's dir>"] }`),
   as this repo's root `.luarc.json` already does.

3. **Validate to the bar.** The referee is

   ```sh
   dropterm plugin validate <your-plugin-dir>
   ```

   a scan of the manifest plus a byte-compile of the script; it never
   runs the plugin. `<your-plugin-dir>` may be one plugin dir or a
   plugins root; with no argument it is the config dir's `plugins/`,
   what a running instance loads. The bar is the summary line: exit
   `0` with `0 warning(s)`. Its four classes say what to do:

   - **exit `0` and `0 warning(s)`** - every dir scanned as a plugin,
     every script byte-compiled, nothing dropped. This is green.
   - **`[fault]`** (exit `1`) - a plugin skipped, or a script that
     does not compile. The line is the fix.
   - **`[warning]`** - something you wrote was dropped or will raise:
     an unknown key, a mistyped row, a name the runtime does not
     install, a command declared but never registered. Each line
     names what; fix each at its cause - a warning leaves the
     exit code at `0`.
   - **`[advisory]`** - an advisory vocabulary word was used. Legal,
     nothing dropped; the count is information.

   Repeat until every warning is fixed. No artifact here claims
   one-shot generation.

4. **Hand off.** Give the user one install command and what they will
   see:

   ```sh
   dropterm plugin install /absolute/path/to/your-plugin-dir
   ```

   The path is absolute: the command runs in the user's shell,
   wherever that sits, and install resolves the path against the
   directory it runs from - a checkout-relative path lands only from
   the checkout's root. The install runs the same checks you just
   ran - a plugin that does
   not byte-compile installs nothing - states what it is about to
   run, and asks once: plugins run with full user access, as the
   user, unsandboxed, with `io` and `os`; it is the user's to run.
   (`--yes` skips the ask; `--link` installs a symlink, and your
   edits show on DropTerm's next plugins reload.) What to expect after
   it: a command ships unbound (the user binds it under
   Settings → Keybindings → Script commands, or picks it from the
   palette); a side-panel view paints once the right side panel is
   shown; a profile is an offer the user adds on Settings → Plugins.
   Hot reload picks the dir up in place, edits to the installed copy
   reload too, and removing the dir removes the plugin; the
   `dropterm: plugins:` log lines narrate every load.

No harness? The same loop runs over plain chat: the plugins page's
[Authoring with a chat model](../docs/docs/plugins.md#authoring-with-a-chat-model)
carries a sample prompt to paste into any chat model - DeepSeek Chat
included - with the user running the validator and carrying its
output back.

## What green does not cover

The referee reads the files. It cannot see the runtime, where a
plugin at the bar can still do nothing, or lose work. Each of these
cost a green plugin its behavior once:

- **A listener nothing wakes.** An event never loads a lazy plugin:
  a script that only listens declares `"activation": ["on_startup"]`
  or it never runs ([Activation](../docs/docs/plugins.md#activation)).
- **`send_text` dropped.** It writes nowhere inside a `slot-event`
  handler, in a handler whose ctx carries no tab, or in a panel-view
  ask; answer from state, progress, output or the panels calls
  instead ([Commands and send_text](../docs/docs/plugins.md#commands-and-send_text)).
- **The rail hidden.** The right side panel is off by default
  (`panel_rail_enabled`), so a rail view or an output channel paints
  only once the user turns it on
  ([Panel views](../docs/docs/plugins.md#panel-views)).
- **Commands unbound.** A declared command reaches a chord or the
  palette only once the user binds or picks it
  ([Binding and dispatch](../docs/docs/script-commands.md#bind-a-chord)).
- **Profiles are offers.** Nothing runs until the user adds one on
  Settings → Plugins, and adding is a snapshot the plugin never
  touches again ([Profiles](../docs/docs/plugins.md#profiles)).
- **Events that need a launch.** Terminal events flow only if
  `plugins/` stood when DropTerm started: a first plugin copied into
  a fresh install hears none until the next launch
  ([Terminal events](../docs/docs/plugins.md#terminal-events)).
- **Hot reload rebuilds the interpreter.** A reload clears a progress
  chip, closes a dialog and empties the seats; state on disk and
  output lines stay
  ([Timeouts and reloads](../docs/docs/plugins.md#timeouts-and-reloads)).
- **The 1 s cap.** Every dispatch has a hard cap of one second; past
  it the interpreter is torn down and every registration is lost.
  Keep handlers quick and do long work outside them
  ([Timeouts and reloads](../docs/docs/plugins.md#timeouts-and-reloads)).

## Where each answer lives

- **What a name means** - `dropterm plugin docs` prints the whole
  vocabulary reference, every name marked pinned or advisory;
  [coverage.md](coverage.md) maps each name to the example that
  demonstrates it.
- **The runtime, the manifest, the trust model** -
  [docs/plugins.md](../docs/docs/plugins.md). Read the trust section
  before anything is installed: a plugin is your own config executing
  as you, unsandboxed.
- **The verbs' reference** - [docs/cli.md](../docs/docs/cli.md):
  `dropterm plugin validate`, `dropterm plugin docs`, and the rest.

## Bounds, stated plainly

- Nothing in this kit executes a plugin: validation is a scan plus a
  byte-compile of the shipped Lua 5.4. The first execution belongs to
  DropTerm, after the user installs.
- Green is the referee's verdict on the files: the manifest scans,
  the script compiles, and nothing the scan read was dropped. The
  list above is what it cannot see.
- A surface waived in [coverage.md](coverage.md) has no example, and
  none is promised.
- Suggestions are not a plugin surface: the ghost text and the
  completions menu stay built in, and completions for a user's own
  commands go in `completions.toml` beside the config
  ([the completions data file](../docs/docs/configuration.md#the-completions-data-file)).
