import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/tab-menu): two tab-menu rows on a tab's
// right-click menu, under one Plugins entry - Mark for review
// (tabs.label 'review' 'yellow', skipped when already marked) and
// Clear label (the empty-text clear). The badge is the core labels
// plugin's paint, a yellow review label beside the tab's title.

const MENU_ROW = 26;

emit({
  name: "tab-menu",
  alt: "The DropTerm window with the tab-menu example's Plugins submenu open on a tab's right-click menu - Mark for review and Clear label - beside a tab wearing its review badge.",
  opts: {
    tabs: [
      { label: "Terminal 1", active: true },
      { label: "Terminal 2", badge: "review" },
      { label: "Terminal 3" },
    ],
    dialog: ({ rrect, frame, text, x0, x1, y0 }) => {
      const out = [];
      const rows = [
        "Pin Tab",
        "Duplicate Tab",
        "Move to top",
        "Move to bottom",
        "",
        "Plugins ›",
        "",
        "Close Tab",
      ];
      // The main menu, anchored under the strip's right corner.
      const w = 176;
      const h = rows.length * MENU_ROW + 12;
      const x = x1 - w - 14;
      const y = y0 + 8;
      out.push(`<g filter="url(#fig-shadow)">`);
      out.push(rrect(x, y, w, h, 8, "fl-strip"));
      out.push(`</g>`);
      out.push(frame(x + 0.5, y + 0.5, w - 1, h - 1, 8, "s-border", 1));
      let ry = y + 22;
      for (const row of rows) {
        if (row === "") {
          out.push(
            `<path class="iso-line s-border" stroke-width="1" d="M${x + 10} ${ry + 2}L${x + w - 10} ${ry + 2}"/>`,
          );
          ry += 10;
          continue;
        }
        const lit = row === "Plugins ›";
        if (lit) out.push(rrect(x + 6, ry - 14, w - 12, 24, 5, "fl-acc"));
        out.push(text(x + 14, ry + 2, row, { size: 12, cls: lit ? "c-onacc" : "c-fg" }));
        ry += MENU_ROW;
      }
      // The Plugins submenu, opening to the left of its parent entry.
      const sub = ["Mark for review", "Clear label"];
      const sw = 168;
      const sh = sub.length * MENU_ROW + 12;
      const sx = x - sw - 6;
      const sy = y + 4 * MENU_ROW + 18;
      out.push(`<g filter="url(#fig-shadow)">`);
      out.push(rrect(sx, sy, sw, sh, 8, "fl-strip"));
      out.push(`</g>`);
      out.push(frame(sx + 0.5, sy + 0.5, sw - 1, sh - 1, 8, "s-border", 1));
      // The pointer rests on the first row, as a press would.
      out.push(rrect(sx + 6, sy + 6, sw - 12, 24, 5, "fl-chip"));
      out.push(frame(sx + 6, sy + 6, sw - 12, 24, 5, "s-acc", 1.2));
      sub.forEach((row, index) => {
        out.push(
          text(sx + 14, sy + 22 + index * MENU_ROW, row, {
            size: 12,
            cls: index === 0 ? "c-acc" : "c-fg",
          }),
        );
      });
      return out.join("");
    },
  },
});
