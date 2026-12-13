#!/bin/sh
# DropTerm's one-command install: download the release tarball, verify
# the checksums file's SSH signature and then the tarball against the
# verified checksums, and install the usr/ tree into ~/.local. The
# writes are user-level: the binary, the desktop file, the icon, the
# metainfo, the completions data, and one guarded PATH export line per
# shell startup file when needed. One sudo'd step can precede them: a
# binary whose libraries ldd cannot all resolve gets its missing distro
# packages installed first (slim server images and containers lacking
# libxkbcommon-x11-0 and libxcb1 are the usual case), and without sudo
# the installer stops there, naming what to install.
#
# On macOS the install places DropTerm.app in ~/Applications (or
# $DROPTERM_APP_DIR), symlinks $PREFIX/bin/dropterm into the bundle for
# CLI verbs, and copies the optional extended completions file under
# Application Support (or an absolute $XDG_DATA_HOME). Pre-bundle
# releases (v0.7.0 and earlier) fall back to installing the bare binary
# at $PREFIX/bin/dropterm. No desktop file, metainfo, or Shell extension
# is staged there and no ldd step runs, so nothing needs sudo. The macOS
# build is Apple-Silicon only; an Intel Mac is refused by name.
#
# Inspect before running: fetch this file, read it, then run it:
#   curl -fsSL .../install.sh -o install.sh && less install.sh && sh install.sh
#
# The verification is two steps, in order: `sha256sums` is checked
# against its signature with `ssh-keygen -Y verify` (the signing key's
# public half ships as keys/allowed_signers *at the release tag*, so a
# released version always verifies against the keys its tree carried),
# and only then is the tarball checked against the verified checksums.
# This protects the release assets against tampering or substitution;
# it does not protect against a compromise of the repository itself -
# the classic bootstrap gap of `curl | sh`, which is why the script is
# short, commented, and meant to be read first.
#
# A release whose assets carry no signature (the early releases) gets
# checksum verification alone: the tarball is checked against the
# release's sha256sums, fetched over HTTPS, and the script prints that
# the checksums file itself could not be signature-verified. Nothing
# is silent about the downgrade.
#
# Environment:
#   DROPTERM_VERSION=X.Y.Z     release to install (default: latest)
#   DROPTERM_PREFIX=DIR        install root (default: ~/.local; the
#                              tree lands in DIR/bin and DIR/share)
#   DROPTERM_APP_DIR=DIR       macOS .app install dir (default: ~/Applications)
#   DROPTERM_NO_MODIFY_PATH=1  print the PATH line instead of appending
#                              it to shell startup files
#
# Signed checksums ship from v0.6.0; releases before that era install
# on checksum verification alone, with the downgrade printed.
#
# Uninstall: quit any running instance (tray menu → Quit, or
# `dropterm toggle` … the tray), then remove:
#   $PREFIX/bin/dropterm
#   $PREFIX/share/applications/io.github.l1br3_io.dropterm.desktop
#   $PREFIX/share/metainfo/io.github.l1br3_io.dropterm.metainfo.xml
#   $PREFIX/share/icons/hicolor/scalable/apps/io.github.l1br3_io.dropterm.svg
#   $PREFIX/share/io.github.l1br3_io.dropterm/  (directory)
# plus the PATH lines this script appended to ~/.bashrc / ~/.profile
# (and ~/.zshrc when the shell is zsh). An existing /usr install from
# the release tarball is untouched but shadowed: ~/.local wins on PATH
# and in the app grid; remove it with the README's uninstall steps.
# On macOS the same command installs these paths instead:
#   $APP_DIR/DropTerm.app  (default: ~/Applications/DropTerm.app)
#   $PREFIX/bin/dropterm   (symlink into DropTerm.app/Contents/MacOS/dropterm)
#   ~/Library/Application Support/io.github.l1br3_io.dropterm/completions-extended.toml
#   (under $XDG_DATA_HOME instead, when it is absolute)
# plus the PATH lines.
set -eu

repo="l1br3-io/dropterm"
principal="dropterm-release"

die() { printf 'dropterm: error: %s\n' "$*" >&2; exit 1; }
note() { printf 'dropterm: %s\n' "$*"; }

have() { command -v "$1" >/dev/null 2>&1; }

fetch() { # url -> stdout
    if have curl; then
        curl -fsSL --proto '=https' --tlsv1.2 "$1"
    elif have wget; then
        wget -qO- "$1"
    else
        die "curl or wget is required"
    fi
}

download() { # url destination
    if have curl; then
        curl -fsSL --proto '=https' --tlsv1.2 -o "$2" "$1"
    elif have wget; then
        wget -qO "$2" "$1"
    else
        die "curl or wget is required"
    fi
}

