#!/bin/sh
# Rasterizes the tray icon once from the app SVG into the two PNGs the
# Windows tray decodes at run time (windows-desktop, P68). The tool is
# ImageMagick 6's `convert`: this machine's only rasterizer (no rsvg,
# inkscape, magick, or resvg; ImageMagick's own SVG delegate is
# missing, so its built-in renderer draws - the trial drew the panel,
# the chevron, the dash, and the wedge right at both sizes).
# `windows-release` reads the same two files for the program's .ico.
# Run from the repository root. No justfile recipe calls this: no gate
# may need ImageMagick.
set -eu

svg=res/icons/hicolor/scalable/apps/io.github.l1br3_io.dropterm.svg

for n in 16 32; do
    convert -background none -density 576 "$svg" -resize "${n}x${n}" -depth 8 "res/icons/dropterm-${n}.png"
done
