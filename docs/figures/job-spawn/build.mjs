import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/job-spawn): palette-pick `job-spawn` starts
// `sleep 2; echo done` off the plugin thread; the start row lands at once,
// the result row about two seconds later, both in the plugin's own output
// channel `job`: "job 1 started", then "job 1 exited 0, wrote: done"
// (the README's walkthrough). The row wraps in the rail's width; lay the
// result out in two lines. The rail is gated off by default - captions say so.

emit({
  name: "job-spawn",
  alt: "The DropTerm window with the job-spawn plugin's job section in the right rail: job 1 started, then job 1 exited 0, wrote: done.",
  opts: {
    rail: ({ x0, y0, title, text }) => {
      const out = [title("job")];
      const rows = [
        ["job 1 started", "c-dim"],
        ["job 1 exited 0,", "c-fg"],
        ["wrote: done", "c-fg"],
      ];
      rows.forEach(([row, cls], index) => {
        out.push(text(x0 + 14, y0 + 58 + index * 22, row, { size: 12, cls }));
      });
      return out.join("");
    },
  },
});
