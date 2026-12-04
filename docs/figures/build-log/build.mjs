import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/build-log): an output channel named "build" in
// the right rail, below the panel views - one row per streamed line.
// log-run streams "job started HH:MM:SS", the lines of `uname -s` and
// `uptime -p`, then "job done". Newest-200/4096-byte caps are caption facts.

emit({
  name: "build-log",
  alt: "The DropTerm window with the build-log plugin's build section in the right rail: a start stamp, the machine's facts from uname and uptime, and the done line, one row per streamed line.",
  opts: {
    rail: ({ x0, y0, title, text }) => {
      const out = [title("build")];
      const rows = [
        ["job started 14:03:22", "c-dim"],
        ["Linux", "c-fg"],
        ["up 2 weeks, 3 days,", "c-fg"],
        ["4 hours, 51 minutes", "c-fg"],
        ["job done", "c-green"],
      ];
      rows.forEach(([row, cls], index) => {
        out.push(text(x0 + 14, y0 + 58 + index * 22, row, { size: 12, cls }));
      });
      return out.join("");
    },
  },
});
