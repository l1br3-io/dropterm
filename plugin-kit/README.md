# The DropTerm plugin kit

Authoring a DropTerm plugin with an agent starts here: this file is
the one path to point the agent at. Everything below runs offline —
no display server, no running DropTerm, no bus.

## What is in the kit

| Path | What it is |
|---|---|
| `README.md` | this file: the loop and the map |
| `plugin.schema.json` | the manifest's JSON Schema: the shape every legal `plugin.json` follows |
| `dropterm.lua` | the LuaCATS stub: every name the runtime port installs, annotated for LSP diagnostics before any run |
| `examples/` | the gallery: one concept per dir, each README walking its files — what you should see, file by file |
| `examples/corpus.md` | the whole gallery in one file: every README and every file's text, generated from the dirs, never hand-edited |
| `coverage.md` | every closed name in the plugin contract, each covered by an example or explicitly waived |

## The loop

1. **Start from an example.** Copy the smallest whole example that
   shows the surface you want (the [index](examples/README.md) scans
   by "I want a chip", "I want a menu row", …). For a full read
   before writing anything, read [corpus.md](examples/corpus.md) once:
   it is the gallery in one shot.

2. **Edit.** The manifest (`plugin.json`) declares; the script
   (`plugin.lua`) runs. Check manifest keys against
   [plugin.schema.json](plugin.schema.json) and runtime names against
   [dropterm.lua](dropterm.lua): the vocabulary is closed, and an
   invented key or name buys only a warning and a dropped row.

3. **Validate** — offline; a scan plus a byte-compile; the plugin is
   never executed:

   ```sh
   dropterm plugin validate <your-plugin-dir>
   ```

   - **exit `0`** — every dir scanned as a plugin, every script
     byte-compiled. Green means *it will load and run*.
   - **exit `1`** — at least one fault: a plugin skipped (a manifest
     that does not parse, an id that would not register) or a script
     that does not compile. The findings are the fix list.
   - **warnings never change the exit code** — unknown keys,
     wrong-typed rows the scan drops, advisory vocabulary usage. Read
     them: each says what got dropped.
   - `<your-plugin-dir>` may be one plugin dir or a plugins root (many
     dirs); with no argument the verb checks the config dir's
     `plugins/` — what a running instance actually loads.

4. **Repeat until exit `0`.** That is the bar: iterate to green. No
   artifact here claims one-shot generation, and none should.

5. **Install.** Copy the dir into the plugins dir:
   `~/.config/io.github.l1br3_io.dropterm/plugins/` (the dev build
   reads its own; the setup wizard's plugins page prints which). Hot
   reload picks it up in place — edits to the installed copy reload
   too — and removing the dir removes the plugin. The
   `dropterm: plugins:` log namespace narrates every load.

## Where each answer lives

- **What a name means** — `dropterm plugin docs` prints the whole
  vocabulary reference, every name marked pinned or advisory;
  [coverage.md](coverage.md) maps each name to the example that
  demonstrates it.
- **The runtime, the manifest, the trust model** —
  [../docs/docs/plugins.md](../docs/docs/plugins.md). Read the trust section
  before installing anything: a plugin is your own config executing
  as you, unsandboxed.
- **The verbs' reference** — [../docs/docs/cli.md](../docs/docs/cli.md):
  `dropterm plugin validate`, `dropterm plugin docs`, and the rest.

## Bounds, stated plainly

- Nothing in this kit executes a plugin: validation is a scan plus a
  byte-compile of the shipped Lua 5.4. The only thing that ever runs
  a plugin's Lua is DropTerm itself, after install, as you.
- A surface [waived](coverage.md) in the coverage map has no example,
  and none is promised; the gap list there is the honest map of what
  the gallery does not teach.
- An agent session reaching a working plugin is not a verified,
  shipped claim: the loop above is the contract, the kit's files are
  the ground truth, and `dropterm plugin validate` is the referee.
