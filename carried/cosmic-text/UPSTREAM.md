# The carry: cosmic-text 0.19.0 + the color emoji font ahead of the monochrome families

This carry (`carried/cosmic-text`) is `cosmic-text` 0.19.0 exactly as
published on crates.io, with one file patched: `src/font/fallback/unix.rs`
moves `"Noto Color Emoji"` from last to second place in the Unix common
fallback list, right after `"Noto Sans"`. The move is the diff of
pop-os/cosmic-text [PR #328]: it restores the list's order before
[PR #68] put the emoji font last.

## What it fixes

[l1br3-io/dropterm#7]: on Linux, most emoji render in black and white.

The bundled terminal font (Noto Sans Mono) carries no emoji, so every
emoji takes cosmic-text's fallback path. `shape_run` serves each missing
cluster from the first family of the common fallback list, in list
order, that has a glyph for it. The emoji font is the only family of
that list with color glyphs, so every covering family ahead of it wins
a codepoint in monochrome. Which families cover which emoji depends on
what is installed; with the bundled font as primary, on the system the
probe ran on:

| Cluster | Rendered from (published order) |
|---|---|
| 😀 | DejaVu Sans |
| ✅ | FreeSans |
| 🔥 | FreeMono |
| 👍 🔍 🟢 🖥 📦 | Noto Sans Symbols2 |
| 🚀 | Noto Color Emoji (no earlier family covers it) |

Only the last row is color, which is the issue's report: of its five
emoji, one renders in color.

## The change

One two-line move in `src/font/fallback/unix.rs`: the `"Noto Color
Emoji"` entry and its comment, from the end of `common_fallback()` to
second place. Nothing else differs from the published crate (the
archive's SHA-256 is the `Cargo.lock` checksum at the carry,
`be17b688510d934ce13f48a2beba700e11583e281e0fda99c22bb256a14eda73`).

The copy omits what the workspace build never reads: the crate's
`fonts/` fixture directory (about 3.7 MB of third-party fonts that three
of its tests and two of its benches load at runtime), `sample/`,
`screenshots/`, its dev scripts, CI files and dotfiles, `Cargo.lock` and
`deny.toml`. The file compiles only on Unix other than macOS and Android
(`all(unix, not(any(target_os = "android", target_os = "macos")))`), so
the carry is inert on macOS and Windows.

## Upstream

- [pop-os/cosmic-text#327] - "Inconsistent emoji rendering", open since
  2024-11-16.
- [PR #328] - the revert of PR #68, open since 2024-11-16: +2/-2 lines,
  the same move as this carry.
- [PR #68] (commit `66288ab`, merged 2023-02-04) - moved the emoji font
  last because, with it second, it served the digits and the space on a
  system without Noto Sans.
- [squidowl/cosmic-text PR #1] - the fix PR #68's author named on #328
  (emoji detection during font selection), done in a downstream fork
  (+249/-43 across six files): detect
  color glyph support in `Font`, and during shaping upgrade clusters
  with emoji presentation to a color font even when an earlier family
  covers them. That keeps text-default symbols monochrome. It is the
  retirement to aim for; a two-line reorder cannot express it.

## Why second, not first

PR #328's author reports that the emoji font *first* "breaks text
rendering completely". Measured on 0.19.0 with Noto Sans installed and
a primary that is not installed: with the emoji font first, 58 clusters
that are not emoji (the space, the digits, `# * © ®`) move from Noto
Sans to the emoji font - PR #68's report reproduced. Second, none do:
Noto Sans still serves them.

## What it costs

A reorder cannot tell an emoji from a text symbol, so every codepoint
that the emoji font covers and an earlier family covered monochrome now
renders in color. Over Noto Color Emoji's whole cmap, with the bundled
font as primary and this system's fonts (cmap accounting):

| Codepoints the bundled font lacks | Count | Result of the carry |
|---|---|---|
| default emoji presentation (😀 ✅ 🔥 …) | 369 | color: the fix |
| emoji with default text presentation | 185 | color: the cost |
| covered by both fonts (`0-9 # * © ® ™ ℹ …`) | 30 | unchanged: the primary keeps them |

The cost set, by the family that renders it today: DejaVu Sans (☺ ☹ ⚠ ☑
☎ ✂ ✈ ✉ ✏ ✔ ✖ ❤ ❄ ❇ ⚙ ☀ ☁ ☂ ♀ ♂ ♠ ♣ ♥ ♦ ♟ …), Noto Sans Symbols2
(⏱ ⛈ 🖥 🖨 🖱 🗺 🛠 …), FreeSans (⏮ ⏭ ⏯ ⏸ ⏹ ⏺ Ⓜ 🅰 🅱 🅾 🅿), Noto
Sans Symbols and FreeMono (a handful each). `✓ ✗ ★ ☆ ♪ ♫ ← ↑ → ↓` are
not emoji and do not move. A text-presentation selector (VS15) does not
hold them back: `❤︎` renders in color like `❤️`. The owner accepted this
tradeoff on the issue; the presentation-aware fix belongs upstream.

Two further limits:

- A configured font that ships its own emoji glyphs keeps them, because
  the shaper never replaces a glyph the primary has: under DejaVu Sans
  Mono, ❤ ⚡ ✔ stay monochrome.
- The PR #68 exposure survives in one corner: text shaped with a primary
  that is not installed, on a system without Noto Sans, takes the digits
  and the space from the emoji font. Terminal text always names an
  installed family (`resolve_family` in `dropterm/src/terminal/host.rs`
  walks to the bundled face), so terminal output is not exposed.

## How it was measured

A scratch crate outside the tree (not committed) shaped a corpus through
`ShapeLine::new(.., Shaping::Advanced, 4)` - the call gpui-pre-wgpu's
text system makes - with a `FontSystem` that loads the two bundled
`NotoSansMono-*.ttf` faces plus the system fonts, for three primaries
(Noto Sans Mono, DejaVu Sans Mono, and an uninstalled one) and with Noto
Sans present and removed, once per list variant. Keyed on cluster, all
2704 clusters split identically under the three variants; with the
bundled font, the one-character default-emoji entries from the color
font went from 6 of 23 (published) to 23 of 23 (second and first), and
63 text-default characters changed family. The cmap table above comes
from `fc-query --format=%{charset}` over the same fonts and
`Emoji_Presentation` from Unicode's `emoji-data.txt`.

## Retirement

A `cosmic-text` release whose `unix.rs` carries PR #328, or the
presentation-aware fix. On a cosmic-text bump before that: replace the
copy's sources with the new release and re-apply the two-line move; the
`dropterm` crate's test
`the_carried_text_shaper_tries_the_color_emoji_font_before_the_monochrome_families`
fails `just check` when the move is missing. When the release carries
it: delete `carried/cosmic-text/`, remove its `exclude` and
`[patch.crates-io]` entries in the root `Cargo.toml`, and remove that
test.

[l1br3-io/dropterm#7]: https://github.com/l1br3-io/dropterm/issues/7
[pop-os/cosmic-text#327]: https://github.com/pop-os/cosmic-text/issues/327
[PR #328]: https://github.com/pop-os/cosmic-text/pull/328
[PR #68]: https://github.com/pop-os/cosmic-text/pull/68
[squidowl/cosmic-text PR #1]: https://github.com/squidowl/cosmic-text/pull/1
