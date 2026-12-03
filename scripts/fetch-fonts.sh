#!/bin/sh
# The single way the site's fonts arrive (SPEC-site-shell, ruling 11):
# download the two pinned upstream archives, extract the four source
# files and their two licence texts, subset each font to Latin with
# pyftsubset (the upstream files do not fit the 300 KB budget as
# shipped), and write everything into docs/docs/assets/fonts/ with a
# FONTS.sha256 carrying each file's sha256, source URL, path inside
# the archive, and — for the fonts — the exact subset command. Two
# runs produce byte-identical files: the URLs are pinned and nothing
# time-dependent enters the output. The total size of the four subsets
# is checked against the 300 KB budget before anything is written.
#
# Needs curl, python3 (its zipfile module, so no unzip binary), and
# pyftsubset — when the last is missing the script names it and its
# one-line install and stops. `sha256sum -c FONTS.sha256` passes
# against what it writes.
set -eu

REPO=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
DEST="$REPO/docs/docs/assets/fonts"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# Pinned upstream releases, measured 2026-12-03 (SPEC.md verified
# facts): Inter's variable web font and JetBrains Mono's three static
# weights — JBMono ships no variable web font — plus the licence name
# each archive carries.
INTER_URL="https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip"
INTER_FONT="web/InterVariable.woff2"
INTER_LICENCE="LICENSE.txt"
JBMONO_URL="https://github.com/JetBrains/JetBrainsMono/releases/download/v2.304/JetBrainsMono-2.304.zip"
JBMONO_REGULAR="fonts/webfonts/JetBrainsMono-Regular.woff2"
JBMONO_MEDIUM="fonts/webfonts/JetBrainsMono-Medium.woff2"
JBMONO_BOLD="fonts/webfonts/JetBrainsMono-Bold.woff2"
JBMONO_LICENCE="OFL.txt"
UNICODES="U+0020-007E,U+00A0-00FF"
SUBSET="pyftsubset --unicodes=$UNICODES --flavor=woff2"

for tool in curl python3 pyftsubset sha256sum; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        if [ "$tool" = "pyftsubset" ]; then
            echo "fetch-fonts needs pyftsubset (fonttools): python3 -m pip install fonttools" >&2
        else
            echo "fetch-fonts needs $tool on PATH" >&2
        fi
        exit 1
    fi
done

# Fail loudly when a pinned path is absent from its archive: a renamed
# upstream layout must stop here, not ship empty fonts.
extract_or_die() {
    dir="$1"
    path="$2"
    url="$3"
    if [ ! -f "$dir/$path" ]; then
        echo "fetch-fonts: $url carries no $path — the pinned release layout changed" >&2
        exit 1
    fi
}

curl -fsSL --retry 3 -o "$TMP/inter.zip" "$INTER_URL"
python3 -m zipfile -e "$TMP/inter.zip" "$TMP/inter"
extract_or_die "$TMP/inter" "$INTER_FONT" "$INTER_URL"
extract_or_die "$TMP/inter" "$INTER_LICENCE" "$INTER_URL"

curl -fsSL --retry 3 -o "$TMP/jbmono.zip" "$JBMONO_URL"
python3 -m zipfile -e "$TMP/jbmono.zip" "$TMP/jbmono"
for font in "$JBMONO_REGULAR" "$JBMONO_MEDIUM" "$JBMONO_BOLD"; do
    extract_or_die "$TMP/jbmono" "$font" "$JBMONO_URL"
done
extract_or_die "$TMP/jbmono" "$JBMONO_LICENCE" "$JBMONO_URL"

mkdir -p "$TMP/out"
pyftsubset "$TMP/inter/$INTER_FONT" --output-file="$TMP/out/Inter.woff2" \
    --unicodes="$UNICODES" --flavor=woff2
pyftsubset "$TMP/jbmono/$JBMONO_REGULAR" --output-file="$TMP/out/JetBrainsMono-Regular.woff2" \
    --unicodes="$UNICODES" --flavor=woff2
pyftsubset "$TMP/jbmono/$JBMONO_MEDIUM" --output-file="$TMP/out/JetBrainsMono-Medium.woff2" \
    --unicodes="$UNICODES" --flavor=woff2
pyftsubset "$TMP/jbmono/$JBMONO_BOLD" --output-file="$TMP/out/JetBrainsMono-Bold.woff2" \
    --unicodes="$UNICODES" --flavor=woff2

cp "$TMP/inter/$INTER_LICENCE" "$TMP/out/OFL-Inter.txt"
cp "$TMP/jbmono/$JBMONO_LICENCE" "$TMP/out/OFL-JetBrainsMono.txt"

# The budget is checked before anything reaches the tree: over it, the
# run stops and asks (the task never widens the ranges or the budget
# on its own — SPEC-site-shell, ruling 11).
budget=$((300 * 1024))
total=0
for font in Inter.woff2 JetBrainsMono-Regular.woff2 JetBrainsMono-Medium.woff2 JetBrainsMono-Bold.woff2; do
    size=$(wc -c < "$TMP/out/$font")
    total=$((total + size))
    echo "$font: $size bytes"
done
echo "total: $total bytes (budget $budget)"
if [ "$total" -gt "$budget" ]; then
    echo "fetch-fonts: the Latin subsets exceed the 300 KB budget — stop and ask, do not widen the ranges or the budget (SPEC-site-shell, ruling 11)" >&2
    exit 1
fi

mkdir -p "$DEST"
for file in Inter.woff2 JetBrainsMono-Regular.woff2 JetBrainsMono-Medium.woff2 \
    JetBrainsMono-Bold.woff2 OFL-Inter.txt OFL-JetBrainsMono.txt; do
    cp "$TMP/out/$file" "$DEST/$file"
done

# The manifest is regenerated from the written files, so it cannot
# drift from them: one checksum line per file (sha256sum skips the #
# metadata lines), each naming its source URL and path inside the
# archive, and for the fonts the exact subset command.
write_entry() {
    file="$1"
    src="$2"
    path="$3"
    extra="$4"
    (cd "$DEST" && sha256sum "$file")
    echo "#   source: $src"
    echo "#   archive path: $path"
    if [ -n "$extra" ]; then
        echo "#   subset: $extra"
    fi
}
{
    echo "# Provenance for the fonts in this directory; regenerated by"
    echo "# scripts/fetch-fonts.sh. sha256sum -c FONTS.sha256 passes."
    echo "#"
    write_entry "Inter.woff2" "$INTER_URL" "$INTER_FONT" "$SUBSET"
    write_entry "JetBrainsMono-Regular.woff2" "$JBMONO_URL" "$JBMONO_REGULAR" "$SUBSET"
    write_entry "JetBrainsMono-Medium.woff2" "$JBMONO_URL" "$JBMONO_MEDIUM" "$SUBSET"
    write_entry "JetBrainsMono-Bold.woff2" "$JBMONO_URL" "$JBMONO_BOLD" "$SUBSET"
    write_entry "OFL-Inter.txt" "$INTER_URL" \
        "$INTER_LICENCE (renamed copy, contents unmodified)" ""
    write_entry "OFL-JetBrainsMono.txt" "$JBMONO_URL" \
        "$JBMONO_LICENCE (renamed copy, contents unmodified)" ""
} > "$DEST/FONTS.sha256"
