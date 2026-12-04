import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/ssh-profiles, manifest-only): three offered
// profiles - web-prod, db-staging, build-box - that stand as cards on the
// Plugins settings page and, once added, show in the tab strip's + folder,
// the palette's Switch Profile and the Profiles page. The figure draws the
// strip's + folder open with the three profiles in it.

emit({
  name: "ssh-profiles",
  alt: "The DropTerm window with the ssh-profiles plugin's offered profiles in the tab strip's plus folder: web-prod, db-staging and build-box, ready to open as profiles.",
  opts: {
    dialog: ({ rrect, frame, text, x0, x1, y0, y1 }) => {
      const out = [];
      const rows = ["New tab", "web-prod", "db-staging", "build-box"];
      const w = 158;
      const h = rows.length * 26 + 10;
      const x = 246;
      const y = y0 + 6;
      out.push(`<g filter="url(#fig-shadow)">`);
      out.push(rrect(x, y, w, h, 8, "fl-strip"));
      out.push(`</g>`);
      out.push(frame(x + 0.5, y + 0.5, w - 1, h - 1, 8, "s-border", 1));
      rows.forEach((row, index) => {
        out.push(text(x + 14, y + 24 + index * 26, row, { size: 12, cls: index === 0 ? "c-dim" : "c-fg" }));
        if (index === 0) out.push(rrect(x + 10, y + 33, w - 20, 1, 0, "fl-border"));
      });
      return out.join("");
    },
  },
});
