import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/project-go): palette-pick `project-go` opens the
// pick dialog - kind 'pick', title "Go to project" - one row per project in
// the script's list, each named by its last path segment: /home/me/src/app,
// /home/me/src/dropterm, /home/me/notes give app, dropterm, notes. The pick
// rides the palette's shape: full-surface scrim, top-centered panel. Picking
// one selects the tab already working there or opens a new tab in it; Escape
// or the scrim dismisses.

emit({
  name: "project-go",
  alt: "The DropTerm window with the project-go plugin's Go to project pick dialog over the pane: app focused in accent, dropterm and notes below.",
  opts: {
    dialog: ({ rrect, frame, text, x0, x1, y0, y1 }) => {
      const out = [];
      out.push(rrect(x0, y0, x1 - x0, y1 - y0, 0, "fl-scrim"));
      const w = 340;
      const rows = ["app", "dropterm", "notes"];
      const h = 62 + rows.length * 40;
      const x = Math.round((x1 - x0 - w) / 2);
      const y = y0 + 20;
      out.push(`<g filter="url(#fig-shadow)">`);
      out.push(rrect(x, y, w, h, 8, "fl-strip"));
      out.push(`</g>`);
      out.push(frame(x + 0.5, y + 0.5, w - 1, h - 1, 8, "s-border", 1));
      out.push(text(x + 16, y + 27, "Go to project", { size: 12.5, cls: "c-fg", weight: "600" }));
      rows.forEach((row, index) => {
        const top = y + 42 + index * 40;
        out.push(rrect(x + 10, top, w - 20, 34, 5, "fl-chip"));
        if (index === 0) out.push(frame(x + 10, top, w - 20, 34, 5, "s-acc", 1.4));
        out.push(text(x + 20, top + 21, row, { size: 12.5, cls: index === 0 ? "c-acc" : "c-fg", weight: index === 0 ? "600" : undefined }));
      });
      return out.join("");
    },
  },
});
