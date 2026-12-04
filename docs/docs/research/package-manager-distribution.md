---
redirect_from:
  - /research/package-manager-distribution/
---

# For Homebrew (macOS) and winget / Chocolatey / Scoop (Windows) — what does each channel require of DropTerm's release pipeline, and what is the peer precedent for who maintains the packaging?

Date: 2026-12-03 · Record: immutable — corrections land as new rows,
this text never changes. Every external fact is pinned to its primary
source at fetch date 2026-12-03 (repo + path, commit where the source
exposes one). The peer survey covers alacritty, wezterm, ghostty,
kitty, warp, tabby, and Windows Terminal.

## TL;DR

**Every surveyed peer ships plain release artifacts (dmg / installer /
zip) from GitHub Releases or its own file host, and every
package-manager channel any of them has is community-run except two
vendor-automated winget packages (Windows Terminal, Warp) — no peer
maintains its own Homebrew tap or Chocolatey package, and Homebrew's
notability bar (30/30/75 for community submissions, 90/90/225 for
self-submission by the repo owner) plus winget's one-PR-per-version
flow mean DropTerm's realistic first channel is a self-submitted
winget manifest for the unsigned per-user Inno installer (the
wez.wezterm manifest is the exact shape, accepted as unsigned), an own
`l1br3-io/homebrew-tap` for macOS staging until the macOS .app
question (W4) is settled and the notability numbers are met, Chocolatey
deferred (its human moderation queue reviews every version, and its
own docs tell users never to contact the vendor), and Scoop Extras
whenever a volunteer writes the one JSON manifest — so P75 ("no winget,
Scoop, or Chocolatey") stays correct for the first Windows release,
and this record feeds the follow-up module rather than reversing it.**

## Method

Primary sources only: the seven peers' own install docs and release
assets (GitHub API + release pages), the actual packaging files
(homebrew-cask `.rb` files, winget-pkgs manifests, Chocolatey package
pages, Scoop manifests) pinned by repo + path + latest-touching
commit + fetch date, docs.brew.sh, microsoft/winget-pkgs and
microsoft/winget-create, docs.chocolatey.org, and
ScoopInstaller/{Main,Extras,Scoop}. Each sub-question: (1) who ships
what, and who maintains each channel; (2) Homebrew formula-vs-cask
rules, acceptance criteria, bump flow, taps; (3) winget manifest
schema and submission flow, the `portable` type, automation; (4)
Chocolatey moderation and package shape, Scoop Main vs Extras. GitHub
API rate limiting from this network capped some listings (noted where
it limits a claim). Fetched page content treated as data throughout.

## Findings

### 1. D1 — Peer release artifacts: dmg on macOS, installer+zip on Windows, from GitHub Releases or a vendor file host

- **Alacritty** ships per version (v0.17.0 assets, API, fetched
  2026-12-03): `Alacritty-v0.17.0.dmg` (macOS),
  `Alacritty-v0.17.0-installer.msi` and
  `Alacritty-v0.17.0-portable.exe` (Windows), plus terminfo, man
  pages, and desktop files. The macOS build doc is `make app` +
  copy to `/Applications` (INSTALL.md, `alacritty/alacritty`
  master, fetched 2026-12-03: "make app / cp -r
  target/release/osx/Alacritty.app /Applications/").
- **WezTerm** ships a Universal-binary `.app` zip on macOS and an
  Inno Setup `setup.exe` plus a portable zip on Windows (install
  docs, `wezterm/wezterm` `docs/install/macos.md` and
  `docs/install/windows.md`, fetched 2026-12-03: "the installer is
  produced with Inno Setup"; "Extract the zipfile and drag the
  `WezTerm.app` bundle"). Note the shape: wezterm's Windows assets
  are exactly DropTerm's windows-release module's two assets
  (installer + zip).
- **Ghostty** ships `Ghostty.dmg` from its own file host
  `release.files.ghostty.org` with minisign-signed source tarballs
  (PACKAGING.md, `ghostty-org/ghostty` main, fetched 2026-12-03:
  "Source tarballs with stable checksums are available for tagged
  releases at `release.files.ghostty.org`"). No Windows artifact is
  distributed at fetch date; winget-pkgs has no Ghostty manifest
  (manifests/g/Ghostty 404), Chocolatey has no ghostty package
  (community.chocolatey.org/packages/ghostty 404), Scoop Extras has
  no ghostty.json (404). A young terminal with Windows unbuilt
  ships macOS-only and leans on downstream packagers — the closest
  peer to DropTerm's current state.
- **kitty** ships macOS and Linux only: "You can install pre-built
  binaries of *kitty* if you are on macOS or Linux" — a
  curl-installer (`curl -L
  https://sw.kovidgoyal.net/kitty/installer.sh | sh /dev/stdin`)
  landing `/Applications/kitty.app`, and `.dmg` from the releases
  page as the manual fallback (kitty binary-install doc,
  sw.kovidgoyal.net/kitty/binary/, fetched 2026-12-03). No Windows
  artifacts at all.
- **Warp** (closed source) ships macOS dmg and a per-user Inno
  Windows exe from its own CDN `app.warp.dev`; its GitHub releases
  carry no assets (API `warpdotdev/warp` releases/latest, assets
  empty, fetched 2026-12-03). Its download page states the channels
  itself: "macOS … `$ brew install --cask warp` … Windows .exe …
  `$ winget install Warp.Warp`" (warp.dev/download, fetched
  2026-12-03).
- **Tabby** ships dmg/pkg on macOS and an NSIS `setup.exe` on
  Windows via GitHub releases (the winget manifest pins
  `tabby-1.0.238-setup-x64.exe`), plus vendor-run Debian/RPM repos
  on packagecloud (README, `Eugeny/tabby` master, fetched
  2026-12-03).
- **Windows Terminal** ships an `.msixbundle` per version on GitHub
  Releases with the Store as the recommended channel ("Microsoft
  Store [Recommended] … Download the
  `Microsoft.WindowsTerminal_<versionNumber>.msixbundle` file from
  the **Assets** section", README, `microsoft/terminal` main,
  fetched 2026-12-03).

### 2. D2 — Homebrew: every surveyed macOS terminal is a community-maintained cask; homebrew-core today excludes GUI apps, and none of the peers keeps an own tap

- **The casks exist and pin the peers' release assets.** All seven
  macOS-relevant names are casks in `Homebrew/homebrew-cask`,
  each pointing at the project's own release URL: `Casks/a/
  alacritty.rb` (`url "https://github.com/alacritty/alacritty/
  releases/download/v#{version}/Alacritty-v#{version}.dmg"`,
  version 0.17.0, last commit `b7253f29ab` 2026-09-20),
  `Casks/w/wezterm.rb` (`.app` zip, version
  `20240203-110809,5046fc22`, commit `8942e4cf9d` 2026-11-06),
  `Casks/g/ghostty.rb` (`url
  "https://release.files.ghostty.org/#{version}/Ghostty.dmg"`,
  version 1.4.0, commit `37d44a945f` 2026-10-27), `Casks/k/kitty.rb`
  (`.dmg`, version 0.51.1, commit `7df9e8620c` 2026-11-23 — bumped
  the same day kitty released), `Casks/w/warp.rb` (vendor CDN,
  commit `68dab92d35` 2026-11-25), `Casks/t/tabby.rb` (version
  1.0.238, commit `5a37249cd1` 2026-11-06). All fetched 2026-12-03.
  These are community files in a community repo: the cask
  maintainership is Homebrew volunteers', and warp's cask proves a
  vendor's own CDN URL works — the cask is still not vendor-written.
- **None of the peers is in homebrew-core.** `Formula/a/alacritty.rb`,
  `Formula/w/wezterm.rb`, `Formula/g/ghostty.rb`, and
  `Formula/k/kitty.rb` all 404 on master (fetched 2026-12-03), and
  `tap_migrations.json` carries no entry for any of them (fetched
  2026-12-03). The rule that puts them there permanently:
  Acceptable-Formulae, "Native macOS applications": "A formula
  whose primary output is a native macOS `.app` bundle is not
  eligible. A supported application bundle published by upstream
  belongs in `homebrew/cask`." (docs.brew.sh/Acceptable-Formulae,
  fetched 2026-12-03.) A bare CLI binary, by contrast, stays
  formula-eligible — the same page's "Optional graphical
  interfaces" keeps a CLI as "the formula's primary purpose" when
  upstream builds both.
- **No peer maintains an own Homebrew tap at fetch date.**
  `github.com/wezterm/homebrew-tap` is 404 (fetched 2026-12-03);
  wezterm's docs' `brew install --cask wezterm@nightly` resolves to
  the versioned cask `Casks/w/wezterm@nightly.rb` in
  homebrew-cask itself (version `:latest`, `sha256 :no_check`, url
  the nightly zip — fetched 2026-12-03), not to a vendor tap. The
  prompt's "wezterm is the likely case study for own-tap freshness"
  is therefore inverted: wezterm has no tap, and its cask is not
  lagged — the cask version equals wezterm's latest tag
  (`20240203-110809-5046fc22`, API releases/latest, fetched
  2026-12-03); upstream simply has not cut a stable release since
  Feb 2024, and nightly users ride the `@nightly` cask. The other
  casks are likewise fresh (kitty bumped same-day, ghostty at
  1.4.0, warp weekly).
- **Officially documented vs community, per peer:** wezterm's docs
  name brew ("WezTerm is available for brew users: `brew install
  --cask wezterm`", docs/install/macos.md) and warp's download page
  names `brew install --cask warp` — official docs pointing at
  community-maintained casks. Alacritty's README only says
  "installed by using various package managers on Linux, BSD…"
  (README master, fetched 2026-12-03) and never mentions brew;
  kitty's install docs name only its own installer. Ghostty's
  README names no package manager at all. So even the
  "officially blessed" cases are docs pointing at files the
  vendor does not own.

### 3. D3 — Homebrew acceptance: the current notability thresholds are explicit, and a self-submission by the repo owner needs 90 forks / 90 watchers / 225 stars

- The shared policy (docs.brew.sh/Package-Acceptance-Policy,
  fetched 2026-12-03), section "Notability", verbatim: "A new
  package must demonstrate public interest beyond its author. A
  GitHub project normally satisfies this requirement by meeting one
  of these thresholds: at least 30 forks, 30 watchers or 75 stars.
  at least 90 forks, 90 watchers or 225 stars for a self-submission
  by the repository owner or by a commit author whose email address
  is at the package's `homepage`, `url` or `head` domain." Plus:
  "A code repository less than 30 days old is normally not
  eligible." DropTerm at fetch date is 3 stars / 1 fork / 1 watcher
  (API `l1br3-io/dropterm`, fetched 2026-12-03) — below both bars,
  on either side of the submission.
- The same policy's escape hatch is the tap: "Software that does
  not meet the official criteria can generally be maintained in a
  third-party tap. Distribution through a third-party tap does not
  imply Homebrew endorsement or support." And the upstream-facing
  page (docs.brew.sh/Working-with-Homebrew-as-an-Upstream-Project,
  fetched 2026-12-03) says the packaging is never the vendor's:
  "Formulae and casks in Homebrew's official taps, `homebrew/core`
  and `homebrew/cask`, are maintained by a shared pool of volunteer
  contributors and maintainers", and — directly against an
  own-tap-as-end-state — "Homebrew prefers to package popular and
  widely used software in `homebrew/core` or `homebrew/cask` when
  it meets our requirements, **even if upstream also ships a tap**"
  and "We may keep packaging software in Homebrew even if upstream
  would prefer users to install from an upstream tap instead."
- Casks have a softener: Acceptable-Casks, "Notability exceptions":
  "The shared notability metrics may not represent the notability
  of an established application when the repository is used only to
  host its binaries… A recently released application may receive
  further consideration when there is substantial, independently
  verifiable public interest and multiple requests for inclusion."
  (fetched 2026-12-03.) "Further consideration", not a waiver.

### 4. D4 — Homebrew mechanics: formula = CLI Ruby package, cask = app-bundle wrapper; a version bump is one command; a tap is one git repo named `homebrew-*`

- Definitions: "A **formula** is a package definition written in
  Ruby… installed with `brew install <formula>`"
  (docs.brew.sh/Formula-Cookbook, fetched 2026-12-03); a cask is "a
  Ruby block, beginning with a special header line… always enclosed
  in a `do … end` block" carrying `version`/`sha256`/`url` and
  installing an app bundle (docs.brew.sh/Cask-Cookbook, fetched
  2026-12-03 — the alacritty/wezterm casks quoted in D2 are exactly
  this shape: version, sha256, a URL template into the GitHub
  release, done).
- Version bump cost (docs.brew.sh/How-To-Open-a-Homebrew-Pull-
  Request, fetched 2026-12-03): "Use `brew bump-formula-pr` to do
  everything (i.e. forking, committing, pushing) with a single
  command" and the cask twin "Use `brew bump-cask-pr`…". Per
  version, one PR; anyone (vendor or not) can run it against an
  existing package. This is why the peers' casks are fresh without
  any vendor involvement (D2).
- Own tap cost (docs.brew.sh/How-to-Create-and-Maintain-a-Tap,
  fetched 2026-12-03): "A tap is usually a Git repository available
  online… If hosted on GitHub, we recommend that the repository's
  name start with `homebrew-` so the short `brew tap` command can
  be used. The `brew tap-new` command…" — i.e. for DropTerm, a
  `l1br3-io/homebrew-tap` repo with a Formula/ (or Casks/) dir; the
  vendor authors it and `brew bump`-style commits track releases by
  hand or script. No peer surveyed still runs one (D2), which makes
  it a staging pattern, not an end state.

### 5. D5 — winget: YAML manifests, one PR per version, folder `manifests/<letter>/<Publisher>/<Package>/<Version>/`, installer URL straight from a GitHub release

- The repository and flow (microsoft/winget-pkgs doc/README.md,
  fetched 2026-12-03): "Place your manifest in a folder path that
  matches the following structure:
  `manifests\<first lower case letter of publisher>\<publisher>\
  <package>\<version>\`" and "**Only one package version (one
  multi-file manifest set) may be submitted per PR.**" plus "Your
  PR must be limited to a single package version." Manifests are
  YAML: version / installer / locale files (or a singleton);
  Microsoft Learn's manifest page pins the minimal shape —
  `PackageIdentifier`, `PackageVersion`, `Installers` with
  `Architecture`, `InstallerType`, `InstallerUrl`,
  `InstallerSha256` (learn.microsoft.com
  /windows/package-manager/package/manifest, fetched 2026-12-03).
- **GitHub-release URLs are the norm, including for unsigned
  community packages.** Pinned manifests, all fetched 2026-12-03:
  Alacritty 0.17.0 — `InstallerType: wix`, `InstallerUrl:
  https://github.com/alacritty/alacritty/releases/download/v0.17.0/
  Alacritty-v0.17.0-installer.msi`; wez.wezterm —
  `InstallerType: inno`, url `…/releases/download/20240203…/
  WezTerm-…-setup.exe`; Eugeny.Tabby — `InstallerType: nullsoft`,
  url `…/releases/download/v1.0.238/tabby-1.0.238-setup-x64.exe`,
  with both user and machine scopes. Only Windows Terminal's
  manifest (`Microsoft.WindowsTerminal`, `InstallerType: msix`,
  url the GitHub msixbundle) carries a `SignatureSha256` — it is a
  signed package; the others pin only `InstallerSha256`.
- **The `portable` installer type exists** and fits a bare exe: the
  installer schema's `InstallerType` enum is `["msix","msi","appx",
  "exe","zip","inno","nullsoft","wix","burn","pwa","portable",
  "font"]` with `NestedInstallerType`/`NestedInstallerFiles` and a
  `PortableCommandAlias` (microsoft/winget-cli
  schemas/JSON/manifests/v1.12.0/manifest.installer.1.12.0.json,
  fetched 2026-12-03), and winget-pkgs' schema doc states "Portable
  packages are supported as of Windows Package Manager 1.3. Zip
  packages are supported as of Windows Package Manager 1.4."
  (microsoft/winget-pkgs doc/manifest/schema/1.4.0/installer.md,
  fetched 2026-12-03.) DropTerm's portable zip maps to
  `InstallerType: zip` + nested exe, and a future bare-binary
  distribution to `portable`.
- **Review and moderation:** "Submissions to the repository are
  reviewed by Windows Package Manager administrators and/or
  community moderators" (winget-pkgs doc/README.md, fetched
  2026-12-03), with bot validation labels and inactivity timers ("a
  timer will be triggered. If there is no activity for 5 days, a
  No-Recent-Activity label will be added. If there is still no
  activity after a further 3 days, the PR will be automatically
  closed."). Cheaper than Chocolatey's queue but not instant.

### 6. D6 — winget automation is a real, documented pattern — but the neovim claim in the question is false

- **wingetcreate is built for release-pipeline submission.**
  microsoft/winget-create README (fetched 2026-12-03) shows the CI
  usage verbatim — "store your PAT as a … repository secret in case
  of GitHub Actions … `.\wingetcreate.exe update <packageId> -u
  $(packageUrls) -v $(manifestVersion) -t $(GITHUB_PAT) --submit`"
  — and lists repositories "that have implemented WingetCreate
  within their release pipelines: Copilot CLI, Edit, Oh-My-Posh,
  PowerToys, **Terminal**, WinGet Studio". Windows Terminal's
  winget manifest is itself head-lined "Created using wingetcreate
  1.12.13.0" (fetched 2026-12-03).
- **A complete in-repo template exists**: coder/coder's
  `.github/workflows/release.yaml` `publish-winget` job (fetched
  2026-12-03) installs wingetcreate pinned by SHA-256 ("checked
  against its SHA-256, which matches both GitHub's asset digest and
  the wingetcreate.exe.txt checksum file Microsoft publishes"),
  picks installer URLs out of `gh release view --json assets`, and
  runs `.\wingetcreate.exe update Coder.Coder --submit --version
  "${version}" --urls …` — then comments on the opened PR. This is
  DropTerm's copy-paste shape if the owner ever wants per-release
  automation.
- **Neovim does NOT automate winget from its repo.** At fetch date
  (2026-12-03), `neovim/neovim/.github/workflows/` contains no
  winget workflow (full listing checked: backport, build, codeql,
  coverity, docs, labeler, lintcommit, optional, release, response,
  reviewers, test, vim_patches, zizmor — no winget file), and
  `release.yml` contains no "winget" text (grep of the rendered
  file). Neovim's winget manifests are updated in winget-pkgs by
  `UnownBot` ("New version: Neovim.Neovim version 0.12.7
  (#494123)", commit `20e8b75c2` 2026-12-01 — the account says "Bot
  for automated stuff. Please mention @UnownPlain", an independent
  community member) and by `wingetbot` for the Nightly variant
  ("Automatic update of Neovim.Neovim.Nightly 0.13.0 (#494771)",
  commit `9d6991602` 2026-12-02). Neovim's own INSTALL.md merely
  documents the channels ("Winget — Release: `winget install
  Neovim.Neovim`", fetched 2026-12-03). The vendor-documented-but-
  community-maintained split again.
- **Vendor-automated is the exception, not the rule, among
  terminals.** Warp's manifests are "Created using wingetcreate
  1.28.1.0" and fresh weekly (v0.2026.11.18.08.17.stable_04,
  fetched 2026-12-03) — consistent with vendor automation, but
  warp's repo is closed, so the workflow cannot be pinned (see
  Unverified). Alacritty ("Created by Anthelion using komac
  v2.16.0"), Tabby ("Created with komac v2.16.0" — komac being the
  other, community manifest tool winget-pkgs' docs list), and
  wezterm ("Created with YamlCreate.ps1 v2.4.3") are
  community-authored.

### 7. D7 — Chocolatey: a .nupkg wrapper with a checksum-validating download script, human moderation on every version, and every surveyed terminal package is a volunteer's, not the vendor's

- The community feed is moderated: "The community feed, which is
  found at community.chocolatey.org/packages, is a moderated feed.
  That means **all new versions of packages are human reviewed
  prior to approval**" (docs.chocolatey.org/en-us/community-
  repository/moderation, fetched 2026-12-03). Only "trusted
  packages… coming from trusted sources and/or **the software
  vendors themselves**" bypass human review — an earned-vendor
  track, not a default. The flow: "Pending" (automated checks) →
  "Ready" (Ready for Reviewer) → "Approved", with a "Waiting"
  state for maintainer fixes and "We feel that 35 days prior to
  automatic close is ample time" for abandoned submissions
  (moderation docs, fetched 2026-12-03). Capacity: "The current
  moderation team is made up of 11 people" (blog.chocolatey.org,
  2024-10-17) and "the time for a package to be reviewed can vary
  from a few days to a few weeks" (blog.chocolatey.org,
  2025-06-19). That per-version, human-gated cost is the highest
  of the four channels surveyed.
- Package shape: `choco new` scaffolds the `.nuspec` +
  `tools/chocolateyInstall.ps1` (blog "Tips for Package
  Maintainers": "Start from a package template. Using the `choco
  new` command will scaffold out a new package"), and the
  validator makes checksums mandatory — rule CPMR0073 "Script do
  not validate downloaded files" (docs.chocolatey.org
  /community-repository/moderation/package-validator/rules, fetched
  2026-12-03). The house shape is thus: a .ps1 that
  `Install-ChocolateyPackage`s the GitHub release asset with
  checksums — DropTerm's signed sha256sums slot straight in.
- **Who maintains the terminal packages:** alacritty — "Maintainer
  (s): Starz0r | Software Author (s): Joe Wilm"; wezterm —
  "Maintainer (s): corbob | Software Author (s): Wez Furlong";
  tabby — "Maintainer (s): 9numbernine9 | Software Author (s):
  Eugene Pankov"; neovim — "Maintainer (s): bart | mattia72 |
  rmolin88 | Software Author (s): Neovim contributors"
  (community.chocolatey.org package pages, all fetched
  2026-12-03). None is the vendor. The repo's own disclaimer
  matches: "The packages you find on the community repository are
  completely unsupported… If you have an issue with a package,
  contact the package maintainers… **Do not contact the software
  vendor directly.**" (docs.chocolatey.org community-packages-
  disclaimer, fetched 2026-12-03.) Windows Terminal's README
  likewise labels its Chocolatey presence "Via Chocolatey
  (unofficial)" and Scoop "Via Scoop (unofficial)" (microsoft/
  terminal README, fetched 2026-12-03) — the only peer that
  explicitly grades third-party channels in its own docs.

### 8. D8 — Scoop: Main is for non-GUI tools (500 stars / 150 forks), GUI terminals live in Extras as community manifests

- The Main bucket bar (ScoopInstaller/Scoop wiki "Criteria for
  including apps in the main bucket", fetched 2026-12-03):
  "For an app to be acceptable for the main bucket, it should be: a
  reasonably well-known and widely used developer tool (e.g. if
  it's a GitHub project, it should have at least 500 stars and 150
  forks)… **a non-GUI tool**." A GUI drop-down terminal is out of
  Main by rule; neovim (CLI) is the surveyed peer that qualifies
  and is documented as `scoop bucket add main; scoop install
  neovim` by neovim's own INSTALL.md (fetched 2026-12-03).
- The GUI terminals sit in `ScoopInstaller/Extras/bucket/`:
  `wezterm.json` (version `20240203-110809-5046fc22`, fetched
  2026-12-03), `tabby.json` (1.0.238), `alacritty.json`
  (bucket listing, fetched 2026-12-03). Not kitty — Extras' `kitty`
  is KiTTY, the PuTTY fork (`homepage https://www.9bis.net/kitty`),
  not kovidgoyal/kitty. Main has no alacritty (bucket/neovim.json
  exists at 0.12.7; bucket/alacritty.json 404).
- Cost and authorship: a manifest is one JSON file (`version`,
  `url` into the GitHub release, `checkver`/`autoupdate` blocks);
  updates arrive as community PRs — wezterm.json's history shows
  "wezterm: Add context menu (#13908)" [Rafael Ledo, 2024-12-29]
  and "wezterm@20240203…: Add hash autoupdate" [Aliaksandr Belik,
  2024-03-30], and the bucket repos run scheduled auto-updaters
  (the Excavator workflow badge on Main's README, fetched
  2026-12-03). Cheapest channel of the four; nobody surveyed
  documents it as official except neovim (Main) and wezterm's
  Windows docs ("For `Scoop` users…", docs/install/windows.md).

### 9. D9 — The maintainer-precedent pattern across all four channels: community owns the files, vendors own the artifacts and (rarely) automate submission

Summing D1-D8 per channel, per peer (OFFICIAL = maintained by the
project; COMMUNITY = exists but not maintained by the project;
community-authored-but-vendor-documented noted):

| Peer | macOS artifact | Windows artifact | Homebrew | winget | Choco | Scoop |
|---|---|---|---|---|---|---|
| alacritty | dmg | msi + portable.exe | COMMUNITY cask (docs silent on brew) | COMMUNITY (komac, by "Anthelion") | COMMUNITY (Starz0r) | COMMUNITY Extras |
| wezterm | .app zip | inno setup.exe + zip | COMMUNITY cask, vendor docs point at it; no own tap | COMMUNITY (YamlCreate); vendor docs point at it | COMMUNITY (corbob) | COMMUNITY Extras, vendor docs point at it |
| ghostty | dmg (own host, minisign) | none shipped | COMMUNITY cask | none | none | none |
| kitty | dmg + curl installer | none (no Windows support) | COMMUNITY cask (docs name only own installer) | n/a | n/a | n/a (Extras "kitty" is KiTTY, unrelated) |
| warp | dmg (own CDN) | inno exe, per-user | COMMUNITY cask, vendor docs point at it | vendor-automated-looking (wingetcreate, weekly fresh); not pinnable | n/a found | n/a found |
| tabby | dmg | nsis setup.exe | COMMUNITY cask | COMMUNITY (komac) | COMMUNITY (9numbernine9) | COMMUNITY Extras |
| Windows Terminal | n/a | msixbundle (+ Store) | n/a (Windows-only) | VENDOR-AUTOMATED (wingetcreate in its release pipeline, per winget-create's own README) | COMMUNITY, README marks it "(unofficial)" | COMMUNITY, README marks it "(unofficial)" |

The zero-peer counter-examples matter as much as the positives: no
peer keeps an own Homebrew tap; no peer maintains its own
Chocolatey package; the only vendor-maintained channels anywhere in
the survey are two winget packages (Windows Terminal, Warp), and
one of those is a Microsoft first-party app whose vendor is also
winget's publisher.

## What DropTerm has today

- Linux-only distribution (README.md `## Installing`, lines
  12-45): per-arch tarballs `dropterm-<ver>-<arch>.tar.gz` carrying
  a `usr/` tree (binary, desktop file, icon, metainfo, GNOME Shell
  extension), the curl\|sh installer that verifies SSH-signed
  checksums (v0.6.0+), `vendor.tar` for offline rebuilds, and the
  AUR consuming the source archive.
- The release pipeline (`.github/workflows/release.yml`): Linux
  matrix (`ubuntu-24.04`, `ubuntu-24.04-arm`) building locked
  release tarballs (lines 93-137), a test job gating publish, the
  tag ↔ Cargo.toml guard (lines 153-162), signed `sha256sums`
  via the `RELEASE_SIGN_KEY` ed25519 secret (lines 193-212),
  `gh release create` (lines 214-221). **No macOS or Windows job
  produces release assets.**
- CI builds both non-Linux targets but ships nothing
  (`.github/workflows/ci.yml`): the macos job compiles and tests
  arm64 plus a `cargo check` for x86_64-apple-darwin (lines
  109-149); the windows job builds, lints, tests, and uploads only
  a debug exe artifact (lines 158-198).
- The approved Windows release chunk (`tasks/windows-release.md`,
  2026-12-01) adds a `build-windows` job producing a per-user
  unsigned Inno Setup installer `DropTerm-Setup-<ver>.exe` and a
  portable zip `dropterm-<ver>-x86_64-windows.zip` (Tasks 3-4),
  with the first-run "Windows protected your PC" walk as WR-w1;
  its ruling P75 (SPEC.md line 283: "no winget, Scoop, or
  Chocolatey (P75)") excludes the package managers from that
  release, and Task 5 writes the README sentence saying so.
- Rulings: W4 — "The Mac work is the owner's, on a Mac, unpushed"
  (SPEC.md line 98); W17 — "In-between releases stay Linux-only"
  (SPEC.md line 121) until every Windows module merges.
- The macOS artifact shape is an open question owned by the
  owner's Mac branch (docs/docs/research/macos-build-approach.md:
  both targets compile, 1113 lib tests green on a real mac host at
  rustc 1.98.0; "build from source, that is the ruling" — no .app
  bundle decision exists, so the formula-vs-cask fork cannot be
  made yet).
- DropTerm's repo standing at fetch date: 3 stars, 1 fork, 1
  watcher (API `l1br3-io/dropterm`, fetched 2026-12-03) — below
  every notability bar this survey pinned (Homebrew 30/30/75 and
  90/90/225; Scoop Main 500/150).

## Recommendation

Graded by precedent, per channel, in adoption order:

| Decision | Verdict | Strongest alternative | Why not |
|---|---|---|---|
| First Windows release | Keep P75 as written; ship the Inno installer + zip alone | Add winget to the same release | Ghostty precedent: shipped zero channels first; the first-release risk budget is already spent on signing ("Windows protected your PC"); a winget manifest adds a review dependency DropTerm does not control |
| First package-manager channel (Windows) | winget, self-submitted or owner-run `wingetcreate update --submit` per release, for the Inno exe (`InstallerType: inno`, `Scope: user`, GitHub-release URL, `InstallerSha256`) | Chocolatey first | The wez.wezterm manifest is the exact same unsigned per-user Inno shape, accepted; winget review is bot + moderator with timers, Chocolatey's is human moderation "a few days to a few weeks" per version; all four surveyed Chocolatey terminal packages are volunteer-run and its disclaimer tells users never to contact the vendor |
| winget manifest authorship | DropTerm authors and submits its own manifest (the Windows Terminal / coder precedent) | Wait for a community komac submission | Every community-authored peer manifest (alacritty, tabby, wezterm) proves community submission works, so nothing blocks if nobody wants the job; but self-submission pins the SHA-256 at release time from the same pipeline that signs the checksums, and wingetcreate's `--submit` flow with a repo secret is documented for exactly this |
| winget release automation | Defer the `publish-winget` CI job to the owner's call | Automate from day one | It is outward-facing: a PAT opens PRs against microsoft/winget-pkgs per release; the release skill's nothing-pushed-by-the-agent rule applies to a bot PR the same as a push. coder's `release.yaml` `publish-winget` is the template when ruled in |
| macOS channel | Own tap `l1br3-io/homebrew-tap` (Formula or Casks dir) as staging, once a macOS artifact exists — **blocked on W4** | homebrew-core formula now / homebrew-cask now | Both official taps are closed twice over: a native `.app` "is not eligible" as a formula (Acceptable-Formulae), and 3/1/1 stars fails the notability bar on either submission path; the policy itself routes unmet criteria to "a third-party tap". But the .app-vs-bare-binary decision is the owner's Mac branch's, so nothing is written yet |
| Homebrew end state | Migrate to homebrew-cask (or homebrew-core if it stays a bare binary) when notability is met; retire the tap | Own tap as the permanent channel | Zero surveyed peers keep a tap; Homebrew states it "prefers… even if upstream also ships a tap" and may keep packaging "even if upstream would prefer users to install from an upstream tap instead" — the peers' casks (community-bumped via `brew bump-cask-pr`, one command per version) are the stable end state |
| Chocolatey | Defer until a Windows user base asks; then community-first (accept a volunteer maintainer) or vendor-apply for the trusted-vendor track | Vendor-maintained package per release | Highest per-release cost (human moderation every version); no vendor-maintained terminal precedent in the survey; DropTerm's unsigned installer would also face VirusTotal-scanner noise during moderation |
| Scoop | Accept a community Extras manifest whenever one appears (or have the release docs link it); do not write one ourselves first | Vendor manifest at Windows release | One JSON file, lowest cost — but also lowest reach among the four, and every GUI-terminal precedent there is community-written; wezterm's docs show the vendor can simply link a community manifest |
| What changes in release.yml for all of this | Nothing in the windows-release module. If winget lands: one `publish-winget` job (owner-ruled). Homebrew and Scoop: nothing ever — their flows consume the GitHub release assets DropTerm already publishes | — | The channel costs are all out-of-pipeline: PRs and manifests, not new build jobs |
| What stays the owner's call | The macOS artifact shape (W4 gates formula-vs-cask); the winget `PackageIdentifier` (`l1br3_io.dropterm` matches winget's `Publisher.Package` shape off the app id's domain — the name is a call); whether to run `wingetcreate` automation with a PAT secret; and reversing P75 in a later module's spec | — | This record proposes; per the house rule, a new module spec (and P75's amendment) carries any of it forward |

Rejected alternatives spelled out:

- **homebrew-core formula first** — rejected on three independent
  grounds (any one suffices): the .app rule, the notability
  numbers, and W4's unresolved artifact shape.
- **Vendor-maintained Chocolatey package first** — rejected:
  costliest per release, zero peer precedent, vendor-contact
  explicitly disclaimed.
- **Scoop Main** — rejected by rule ("a non-GUI tool").
- **Own tap as the end state** — rejected as end state, adopted as
  staging only (see table).
- **Automated manifest PRs before an owner ruling** — rejected:
  outward-facing automation from CI, the release skill's stop-and-
  ask class.

## What would change these verdicts

- **The owner's Mac branch ships a `.app` (or rules bare-binary)**:
  the formula-vs-cask fork unblocks and the tap's first entry gets
  written.
- **DropTerm crosses 30/30/75 (or 90/90/225 for self-submission)**:
  the homebrew-cask submission path opens and the tap's retirement
  trigger starts its clock.
- **DropTerm code-signs Windows installers**: winget and Chocolatey
  review friction drops (no SmartScreen walk row, cleaner VirusTotal
  moderation) and the manifest gains an optional `SignatureSha256`.
- **A community volunteer offers a komac winget or Scoop Extras
  manifest**: accept it — that is the alacritty/tabby precedent —
  and skip the self-submission work.
- **winget-pkgs policy changes on unsigned installers** (none found
  in the pinned docs today): the first-channel verdict re-opens;
  re-read the winget-pkgs docs at that point.

## Sources

All fetched 2026-12-03. GitHub files pinned by repo + path (+ last
touching commit where the API exposed one).

- Peers' release assets and docs:
  `alacritty/alacritty` INSTALL.md + releases/latest API (v0.17.0
  asset list); `wezterm/wezterm` docs/install/macos.md +
  docs/install/windows.md; `ghostty-org/ghostty` PACKAGING.md;
  sw.kovidgoyal.net/kitty/binary/; warp.dev/download;
  `Eugeny/tabby` README; `microsoft/terminal` README.
- Homebrew: `Homebrew/homebrew-cask` Casks/a/alacritty.rb,
  Casks/w/wezterm.rb, Casks/w/wezterm@nightly.rb, Casks/g/ghostty.rb,
  Casks/k/kitty.rb, Casks/w/warp.rb, Casks/t/tabby.rb (commits
  `b7253f29ab`, `8942e4cf9d`, `37d44a945f`, `7df9e8620c`,
  `68dab92d35`, `5a37249cd1` respectively); `Homebrew/homebrew-core`
  tap_migrations.json + Formula/{a,w,g,k}/*.{rb} (404s pinned);
  docs.brew.sh Formula-Cookbook, Cask-Cookbook,
  Acceptable-Formulae, Acceptable-Casks, Package-Acceptance-Policy,
  How-To-Open-a-Homebrew-Pull-Request,
  How-to-Create-and-Maintain-a-Tap,
  Working-with-Homebrew-as-an-Upstream-Project;
  `wezterm/homebrew-tap` (404).
- winget: `microsoft/winget-pkgs` README.md, doc/README.md,
  doc/manifest/schema/1.4.0/installer.md, manifests/a/Alacritty/
  Alacritty/0.17.0/Alacritty.Alacritty.installer.yaml,
  manifests/w/wez/wezterm/20240203-110809-5046fc22/wez.wezterm.
  installer.yaml, manifests/w/Warp/Warp/v0.2026.11.18.08.17.
  stable_04/Warp.Warp.installer.yaml, manifests/e/Eugeny/Tabby/
  1.0.238/Eugeny.Tabby.installer.yaml, manifests/m/Microsoft/
  WindowsTerminal/1.25.3131.0/Microsoft.WindowsTerminal.installer.yaml,
  the Neovim/Neovim commit list (`20e8b75c2`, `9d6991602`);
  `microsoft/winget-cli` schemas v1.12.0 (installer enum incl.
  `portable`, `PortableCommandAlias`); learn.microsoft.com
  /windows/package-manager/package/manifest; `microsoft/
  winget-create` README + doc/submit.md; `neovim/neovim`
  .github/workflows listing + release.yml (negative check) +
  INSTALL.md; `coder/coder` .github/workflows/release.yaml
  (`publish-winget` job); `UnownBot` account profile.
- Chocolatey: docs.chocolatey.org/en-us/community-repository/
  moderation (+ package-validator/rules, CPMR0073) and
  community-packages-disclaimer; blog.chocolatey.org 2024-10-17
  ("Celebrating 10 Years of Moderation", 11 moderators) and
  2025-06-19 ("Behind the Curtain", days-to-weeks review);
  community.chocolatey.org/packages/{alacritty,wezterm,tabby,
  neovim} maintainer lines.
- Scoop: `ScoopInstaller/Scoop` wiki "Criteria for including apps
  in the main bucket"; `ScoopInstaller/Main` README + bucket/
  neovim.json + bucket/alacritty.json (404); `ScoopInstaller/
  Extras` bucket/{wezterm,tabby,ghostty,kitty}.json + wezterm.json
  commit list; the Excavator badge on Main's README.
- DropTerm (local, this repo): README.md, .github/workflows/
  release.yml, .github/workflows/ci.yml, tasks/windows-release.md,
  SPEC.md (W4, W17, P75), docs/docs/research/macos-build-approach.md,
  docs/docs/releases.md, and the `l1br3-io/dropterm` repo API
  (3 stars / 1 fork / 1 watcher).

## Unverified

- **winget-pkgs' written policy on unsigned installers.** No
  signing requirement appears in the pinned submission docs, and
  the accepted wezterm/tabby/alacritty manifests point at
  installers with only `InstallerSha256` (no `SignatureSha256`) —
  that precedent is pinned; an explicit policy sentence either way
  was not found. Whether wezterm's or tabby's setup.exe is
  actually code-signed is likewise unverified (their docs and
  manifests do not say).
- **When and how kitty, wezterm, and alacritty left
  homebrew-core.** The formulae 404 today and `tap_migrations.json`
  has no entries for them, and the commits API returned no history
  at the old paths — the operative fact (not in core today, cask
  instead) is pinned, but the mechanism and date of the move are
  not. Same for whether ghostty was ever a core formula.
- **Warp's winget automation.** "Created using wingetcreate" plus
  weekly-fresh versions strongly suggests a vendor pipeline, but
  warp's source is closed and no workflow can be pinned; the
  vendor-automated label for warp is inference, not evidence.
- **Neovim's absence of winget automation** was verified over the
  complete `.github/workflows/` listing and the full text of
  `release.yml`, not an exhaustive search of `scripts/` or org-level
  repos; a submission path outside the main repo cannot be fully
  excluded. The community authorship of its manifests (UnownBot,
  wingetbot) is pinned regardless.
- **Ghostty's Windows status** is stated from negatives (no winget
  manifest, no Chocolatey package, no Scoop manifest, no
  distributed Windows artifact found) — the repo does carry a
  `dist/windows/` build tree, so Windows exists as scaffolding, not
  as a shipped artifact, at fetch date.
- **GitHub API pagination caps** (1000 entries) clipped two Scoop
  bucket listings; the per-file checks used to compensate are
  pinned individually, but an exhaustive "what else is in Main"
  claim is not made.
- **DropTerm's AUR package** was not re-surveyed here (Linux
  channel, out of scope); its existence is carried from the local
  README.
