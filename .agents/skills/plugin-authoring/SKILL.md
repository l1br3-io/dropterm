---
name: plugin-authoring
description: >
  Routes an authoring agent to DropTerm's plugin kit: the loop, the
  artifacts, and the referee. Use when asked to write, fix, extend, or
  validate a DropTerm plugin, when a `plugin.json` or `plugin.lua` of
  DropTerm's is in play, or when someone says "plugin kit", "plugin
  validate", or "author a DropTerm plugin".
---

# Plugin authoring (DropTerm)

A router, not a brain: this skill carries no authoring knowledge of
its own. Everything the work needs is already shipped as artifacts.
Paths are repo-root-relative.

## The route

1. **Read `plugin-kit/README.md` first.** It is the single entry
   point: the kit's map and the whole loop — start from an example,
   edit against the schema and the stub, validate until exit `0`,
   install by copying, watch the `dropterm: plugins:` log.
2. **Run the loop as the README states it.** The referee is
   `dropterm plugin validate <dir>`: offline, compile-only, its exit
   code the pass/fail line — `0` green, `1` any fault, warnings never
   move it. Iterate to green; that is the bar. Nothing here claims
   one-shot generation, and none should.
3. **Few-shot material:** `plugin-kit/examples/` — one concept per
   dir, each README walking its files. `plugin-kit/examples/corpus.md`
   is the whole gallery in one file; read it once before writing
   anything novel. `plugin-kit/coverage.md` says which surfaces have
   an example and which are explicitly waived — never invent an
   example for a waived surface.

## When to use

- Writing a new DropTerm plugin or a new surface for one.
- Fixing a plugin that fails `dropterm plugin validate`, or that
  loads but misbehaves (read its README's claims against its code).
- Checking a manifest or a script's names against the contract.

## Do not

- **Never execute a plugin to validate it.** The verb byte-compiles;
   running a plugin's Lua is DropTerm's job, after install, as the
   user. Compiling is checking; executing is not.
- **Never invent manifest keys or module names.** The vocabulary is
   closed (`plugin-kit/dropterm.lua` is the runtime's full surface,
   `plugin-kit/plugin.schema.json` the manifest's shape); an invented
   name buys only a warning and a dropped row.
- **Never promise or stage a live agent walk** ("an agent session
   reaches a working plugin"). It is an owner-run candidate, not part
   of this work; the offline loop is the whole contract.
