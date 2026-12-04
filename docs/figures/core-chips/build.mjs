import { emit } from "../lib/emit.mjs";

// Truth (dropterm/src/core/plugins/core-chips + docs/docs/bands.md): the
// shipped chrome is one Lua plugin in the binary - eight views, one chip each:
// process ○ shell / ● name, cwd ⌂ ~/…, branch ⎇, command ⧗ name 2:41,
// scrolled ↑<lines> (only when scrolled), clock ◷, activity ● (attention red,
// only when output landed while hidden), pasted ▦ N images (absent at zero).
// The band's right-click menu: Move to top, Move to bottom, Hide, New Tab,
// Pasted Images…, Settings…. The figure draws a working state: a foreground
// build, a scrolled pane, missed activity and pasted images.

emit({
  name: "core-chips",
  example: false,
  alt: "The DropTerm window with its full chips band - foreground process, directory, git branch, last command with its duration, the scrolled-back count, the clock, the missed-activity mark and the tab's pasted images - and the band's right-click menu open above it.",
  opts: {
    chips: [
      ["● just", "c-fg"],
      ["⌂ ~/dropterm4", "c-fg"],
      ["⎇ main", "c-fg"],
      ["⧗ build 2:41", "c-fg"],
      ["↑12", "c-dim"],
      ["◷ 12:34", "c-fg"],
      ["●", "c-red"],
      ["▦ 3 images", "c-fg"],
    ],
    pane: {
      lines: [
        [["$ just build", "c-fg"]],
        [["wrote target/site/build", "c-dim"]],
        [["$ just check", "c-fg"]],
        [["ok", "c-green"], ["  fmt · clippy · test · docs-check", "c-dim"]],
      ],
      prompt: false,
    },
    dialog: ({ rrect, frame, text, x0, x1, y0, y1 }) => {
      const out = [];
      const w = 168;
      const rows = ["Move to top", "Move to bottom", "Hide", "New Tab", "Pasted Images…", "Settings…"];
      const h = rows.length * 26 + 12;
      const x = x1 - w - 14;
      const y = y1 - h - 8;
      out.push(`<g filter="url(#fig-shadow)">`);
      out.push(rrect(x, y, w, h, 8, "fl-strip"));
      out.push(`</g>`);
      out.push(frame(x + 0.5, y + 0.5, w - 1, h - 1, 8, "s-border", 1));
      rows.forEach((row, index) => {
        out.push(text(x + 14, y + 24 + index * 26, row, { size: 12, cls: index === 2 ? "c-fg" : "c-fg" }));
      });
      return out.join("");
    },
  },
});