latest_version() {
    api="https://api.github.com/repos/$repo/releases/latest"
    payload="$(fetch "$api")" || die "cannot query the latest release"
    tag="$(printf '%s\n' "$payload" |
        sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1)"
    [ -n "$tag" ] || die "cannot read the latest release tag"
    printf '%s' "${tag#v}"
}

resolve_arch() {
    machine="$(uname -m)"
    case "$machine" in
        x86_64 | amd64) printf '%s' "x86_64" ;;
        aarch64 | arm64) printf '%s' "aarch64" ;;
        *) die "no prebuilt tarball for $machine; build from source: see the README's Building section" ;;
    esac
}

sha256_of() {
    if have sha256sum; then
        sha256sum "$1" | cut -d' ' -f1
    elif have shasum; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        die "sha256sum (or shasum) is required to verify the download"
    fi
}

on_path() {
    case ":$PATH:" in
        *":$1:"*) return 0 ;;
        *) return 1 ;;
    esac
}

add_to_path() { # dir -> append one guarded export line per shell startup file
    dir="$1"
    line="export PATH=\"$dir:\$PATH\""
    for f in "$HOME/.bashrc" "$HOME/.profile"; do
        if ! grep -qF "$line" "$f" 2>/dev/null; then
            printf '\n%s\n' "$line" >> "$f" ||
                die "cannot append to $f"
            note "  appended to $f"
        fi
    done
    case "$(basename "${SHELL:-}")" in
        zsh)
            f="$HOME/.zshrc"
            if ! grep -qF "$line" "$f" 2>/dev/null; then
                printf '\n%s\n' "$line" >> "$f" ||
                    die "cannot append to $f"
                note "  appended to $f"
            fi
            ;;
        fish)
            note "  fish: run once: fish_add_path $dir"
            ;;
    esac
}

# The binary needs two X11 libraries on every desktop, Wayland included
# (libxkbcommon-x11 and libxcb; the README's Installing section names
# the packages), and a slim server image or container may ship neither.
# This gate runs on the extracted, signature-verified binary: ldd lists
# every soname the loader cannot resolve, and each known one maps to the
# distro package that ships it. Package names come from this table
# alone - nothing parsed out of ldd's output reaches the package
# manager - so a crafted library name can only fail the install, never
# install anything.
soname_package() { # soname package-manager -> package name, empty when unmapped
    case "$2:$1" in
        apt:libxkbcommon-x11.so.0) printf '%s' "libxkbcommon-x11-0" ;;
        apt:libxcb.so.1) printf '%s' "libxcb1" ;;
        dnf:libxkbcommon-x11.so.0) printf '%s' "libxkbcommon-x11" ;;
        dnf:libxcb.so.1) printf '%s' "libxcb" ;;
        pacman:libxkbcommon-x11.so.0) printf '%s' "libxkbcommon" ;;
        pacman:libxcb.so.1) printf '%s' "libxcb" ;;
        zypper:libxkbcommon-x11.so.0) printf '%s' "libxkbcommon-x11-0" ;;
        zypper:libxcb.so.1) printf '%s' "libxcb1" ;;
    esac
}

missing_runtime_libraries() { # binary -> unresolved sonames, one per line, on stdout
    ldd "$1" 2>/dev/null |
        sed -n 's/^[[:space:]]*\([^ ][^ ]*\).*not found.*/\1/p'
}

ensure_runtime_libraries() { # binary -> install the distro packages any unresolved soname lives in
    binary="$1"
    missing="$(missing_runtime_libraries "$binary")"
    [ -n "$missing" ] || return 0
    note "missing runtime libraries:$(printf ' %s' $missing)"

    if have apt-get; then
        manager=apt
    elif have dnf; then
        manager=dnf
    elif have pacman; then
        manager=pacman
    elif have zypper; then
        manager=zypper
    else
        die "no apt, dnf, pacman, or zypper; install the packages shipping:$(printf ' %s' $missing) and re-run"
    fi

    packages=""
    unmapped=""
    for soname in $missing; do
        package="$(soname_package "$soname" "$manager")"
        if [ -n "$package" ]; then
            case " $packages " in
                *" $package "*) ;;
                *) packages="$packages $package" ;;
            esac
        else
            unmapped="$unmapped $soname"
        fi
    done
    [ -z "$unmapped" ] ||
        die "no known package for:$unmapped - find it with dnf provides / zypper what-provides / pacman -F, install it, and re-run"

    case "$manager" in
        apt) install_command="apt-get install -y" ;;
        dnf) install_command="dnf install -y" ;;
        pacman) install_command="pacman -S --needed --noconfirm" ;;
        zypper) install_command="zypper --non-interactive install" ;;
    esac

    # The main flow refuses root, so reaching here means sudo is the
    # only route to the package manager.
    if ! have sudo; then
        die "sudo is unavailable, so the packages cannot be installed here - install:$packages by hand and re-run"
    fi
    note "installing:$packages via $manager"
    if ! sudo $install_command $packages; then
        die "installing:$packages failed - install them by hand and re-run"
    fi

    still="$(missing_runtime_libraries "$binary")"
    [ -z "$still" ] ||
        die "still missing after the package install:$(printf ' %s' $still)"
    note "runtime libraries: installed"
}

