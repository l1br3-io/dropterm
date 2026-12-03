# Product

<!-- impeccable:product-schema 1 -->

## Platform

native desktop (not web, ios, or android). Layer-shell Wayland is the per-release-tested primary (COSMIC flagship; sway, Hyprland, KDE Plasma on the same protocol); X11, GNOME (window mode plus the bundled GNOME Shell extension, experimental), and macOS (source builds) are milestone-tested secondaries; Windows is builds-only until test hardware exists (owner ruling, `docs/docs/research/portability-plan.md`). A landing page and docs site ship from `docs/` via Jekyll on GitHub Pages under the `/dropterm` baseurl.

## Users

Primary: keyboard-centric desktop users who live in the terminal and want it one keypress away — the Yakuake/Guake drop-down shape, native on COSMIC and other Wayland desktops. Confirmed secondary audiences: Lua plugin authors (served by the plugin-kit authoring loop) and integrators/scripters driving the CLI verbs and the documented D-Bus V1 contract. macOS source-build users are a supported secondary tier; GNOME/X11 users get the experimental window mode.

## Product Purpose

DropTerm slides a full terminal over your work at one keypress: a layer-shell overlay anchored to a screen edge, out of Alt-Tab and the dock, with the shell session alive while hidden. It exists because the drop-down pattern's existing implementations ride web views or tie to one desktop; DropTerm keeps the shape and rebuilds the stack natively per platform, in Rust on GPUI. Success means wide adoption as an open-source tool (owner-confirmed): an install that verifies itself, docs one hop from every answer, and a resource footprint published where users can read it.

## Positioning

A true layer-shell drop-down on a native per-platform stack — no web view, no minimize/restore window trick — plus capabilities no neighbor carries: hot-reloaded Lua 5.4 plugins over typed slots (commands, tab titles, chips, dialogs, panel views, state, clipboard, menu rows), a stable documented D-Bus V1 and CLI contract, and COSMIC-first setup (the wizard writes the COSMIC custom shortcut itself). Neighbors: Yakuake is Qt/KDE-bound, Guake is GNOME/Python, cosmic-ext-quake-terminal is a minimal extension; none publish a memory-diagnostics surface or pin per-desktop limitations in settings with docs to match.

## Operating Context

- Daily use: summoned by a user-bound global key (a COSMIC custom shortcut, or per-desktop equivalents), used in brief sessions over other work, dismissed the same way; the PTY never tears down on hide.
- Desktops: COSMIC (flagship), other Wayland compositors, GNOME/X11 window mode with the optional Shell extension, macOS from source (settings under `~/Library/Application Support/dropterm/`).
- Distribution: release tarballs (x86_64, aarch64) with SSH-signed checksums (from v0.6.0 on), a curl-piped installer that verifies before writing and installs to `~/.local`, `vendor.tar` for offline rebuilds. No Flatpak (compositor limitation, non-goal).
- Evaluation: the docs site on GitHub Pages (landing at `docs/src/pages/index.js`, `llms.txt` for agents), the research decision log (40+ records with rejected alternatives), the manual test checklist walked on real hardware, the always-on RAM log.
- Integration: D-Bus V1 (documented, stability-promised), CLI verbs, shell-integration scripts for bash/zsh/fish injected at spawn.

## Capabilities and Constraints

Capabilities (shipped on main): drop-down core with the 150 ms slide, tabs (rename/duplicate/reorder/context menu), profiles with in-place switching, the chips band, autosuggestions and opt-in rich input, the command palette, inline images (OSC 1337), theming (12 built-in schemes plus user RON scheme files), session persistence, tray icon, bell notifications, the Lua 5.4 plugin system (hot reload, full-trust model stated plainly, manifest permissions), the CSS-convention styling engine, and the plugin-kit authoring loop with an examples gallery.

Constraints that bind future work:

- COSMIC exposes no XDG GlobalShortcuts portal, so the app never registers hotkeys on Linux (macOS registers in-app via Carbon); binding the summon key is always the user's act.
- No Flatpak: cosmic-comp does not expose layer-shell to sandboxed clients.
- Never wraps an external terminal emulator (non-goal); the carried engine (alacritty_terminal, vte) is forked under GPL-3.0 with System76/cosmic-term attribution preserved.
- Platform tiers per the portability ruling; GNOME's slide is pinned off (the compositor cannot animate it) — limitations are documented and pinned in settings, never worked around silently.
- Plugin capabilities are the extension path: core patches duplicating a plugin-surface capability are not merged (CONTRIBUTING).
- Every config key must stay documented in `docs/docs/configuration.md` (test-enforced); every shipped feature carries its docs page.
- Runtime rows are walked by maintainers on real hardware; self-certified rows are not accepted.

## Brand Commitments

- Name: DropTerm (the site wordmark renders lowercase "dropterm"); App ID `io.github.l1br3_io.dropterm`; binary `dropterm`.
- License: GPL-3.0-only, with cosmic-term (System76) attribution preserved in `dropterm/src/core/terminal/`.
- Voice (observed house style, repo-wide): direct, second-person, concrete; states limitations plainly and never oversells.
- Icon assets exist: the app icon under `res/` and the terminal-glyph favicon on the landing page. (Palette and typography are visual-world territory, recorded separately if ever needed.)

## Evidence on Hand

- v0.5.0 is released; releases from v0.6.0 on carry SSH-signed checksums (`keys/allowed_signers`); release notes are curated per version.
- A complete docs site (25+ pages): FAQ, known issues, configuration (55 keys), keybindings, CLI reference, D-Bus contract, plugins, plugin-kit examples.
- The research decision log (40+ records) with rejected alternatives, including the GPUI port plan, the mimicry-targets survey, and the landing-hero copy survey (2026-12-02).
- Absences future work must not fabricate: no testimonials, user counts, peer benchmarks, press, or pricing exist anywhere in the repo. Adoption claims need real data first. The GNOME Shell extension and X11 window mode are experimental and not fully walked by hand — say so when presenting them.

## Product Principles

1. Honest per platform: where a desktop can't do something, switch it off and say so; never fake native behavior.
2. The session is sacred: hide/show never tears down the PTY; tabs, profiles, and sessions survive restarts.
3. Extend, don't bloat: new capabilities go through the plugin and D-Bus surfaces first; the core stays small and the extension contract stays stable and documented.
4. Keyboard-first: the summon key is the product; every action is reachable by chord or CLI verb.
5. Earn adoption: installs that verify themselves, docs one hop from every answer, a published footprint, and an authoring kit that lowers the plugin floor.

## Accessibility & Inclusion

Keyboard-first is the accessibility story (owner-confirmed): the product is keyboard-centric by design — global summon, full chord coverage, the command palette — and screen-reader/assistive-tech support is explicitly deferred, not promised. The web surfaces (landing, docs) carry baseline practices as observed implementation (focus-visible outlines, aria labels and roles, `prefers-reduced-motion` support); no WCAG target is committed.
