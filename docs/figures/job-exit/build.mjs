import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/job-exit): on child-exit, notify-send with title
// "DropTerm" and body "Tab %d: job finished (exit %d)"; on exit, "Tab %d:
// shell exited". The figure draws the job's notification with a zero exit.

emit({
  name: "job-exit",
  alt: "The DropTerm window, and beside it the job-exit plugin's desktop notification: a card titled DropTerm reading Tab 3: job finished (exit 0).",
  opts: {
    notif: { title: "DropTerm", body: "Tab 3: job finished (exit 0)" },
  },
});
