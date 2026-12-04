import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/deploy-panel): a declared Panel titled "Deploy"
// (on_summon: float) whose member view answers two rows - "Deploy target:
// <destination>" (or "this machine") and "Bind deploy-float, or pick the
// panel in the palette." Floated, it is a titled window inside the drop-down
// with the user's drag and a dock button. The figure draws the floated state,
// local pane so the target reads "this machine".

emit({
  name: "deploy-panel",
  alt: "The DropTerm window with the deploy-panel plugin's panel floated: a titled window named Deploy inside the drop-down, reading Deploy target: this machine, with the note to bind deploy-float or pick the panel in the palette.",
  opts: {
    dialog: ({ rrect, frame, text, x0, x1, y0, y1 }) => {
      const out = [];
      const w = 340;
      const h = 118;
      const x = Math.round((x1 - x0 - w) / 2);
      const y = y0 + 56;
      out.push(`<g filter="url(#fig-shadow)">`);
      out.push(rrect(x, y, w, h, 8, "fl-strip"));
      out.push(`</g>`);
      out.push(frame(x + 0.5, y + 0.5, w - 1, h - 1, 8, "s-border", 1));
      out.push(rrect(x + 1, y + 1, w - 2, 30, 7, "fl-chip"));
      out.push(text(x + 14, y + 21, "Deploy", { size: 12.5, cls: "c-fg", weight: "600" }));
      const bw = 42;
      out.push(rrect(x + w - bw - 10, y + 6, bw, 20, 5, "fl-bg"));
      out.push(frame(x + w - bw - 10, y + 6, bw, 20, 5, "s-dim", 0.8));
      out.push(text(x + w - bw - 10 + bw / 2, y + 20, "Dock", { size: 10, cls: "c-fg", anchor: "middle" }));
      out.push(text(x + 16, y + 54, "Deploy target: this machine", { size: 12.5, cls: "c-fg" }));
      out.push(text(x + 16, y + 78, "Bind deploy-float, or pick the", { size: 12.5, cls: "c-dim" }));
      out.push(text(x + 16, y + 97, "panel in the palette.", { size: 12.5, cls: "c-dim" }));
      return out.join("");
    },
  },
});
