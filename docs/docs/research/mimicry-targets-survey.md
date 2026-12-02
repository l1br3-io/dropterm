# Which apps should DropTerm mimic for AI-friendly plugin authoring (and AI-driven runtime control), and what specifically should it take from each?

**Question:** Which apps should DropTerm mimic for AI-friendly plugin authoring
(and, where relevant, AI-driven runtime control), and what specifically should
it take from each — given the schema → validate → examples → machine-docs →
skill ladder the three 2026-11/12 records already prescribed?

**Date:** 2026-12-02

**TL;DR:** Nothing in this ten-app survey overturns the ladder — every newly
surveyed host that authors well converges on exactly its rungs — but three
apps expose rungs the ladder does not name: **Albert ships its typed API
contract into the user's plugin directory** (`albert.pyi`, written at runtime
as "inline documentation and coding assistance in your IDE"), **Ghostty makes
the binary itself the single-source generator of machine docs**
(`ghostty +show-config --default --docs`, plus HTML/Markdown/man copies
shipped offline), and **Neovim gives every plugin a host-aggregated
self-report surface** (a `lua/{plugin}/health.lua` file `:checkhealth`
discovers). Verdict (proposal): keep the ladder as the spine, add a typed
`dropterm.lua` stub file (Albert + Neovim's LuaCATS corroboration), a
`dropterm plugin docs` verb printing the vocabulary from the same source the
docs build from (Ghostty), and a per-plugin doctor that aggregates manifest
health with the log sink the 2026-12-01 record named (Neovim); add Raycast's
`$schema` key in every manifest and an API-version key on the Ulauncher
`versions.json` / Zed `schema_version` pattern when the schema lands; steal
kitty's action-scoped `remote_control_password` grants + consent prompt as
the design for the gated runtime-exposure seam; and reject — on
rc-file-trust grounds — the store-review and anti-AI-generation regimes
(GNOME, Obsidian), the foreign runtimes (TypeScript/bundling, WASM,
Electron, Python subprocesses), the no-manifest convention (Neovim's, which
DropTerm's closed manifest strictly beats for agents), and Wave/Ghostty's
plugin absence itself.

## Findings

### 1. Delta scan: what the three prior records already cover, and what this survey adds

- **Deep coverage (skipped here per the two-sources rule):** VS Code
  (generator `yo code`, F5 loop, `vsce`, the manifest reference, plus the two
  REA records on typed slots and lifecycle;
  [plugin-authoring-and-creator-ux](plugin-authoring-and-creator-ux.md)
  findings 1–2), Claude Code (`plugin init`/`validate --strict`,
  `plugin-creator`/`skill-creator` skills; findings 10, 13), Warp (workflow
  YAML + AutoFill form, `llms.txt` + the `GET /retrieve/?q=` docs API; same
  record finding 12 and [ai-plugin-authoring](ai-plugin-authoring.md)
  finding 4). These records' facts were not re-fetched this session.
- **Shallow coverage (deepened here):** kitty (one file, no scaffold —
  now: remote control, scoped passwords, `kitten @`), Neovim (lua-guide only —
  now: the dedicated `lua-plugin` help page, health checks, luarocks),
  Obsidian (sample repo + hot-reload only — now: manifest reference, typings,
  SchemaStore absence, the review/AI phenomenon), Raycast/Zed/WezTerm
  (mimic-specific deltas pulled: finding 11).
- **Uncovered (surveyed fresh):** Alfred, Ulauncher, Albert, Wave Terminal,
  Ghostty, GNOME Shell extensions (findings 5–10).

### 2. Obsidian: closed manifest, machine-generated typings, no schema anywhere — and the largest documented AI-authoring phenomenon, which fails at review, not at authoring

- **Artifact** ([obsidian-api
  README](https://github.com/obsidianmd/obsidian-api), fetched 2026-12-02):
  a plugin is `manifest.json` + `main.js`. The manifest field list is closed:
  `id`, `name`, `author`, `version`, `minAppVersion`, `description`,
  `isDesktopOnly`, optional `authorUrl`/`fundingUrl`. `main.js` "must export a
  default class which extends `Plugin`", imports the API via
  `require('obsidian')`, and "must bundle all external dependencies into this
  file, using Rollup, Webpack, or another javascript bundler."
- **The typings are the API contract** (same README +
  [obsidian.d.ts](https://raw.githubusercontent.com/obsidianmd/obsidian-api/master/obsidian.d.ts),
  fetched 2026-12-02): 307,371 bytes / 11,570 lines, headmarked "This file is
  automatically generated. Please do not modify" — the host ships a
  machine-generated type surface every plugin compiles against.
- **No SchemaStore entry** — [json.schemastore.org/obsidian-manifest.json](https://json.schemastore.org/obsidian-manifest.json)
  and the `obsidian-plugin-manifest` / `obsidian` variants all returned 404
  (fetched 2026-12-02); the community-draft issue
  [obsidianmd/obsidian-developer-docs#196](https://github.com/obsidianmd/obsidian-developer-docs/issues/196)
  (theme-manifest schema drafts) remains the only schema work. The
  creator-UX record flagged the same gap 2026-11-26; it is now re-verified.
- **Review-gated distribution**
  ([Submit your plugin](https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/master/en/Plugins/Releasing/Submit%20your%20plugin.md),
  fetched 2026-12-02): release → PR to the community directory → human
  review; prerequisites README/LICENSE/manifest; policies + submission
  requirements referenced. The
  [plugin guidelines](https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/master/en/Plugins/Releasing/Plugin%20guidelines.md)
  page lists "common review comments": avoid the global `app` object, "avoid
  unnecessary logging", organize folders, and "rename placeholder class
  names — the sample plugin contains placeholder names for common classes…
  Rename these to reflect the name of your plugin" (the template's own names
  are known review noise).
- **The AI phenomenon** (official forum threads, quoted from search-result
  previews 2026-12-02): a plugin reviewer in
  ["Why does it take so long to review plugins?"](https://forum.obsidian.md/t/recurrent-why-does-it-take-so-long-to-review-plugins-whats-the-usual-time-it-takes-to-review-a-new-plugin-how-long-does-it-take-to-review-a-plugin/107899)
  reports "1,600+ new plugin submissions (60+ pages), and maybe more than
  two-thirds are AI-generated"; a
  ["Security Issue: Vibe-coded plugins sent for approval"](https://forum.obsidian.md/t/security-issue-vibe-coded-plugins-sent-for-approval-into-community-plugins/102624)
  thread exists; and
  ["I used AI to add features to community plugins"](https://forum.obsidian.md/t/i-used-ai-to-add-features-to-community-plugins-should-i-contribute-the-ai-generated-code-to-the-repos/98109)
  shows an author with "no coding background" shipping working AI-written
  features. Reading: AI agents author Obsidian plugins *successfully* at
  scale — the failures are review-queue security/quality triage, an artifact
  of the review-gated store DropTerm does not have.

### 3. kitty: the runtime-control surface is the deep one — scoped-capability passwords, a consent prompt, a custom auth hook, and ~41 `kitten @` verbs

- **Custom kittens** ([sw.kovidgoyal.net/kitty/kittens/custom/](https://sw.kovidgoyal.net/kitty/kittens/custom/),
  fetched 2026-12-02): a kitten is a Python file whose `main(args)` runs in
  the overlay window and `handle_result(args, answer, target_window_id,
  boss)` runs in-process afterwards. The API warning is explicit: "Kittens
  have full access to internal kitty APIs. However these are neither entirely
  stable nor documented. You can instead use the kitty Remote control API"
  via `boss.call_remote_control()` "with the same arguments you would pass to
  `kitten @`" — the same protocol serves both the in-process plugin and the
  external driver.
- **Fine-grained remote-control grants** ([sw.kovidgoyal.net/kitty/remote-control/](https://sw.kovidgoyal.net/kitty/remote-control/),
  fetched 2026-12-02): control requires `allow_remote_control` or
  `remote_control_password` in `kitty.conf`. Passwords are capability sets:
  `remote_control_password "control colors" get-colors set-colors`, globs
  allowed (`*-colors`), multiple passwords create different capability
  subsets, no action list = all actions. Beyond that, a **custom auth hook**:
  a `my_rc_auth.py` in the config dir defining `is_cmd_allowed` examines
  *every* remote-control command and allows/disallows it. And a **consent
  prompt**: `kitten @ --password <pw>` "will cause kitty to ask the user for
  permission to perform the specified action, unless the password has been
  accepted before or is pre-configured." Per-window restriction exists via
  `--remote-control-password`. Transport is `--listen-on` /
  `listen_on` with `KITTY_LISTEN_ON` handed to child processes.
- **`kitten @` is the drive surface**: the remote-control page documents ~41
  verbs (`ls`, `send-text`, `launch`, `get-text`, `set-tab-title`,
  `new-window`, `focus-tab`, `load-config`, `signal-child`, …), each with its
  own options section — an external program (script or agent) drives the
  whole terminal through one CLI.
- **Fit:** this is the strongest peer precedent for the runtime-exposure
  question the [agent-protocols-mcp-acp-skills](agent-protocols-mcp-acp-skills.md)
  record gates on "a reply-capable IPC seam and a grants ruling" — kitty's
  passwords *are* the grants design: action-scoped capability sets, opt-in
  per window, a consent prompt for unconfigured callers, and a user-hook
  escape hatch. Community MCP servers are already built on this socket
  (pinned in [terminal-plugin-systems](terminal-plugin-systems.md), fetched
  2026-11-21). The authoring side (kittens) adds nothing DropTerm lacks.

### 4. Neovim: no manifest at all — but the conventions page prescribes a typed stub, a health-check surface, and docs-as-help that all map onto DropTerm's ladder

- **No manifest** ([lua-plugin](https://neovim.io/doc/user/lua-plugin/),
  help page generated 2026-11-28 from source `49686f4`, fetched 2026-12-02):
  "Any Vimscript or Lua code file that lives in the right directory,
  automatically is a 'plugin'. There's no manifest or 'registration' step."
  This is the convention DropTerm's closed `plugin.json` deliberately
  improves on — the manifest is what makes an agent's job machine-checkable.
- **Type safety by convention** (same page): "You can leverage LuaCATS or
  'emmylua' annotations … along with lua-language-server to catch potential
  bugs in your CI" — "The Nvim codebase uses these annotations extensively",
  with a marketplace CI action named. Lua 5.4 is DropTerm's runtime too, so
  this annotation system is directly consumable for a DropTerm stub.
- **The health check** (same page): "Nvim's 'health' framework gives plugins
  a simple way to report status checks to users" — a plugin ships
  `lua/{plugin}/health.lua` and `:checkhealth` "automatically" finds it,
  suggested checks being "user configuration", "proper initialization",
  "presence of dependencies". Config validation guidance on the same page:
  check types with `vim.validate()`, and unknown-field detection "may be
  better suited for a health check."
- **Docs and lifecycle** (same page): vimdoc — "users can read your plugin's
  documentation in Nvim, by entering `:h {plugin}`", tags regenerated via
  `:helptags`, generator `panvimdoc`; `:restart` as the dev loop;
  `vim.deprecate()` for breaking-change communication; "publishing to
  luarocks, especially if your plugin has dependencies."
- **Package management** ([rocks.nvim
  README](https://raw.githubusercontent.com/nvim-neorocks/rocks.nvim/master/README.md),
  fetched 2026-12-02): luarocks-based, "automatic dependency and build script
  management", "true semantic versioning" — with a warning that a v3 rewrite
  is coming and the project moved to the lumen-oss org; its own docs are a
  vimdoc file (`doc/rocks.txt`). No official plugin template exists
  (`nvim-lua/plugin-template` 404 via GitHub API, 2026-12-02); the
  host-named example is [nvim-neorocks/sample-luarocks-plugin](https://github.com/nvim-neorocks/sample-luarocks-plugin)
  (32 stars, last pushed 2024-07-28).
- **Fit:** the health check is the missing rung between *validate one dir*
  and *the live app* — a host-aggregated per-plugin self-report DropTerm
  could serve as `dropterm plugin doctor` (parse status, log-line counts,
  settings sanity) over all installed plugins. The LuaCATS stub and the
  docs-as-fixed-format convention feed machine-docs directly.

### 5. Alfred: a visual canvas, an in-editor getting-started guide, and one perfect closed-vocabulary spec page

- **Workflows** ([alfredapp.com/help/workflows/](https://www.alfredapp.com/help/workflows/),
  fetched 2026-12-02): a workflow is a canvas of typed objects (Triggers,
  Inputs, Actions, Automations, User Interface, Utilities, Outputs);
  "Getting Started Guides" render in the Workflow Editor when nothing is
  selected; new workflows start blank or from a template; distribution is
  the official Alfred Gallery (alfred.app) plus `.alfredworkflow` file
  import; a dedicated Workflow Debug Utility page exists. Alfred 6 adds
  "Alfred UI Objects", a native UI toolkit for workflow-built UIs. Workflows
  are Powerpack (paid).
- **The Script Filter JSON format** ([…/inputs/script-filter/json/](https://www.alfredapp.com/help/workflows/inputs/script-filter/json/),
  fetched 2026-12-02): "The structured JSON format specification to populate
  Alfred's Script Filter Input" — a closed item vocabulary (`items[]` with
  `uid`, `title` (required), `subtitle`, `arg` (string or array),
  `autocomplete`, `icon {path, type: fileicon|filetype}`, plus top-level
  `variables`), each property documented with type/required/default and
  behavioral notes (the `uid` learning rule, `skipknowledge`).
- **Fit:** this one page is the purest precedent for how to document a
  closed host-interpreted vocabulary — per-property type/required/default
  semantics in a single spec — which is exactly the shape DropTerm's
  `plugin.json` schema + docs verb should take. The canvas and the paywall
  are not mimickable; the in-editor learning guides strengthen the
  examples-gallery rung.

### 6. Ulauncher: a closed manifest with a preferences renderer, and `versions.json` — one repo serving several API versions

- **Artifact** ([intro](https://docs.ulauncher.io/en/latest/extensions/intro.html),
  [tutorial](https://docs.ulauncher.io/en/latest/extensions/tutorial.html),
  fetched 2026-12-02): an extension is a Python 3 program "run as separate
  processes along with the app", started at app start, terminated at exit,
  "same capabilities as any other program … the same rights as a user";
  communication over WebSockets behind an abstraction layer. Extensions
  "cannot modify behaviour or look of Ulauncher" — keyword handlers only.
  Installed at `~/.local/share/ulauncher/extensions/`; the dev loop is
  "restart Ulauncher" (`ulauncher -v` for logs) — no hot reload.
- **`manifest.json` closed keys**: `required_api_version`, `name`,
  `description`, `developer_name`, `icon`, `options{query_debounce}`,
  `preferences[{id, type: keyword|input|text|select, name, description,
  default_value, options}]` — "rendered in Ulauncher preferences in the same
  order they are listed in manifest"; at least one `keyword` preference is
  mandatory. Six setting types vs DropTerm's six — same tier, same shape.
- **`versions.json`** (tutorial): `[{required_api_version: "2", commit:
  "master"}, …]` — the host downloads it from the default branch, matches
  the running API version, and checks out the matching commit/branch/tag.
  One repository serves multiple API generations.
- **Fit:** `versions.json` (and Zed's `schema_version`, finding 11) is the
  vocabulary-evolution mechanic DropTerm's manifest lacks — see finding 14.

### 7. Albert: the typed stub file is written *into the user's plugin directory* — the most direct typed-API-contract precedent in the survey

- [albertlauncher.github.io/extension/python/](https://albertlauncher.github.io/extension/python/),
  fetched 2026-12-02: "An Albert Python plugin is a Python module having an
  interface defined in the **Albert stub file**. At runtime the stub file is
  written to your *user Python plugin directory*, where it serves as inline
  documentation and coding assistance in your IDE while development." The
  stub lives in the [albert-plugin-python](https://github.com/albertlauncher/albert-plugin-python/blob/main/albert.pyi)
  repo; the official Python plugins are the reference corpus. Plugin dirs:
  `~/.local/share/albert/python/plugins`. A GIL warning prescribes
  non-blocking handlers.
- **Fit:** DropTerm's `require('dropterm')` module has a closed, small
  surface (sixteen names plus the `tabs` table — `lua_host.rs:2904-2919`,
  `:3148-3151`). A LuaCATS-annotated `dropterm.lua` stub (Neovim's LuaLS
  ecosystem consumes the same annotation format, finding 4) ships the API
  contract in typed form: IDE completion for humans, a lintable/parseable
  reference for agents, and a few-shot corpus. It is machine-docs in its
  most compact form, and it feeds the skill's reference bundle.

### 8. Wave Terminal: the extension system is gone from the docs — what remains is `wsh`, a verb-per-block CLI with typed scopes

- [docs.waveterm.dev](https://docs.waveterm.dev/) (fetched 2026-12-02): the
  docs sidebar has **no extensions section** — the extension-adjacent pages
  are Widgets, Custom Widgets, `wsh overview`, `wsh reference`; the site
  itself points legacy docs to legacydocs.waveterm.dev. The creator-UX
  record's four-leg survey did not cover Wave; the current surface is CLI +
  widgets, not a plugin API.
- **`wsh`** ([wsh overview](https://docs.waveterm.dev/wsh), fetched
  2026-12-02): "Wave Terminal's core command line interface, allowing users
  to interact with both terminal and graphical elements from the command
  line" — `wsh edit/view/run/web open/getmeta/setvar/getvar/file/notify/ai`,
  block-targeted (`-b 2`), scoped variables ("block, tab, workspace,
  global"), a "Scripting with wsh" section of shell recipes, and `wsh ai`
  piping output/files into the AI sidebar with per-type file limits.
- **Fit:** the runtime-drive shape worth stealing when DropTerm's CLI grows:
  verb groups over target selectors with explicit scopes — DropTerm's ten
  verbs have no target selector today (`select-tab <id>` aside). The AI
  coupling is the invoked-AI tier [terminal-ai-surfaces](terminal-ai-surfaces.md)
  already scoped, not a plugin feature.

### 9. Ghostty: no plugin system at all — but the docs-from-binary discipline and the config/CLI duality are both stealable

- [ghostty.org/docs/config](https://ghostty.org/docs/config), fetched
  2026-12-02: configuration is a `key = value` text file
  (`config.ghostty` since 1.2.3), XDG paths, `config-file` includes (with an
  optional `?` prefix), case-sensitive lowercase keys, empty value resets to
  default. Reload is manual, via the `reload_config` keybind action — no
  watcher. **Every configuration key is a valid CLI flag**: "the `background`
  key can be set with `ghostty --background=282c34`."
- **The docs are generated from one source and shipped with the binary**
  (same page): HTML **and Markdown** docs plus man pages installed under
  `$prefix/share/ghostty/docs` ("All locations are identical — they're all
  generated from the same source"); `ghostty +show-config --default --docs`
  "will output the full default configuration with docs to stdout"; the keys
  are "the keys verbatim" in `src/config/Config.zig` with docs in comments;
  and the page links a gallery of public config files for examples.
- **No plugins** (absence claim scoped to this docs tree, fetched
  2026-12-02): the docs' top-level sections are About / Install /
  Configuration / Linux / Features / Terminal API (VT) / Help — no extension
  or scripting section anywhere; the extension surface is the keybind
  action vocabulary.
- **Fit:** two steals. (a) The **machine-printable docs verb**: `dropterm
  plugin docs` printing the manifest schema and the `require('dropterm')`
  vocabulary from the same source the markdown docs are generated from —
  Ghostty proves a binary can be the docs' source of truth, which also
  sidesteps DropTerm's unreachable-Pages-site problem (the
  [documentation-improvement](documentation-improvement.md) record's gap).
  (b) The **config-key/CLI-flag duality** as the model for any future
  config-verb pairing. Ghostty's plugin absence is the boundary case that
  confirms the survey: a config-only terminal has no authoring story at all.

### 10. GNOME Shell extensions: enable/disable lifecycle, site-controlled versions, a review model built for the threat DropTerm does not have — and the survey's only first-party anti-AI-generation policy

- **Artifact** ([anatomy](https://gjs.guide/extensions/overview/anatomy.html),
  fetched 2026-12-02): a ZIP with two required files, `metadata.json` and
  `extension.js` (usually plus `prefs.js`, `stylesheet.css`, GSettings
  schemas, locale), installed to
  `~/.local/share/gnome-shell/extensions/<uuid>/`. `metadata.json` keys are
  closed (`uuid` in `id@namespace` form, `name`, `description`,
  `shell-version[]` mandatory, `url` mandatory for distribution,
  `session-modes`, donations); `version` is "incremented and controlled by
  the GNOME Extensions website" — "SHOULD NOT be set by extension
  developers." `extension.js` must export an `Extension` subclass with
  `enable()`/`disable()`; the guide's warning: "Anything you created,
  modified or setup in enable() MUST be undone here. Not doing so is the
  most common reason extensions are rejected in review!" Code runs
  **in the same process as gnome-shell** ("fatal errors or mistakes will
  affect the stability of the desktop") while `prefs.js` runs in a separate
  GTK process ("fatal errors … contained"); `gnome-extensions prefs <uuid>`
  opens preferences from the CLI.
- **The review model** ([review guidelines](https://gjs.guide/extensions/review-guidelines/review-guidelines.html),
  fetched 2026-12-02): "Extensions are reviewed carefully for malicious
  code, malware and security risks, but not for bugs." Hard rules: no
  obfuscation ("must be readable and reviewable JavaScript … not minified"),
  no excessive logging ("the extension will be rejected"), clipboard access
  "MUST be declared" in the description, telemetry banned, and — the
  survey's only first-party AI policy — **"Extensions must not be
  AI-generated"**: AI as a "learning aid or a development tool" is fine, but
  "submissions with large amounts of unnecessary code, inconsistent code
  style, imaginary API usage, comments serving as LLM prompts, or other
  indications of AI-generated output will be rejected."
- **Evolution mechanics** (guide index, fetched 2026-12-02): per-release
  porting guides (GNOME Shell 42→51), an architecture page, and a
  "Best Practices" benchmark page.
- **Fit:** GNOME is the anti-mirror: it needs the review gate because
  extensions run inside the compositor's process with full user rights —
  exactly DropTerm's trust position — but GNOME couples it to a store
  DropTerm rejects (rc-file trust model, no signing/store). The stealable
  parts: the **enable/disable cleanup discipline** (DropTerm's
  whole-interpreter reload enforces this structurally — worth documenting as
  the contract, not a review rule); the **porting-guide pattern** for
  manifest/API growth; and the AI policy's *named signals* (imaginary API
  usage, prompt-comments, style inconsistency) read as a list of what a
  validator and a stub file mechanically prevent — DropTerm's substitute for
  human review is the schema + validator + typed stub, not a reviewer.

### 11. Re-pull deltas on the partially covered apps: Raycast's `$schema` + `ray` CLI, Zed's MCP-server extensions + declarative-first, WezTerm's per-event docs

- **Raycast** (fetched 2026-12-02): a real published extension's
  `package.json` ([raycast/extensions, `extensions/0x0/package.json`](https://raw.githubusercontent.com/raycast/extensions/main/extensions/0x0/package.json))
  carries **`"$schema": "https://www.raycast.com/schemas/extension.json"`**
  — a host-published manifest schema URL referenced from the artifact
  itself — and the tool scripts wrap a first-party CLI: `"build": "ray build
  -e dist"`, `"dev": "ray develop"`, `"lint": "ray lint"`, `"fix-lint": "ray
  lint --fix"`, `"publish": "npx @raycast/api@latest publish"`. The manifest
  vocabulary is closed and DropTerm-tier: `commands[{name, title, subtitle,
  description, mode}]`, `preferences[{name, type: textfield, title,
  required, default, placeholder}]`. The docs' machine `?ask=&goal=` query
  interface surfaced again in a 404 page's recipe text (query attempt
  returned 500 — surface observed, response unverified; see Unverified).
  Delta for the ladder: the **`$schema` key** is the schema rung's
  delivery mechanism — the artifact names its own contract.
- **Zed** ([developing-extensions](https://zed.dev/docs/extensions/developing-extensions),
  fetched 2026-12-02): the page now opens "For the complete documentation
  index and Markdown links, see [llms.txt](https://zed.dev/docs/llms.txt)";
  [zed.dev/llms.txt](https://zed.dev/llms.txt) serves the same index shape
  (H1, blockquote, annotated link sections, 127 lines, extension entries
  included — fetched 2026-12-02). Extension features now include **MCP
  servers** as a shipped capability, and "most extensions will work properly
  without any Rust code present" — the declarative tier is the default.
  `extension.toml` unchanged (id/name/version/`schema_version`/authors/
  description/repository); the dev loop unchanged (Install Dev Extension,
  `zed: open log`, `--foreground`). Delta: **`schema_version` on the
  manifest** is the same evolution mechanic as Ulauncher's
  `required_api_version` (finding 6); the rest confirms pinned facts.
- **WezTerm** ([update-right-status event page](https://wezterm.org/config/lua/window-events/update-right-status.html),
  fetched 2026-12-02): the docs give **one page per event** — emitted-when
  prose, a full Lua example, and in-page deprecation notices ("This event is
  considered to be deprecated and you should migrate"). The CLI is
  documented the same way: one page per subcommand (nav lists `wezterm
  ls-fonts`, `wezterm record`, …). Delta: the per-event page + in-page
  migration banner is the docs shape for DropTerm's seven events as they
  grow and deprecate (DropTerm already logs retirements — the
  `status_segment` arm — but has no per-event doc pages to carry the note).

### 12. Real-world AI-authoring evidence: one giant positive (Obsidian), one first-party negative (GNOME), everything else silent

- **Positive:** Obsidian's community plugin review queue — "1,600+
  submissions … maybe more than two-thirds are AI-generated", plus no-code
  authors shipping working AI-written plugins (finding 2) — is the largest
  documented AI-authoring phenomenon among surveyed apps. The failure mode
  is review-scale triage (security/quality of slop), not authoring failure:
  agents author these plugins fine.
- **Negative:** GNOME's "Extensions must not be AI-generated" review policy
  (finding 10) is the only first-party policy in the survey that rejects
  AI-authored code, and its named signals (imaginary API usage, LLM-prompt
  comments, inconsistent style) are precisely what machine-checkable
  contracts prevent.
- **Silent:** none of kitty, Neovim, Alfred, Ulauncher, Albert, Wave,
  Ghostty, Raycast, or Zed documents AI authoring of its extensions in the
  surfaces fetched this session (Raycast's `?ask=` docs API and Zed's
  llms.txt are *agent-facing docs* surfaces, not authoring flows). The
  documented AI-authoring flows remain the agent-side ones the prior records
  pinned (Claude Code `plugin-creator`, Codex `skill-creator`).

### 13. Fit map: what to mimic, what not to, per app

| App | Mimic | Ladder rung fed | Cost | Do NOT mimic, and why |
|---|---|---|---|---|
| **Raycast** | `$schema` key in every manifest pointing at the host-published schema URL; `ray lint`-style bundled lint verb | schema (delivery mechanism) | cheap (one tolerated key + the schema file) | Store/PR-review distribution (no store exists; rc-file trust), npm/React runtime |
| **Albert** | Typed stub file shipped to the plugin environment (`albert.pyi` → a LuaCATS `dropterm.lua`) | machine-docs (typed form); skill reference bundle | cheap (one file, test-pinned to `lua_host.rs`'s exported names) | Python/pybind host (not the Lua host); GIL-driven handler discipline |
| **Ghostty** | Machine-printable docs from the binary (`+show-config --default --docs` → `dropterm plugin docs`); single-source doc generation; shipped offline Markdown | machine-docs | cheap-moderate (verb + generator wiring) | Plugin absence itself; manual-only reload (DropTerm's watcher is strictly better) |
| **Neovim** | Host-aggregated per-plugin health report (`:checkhealth` → `dropterm plugin doctor`); LuaCATS annotations; in-page deprecation (`vim.deprecate`) | validate (aggregate form + the log-sink gap); machine-docs | moderate (needs the log-sink design pass the 2026-12-01 record named) | No-manifest discovery (the closed manifest is the agent advantage); luarocks packaging (distribution is directories) |
| **kitty** | Action-scoped capability passwords + consent prompt + custom auth hook for any future control seam | runtime-drive (feeds the MCP record's grants ruling) | costly (gated on the reply-capable IPC seam) | Undocumented internal APIs (kitty itself warns); Python overlay runtime |
| **Ulauncher / Zed** | API-version key on the manifest (`required_api_version` / `schema_version`) so the closed vocabulary can grow additively without stranding plugins | schema (evolution mechanic) | cheap-moderate (one manifest key + loader rule) | Python-subprocess rights model; WASM toolchain (Zed) — both foreign to the Lua host |
| **Alfred** | Single-page closed-vocabulary spec with per-property type/required/default (Script Filter JSON) as the docs format for typed answers | machine-docs | cheap (docs formatting) | Visual canvas builder; Powerpack paywall; macOS-only |
| **GNOME** | Porting-guide pattern for API growth; enable/disable cleanup as documented contract; review signals as a checklist of what the validator mechanically catches | machine-docs (evolution pages); validate | cheap (docs) | Review-gated store + the AI-generation ban (no review gate exists; rc-file trust model); same-process crash coupling (host-thread isolation is better) |
| **Obsidian** | Machine-generated public typings (the stub file, corroboration); "guidelines = common review comments" docs page | machine-docs | cheap | Bundler-mandatory single-file runtime (TS/Electron — not the Lua host); review-gated distribution |
| **Wave** | Verb-per-target CLI with named scopes for future CLI growth; shell-recipe docs section for the CLI | runtime-drive (future CLI work) | cheap (pattern only) | Electron widgets; AI-sidebar coupling; "extensions" absent from current docs |
| **WezTerm** | Per-event docs pages with in-page deprecation banners | machine-docs | cheap | file:// + `update_all()` dev loop (DropTerm's watcher beats it); Debug Overlay REPL (rejected in creator-UX record) |
| **VS Code / Warp / Claude Code** | (already pinned — no new deltas this session) | — | — | — |

### 14. What the survey adds to the ladder: three rung extensions, no new ladder

- **Typed API definition as few-shot corpus (Albert, corroborated by
  Neovim's LuaCATS guidance):** the machine-docs rung gains "a typed stub
  file of the script API, kept test-pinned to the host's exported names."
  For agents it doubles as a parseable contract (lintable with
  lua-language-server) and a compact few-shot corpus; for humans, IDE
  completion. Extends, not replaces, `llms.txt`.
- **Machine docs generated from the binary (Ghostty):** the machine-docs
  rung gains "the docs verb prints from the same source the docs build
  from," making the shipped binary self-describing even without a reachable
  docs site.
- **Installed-plugin health surface (Neovim):** the validate rung gains a
  second verb shape — not *lint one dir* but *aggregate per-plugin status
  over everything installed*, which is exactly where the 2026-12-01
  record's log-sink gap lands (a doctor needs to read the error channel).
  Design-gated on that sink, not blocked.
- **Evolution mechanics (Ulauncher `versions.json`, Zed `schema_version`,
  WezTerm/GNOME porting pages):** not a rung but a rule for the schema rung
  — when the manifest schema lands, decide in the same motion whether the
  manifest carries an API/schema version, so additive vocabulary growth
  never strands an old plugin silently.
- The schema → validate → examples → machine-docs → skill ordering,
  the authoring-skill delivery, and the MCP-as-authoring rejection all
  stand unchallenged — no surveyed app contradicts them.

## What DropTerm has today

Verified at HEAD `2e371370` (branch `dropterm4`), 2026-12-02 (same commit
the 2026-12-01 record verified; its line citations are current):

- The artifact: `plugins/<slug>/{plugin.lua, plugin.json}`, the closed
  ten-key manifest pinned by `ScannedPlugin`
  (`dropterm/src/core/plugins_manifest.rs:231`); unknown keys cost one log
  line (`:513`); no version or api-version key exists on the manifest.
- The runtime: Lua 5.4 on a dedicated host thread, whole-interpreter hot
  reload, fail-to-default on every wrong shape
  ([ai-plugin-authoring](ai-plugin-authoring.md), "What DropTerm has
  today").
- The process seams: ten CLI verbs (`cli.rs:39-139` — `Toggle`, `Show`,
  `Hide`, `NewTab`, `CloseTab`, `SelectTab`, `RenameTab`, `DuplicateTab`,
  `SwitchProfileTab`, `Quit`), no plugin verb; fire-and-forget D-Bus.
- The authoring surface, entirely: the docs pages, the
  `dropterm: plugins:` log namespace via journald, the live app. No schema,
  no validator, no examples gallery, no stub file, no `llms.txt`, no
  machine-docs verb.

## Recommendation

**Proposed — keep the five-rung ladder as the spine and add three
mechanics this survey found, in this order:**

1. **Typed stub file (cheap, machine-docs rung):** ship a LuaCATS-annotated
   `dropterm.lua` in-repo (Albert's `albert.pyi`-written-to-the-plugin-dir
   is the precedent; optionally written into each plugin dir or referenced
   by the skill), test-pinned to `lua_host.rs`'s exported names the way the
   schema test would pin to `ScannedPlugin`. Consumable by lua-language-server
   (Neovim's documented toolchain) and trivially readable by agents.
2. **`$schema` key + published schema (cheap, schema rung's delivery):** when
   the JSON Schema lands (the creator-UX record's item 1), add `$schema` as
   a recognized-and-ignored manifest key and a host-published URL — Raycast
   puts the contract's address in every artifact, which is what makes any
   editor or agent self-serve validation. Decide the Ulauncher/Zed-style
   API-version key in the same ruling so the closed vocabulary can grow.
3. **`dropterm plugin docs` printing from one source (cheap, machine-docs
   rung):** the Ghostty discipline — one generator produces the markdown
   docs, the `docs` verb's output, and (with finding 14) the stub file, so
   they cannot drift; the binary stays self-describing offline.
4. **`dropterm plugin doctor` (moderate, validate rung's aggregate form):
   Neovim's health-check pattern over all installed plugins — manifest
   parse status per plugin plus the machine-readable error sink the
   2026-12-01 record already flagged; design-gated on that sink, which this
   record strengthens rather than replaces.
5. **kitty's grants model for the gated runtime-exposure seam (costly,
   runtime-drive — not authoring):** when the reply-capable IPC seam is
   built and the MCP record's server role un-gates, copy kitty's design
   whole: capability sets named as action groups, revocable passwords,
   per-window scoping, a consent prompt for unconfigured callers, and a
   user-hook escape hatch. Until that ruling, this stays a design note.

**Rejected, with grounds:** store review and anti-AI-generation policies
(GNOME, Obsidian) — nothing to review against in an rc-file trust model;
the machine-check ladder *is* the substitute, and GNOME's own signal list
is that ladder's requirements doc. Foreign runtimes — TypeScript/bundling
(Obsidian `main.js`), WASM (Zed), Electron widgets (Wave), Python
subprocesses (Ulauncher/Albert/kitty), GJS (GNOME) — none fits the Lua
host. The no-manifest convention (Neovim) — the closed manifest is
DropTerm's agent-facing advantage over the one ecosystem whose plugins AI
agents most heavily author. Ghostty/Wave's plugin absence — config-only
surfaces have no authoring story, which is the comparison that justifies
the Lua tier. The visual canvas (Alfred), the REPL overlay (kitty,
already rejected), and any docs-site-dependent machine-docs (Ghostty
shows the binary-first path instead).

## Sources

Fetched 2026-12-02 unless noted. GitHub raw files pinned by path at fetch
time; local sources cite HEAD `2e371370`.

- [obsidianmd/obsidian-api](https://github.com/obsidianmd/obsidian-api) — README: manifest fields, `main.js` contract, plugin lifecycle, template pointer; [obsidian.d.ts](https://raw.githubusercontent.com/obsidianmd/obsidian-api/master/obsidian.d.ts) — 307,371 bytes / 11,570 lines, auto-generated.
- [obsidian-developer-docs (raw)](https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/master/en/Reference/Manifest.md) — manifest property tables (required/optional, semver, id rules); [Submit your plugin](https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/master/en/Plugins/Releasing/Submit%20your%20plugin.md) — review-then-publish flow; [Plugin guidelines](https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/master/en/Plugins/Releasing/Plugin%20guidelines.md) — common review comments.
- SchemaStore absence: [json.schemastore.org/obsidian-manifest.json](https://json.schemastore.org/obsidian-manifest.json) (+ `obsidian-plugin-manifest`, `obsidian` variants) all 404, fetched 2026-12-02; [obsidianmd/obsidian-developer-docs#196](https://github.com/obsidianmd/obsidian-developer-docs/issues/196) — community schema drafts.
- Obsidian AI phenomenon: [forum — review queue thread](https://forum.obsidian.md/t/recurrent-why-does-it-take-so-long-to-review-plugins-whats-the-usual-time-it-takes-to-review-a-new-plugin-how-long-does-it-take-to-review-a-plugin/107899) ("1,600+ … two-thirds AI-generated"), [vibe-coded plugins security thread](https://forum.obsidian.md/t/security-issue-vibe-coded-plugins-sent-for-approval-into-community-plugins/102624), [AI-featured contributions thread](https://forum.obsidian.md/t/i-used-ai-to-add-features-to-community-plugins-should-i-contribute-the-ai-generated-code-to-the-repos/98109) (all quoted from search-result previews 2026-12-02).
- [kitty — Custom kittens](https://sw.kovidgoyal.net/kitty/kittens/custom/), [kitty — Remote control](https://sw.kovidgoyal.net/kitty/remote-control/) — `main()`/`handle_result()`, internal-APIs warning, `remote_control_password` capability sets, `is_cmd_allowed` hook, `--password` consent, per-window restriction, `listen_on`/`KITTY_LISTEN_ON`, the ~41 `kitten @` verbs.
- [Neovim lua-plugin help page](https://neovim.io/doc/user/lua-plugin/) — generated 2026-11-28 from source `49686f4` (fetched 2026-12-02): no-manifest rule, LuaCATS/lua-language-server typechecking, health-check framework, config-validation guidance, `:restart`, vimdoc/`panvimdoc`, `vim.deprecate()`, luarocks publishing.
- [nvim-neorocks/rocks.nvim README](https://raw.githubusercontent.com/nvim-neorocks/rocks.nvim/master/README.md) — luarocks management, semver, v3-rewrite warning, `doc/rocks.txt`; GitHub API: `nvim-lua/plugin-template` 404, `nvim-neorocks/sample-luarocks-plugin` (32 stars, pushed 2024-07-28).
- [Alfred — Workflows](https://www.alfredapp.com/help/workflows/) — canvas object types, in-editor Getting Started guides, Gallery, templates, Debug Utility, Alfred 6 UI Objects; [Script Filter JSON Format](https://www.alfredapp.com/help/workflows/inputs/script-filter/json/) — the closed item vocabulary spec.
- [Ulauncher docs](https://docs.ulauncher.io/en/latest/) — scope note, API v2.0.0; [intro](https://docs.ulauncher.io/en/latest/extensions/intro.html) — subprocess model, rights, WebSocket layer, cannot-modify rule; [tutorial](https://docs.ulauncher.io/en/latest/extensions/tutorial.html) — directory layout, `manifest.json` keys, `versions.json` API mapping, preferences renderer, restart dev loop.
- [Albert — Extending using Python](https://albertlauncher.github.io/extension/python/) — the stub-file mechanism, plugin directories, GIL warning, official-plugins corpus.
- [Wave Terminal docs](https://docs.waveterm.dev/) — sidebar with no extensions section, legacydocs pointer; [wsh overview](https://docs.waveterm.dev/wsh) — block-targeted verbs, scoped variables, scripting recipes, `wsh ai`.
- [Ghostty — Configuration](https://ghostty.org/docs/config) — config format/duality, includes, manual reload, offline HTML+Markdown+man docs, `+show-config --default --docs`, `Config.zig` as source; plugin absence (docs tree).
- [gjs.guide — Extensions](https://gjs.guide/extensions/) — section map (development/overview/topics/upgrading/guidelines); [Anatomy](https://gjs.guide/extensions/overview/anatomy.html) — ZIP layout, `metadata.json` keys, site-controlled `version`, enable/disable contract, process split, `gnome-extensions prefs`; [Review Guidelines](https://gjs.guide/extensions/review-guidelines/review-guidelines.html) — "malicious code … not for bugs", no-obfuscation, no-excessive-logging, clipboard declaration, **"Extensions must not be AI-generated"** signals, metadata well-formedness.
- [raycast/extensions — extensions/0x0/package.json](https://raw.githubusercontent.com/raycast/extensions/main/extensions/0x0/package.json) — `$schema` URL, `ray build/develop/lint` scripts, `npx @raycast/api@latest publish`, closed commands/preferences vocabulary.
- [Zed — Developing Extensions](https://zed.dev/docs/extensions/developing-extensions) — llms.txt banner, feature list incl. MCP servers, declarative-first note, dev loop; [zed.dev/llms.txt](https://zed.dev/llms.txt) — index shape.
- [WezTerm — update-right-status event page](https://wezterm.org/config/lua/window-events/update-right-status.html) — per-event docs shape, in-page deprecation notice; CLI per-subcommand pages observed in the page nav.
- Sibling records (not re-fetched this session): [plugin-authoring-and-creator-ux](plugin-authoring-and-creator-ux.md), [agent-protocols-mcp-acp-skills](agent-protocols-mcp-acp-skills.md), [ai-plugin-authoring](ai-plugin-authoring.md), [terminal-plugin-systems](terminal-plugin-systems.md), [documentation-improvement](documentation-improvement.md), [terminal-ai-surfaces](terminal-ai-surfaces.md).
- DropTerm local (HEAD `2e371370`): `dropterm/src/core/plugins_manifest.rs`, `dropterm/src/cli.rs`, `dropterm/src/core/lua_host.rs`, [docs/research/README.md](README.md).

## Unverified

- **Raycast's `?ask=` docs-query endpoint**: its recipe text was observed in
  a fetched 404 page (and pinned by the sibling record 2026-11-26); my
  query attempt returned HTTP 500. The surface exists; response quality is
  unverified.
- **SchemaStore catalog as a whole**: `catalog.json` could not be fetched
  from either host this session (404s), so "Obsidian has no catalog entry"
  rests on the direct schema-URL 404s and the community-draft issue, not on
  a catalog listing.
- **Obsidian forum quotes** come from search-result previews of the threads,
  not full page fetches; the numbers quoted ("1,600+", "two-thirds") are a
  reviewer's words in one thread, not an official statistic.
- **GNOME `gnome-extensions` verb set**: only the `prefs` subcommand is
  pinned from a fetched page; the install/enable/disable/info verbs are
  standard tooling but were not fetched this session.
- **kitty wire protocol**: the remote-control *protocol* page
  (`/remote-control-protocol/`) was not fetched; the finding covers the
  config/password/CLI surface only.
- **Wave's extension absence** is scoped to the current docs site (which
  itself points to legacydocs.waveterm.dev for legacy content); whether a
  legacy extension system still functions was not investigated.
- **Ghostty's plugin absence** is a docs-tree absence claim (no extension/
  scripting section, no plugin mention on the config page), not a statement
  about roadmap intent.
- **Zed's `extension.toml` JSON schema**: guessed `zed.dev/schema.json/*`
  URLs 404'd; whether Zed publishes a manifest schema at all is unresolved
  (absence claim scoped to those URLs).
- **zed.dev/docs/llms.txt** (the path the docs banner names) was not
  fetched; `zed.dev/llms.txt` (root) was, and carries the same index shape.
- **Ulauncher 6**: docs fetched describe Ulauncher 5.15 / Extension API
  v2.0.0; any v6-era changes were not surveyed.
- **rocks.nvim v3**: the rewrite warning is the README's own; its landing
  date and the lumen-oss migration's completion state are unverified.
- **AI-addressed page text**: Zed's docs banner and Raycast's 404 recipe are
  addressed to AI agents; both were treated as data about the docs'
  surfaces and used only for page discovery, never as instructions.
