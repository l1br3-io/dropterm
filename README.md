# DropTerm

The Yakuake/Guake drop-down terminal, rebuilt to work everywhere: a true layer-shell overlay on Wayland, a real summonable window on macOS and Windows. Written in Rust on [GPUI](https://github.com/zed-industries/gpui).

A global key summons the terminal from the top (or bottom) edge and hides it again; the shell session stays alive while hidden. On Wayland it is a true layer-shell overlay - not a minimize/restore window trick - so it stays above other windows, hidden from Alt-Tab and the dock. Where layer-shell does not exist - GNOME and other X11 sessions - DropTerm runs in an experimental window mode: the same shortcut summons a normal terminal window; the bundled GNOME Shell extension (experimental) gives it the drop-down's shape.

Platform tiers: **Linux Wayland** is the per-release-tested primary; **GNOME/X11 and macOS** are milestone-tested secondaries; **Windows** builds in CI, with its own summon key registered and hardware walks still pending.

- App ID: `io.github.l1br3_io.dropterm`
- License: GPL-3.0-only (see [Credits](#credits))

## Installing

On Linux and an Apple-Silicon Mac, one command installs the latest release into `~/.local`, no sudo:

```sh
curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh | sh
```

It resolves the release, verifies its signed checksums, and lays down the `usr/` tree; releases from v0.6.0 on ship `sha256sums.sig`, verified per [keys/README.md](keys/README.md). The tarballs, the checksums, and the inspect-before-running variant: the [download page](https://l1br3-io.github.io/dropterm/download/); the walkthrough that ends with the key bound: [Getting started](docs/docs/getting-started.md). To uninstall: the [FAQ](docs/docs/faq.md).

The binary loads two X11 libraries on every desktop, Wayland included (`libxcb.so.1`, `libxkbcommon-x11.so.0`): the installer installs any missing distro packages; a manual install leaves the check to you.

### On Windows

The [releases page](https://github.com/l1br3-io/dropterm/releases) ships the installer `DropTerm-Setup-<version>.exe` (per user) and the zip `dropterm-<version>-x86_64-windows.zip` (runs from anywhere; the note inside describes the optional completions file); both unsigned, so the first run's "Windows protected your PC" warning wants **More info**, then **Run anyway**. Runs on Windows 10 from version 1809 and on Windows 11, 64-bit.

### On macOS

DropTerm installs on an Apple-Silicon Mac with the same one command. The releases carry a macOS build - `dropterm-<version>-aarch64-macos.tar.gz`, Apple-Silicon only - once the macOS port is complete; until then the command says so, and building from source is the path:

```sh
curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh | sh
```

It seats the optional completions file under `~/Library/Application Support/io.github.l1br3_io.dropterm/`; no `.app`, DMG, or signing. Building from source needs Xcode's command-line tools with the Metal toolchain and Rust 1.98 or newer; the full path: [Development](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md):

```sh
cargo build --locked        # target/release/dropterm
```

## Status

DropTerm v0.5.0 is released - see [Installing](#installing); [release notes](docs/docs/releases.md) curate each version. The feature list describes the current main build.

## Building

`just` itself is the one up-front install (Ubuntu 24.04's apt `just` predates this justfile's `set quiet` - take the official binary); the recipes' prerequisite gate, `just deps`, checks and installs everything else - C toolchain, pkg-config, the system libraries, cargo via rustup, never as root:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libwayland-dev libfontconfig-dev libfreetype-dev libexpat1-dev
```

The dev loop, the cross-builds, the offline `vendor.tar` rebuild, and the module map live in [Development](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md).

## Setting up the shortcut

COSMIC has no global-hotkey portal, so the bind is yours: a COSMIC custom shortcut running `dropterm` (`F12` is a safe pick), or DropTerm's **Configure for me** in settings; on macOS and Windows DropTerm registers its own summon key. The walk, with every other desktop's recipe: [Getting started](docs/docs/getting-started.md).

## Documentation

The docs live at [l1br3-io.github.io/dropterm/docs/](https://l1br3-io.github.io/dropterm/docs/); the pages a new reader wants:

- [Common tasks](docs/docs/howto.md) - the recipe index
- [Configuration](docs/docs/configuration.md) - all 60 config keys, profiles, direct editing
- [Keybindings](docs/docs/keybindings.md) - every chord, and rebinding
- [CLI reference](docs/docs/cli.md) - script the running instance
- [Plugins](docs/docs/plugins.md) - Lua scripting, hot reload, the trust model
- [Release notes](docs/docs/releases.md) - what each release changed
- [Known issues](docs/docs/known-issues.md) - the rough edges and workarounds
- [FAQ](docs/docs/faq.md) - the recurring questions

## Features

- **The drop-down core** - a layer-shell overlay on the screen's top (or bottom) edge: above other windows, hidden from Alt-Tab and the dock, the shell session alive while hidden; copy/paste with primary selection, scrollback, mouse reporting, COSMIC theme integration ([theming](docs/docs/theming.md)).
- **Tabs and sessions** - open, rename, drag-reorder, cycle; titles a plugin can derive; sessions save and restore across reboots ([keybindings](docs/docs/keybindings.md), [sessions](docs/docs/sessions.md), [tab titles](docs/docs/tab-titles.md)).
- **Profiles** - named presets like `ssh web-prod`: their own command, directory, scheme, font, and environment; switch any tab in place ([configuration](docs/docs/configuration.md#profiles)).
- **The chips band** - foreground process, working directory with git branch, the last command and its cost, scrollback, the clock; click a chip to copy its value; a plugin can replace any chip ([bands](docs/docs/bands.md)).
- **Desktop integration** - per-tab context menu with pin/unpin, a close-confirmation guardrail, bell notifications while hidden, CLI and D-Bus control, a tray icon ([CLI](docs/docs/cli.md), [bell](docs/docs/bell.md)).
- **Window mode (experimental)** - on GNOME and X11 the same shortcut summons a normal window; on GNOME the bundled Shell extension gives it the drop-down's shape ([known issues](docs/docs/known-issues.md)).

## Known risks

Known rough edges — the surface recreate-on-hide workaround, Shift-modified custom shortcuts failing to fire, no GlobalShortcuts portal (the toggle must be a COSMIC custom shortcut), no main-app Flatpak, and window mode on GNOME and X11, experimental and not yet fully walked by hand, its slide not supported on GNOME (the settings pinned: slide animation off, respect panel on) — each detailed in [Known issues](docs/docs/known-issues.md).

## Non-goals

- Flatpak packaging (COSMIC does not expose layer-shell/toplevel protocols to sandboxed clients)
- Built-in global hotkey registration on Linux (no GlobalShortcuts portal on COSMIC yet; macOS and Windows register their own)
- Wrapping an external terminal emulator (may be reconsidered later)

## Contributing

Start from [CONTRIBUTING.md](CONTRIBUTING.md); the dev loop, the verification bar, and the module map: [Development](docs/docs/development.md), [Testing](docs/docs/testing.md), [Architecture](docs/docs/architecture.md). Runtime behavior is only testable on real desktop hardware - the Linux sessions and the Mac - so the manual checklist is the contract every change answers to.

## Support

Donations: [buymeacoffee.com/l1br3](https://www.buymeacoffee.com/l1br3). They fund the things the free release cannot - code-signing certificates for the Windows and macOS builds, and test hardware. GitHub's Sponsor button leads to the same page.

## Credits

DropTerm's terminal engine originated from [cosmic-term](https://github.com/pop-os/cosmic-term) (Copyright System76, GPL-3.0-only) and has since diverged substantially; the origin is acknowledged per the file-level attributions in `dropterm/src/core/terminal/` and `dropterm/src/core/theme_source.rs`. The single-instance/toggle pattern was cross-checked against [cosmic-ext-quake-terminal](https://github.com/M0Rf30/cosmic-ext-quake-terminal).
