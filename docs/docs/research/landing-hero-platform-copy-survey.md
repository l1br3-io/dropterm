# How do peer tools phrase the cross-platform claim in their hero subtitle?

**Question:** How do other developer tools phrase the cross-platform claim in
the hero subtitle (the line under the H1 on their landing page)? Which peers
state platform support in the hero at all, what sentence shapes recur, how is
a planned or partial platform handled, and does anyone name desktop
environments/shells rather than OS families?

**Date:** 2026-12-02

## Findings

### 1. The explicit platform line under the hero exists — and it reads "Available for macOS, Linux, and Windows"

Two of the fifteen surveyed tools put a plain platform enumeration directly
under the hero, and both use the same construction (all quotes fetched
2026-12-02):

- **Wave Terminal** ([waveterm.dev](https://www.waveterm.dev/), fetched
  2026-12-02): hero "The open source, AI-native terminal that sees your
  entire workspace", subtitle "Wave is an open-source terminal with
  superpowers, integrating file previews, file editing, AI, web browsing, and
  workspace organization." — then the platform claim as its own standalone
  sentence: **"Available for MacOS, Linux, and Windows."** (sic — capital
  "MacOS"). It sits directly under the subtitle, before any feature copy.
- **Zed** ([zed.dev](https://zed.dev/), fetched 2026-12-02): hero H1 "Tools
  for building software together"; the Zed product block reads "The world's
  fastest IDE. Open source." over two Download buttons, followed by the
  bare fragment **"Available for macOS, Linux, and Windows"** — no period,
  placed after the download CTAs.

This is DropTerm's current shape ("Built for COSMIC, GNOME, X11, macOS, and
Windows" is a "Built for" variant of the same list line). The peer list
differs from DropTerm's in two ways, covered in findings 5 and 6: both peers
enumerate only shipped platforms, and both stop at OS families.

### 2. The other hero variant: the "cross-platform" adjective, platforms unnamed

Two tools put a cross-platform adjective in the hero sentence itself and
defer the platform names to install/features copy:

- **Ghostty** ([ghostty.org/docs](https://ghostty.org/docs), fetched
  2026-12-02): "Ghostty is a fast, feature-rich, and cross-platform terminal
  emulator that uses platform-native UI and GPU acceleration." The homepage
  ([ghostty.org](https://ghostty.org), fetched 2026-12-02) carries the same
  sentence as its meta description while the rendered page is a canvas
  animation. The actual platform names live in install prose: "Ready-to-run
  binaries for macOS. Packages or build from source for Linux."
- **WezTerm** ([wezterm.org](https://wezterm.org/), fetched 2026-12-02): H1
  "WezTerm", italic subtitle "WezTerm is a powerful cross-platform terminal
  emulator and multiplexer written by @wez and implemented in Rust". The
  platform names appear as the first Features bullet: **"Runs on Linux,
  macOS, Windows 10, FreeBSD and NetBSD"** — one section below the hero,
  version-qualified for Windows, with the BSDs appended.

### 3. Platform lists in the one-line definition or About prose, not the hero

Three tools state platforms inside a definitional sentence rather than a
dedicated hero line:

- **Tabby** ([tabby.sh](https://tabby.sh/), fetched 2026-12-02): the served
  homepage HTML titles it "Tabby - a terminal for a more modern age" and
  describes it as "a free and open source SSH, local and Telnet terminal with
  everything you'll ever need." The project's own README
  ([Eugeny/tabby](https://raw.githubusercontent.com/Eugeny/tabby/master/README.md),
  fetched 2026-12-02) carries the platform list inside the definition:
  "Tabby (formerly Terminus) is a highly configurable terminal emulator, SSH
  and serial client **for Windows, macOS and Linux**" — the "for X, Y and Z"
  construction, Windows-first because Tabby is Windows-heritage.
- **Alacritty** ([alacritty.org](https://alacritty.org/), fetched
  2026-12-02): the About paragraph states "The supported platforms currently
  consist of BSD, Linux, macOS and Windows." — note the "currently" hedge on
  the list itself.
- **iTerm2** ([iterm2.com](https://iterm2.com/), fetched 2026-12-02): the
  single-platform variant is a version floor in the "What is iTerm2?"
  paragraph: "It works on Macs with **macOS 10.14 or newer**."
- **xterm.js** ([xtermjs.org](https://xtermjs.org/), fetched 2026-12-02):
  the library's platform claim is its runtime, in the hero itself: "Build
  terminals in the browser". No OS list exists.

### 4. The majority pattern: no platform words in the hero — the download UI is the claim

Nine of the fifteen heroes carry zero platform enumeration; support is
communicated by the download affordances around the hero:

- **Per-OS download cards directly under the hero:** **Rio**
  ([rioterm.com](https://rioterm.com/), fetched 2026-12-02) — hero "A modern
  terminal for the 21st century. Open source and trusted by thousands of
  developers." followed by four equal cards (macOS: "Universal binary that
  works on both Apple Silicon and Intel machines."; Windows: "MSI installer
  and portable executables for Windows 10 or later."; Linux: package-manager
  commands; FreeBSD: "Available in the FreeBSD Ports collection."). FreeBSD
  gets the same card as the big three. **Alacritty**'s homepage opens the
  same way: an Installation section with one download link per OS.
- **Per-OS table with architecture columns:** **Hyper**
  ([hyper.is](https://hyper.is/), fetched 2026-12-02) — the hero is just the
  logo with "Download" and "View other platforms" buttons; the install table
  has rows macOS/Windows/Debian/Fedora/"More Linux distros" against 64-bit
  and arm64 columns, with **"N/A"** in the Windows arm64 cell expressing
  partial support.
- **OS-detected primary button + a secondary link:** **Obsidian**
  ([obsidian.md](https://obsidian.md/), fetched 2026-12-02) — hero "Sharpen
  your thinking." / "The free and flexible app for your private thoughts."
  with CTAs **"Get Obsidian for Windows"** and **"More platforms"**. **VS
  Code** ([code.visualstudio.com](https://code.visualstudio.com/), fetched
  2026-12-02) — hero subtitle "Code with precision, collaborate with or
  orchestrate a team of agents, and continue your work wherever you are."
  over a Download button with "Other platforms" beside it; the prose list
  appears deep in the page: "Use VS Code on Windows, macOS, or Linux, or
  open it in your browser at vscode.dev."
- **Platform-locked button + requirements line:** **Raycast**
  ([raycast.com](https://www.raycast.com/), fetched 2026-12-02) — hero
  "Your shortcut to everything." / "A collection of powerful productivity
  tools all within an extendable launcher. Fast, ergonomic and reliable."
  with one CTA, **"Download for Mac"**, qualified by **"macOS Tahoe and
  Apple Silicon required"**. **iTerm2**'s download is likewise a single
  (image) button under a macOS-only page.
- **No claim at all on a multi-platform tool:** **Warp**
  ([warp.dev](https://www.warp.dev/), fetched 2026-12-02) — hero "The
  software factory infrastructure platform" / "build on Warp: factories as
  code, any model or harness, with evals, benchmarks, and self-improvement
  built in." with buttons "request early access" and "download warp
  terminal"; the only platform words on the page are the three per-OS labels
  ("Mac", "Linux", "Windows") attached to the Agent CLI install command.
  **kitty** ([sw.kovidgoyal.net/kitty](https://sw.kovidgoyal.net/kitty/),
  fetched 2026-12-02) — hero "If you live in the terminal, kitty is made for
  YOU!" / "The fast, feature-rich, GPU based terminal emulator."; platforms
  surface only inside install docs ("Desktop integration on Linux", "Notes
  for Linux/macOS packagers").

### 5. Planned or partial platforms: never an item in the hero platform list

Across the corpus, every platform named in a hero-adjacent platform list is
downloadable today. Unbuilt or partial work is expressed four other ways:

- **Beta framing on the CTA:** Wave's hero button is "Download Beta" with a
  "Join Our Beta Updates List" section — the *product* is beta, the platform
  list stays unconditional (waveterm.dev, fetched 2026-12-02).
- **Early-access CTA:** Warp's "request early access" button — but it gates
  the Factories product, not a platform (warp.dev, fetched 2026-12-02).
- **Separate product page for the newer platform:** Raycast keeps the hero
  Mac-first and hands Windows its own page
  ([raycast.com/windows](https://www.raycast.com/windows), fetched
  2026-12-02): "This is personal. We're finally on Windows, where it all
  started for us." with "Windows 10+ | Install via WinGet". The top nav
  carries "iOS" and "Windows" as links, not hero items.
- **Silence:** Ghostty never mentions Windows — zero occurrences of the word
  in its docs HTML this session (ghostty.org/docs, fetched 2026-12-02). An
  unsupported platform is simply not named.

Partial support within a shipped platform takes the shape of qualifiers:
version floors ("macOS 10.14 or newer" — iTerm2; "Windows 10 or later" —
Rio's Windows card; "Windows 10+", "macOS Tahoe and Apple Silicon required"
— Raycast) and N/A table cells (Hyper's Windows arm64).

Reading for DropTerm: the surveyed peers do not put an in-progress platform
inside the hero enumeration. DropTerm's "…and Windows" with Windows in
progress has no precedent in this corpus — the closest peer moves are a
separate page (Raycast) or beta-flagged CTAs (Wave).

### 6. Granularity ceiling: OS families. Nobody names desktop environments, windowing systems, or compositors

No surveyed hero, subtitle, or platform list names a desktop environment,
shell, or windowing system. The granularity ceiling is the OS family, and
peers spend their extra characters on architecture and packaging detail
instead: Wave's cards say "Apple Silicon, Intel" and "Snap, AppImage, .deb,
.rpm, .zip, pacman" (waveterm.dev); Rio's macOS card says "Universal binary
that works on both Apple Silicon and Intel machines"; WezTerm and Alacritty
append the BSDs; Ghostty offers the quality claim "platform-native UI"
instead of platform names (all fetched 2026-12-02). DE integration appears
only as a docs topic, never marketing copy — kitty's install docs have a
"Desktop integration on Linux" section (sw.kovidgoyal.net/kitty, fetched
2026-12-02). DropTerm is the only corpus entry whose platform line mixes
granularities: desktop environments (COSMIC, GNOME) and a windowing system
(X11) listed alongside OS families (macOS, Windows).

### 7. Ordering and casing conventions in the list line

Within the two explicit list lines, the order is macOS-first: "Available for
macOS, Linux, and Windows" (Zed) and "Available for MacOS, Linux, and
Windows." (Wave). Elsewhere Linux-first appears in the cross-platform
middleweights ("Runs on Linux, macOS, Windows 10, FreeBSD and NetBSD" —
WezTerm) and Windows-first only in the Windows-heritage Tabby ("for Windows,
macOS and Linux"). BSD/FreeBSD is always last (WezTerm, Alacritty, Rio's
card order macOS→Windows→Linux→FreeBSD). Both "Available for" lines end with
an Oxford-comma "and Windows"; Zed's is an unpunctuated fragment, Wave's a
full sentence (all fetched 2026-12-02).

## Sources

All fetched 2026-12-02.

- [warp.dev](https://www.warp.dev/) — hero H1/subtitle, "request early
  access"/"download warp terminal" buttons, Agent CLI Mac/Linux/Windows
  labels, Factories early-access framing.
- [ghostty.org](https://ghostty.org) — homepage meta description (canvas
  page); [ghostty.org/docs](https://ghostty.org/docs) — visible tagline,
  "Ready-to-run binaries for macOS. Packages or build from source for
  Linux.", zero Windows occurrences.
- [wezterm.org](https://wezterm.org/) — H1 "WezTerm", italic subtitle, "Runs
  on Linux, macOS, Windows 10, FreeBSD and NetBSD" features bullet, per-OS
  download nav.
- [sw.kovidgoyal.net/kitty](https://sw.kovidgoyal.net/kitty/) — hero
  taglines, no platform words, install-docs-only platform mentions.
- [alacritty.org](https://alacritty.org/) — per-OS installation links,
  "The supported platforms currently consist of BSD, Linux, macOS and
  Windows.", beta-readiness hedge.
- [xtermjs.org](https://xtermjs.org/) — hero "Build terminals in the
  browser".
- [tabby.sh](https://tabby.sh/) — homepage `<title>`/meta description from
  the served HTML (SPA);
  [Eugeny/tabby README](https://raw.githubusercontent.com/Eugeny/tabby/master/README.md)
  — "…terminal emulator, SSH and serial client for Windows, macOS and
  Linux".
- [hyper.is](https://hyper.is/) — "Download"/"View other platforms" hero,
  per-OS/arch install table, Windows arm64 "N/A".
- [waveterm.dev](https://www.waveterm.dev/) — hero, subtitle, "Available for
  MacOS, Linux, and Windows.", "Download Beta", per-OS download cards,
  beta-updates list.
- [rioterm.com](https://rioterm.com/) — hero, per-OS download cards incl.
  FreeBSD, "Windows 10 or later".
- [iterm2.com](https://iterm2.com/) — "It works on Macs with macOS 10.14 or
  newer.", single download button.
- [zed.dev](https://zed.dev/) — hero H1, "Available for macOS, Linux, and
  Windows" after the download CTAs.
- [code.visualstudio.com](https://code.visualstudio.com/) — hero subtitle,
  Download + "Other platforms", "Use VS Code on Windows, macOS, or Linux…"
  prose.
- [obsidian.md](https://obsidian.md/) — hero, "Get Obsidian for Windows" +
  "More platforms" CTAs.
- [raycast.com](https://www.raycast.com/) — hero, "Download for Mac",
  "macOS Tahoe and Apple Silicon required";
  [raycast.com/windows](https://www.raycast.com/windows) — "We're finally on
  Windows…", "Windows 10+ | Install via WinGet".

## Unverified

- **ghostty.org homepage visible hero**: the rendered page is a canvas/JS
  animation; its text could not be read from HTML. The quoted tagline is the
  homepage's own meta description and appears as visible page text on
  ghostty.org/docs (fetched 2026-12-02); its placement as the homepage's
  visible subtitle is unconfirmed.
- **tabby.sh rendered hero**: the homepage is a client-rendered SPA
  (`<app></app>` shell); the quotes come from the served HTML's title/meta
  tags, and the platform list from the project's own README. The rendered
  hero's exact layout and its per-OS download buttons were not verifiable
  from static HTML.
- **Warp casing**: the hero subtitle "build on Warp: …" and the buttons
  "request early access"/"download warp terminal" are lowercase as
  extracted from HTML; CSS text-transform may alter the displayed casing.
- **Obsidian's OS detection**: the fetch (from a Linux client) was served a
  "Get Obsidian for Windows" button; whether that OS name adapts to the
  requester's platform or is a static default was not verifiable from one
  fetch.
- **ghostty.org/docs/install** returned 404 this session; Ghostty's install
  facts were taken from the docs landing page instead.
- **Rendered pixel claims**: all quotes are from HTML/markdown extraction;
  no browser session was used, so visual placement of subtitle vs. buttons
  is inferred from DOM order.
