import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/clipboard-history): rail panel view titled
// "Clipboard", newest clip first, rows cut at 60 chars with …, click writes
// the clip back. Clips are user content; the three here are stand-ins a user
// could have copied. "Entries to keep" defaults to 10 (clamped 1..50).

emit({
  name: "clipboard-history",
  alt: "The DropTerm window with the clipboard-history plugin's Clipboard section in the right rail: three copied lines, newest first, any of which a click puts back on the clipboard.",
  opts: {
    rail: ({ x0, x1, y0, title, rrect, frame, text }) => {
      const out = [title("Clipboard")];
      const clips = ["git push origin main", "cargo watch -x check", "1753941287"];
      clips.forEach((clip, index) => {
        out.push(text(x0 + 14, y0 + 58 + index * 24, clip, { size: 12, cls: "c-fg" }));
      });
      return out.join("");
    },
  },
});
