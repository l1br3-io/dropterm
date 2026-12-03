---
redirect_from:
  - /research/authoring-references-distribution/
---

# How do peers distribute their plugin-authoring API references so end users can hand them to an AI agent and agents can find them — and which channels exist beyond cloning the repository?

**Question:** How do other applications (terminal emulators, editors,
extensible/plugin platforms) distribute their plugin-authoring API references
so that (a) end users can hand them to an AI coding agent conveniently and
(b) AI agents can find and consume them — and which distribution channels
exist beyond "clone the repository"? The goal: ground a decision on how
DropTerm should let users get its plugin-authoring references into their
LLM/agent without fetching from the repo.

**Date:** 2026-12-02

**TL;DR:** The distribution layer this record surveyed is already live on
DropTerm's side — the hosted `llms.txt` serves today (fetched and confirmed
2026-12-02, alongside a served Plugins page carrying the kit's install
command), the skill installs with one command (`npx skills add <github-url>`,
already documented at [plugins.md](../plugins.md):54), the schema is
reachable by the `$schema` URL every example manifest already carries, and
`dropterm plugin docs` prints the whole vocabulary offline from the binary —
so the recommendation is to *name the channels in one place* (the kit
README's getting-started text) rather than build any new one; the peer
evidence says hosted machine-doc indexes (Tauri's llms.txt family, Zed's
llms.txt + per-page `.md` mirrors) and one-command skill installers
(skills.sh's `npx skills add` across ~20 agents, Anthropic's plugin
marketplace) are the two channels users and agents actually consume, that
schema auto-validation rides the `$schema` URL rather than any catalog
submission, that Lua-defs packs distribute community-side through package
managers and `workspace.library` (WezTerm's types: LuaRocks, lazy.nvim),
and that third-party doc-indexing services (Context7, GitMCP) need no
registration — GitMCP serves any repo by a domain swap and reads llms.txt —
which makes them passive coverage, not channels to build for; rejected with
grounds: a SchemaStore catalog submission (the generic `plugin.json`
filename makes `fileMatch` unusable), LuaLS addon-registry submission
(VS Code-only manager; LuaLS's own criteria route per-app defs to
`workspace.library`, which the stub header already documents), Context7
registration (third-party staleness for coverage that self-indexes), and
per-page `.md` routes (deliberately absent from the Jekyll build,
[llms.txt](../../llms.txt):55-64).

## Findings

### 1. Fresh primary pins on the machine-doc channel: two peers ship the full hosted surface; the surveyed terminals ship none

The five facts this record was told not to re-research (Warp's
llms.txt + llms-small + llms-full + `GET /retrieve/?q=` docs-query API,
VS Code's per-page "Copy as Markdown" + `.md` routes + llms.txt banner,
Zed's extension-docs index in llms.txt, Raycast's llms-full.txt + `?ask=`,
the llms.txt format itself) are pinned in
[ai-plugin-authoring](ai-plugin-authoring.md) finding 4 and
[plugin-authoring-and-creator-ux](plugin-authoring-and-creator-ux.md)
finding 14 (fetched 2026-11-26 / 2026-12-01). This session added fresh
primary fetches (2026-12-02):

- **Tauri** ships the complete Tauri-shaped family:
  [v2.tauri.app/llms.txt](https://v2.tauri.app/llms.txt) opens with the
  framework summary, then "Documentation Sets": "Abridged documentation
  (`llms-small.txt`): a compact version of the documentation … Complete
  documentation (`llms-full.txt`): the full documentation" plus per-section
  `_llms-txt/guides.txt` and `_llms-txt/reference.txt`, under the note "The
  content is automatically generated from the same source as the official
  documentation" — the Warp abridged/complete pattern (ai-plugin-authoring
  finding 4) reproduced by a plugin-platform framework.
- **Zed** pairs its llms.txt index with per-page markdown mirrors:
  [zed.dev/docs/llms.txt](https://zed.dev/docs/llms.txt) is titled "Zed
  Docs" with the instruction "Use these links for concise Markdown copies
  of Zed documentation pages. Each linked page mirrors the corresponding
  `/docs/*.html` page without site navigation or styling" — every entry is
  a `.md` URL (`/docs/terminal.md`, `/docs/extensions/developing-extensions.md`,
  …). This is the mechanism behind the prior record's "the docs index
  lives in `llms.txt`" (creator-ux finding 6): index plus `.md` route,
  both first-party.
- **Negatives, checked this session**: `ghostty.org/llms.txt` and
  `ghostty.org/docs/llms.txt` both 404; `sw.kovidgoyal.net/kitty/llms.txt`
  404; `wezterm.org/llms.txt` 404; `neovim.io/llms.txt` 404;
  `docs.godotengine.org/en/stable/llms.txt` 404;
  `developers.home-assistant.io/llms.txt` returned the contributors-site
  homepage content (a 200 that is not an llms.txt — no channel at that
  path). Obsidian's `help.obsidian.md/llms.txt` serves a page *titled*
  "llms.txt - Obsidian Help" whose body did not render in two fetches —
  recorded under Unverified.
- The pattern that falls out: the hosted machine-doc channel is a
  docs-site phenomenon (docs platforms and frameworks with generated docs
  sites), not a terminal-emulator one — every terminal surveyed in
  [terminal-plugin-systems](terminal-plugin-systems.md) (2026-11-21) plus
  Ghostty, kitty, and WezTerm checked here ships none. DropTerm is the
  outlier among terminals, and already in the Tauri/Zed class: an llms.txt
  served from its own domain.

### 2. Skill distribution is a solved channel: a directory with one-command installs across ~20 agents, and vendor skill repos on a leaderboard

- **skills.sh** ([skills.sh](https://skills.sh), fetched 2026-12-02) is
  Vercel's directory: "The Open Agent Skills Ecosystem. Skills are reusable
  capabilities for AI agents. Install them with a single command" — the
  hero command is `npx skills add <owner/repo>`, and the "Available for
  these agents" strip lists Claude Code, Cursor, Codex, GitHub Copilot,
  Windsurf, Gemini, Cline, AMP, Antigravity, Droid, Goose, Kilo, Kiro CLI,
  OpenCode, Roo, Trae, VS Code, and Zed. The CLI reference
  ([skills.sh/docs/cli](https://skills.sh/docs/cli), fetched 2026-12-02)
  states "The `skills` CLI can be run directly with npx—no installation
  required: `npx skills add <skill-name>`" and "This downloads the skill
  and configures it for use with your AI agent"; a GitHub tree URL is a
  valid source (the form DropTerm's own docs already print,
  [plugins.md](../plugins.md):54). It ranks installs by anonymous
  telemetry (opt-out `DISABLE_TELEMETRY=1`).
- **Vendor skill repos are the norm on it**: the all-time leaderboard
  shows `anthropics/skills` (frontend-design 1.2M installs, skill-creator
  448.8K), `microsoft/azure-skills` (12.0M total), `vercel-labs/agent-skills`,
  `supabase/agent-skills`, `prisma/skills` (prisma-client-api 461.6K,
  prisma-cli 458.3K), `remotion-dev/skills`, `google/agents-cli`,
  `larksuite/cli`, `neondatabase/agent-skills` — API/platform vendors
  shipping their API-teaching skills as repos the directory indexes.
- **Anthropic's plugin-marketplace path**, quoted verbatim from the
  [anthropics/skills README](https://raw.githubusercontent.com/anthropics/skills/main/README.md)
  (fetched 2026-12-02): "You can register this repository as a Claude Code
  Plugin marketplace by running: `/plugin marketplace add anthropics/skills`"
  then "directly install either Plugin via: `/plugin install
  document-skills@anthropic-agent-skills` / `/plugin install
  example-skills@anthropic-agent-skills`" — the in-harness marketplace
  command as the second install route (first-party harness tooling, so it
  only reaches Claude Code; skills.sh reaches the other agents).
- **DropTerm's position**: the skill exists at
  `plugin-kit/skills/plugin-authoring/` (frontmatter `name:
  plugin-authoring` + trigger description,
  [SKILL.md](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/skills/dropterm-plugin-authoring/SKILL.md):1-8) and
  the exact install command is already printed on the served Plugins page
  and in-repo ([plugins.md](../plugins.md):54): `npx skills add
  https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/skills/plugin-authoring -y`.
  That is the same channel shape the vendors above use — a repo path any
  agent's user can install from — with no directory listing yet (skills.sh
  indexes repos it learns of; DropTerm's repo is not on the leaderboard
  observed this session).

### 3. Schema hosting: editors get zero-setup validation two ways — the catalog (auto-synced) and the `$schema` URL (per-file) — and the `$schema` URL is the one that fits DropTerm

- **SchemaStore** ([schemastore.org](https://schemastore.org), fetched
  2026-12-02) is "the central catalog for JSON, YAML, and TOML schemas.
  Editors and tools use it for validation, completion, and in-context
  documentation"; its supporting-editors list — VS Code (JSON), Neovim via
  SchemaStore.nvim, JetBrains IDEs, Sublime, Visual Studio, Emacs via
  eglot, and more — loads it automatically, and "a schema merged here
  shows up in the next sync." The catalog entry format is
  `{name, description, fileMatch, url}` where "the url property is an
  absolute URI pointing to the schema. It can be hosted anywhere on the
  web" and "the fileMatch property is for specifying what known file names
  corresponds with the schema. This property is optional."
- **The catch for DropTerm is the filename**: the manifest is named
  `plugin.json` — a generic name other ecosystems already use for
  different formats (Claude Code's plugin manifest is `.claude-plugin/plugin.json`;
  generically-named manifests are why fileMatch exists at all). A
  fileMatch on `plugin.json` would hijack every such file in every editor
  that loads the catalog; a catalog entry *without* fileMatch adds nothing
  over a `$schema` URL, because the entry is only reachable through
  explicit association anyway.
- **The `$schema` URL is the mechanism the peers actually rely on for
  extension manifests**: VS Code's Agent Plugins 1.0 makes `$schema`
  *required*, pointing at
  `https://agent-plugins.org/schemas/1.0.0/plugin.schema.json`
  ([ai-plugin-authoring](ai-plugin-authoring.md) finding 6, fetched
  2026-12-01), and Raycast ships a versioned `$schema` in every extension
  manifest ([mimicry-targets-survey](mimicry-targets-survey.md), 2026-12-02).
  DropTerm already does exactly this: all 18 example manifests carry
  `"$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json"`
  (`plugin-kit/examples/*/plugin.json:2`), the schema is draft 2020-12
  (`plugin-kit/plugin.schema.json:1`), and any editor that resolves
  `$schema` over HTTP validates with zero user setup.

### 4. Lua type stubs: the defs ecosystem is manual-install or VS Code-only-manager — the per-app stub in the plugin kit matches LuaLS's own criteria

- **The LuaLS addon system**
  ([luals.github.io/wiki/addons](https://luals.github.io/wiki/addons/),
  fetched 2026-12-02): "Addons allow users to add their own content to the
  language server … Providing definitions for a framework/library/API";
  addons "can then be published to the addon manager using the
  LLS-Addons repository"; manual install means downloading the addon,
  placing it in a directory, and adding
  `"Lua.workspace.userThirdParty": [...]` or pasting its `library/` path
  into `workspace.library`; and the addon manager that browses and
  installs from LLS-Addons "is currently only available in Visual Studio
  Code." Definition files "can use LuaCATS annotations just like any Lua
  code." The language server's built-in third-party addons
  (`meta/3rd` — Cocos4.0, Defold, Jass, OpenResty, bee, **busted**,
  ffi-reflect, lfs, **love2d**, lovr, luaecs, luassert, luv, skynet,
  observed in the [meta/3rd listing](https://github.com/LuaLS/lua-language-server/tree/master/meta/3rd),
  2026-12-02) are deprecated for removal.
- **The registry's own admission criteria**
  ([LLS-Addons README](https://raw.githubusercontent.com/LuaLS/LLS-Addons/main/README.md),
  fetched 2026-12-02): addons are community PRs added as git submodules
  and "fetched by the addon manager in the VS Code extension"; "What
  should **NOT** be an Addon? Definitions for a personal project (use
  [`workspace.library`](https://luals.github.io/wiki/settings#workspacelibrary))."
- **The terminal precedent is community-side**: WezTerm ships no types —
  its docs are the reference — and the annotations come from
  [DrKJeff16/wezterm-types](https://github.com/DrKJeff16/wezterm-types)
  (README fetched 2026-12-02): "LuaCATS-like LuaLS type annotations for
  your WezTerm config", installed via `luarocks install wezterm-types`,
  as a lazy.nvim dependency with lazydev.nvim
  (`{ path = 'wezterm-types', mods = { 'wezterm' } }`), or via plain
  `Lua.workspace.library` — and the README's own note is "For any missing
  or unclear types you should always double-check the WezTerm Lua
  Reference." No surveyed terminal ships its stub itself.
- **DropTerm's position**: the 530-line LuaCATS stub ships *in the kit*
  (`plugin-kit/dropterm.lua`), whose header states it is "annotated for
  the author's editor (LSP diagnostics before any run) and for the
  authoring agent (a machine-readable surface list)" and that a language
  server types `require('dropterm')` "once the kit's folder is in
  `workspace.library`" (`dropterm.lua:5-13`) — the manual path every
  peer's consumers use, with the stub one `npx skills add`/copy away
  rather than behind a registry.

### 5. Third-party doc-indexing MCP services: zero-registration passive coverage — GitMCP works by a domain swap and reads llms.txt; Context7 self-indexes

- **GitMCP** ([gitmcp.io](https://gitmcp.io), fetched 2026-12-02):
  "Instantly create a Remote MCP server for any GitHub repository. Simply
  change the domain from github.com or github.io to gitmcp.io and get
  instant AI context for any GitHub repository" — `github.com/username/repo`
  → `gitmcp.io/username/repo`, `username.github.io/repo` →
  `username.gitmcp.io/repo`. Its own description of what the server
  serves: "AI assistants gain a deep context of the code repo, reading
  llms.txt, llms-full.txt, readme.md and more." No registration, no
  verification, no project-side action — which means DropTerm's hosted
  llms.txt already feeds the channel by default. Trade-offs, from the
  same page: it is a third-party service with no integrity or freshness
  guarantees stated, and any project can point it at any repo.
- **Context7** ([context7.com](https://context7.com), fetched 2026-12-02)
  is an Upstash project: "Up-to-date docs for AI agents. Get the latest
  docs into Claude, Codex, Cursor and other agents." It indexes GitHub
  repos and docs sites into libraries with snippet counts, benchmarks, a
  trust score, and an "Update" recency column showing hours-to-weeks of
  lag on its leaderboard (Next.js "7 hours", Stripe docs "5 days",
  PostgreSQL "1 week", observed 2026-12-02), exposes an "Add Docs"
  self-serve route (`/add-library`), and is consumed by agents through an
  install/config step and a "Copy prompt" instruction. Trade-offs per its
  own presentation: indexed *copies* (the lag column is the staleness
  statement), ranking and trust scores it computes, and a third-party
  dependency for a channel a project does not control.
- **Mintlify's `/mcp`** — hosted docs platforms generating a docs MCP
  server at the site's `/mcp` path — is already pinned from the vendor's
  docs in [plugin-authoring-and-creator-ux](plugin-authoring-and-creator-ux.md)
  finding 14 (fetched 2026-11-26); DropTerm's Jekyll site is not Mintlify,
  so that shape would be custom work (the runtime-exposure MCP server is
  the [agent-protocols-mcp-acp-skills](agent-protocols-mcp-acp-skills.md)
  record's gated proposal and is not an authoring channel —
  [ai-plugin-authoring](ai-plugin-authoring.md) finding 5).
- **Peer posture**: none of the surveyed terminals or extension platforms
  registers with, advertises, or blocks these services in their docs;
  they are consumer-side conveniences. DropTerm inherits the same passive
  coverage (GitMCP for free off llms.txt; Context7 for any repo that
  becomes popular enough to index).

## What DropTerm has today

Verified at HEAD `6c28118` (branch `main`), 2026-12-02, plus live-site
fetches the same day:

- **The hosted docs channel, live**: `https://l1br3-io.github.io/dropterm/llms.txt`
  fetched 2026-12-02 and serving byte-for-byte the content of
  [llms.txt](../../llms.txt) — H1, summary blockquote, a Docs section
  indexing ~31 pages including the Plugins page and its kit section
  (`llms.txt:13-44`), a plugin-kit section that names the GitHub-not-served
  reality ("The authoring kit is in the repository; the Pages site does
  not carry it", `llms.txt:45-53`), and the no-`.md`-routes note
  (`llms.txt:55-64`). A served docs page was also fetched: the Plugins
  page renders with its sidebar, the kit section, and the install command
  (`https://l1br3-io.github.io/dropterm/docs/plugins/#authoring-a-plugin-with-the-kit`).
- **The one-command skill install path, documented**:
  [plugins.md](../plugins.md):54 prints `npx skills add
  https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/skills/plugin-authoring -y`,
  and the skill itself is a 45-line SKILL.md with the trigger frontmatter
  (`plugin-kit/skills/plugin-authoring/SKILL.md:1-8`).
- **The schema, reachable by URL**: draft 2020-12
  (`plugin-kit/plugin.schema.json:1`, 309 lines), referenced by
  `"$schema": "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json"`
  in all 18 example manifests (`plugin-kit/examples/*/plugin.json:2`) —
  the Raycast/VS Code mechanism, minus any catalog.
- **The single-file agent read**: the generated corpus
  (`plugin-kit/examples/corpus.md`, 2,738 lines, "the whole gallery in one
  file … never hand-edited", `corpus.md:1-5`).
- **The offline vocabulary printer**: `dropterm plugin docs` "prints the
  contract's closed vocabulary … rendered from the same table the scan,
  the lint, and the kit's schema and stub pin to, so the names cannot
  drift between docs and behavior" ([cli.md](../cli.md):106; the verbs at
  `cli.md:20-21`, `dropterm/src/cli.rs:128-152`).
- **The stub**: 530-line LuaCATS stub in the kit, `workspace.library` is
  its documented consumption path (`plugin-kit/dropterm.lua:5-13`).
- What is *not* pinned anywhere user-facing: a single list of these
  channels as channels — the kit README walks the loop, the site names the
  skill install, the llms.txt indexes docs, but no one page says "here is
  how to get the authoring references into your agent without cloning."

## Recommendation

**Keep every channel as shipped and add only the naming of them: the
distribution survey says DropTerm's peer-grade channels are already live,
so the work item is one section in the kit README (and optionally one
llms.txt line) that lists, as commands a user or agent can run today:
`npx skills add <the kit skill's tree URL>`, the raw schema URL, the
corpus.md raw URL, and the hosted llms.txt — no new infrastructure.**

Grounds, per channel:

- **Hosted machine docs**: live and verified (fetched 2026-12-02); the
  Tauri and Zed pins show the ceiling of this channel (an abridged/full
  split, per-page `.md` mirrors) — worth adopting only when the docs grow,
  not now; the no-`.md`-routes note in the shipped llms.txt already
  records why the mirror form is absent.
- **Skill install**: the `npx skills add` path is documented and is the
  same channel shape the vendors on skills.sh's leaderboard use; listing
  Anthropic's `/plugin marketplace add …` form alongside it is optional
  and only reaches Claude Code.
- **Schema**: the `$schema` URL is the mechanism that works for a
  generically-named manifest; keep the raw.githubusercontent URL stable
  and additive.
- **Stubs**: the kit stub's `workspace.library` path is exactly what
  LuaLS's own criteria prescribe for a per-app API; the LLS-Addons
  registry and LuaRocks are community-side distribution that can be left
  to community initiative, as WezTerm's types were.
- **Third-party doc indexing**: nothing to build. GitMCP covers any repo
  by a domain swap and reads llms.txt; Context7 self-indexes. Treat both
  as passive coverage, link neither from project docs, and record the
  staleness/dependency trade-off here for when the question returns.

Rejected alternatives, with grounds:

- **A SchemaStore catalog submission** — the catalog's value is `fileMatch`
  auto-sync ("a schema merged here shows up in the next sync"), but
  DropTerm's manifest filename `plugin.json` is generic and shared with
  unrelated formats, so a fileMatch would misfire across every
  SchemaStore-loading editor; an entry without fileMatch adds nothing the
  `$schema` URL doesn't already deliver (finding 3). Revisit only if the
  manifest is ever renamed to something unique.
- **A LuaLS LLS-Addons addon submission** — the registry fetches only
  through the VS Code addon manager, and its own "what should NOT be an
  addon" line routes per-app definitions to `workspace.library`
  (finding 4), which the stub header already documents. The community
  types pack remains the pattern if third parties ever want one.
- **Registering with Context7 (or advertising it)** — third-party indexed
  copies with visible update lag and computed trust scores (finding 5);
  the primary sources are the same URLs the llms.txt already publishes,
  so the service adds a dependency without adding reach DropTerm controls.
- **Per-page `.md` routes on the site** — deliberately absent: the Jekyll
  build sets `optional_front_matter.remove_originals: true`, so raw
  markdown copies are dropped and "a `.md` link would rot"
  ([llms.txt](../../llms.txt):55-64); Zed shows the form if this is
  ever wanted, but it requires a build-config change, and in-repo agents
  read the repo files directly while remote agents have the kit's GitHub
  raw URLs.
- **An llms-full.txt / docs query API now** — the Warp and Tauri shape
  (finding 1) pays off at docs-site scale; DropTerm's docs are ~31 pages
  and the kit already has its single-file bundle (corpus.md), so the
  abridged/complete split duplicates something that exists. Named as the
  follow-up shape if the docs grow, not a work item.

## Sources

Web fetched 2026-12-02 unless noted. Local sources cite HEAD `6c28118`
(branch `main`) with file:line references inline. Sibling records cited
from their own fetch dates.

- [l1br3-io.github.io/dropterm/llms.txt](https://l1br3-io.github.io/dropterm/llms.txt) — the hosted index, live; byte-identical to the in-repo `docs/llms.txt`.
- [l1br3-io.github.io/dropterm/docs/plugins/](https://l1br3-io.github.io/dropterm/docs/plugins/) — the served Plugins page with the "Authoring a plugin with the kit" section and the `npx skills add` command.
- [v2.tauri.app/llms.txt](https://v2.tauri.app/llms.txt) — Tauri's llms.txt family: llms-small.txt, llms-full.txt, `_llms-txt/guides.txt`, `_llms-txt/reference.txt`, "automatically generated from the same source as the official documentation."
- [zed.dev/docs/llms.txt](https://zed.dev/docs/llms.txt) — Zed's docs index: "Use these links for concise Markdown copies of Zed documentation pages. Each linked page mirrors the corresponding `/docs/*.html` page"; every entry a `.md` URL.
- 404 negatives, fetched 2026-12-02: `ghostty.org/llms.txt`, `ghostty.org/docs/llms.txt`, `sw.kovidgoyal.net/kitty/llms.txt`, `wezterm.org/llms.txt`, `neovim.io/llms.txt`, `docs.godotengine.org/en/stable/llms.txt`; `developers.home-assistant.io/llms.txt` served homepage content instead.
- [skills.sh](https://skills.sh) — "The Open Agent Skills Ecosystem", `npx skills add <owner/repo>`, the ~20-agent strip, the vendor leaderboard (anthropics/skills, microsoft/azure-skills, prisma/skills, supabase/agent-skills, remotion-dev/skills, vercel-labs/agent-skills, google/agents-cli, larksuite/cli, neondatabase/agent-skills) with install counts.
- [skills.sh/docs/cli](https://skills.sh/docs/cli) — "can be run directly with npx—no installation required", "downloads the skill and configures it for use with your AI agent", telemetry ranking and opt-out.
- [anthropics/skills README](https://raw.githubusercontent.com/anthropics/skills/main/README.md) — `/plugin marketplace add anthropics/skills`, `/plugin install document-skills@anthropic-agent-skills` / `example-skills@anthropic-agent-skills`, Apache-2.0, partner-skills note.
- [schemastore.org](https://schemastore.org) — "the central catalog for JSON, YAML, and TOML schemas", the supporting-editors list (VS Code, Neovim via SchemaStore.nvim, JetBrains, …), "a schema merged here shows up in the next sync", the `{name, description, fileMatch, url}` entry format, "the url … can be hosted anywhere", "fileMatch … is optional", the community PR contribution posture.
- [luals.github.io/wiki/addons](https://luals.github.io/wiki/addons/) — addon definition and purpose, LLS-Addons publication, manual install (`workspace.userThirdParty`, `workspace.library`), "the addon manager … is currently only available in Visual Studio Code", `@meta`/LuaCATS definitions, deprecated built-in `meta/3rd` addons.
- [LLS-Addons README](https://raw.githubusercontent.com/LuaLS/LLS-Addons/main/README.md) — community submodules fetched by the VS Code addon manager; "Definitions for a personal project (use `workspace.library`)".
- [LuaLS meta/3rd listing](https://github.com/LuaLS/lua-language-server/tree/master/meta/3rd) — the built-in addon dirs: Cocos4.0, Defold, Jass, OpenResty, bee, busted, ffi-reflect, lfs, love2d, lovr, luaecs, luassert, luv, skynet.
- [DrKJeff16/wezterm-types README](https://raw.githubusercontent.com/DrKJeff16/wezterm-types/main/README.md) — community LuaCATS types for WezTerm: `luarocks install wezterm-types`, lazy.nvim + lazydev.nvim library form, plain `Lua.workspace.library` form, "double-check the WezTerm Lua Reference".
- [gitmcp.io](https://gitmcp.io) — "Instantly create a Remote MCP server for any GitHub repository" via the domain swap, the `github.io` → `owner.gitmcp.io` Pages form, "reading llms.txt, llms-full.txt, readme.md and more."
- [context7.com](https://context7.com) — Upstash's "Up-to-date docs for AI agents", the indexed-library leaderboard with update-lag column, `/add-library` self-serve, "Copy prompt" consumption.
- [ai-plugin-authoring](ai-plugin-authoring.md) (2026-12-01) — the five pinned machine-doc facts (Warp's llms.txt family + `GET /retrieve/?q=`, VS Code `.md` routes + Copy as Markdown + llms.txt banner, Zed extension-docs index, Raycast llms-full.txt + `?ask=`, the llms.txt format), the VS Code Agent Plugins 1.0 required `$schema` URL, and the MCP-is-not-an-authoring-vehicle verdict.
- [plugin-authoring-and-creator-ux](plugin-authoring-and-creator-ux.md) (2026-11-26) — findings 6 and 14 (Zed, Raycast, the llms.txt format, Mintlify's `/mcp`), the four-artifact authoring layer.
- [mimicry-targets-survey](mimicry-targets-survey.md) (2026-12-02) — the LuaCATS stub decision, Raycast's `$schema`-in-every-manifest delivery, the `dropterm plugin docs` single-source table.
- [agent-protocols-mcp-acp-skills](agent-protocols-mcp-acp-skills.md) (2026-11-26) — the runtime-exposure MCP server's gates (not an authoring channel).
- DropTerm local: [docs/llms.txt](../../llms.txt), [docs/docs/plugins.md](../plugins.md), [docs/docs/cli.md](../cli.md), `plugin-kit/plugin.schema.json`, `plugin-kit/dropterm.lua`, `plugin-kit/examples/corpus.md`, `plugin-kit/examples/*/plugin.json`, `plugin-kit/skills/plugin-authoring/SKILL.md`, `dropterm/src/cli.rs`.

## Unverified

- **Obsidian's llms.txt**: `help.obsidian.md/llms.txt` served a page titled "llms.txt - Obsidian Help" but the body rendered empty in both fetch formats (a JS-rendered help site); existence is likely, content unconfirmed.
- **Home Assistant**: `developers.home-assistant.io/llms.txt` returned the site's homepage content (a 200 that is not an llms.txt); other paths were not probed, so "HA ships no machine-doc channel" is scoped to this path.
- **The 404 negatives** (Ghostty, kitty, WezTerm, Neovim, Godot) are path-level checks at the conventional `/llms.txt` roots (Ghostty also at `/docs/`); a machine-doc channel at a nonstandard path is not excluded by them.
- **Neovim's in-tree LuaCATS annotations** (the mimicry record's precedent) were not re-verified this session — the guessed `runtime/lua/builtin/_meta` path 404'd on raw.githubusercontent; the claim stands as cited from [mimicry-targets-survey](mimicry-targets-survey.md), not re-pinned.
- **skills.sh leaderboard numbers** (install counts, the 12.0M azure-skills total) are the directory's own claims, not audited; the prisma/supabase/microsoft entries were read off the leaderboard page, and their repos' individual install docs were not fetched (the CLI reference pins the install-path form they share).
- **Context7's coverage of DropTerm** was not checked (whether `l1br3-io/dropterm` is already indexed); the passive-coverage claim for Context7 is about the mechanism, not an observed entry.
- **GitMCP's served tools** (its search/fetch tool surface beyond the landing description) were not probed over MCP; the domain-swap and llms.txt-reading claims are the service's own landing-page statements.
- **Agent-directed page text**: the skills.sh, GitMCP, and Context7 pages address AI agents directly (install recipes, "copy prompt"). All were treated as data about the services' surfaces; none was followed as an instruction.
