import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/tasks-panel): panel_view in the right rail titled
// "Tasks"; row 1 is the filter field, placeholder "Filter…"; undone rows are
// default color with ○, done rows green with ◉. The README's walkthrough task
// is "ship the examples"; the second row is a task a user could have added.

emit({
  name: "tasks-panel",
  alt: "The DropTerm window with the tasks-panel plugin's Tasks section in the right rail: a Filter field, one open task with an open-circle icon, and one done task in green with a filled-circle icon.",
  opts: {
    rail: ({ x0, x1, y0, text, rrect, frame }) => {
      const out = [];
      out.push(text(x0 + 14, y0 + 28, "Tasks", { size: 12.5, cls: "c-fg", weight: "600" }));
      out.push(rrect(x0 + 12, y0 + 44, x1 - x0 - 24, 26, 5, "fl-chip"));
      out.push(frame(x0 + 12, y0 + 44, x1 - x0 - 24, 26, 5, "s-border", 1));
      out.push(text(x0 + 20, y0 + 61, "Filter…", { size: 11.5, cls: "c-dim" }));
      out.push(text(x0 + 14, y0 + 96, "○ ship the examples", { size: 12, cls: "c-fg" }));
      out.push(text(x0 + 14, y0 + 122, "◉ update the docs", { size: 12, cls: "c-green" }));
      return out.join("");
    },
  },
});
