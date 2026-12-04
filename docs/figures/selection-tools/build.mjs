import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/selection-tools): two context-menu rows,
// "Upper case" and "Lower case" (when: selection), that "stand above
// Settings… behind their own divider" (README). Picking one pastes the
// selection flattened and re-cased, as if typed. The figure draws a selected
// line and the menu over it.

emit({
  name: "selection-tools",
  alt: "The DropTerm window with the selection-tools plugin's context menu open over a selected line: the rows Upper case and Lower case standing above Settings… behind their own divider.",
  opts: {
    pane: {
      lines: [
        [["$ echo ", "c-fg"], ["~/src/oss/l1br3/dropterm4", "c-fg"]],
        [["~/src/oss/l1br3/dropterm4", "c-dim"]],
      ],
      prompt: true,
      ghost: "",
    },
    dialog: ({ rrect, frame, text, x0, x1, y0, y1 }) => {
      const out = [];
      // the selection: highlight over the output line (baseline paneBottom-50)
      out.push(`<rect x="12" y="367" width="204" height="17" rx="3" class="fl-acc" opacity="0.35"/>`);
      // the context menu, anchored beside the selection
      const w = 158;
      const x = 280;
      const y = 320;
      const h = 3 * 28 + 10;
      out.push(`<g filter="url(#fig-shadow)">`);
      out.push(rrect(x, y, w, h, 8, "fl-strip"));
      out.push(`</g>`);
      out.push(frame(x + 0.5, y + 0.5, w - 1, h - 1, 8, "s-border", 1));
      out.push(text(x + 14, y + 24, "Upper case", { size: 12, cls: "c-fg" }));
      out.push(text(x + 14, y + 50, "Lower case", { size: 12, cls: "c-fg" }));
      out.push(rrect(x + 10, y + 62, w - 20, 1, 0, "fl-border"));
      out.push(text(x + 14, y + 88, "Settings…", { size: 12, cls: "c-fg" }));
      return out.join("");
    },
  },
});