# --- Main -------------------------------------------------------------------

os="$(uname -s)"
case "$os" in
    Linux | Darwin) ;;
    *) die "DropTerm ships prebuilt builds for Linux and macOS (found $os); build from source for another system" ;;
esac

[ "$(id -u)" -eq 0 ] &&
    die "don't run this as root; DropTerm installs into the invoking user's home"

have tar || die "tar is required"
if [ "$os" = "Linux" ]; then
    have ldd || die "ldd is required to check the binary's runtime libraries"
fi

version="${DROPTERM_VERSION:-latest}"
if [ "$version" = "latest" ]; then
    version="$(latest_version)"
fi
version="${version#v}"
[ -n "$version" ] || die "empty version"

arch="$(resolve_arch)"
base="https://github.com/$repo/releases/download/v$version"
rawbase="https://raw.githubusercontent.com/$repo/v$version"
# The macOS asset carries -macos; the Linux names were published first
# and cannot change.
suffix=""
if [ "$os" = "Darwin" ]; then
    [ "$arch" = "aarch64" ] ||
        die "the macOS build is Apple-Silicon only - there is no x86_64 build in v$version"
    suffix="-macos"
fi
archive="dropterm-$version-$arch$suffix.tar.gz"

tmp="$(mktemp -d)"
app_stage=""
trap 'rm -rf "$tmp" "${app_stage:-}"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

note "downloading $archive"
download "$base/$archive" "$tmp/$archive" ||
    if [ "$os" = "Darwin" ]; then
        die "cannot download $archive: v$version carries no macOS build - build from source, see the README's On macOS section"
    else
        die "cannot download $base/$archive (is v$version released?)"
    fi
download "$base/sha256sums" "$tmp/sha256sums" ||
    die "cannot download the checksums for v$version"
if download "$base/sha256sums.sig" "$tmp/sha256sums.sig"; then
    download "$rawbase/keys/allowed_signers" "$tmp/allowed_signers" ||
        die "cannot download keys/allowed_signers from the v$version tag"

    have ssh-keygen || die "ssh-keygen (openssh-client) is required to verify the signature"

    # Step 1: the checksums file itself, against the release tag's signers.
    if ssh-keygen -Y verify -f "$tmp/allowed_signers" -I "$principal" \
        -s "$tmp/sha256sums.sig" -n file < "$tmp/sha256sums"; then
        note "sha256sums signature: good ($principal)"
    else
        die "signature check FAILED for v$version's sha256sums; do not install from this source"
    fi
else
    # Early releases carry no signature: the checksums file cannot be
    # signature-verified, and the script says so instead of dying. The
    # tarball is still checked against that file, fetched over HTTPS.
    note "v$version predates signed checksums: the sha256sums file itself cannot be verified"
    note "the tarball is checked against it, fetched over HTTPS - inspect the release if that is not enough"
fi

# Step 2: the tarball, against the now-verified checksums.
expected="$(sed -n "s/^\([0-9a-f]\{64\}\)  $archive\$/\1/p" "$tmp/sha256sums")"
case "$expected" in
    *[!0-9a-f]*) die "no checksum entry for $archive in the verified sha256sums" ;;
esac
[ "${#expected}" -eq 64 ] || die "no checksum entry for $archive in the verified sha256sums"
actual="$(sha256_of "$tmp/$archive")"
[ "$actual" = "$expected" ] ||
    die "checksum mismatch for $archive: expected $expected, got $actual"
note "checksum: good"

tar -xzf "$tmp/$archive" -C "$tmp"
bundle_mode=0
if [ "$os" = "Darwin" ] && [ -f "$tmp/DropTerm.app/Contents/MacOS/dropterm" ]; then
    bundle_mode=1
elif [ -f "$tmp/usr/bin/dropterm" ]; then
    :
elif [ "$os" = "Darwin" ]; then
    die "the archive does not contain DropTerm.app/Contents/MacOS/dropterm or usr/bin/dropterm"
else
    die "the archive does not contain usr/bin/dropterm"
fi

if [ "$os" = "Linux" ]; then
    ensure_runtime_libraries "$tmp/usr/bin/dropterm"
fi

prefix="${DROPTERM_PREFIX:-$HOME/.local}"
prefix="${prefix%/}"
mkdir -p "$prefix/bin" "$prefix/share" 2>/dev/null || die "cannot create $prefix"
[ -w "$prefix" ] ||
    die "$prefix is not writable; DropTerm never uses sudo, so set DROPTERM_PREFIX to a writable directory"
