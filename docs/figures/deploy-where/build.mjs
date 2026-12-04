import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/deploy-where): one command opens a pick dialog —
// title "Deploy where?", rows Staging and Production (class danger) — over the
// palette's shape: full-surface scrim, top-centered panel. The pick logs one
// line, `deploy-where: picked staging|prod`; it never types into the pane.

emit({
  name: "deploy-where",
  alt: "The DropTerm window with the deploy-where plugin's pick dialog over the pane: the title Deploy where? above two rows, Staging highlighted in the accent color and Production in red.",
  opts: {
    dialog: ({ rrect, frame, text, x0, x1, y0, y1 }) => {
      const out = [];
      out.push(rrect(x0, y0, x1 - x0, y1 - y0, 0, "fl-scrim"));
      const w = 340;
      const h = 132;
      const x = Math.round((x1 - x0 - w) / 2);
      const y = y0 + 20;
      out.push(`<g filter="url(#fig-shadow)">`);
      out.push(rrect(x, y, w, h, 8, "fl-strip"));
      out.push(`</g>`);
      out.push(frame(x + 0.5, y + 0.5, w - 1, h - 1, 8, "s-border", 1));
      out.push(text(x + 16, y + 27, "Deploy where?", { size: 12.5, cls: "c-fg", weight: "600" }));
      out.push(rrect(x + 10, y + 42, w - 20, 34, 5, "fl-chip"));
      out.push(frame(x + 10, y + 42, w - 20, 34, 5, "s-acc", 1.4));
      out.push(text(x + 20, y + 63, "Staging", { size: 12.5, cls: "c-acc", weight: "600" }));
      out.push(text(x + 20, y + 101, "Production", { size: 12.5, cls: "c-red" }));
      return out.join("");
    },
  },
});
