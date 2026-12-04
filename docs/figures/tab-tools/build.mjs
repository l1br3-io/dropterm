import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/tab-tools): a right-rail switcher view titled
// "Tabs", one row per tab (row text = the tab's own title), press selects;
// tab-rename asks in a "Rename tab" input dialog. The figure draws the rail
// view; the strip behind holds the tabs the rows list.

emit({
  name: "tab-tools",
  alt: "The DropTerm window with the tab-tools plugin's Tabs section in the right rail: one row per tab, a press on which selects it.",
  opts: {
    rail: ({ x0, y0, title, rrect, frame, text }) => {
      const out = [title("Tabs")];
      const tabs = ["Terminal 1", "Terminal 2"];
      tabs.forEach((tab, index) => {
        const ry = y0 + 44 + index * 30;
        if (index === 0) {
          out.push(rrect(x0 + 10, ry, 180, 24, 5, "fl-chip"));
          out.push(frame(x0 + 10, ry, 180, 24, 5, "s-acc", 1.2));
        }
        out.push(text(x0 + 18, ry + 16, tab, { size: 12, cls: index === 0 ? "c-fg" : "c-dim" }));
      });
      return out.join("");
    },
  },
});