completions_seat=""
app_dst=""
if [ "$os" = "Darwin" ]; then
    if [ "$bundle_mode" -eq 1 ]; then
        app_dir="${DROPTERM_APP_DIR:-$HOME/Applications}"
        app_dir="${app_dir%/}"
        mkdir -p "$app_dir" 2>/dev/null || die "cannot create $app_dir"
        app_dir="$(CDPATH='' cd -- "$app_dir" && pwd)"
        [ -w "$app_dir" ] ||
            die "$app_dir is not writable; DropTerm never uses sudo, so set DROPTERM_APP_DIR to a writable directory"
        app_dst="$app_dir/DropTerm.app"
        app_stage="$app_dir/.DropTerm.app.staging.$$"
        rm -rf "$app_stage"
        cp -a "$tmp/DropTerm.app" "$app_stage"
        rm -rf "$app_dst"
        mv "$app_stage" "$app_dst"
        app_stage=""
        rm -f "$prefix/bin/dropterm"
        ln -s "$app_dst/Contents/MacOS/dropterm" "$prefix/bin/dropterm"
        completions_src="$tmp/DropTerm.app/Contents/Resources/completions-extended.toml"
    else
        rm -f "$prefix/bin/dropterm"
        cp -a "$tmp/usr/bin/." "$prefix/bin/"
        completions_src="$tmp/usr/share/io.github.l1br3_io.dropterm/completions-extended.toml"
    fi
    # The binary reads this file under the app id in its data-local
    # root, which on macOS is an absolute $XDG_DATA_HOME when one is
    # set and Application Support otherwise (the mac data-local root
    # in core/terminal/suggest.rs). It never reads the share/ copy the
    # Linux install seats under the prefix, so the file goes here.
    if [ -f "$completions_src" ]; then
        data="${XDG_DATA_HOME:-$HOME/Library/Application Support}"
        case "$data" in
            /*) ;;
            *) data="$HOME/Library/Application Support" ;;
        esac
        mkdir -p "$data/io.github.l1br3_io.dropterm" 2>/dev/null ||
            die "cannot create $data/io.github.l1br3_io.dropterm"
        cp -a "$completions_src" "$data/io.github.l1br3_io.dropterm/completions-extended.toml"
        completions_seat="$data/io.github.l1br3_io.dropterm/completions-extended.toml"
    fi
else
    cp -a "$tmp/usr/." "$prefix/"
fi
note "installed dropterm v$version:"
if [ "$os" = "Darwin" ]; then
    if [ "$bundle_mode" -eq 1 ]; then
        note "  $app_dst"
        note "  $prefix/bin/dropterm -> $app_dst/Contents/MacOS/dropterm"
    else
        note "  $prefix/bin/dropterm"
    fi
    [ -z "$completions_seat" ] || note "  $completions_seat"
else
    note "  $prefix/bin/dropterm"
    note "  $prefix/share/applications/io.github.l1br3_io.dropterm.desktop"
    note "  $prefix/share/metainfo/io.github.l1br3_io.dropterm.metainfo.xml"
    note "  $prefix/share/icons/hicolor/scalable/apps/io.github.l1br3_io.dropterm.svg"
    note "  $prefix/share/io.github.l1br3_io.dropterm/completions-extended.toml"
fi

if ! on_path "$prefix/bin"; then
    if [ "${DROPTERM_NO_MODIFY_PATH:-0}" = "1" ]; then
        note "warning: $prefix/bin is not on PATH and DROPTERM_NO_MODIFY_PATH=1; add it to your shell startup to type 'dropterm' directly:"
        note "  export PATH=\"$prefix/bin:\$PATH\""
    else
        note "$prefix/bin is not on PATH; adding it to your shell startup files"
        add_to_path "$prefix/bin"
        note "new terminals find 'dropterm' from here on"
    fi
fi

if [ "$os" = "Darwin" ]; then
    if [ "$bundle_mode" -eq 1 ]; then
        note "next: open DropTerm from Spotlight, Finder ($app_dst), or 'open -a DropTerm'"
        note "  the summon key registers at launch, and the CLI symlink drives the running instance"
        note "  (dropterm toggle, show, hide, new-tab)"
    else
        note "next: run 'dropterm' once - the summon key registers at launch,"
        note "  and the verbs (dropterm toggle, show, hide, new-tab) drive the running instance"
    fi
    note "undo: remove the paths above (see the script header for the exact list)"
else
    note "next: bind the toggle - COSMIC Settings → Keyboard → Custom Shortcuts,"
    note "  Command: dropterm; or run 'dropterm' once and take Configure for me"
    note "  in the Keybindings tab (other desktops: README, Setting up the shortcut)"
    note "undo: remove the five paths above (see the script header for the exact list)"
fi
