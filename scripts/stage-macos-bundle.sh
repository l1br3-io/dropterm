#!/bin/sh
# Assemble a DropTerm.app macOS bundle from a built binary, Info.plist template,
# DropTerm.icns, and data/completions-extended.toml.
#
# Usage: scripts/stage-macos-bundle.sh <binary> <version> <out-dir>
set -eu

die() {
    printf 'stage-macos-bundle: %s\n' "$*" >&2
    exit 1
}

[ "$#" -eq 3 ] || die "usage: $0 <binary> <version> <out-dir>"

bin="$1"
version="$2"
out_dir="$3"

[ -n "$bin" ] && [ -f "$bin" ] || die "binary not found: $bin"
[ -n "$out_dir" ] || die "output directory must not be empty"

nl=$(printf '\n_')
nl=${nl%_}
case "$version" in
    *"$nl"*) die "invalid version: $version" ;;
esac
if ! printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$'; then
    die "invalid version: $version"
fi

repo_root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
plist_tmpl="$repo_root/res/packaging/macos/Info.plist"
icns="$repo_root/res/icons/DropTerm.icns"
completions="$repo_root/data/completions-extended.toml"

[ -f "$plist_tmpl" ] || die "Info.plist template not found: $plist_tmpl"
[ -f "$icns" ] || die "DropTerm.icns not found: $icns"
[ -f "$completions" ] || die "completions-extended.toml not found: $completions"

mkdir -p -- "$out_dir"
bundle="$out_dir/DropTerm.app"
rm -rf -- "$bundle"
mkdir -p -- "$bundle/Contents/MacOS" "$bundle/Contents/Resources"

sed "s|@VERSION@|$version|g" "$plist_tmpl" > "$bundle/Contents/Info.plist"
chmod 0644 "$bundle/Contents/Info.plist"
if grep -q '@VERSION@' "$bundle/Contents/Info.plist"; then
    die "Info.plist still contains @VERSION@ after stamping"
fi

install -m 0755 "$bin" "$bundle/Contents/MacOS/dropterm"
install -m 0644 "$icns" "$bundle/Contents/Resources/DropTerm.icns"
install -m 0644 "$completions" "$bundle/Contents/Resources/completions-extended.toml"
