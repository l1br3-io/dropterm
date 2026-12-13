# DropTerm

The Yakuake/Guake drop-down terminal, rebuilt to work everywhere: a true layer-shell overlay on Wayland, a real summonable window on macOS and Windows. Written in Rust on [GPUI](https://github.com/zed-industries/gpui).

A global key summons the terminal from the top (or bottom) edge and hides it again; the shell session stays alive while hidden. On Wayland it is a true layer-shell overlay, hidden from Alt-Tab and the dock; where layer-shell does not exist - GNOME and other X11 sessions - the same shortcut summons a normal terminal window, shaped into a drop-down by the bundled GNOME Shell extension (experimental).

- App ID: `io.github.l1br3_io.dropterm`

## Key Features

- **The drop-down core** - a global key summons from the top (or bottom) edge; on Wayland a true layer-shell overlay, hidden from Alt-Tab and the dock; the shell session stays alive while hidden ([getting started](docs/docs/getting-started.md))
- **Tabs and sessions** - open, rename, drag-reorder, cycle; sessions save and restore across reboots ([keybindings](docs/docs/keybindings.md), [sessions](docs/docs/sessions.md))
- **Profiles** - named presets like `ssh web-prod`: their own command, directory, scheme, font, and environment; switch any tab in place ([configuration](docs/docs/configuration.md#profiles))
- **Autocomplete** - fish-style ghost text from the tab's own history, over the shell's own line ([autosuggestions](docs/docs/autosuggestions.md), [rich input](docs/docs/rich-input.md))
- **Command palette** - `Ctrl+Shift+P` over every app verb: fuzzy search, every action one keystroke away ([command palette](docs/docs/command-palette.md))
- **The chips band** - foreground process, working directory with git branch, the last command and its cost, scrollback, the clock; click a chip to copy; a plugin can replace any chip ([bands](docs/docs/bands.md))
- **Shell integration** - DropTerm's own emitter scripts for bash, zsh, and fish, injected at spawn ([shell integration](docs/docs/shell-integration.md))
- **Theming** - COSMIC theme integration, 12 built-in color schemes, your own scheme files ([theming](docs/docs/theming.md))
- **Desktop integration** - per-tab context menu with pin/unpin, a close-confirmation guardrail, bell notifications while hidden, CLI and D-Bus control, a tray icon ([CLI](docs/docs/cli.md), [bell](docs/docs/bell.md))
- **Plugins** - Lua scripting, hot reload, the trust model ([plugins](docs/docs/plugins.md))
- **Window mode (experimental)** - on GNOME and X11 the same shortcut summons a normal window; on GNOME the bundled Shell extension gives it the drop-down's shape ([known issues](docs/docs/known-issues.md))

## Installing

One command installs the latest release on Linux and Apple-Silicon Macs, no sudo:

```sh
curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh | sh
```

On Linux this installs into `~/.local`. On Apple-Silicon Macs (`dropterm-<version>-aarch64-macos.tar.gz`), it installs `DropTerm.app` into `~/Applications/` (open from Spotlight or Finder with no Terminal window; unsigned, so allow it once in Privacy & Security) and symlinks `~/.local/bin/dropterm` for CLI verbs. The installer verifies signed checksums and installs missing Linux distro packages; on a manual Linux install, check `libxcb.so.1` and `libxkbcommon-x11.so.0`. Tarballs, checksums, and the inspect-first command are on the [download page](https://l1br3-io.github.io/dropterm/download/); [Getting started](docs/docs/getting-started.md) walks through first launch and shortcuts. To uninstall, see the [FAQ](docs/docs/faq.md).

### On Windows

The [releases page](https://github.com/l1br3-io/dropterm/releases) ships the installer `DropTerm-Setup-<version>.exe` (per user) and the zip `dropterm-<version>-x86_64-windows.zip` (runs from anywhere; the note inside describes the optional completions file); both unsigned, so the first run's "Windows protected your PC" warning wants **More info**, then **Run anyway**. Runs on Windows 10 from version 1809 and on Windows 11, 64-bit.

### Platform support

**Linux Wayland** is the per-release-tested primary; **GNOME/X11 and macOS** are milestone-tested secondaries; **Windows** builds in CI, with its own summon key registered and hardware walks still pending.

## Setting up the shortcut

COSMIC has no global-hotkey portal, so the bind is yours: a COSMIC custom shortcut running `dropterm` (`F12` is a safe pick), or DropTerm's **Configure for me** in settings; on macOS and Windows DropTerm registers its own summon key. The walk, with every other desktop's recipe: [Getting started](docs/docs/getting-started.md).

## Status

DropTerm v0.8.0 is released - see [Installing](#installing); [release notes](docs/docs/releases.md) curate each version.

## Documentation

The docs live at [l1br3-io.github.io/dropterm/docs/](https://l1br3-io.github.io/dropterm/docs/); the pages a new reader wants:

- [Getting started](docs/docs/getting-started.md) - install, bind the key, first summon
- [Common tasks](docs/docs/howto.md) - the recipe index
- [Configuration](docs/docs/configuration.md) - all 65 config keys, profiles, direct editing
- [Keybindings](docs/docs/keybindings.md) - every chord, and rebinding
- [Autosuggestions](docs/docs/autosuggestions.md) - fish-style ghost text from the tab's own history
- [Rich input](docs/docs/rich-input.md) - suggestions over the shell's own line
- [Command palette](docs/docs/command-palette.md) - every app verb, one keystroke away
- [Links](docs/docs/links.md) - hover a link to see where it really points
- [DropTerm links](docs/docs/dropterm-links.md) - a printed `dropterm://` address runs the palette row it names
- [Shell integration](docs/docs/shell-integration.md) - emitter scripts for bash, zsh, and fish
- [Sessions](docs/docs/sessions.md) - what is saved, and how restore behaves
- [Theming](docs/docs/theming.md) - the 12 built-in schemes and your own
- [CLI reference](docs/docs/cli.md) - script the running instance
- [Plugins](docs/docs/plugins.md) - Lua scripting, hot reload, the trust model
- [Release notes](docs/docs/releases.md) - what each release changed
- [Known issues](docs/docs/known-issues.md) - the rough edges and workarounds
- [FAQ](docs/docs/faq.md) - the recurring questions

## Building from Source

`just` itself is the one up-front install (Ubuntu 24.04's apt `just` predates this justfile's `set quiet` - take the official binary); the recipes' prerequisite gate, `just deps`, checks and installs everything else - C toolchain, pkg-config, the system libraries, cargo via rustup, never as root:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libwayland-dev libfontconfig-dev libfreetype-dev libexpat1-dev
```

On macOS, building needs Xcode's command-line tools with the Metal toolchain and Rust 1.98 or newer:

```sh
cargo build --locked        # target/release/dropterm
```

The dev loop, the cross-builds, the offline `vendor.tar` rebuild, and the module map live in [Development](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md).

## Contributing

Start from [CONTRIBUTING.md](CONTRIBUTING.md); the dev loop, the verification bar, and the module map: [Development](docs/docs/development.md), [Testing](docs/docs/testing.md), [Architecture](docs/docs/architecture.md). Runtime behavior is only testable on real desktop hardware, so the manual checklist is the contract every change answers to.

### Supporting DropTerm ❤️

If DropTerm is useful to you or your company, consider sponsoring development: donations fund the things the free release cannot - code-signing certificates for the Windows and macOS builds, and AI support.

<a href="https://www.buymeacoffee.com/l1br3" target="_blank"><img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Buy Me A Coffee" style="height: 40px !important; width: 145px !important;"></a>

The **Sponsor** button here leads to the same page.

Not a donor? Bug reports, doc improvements, and a star all help.

## License

DropTerm is licensed under [GPL-3.0-only](LICENSE).
