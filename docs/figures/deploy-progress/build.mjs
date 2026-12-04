import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/deploy-progress): while the demo job runs, the
// chip `◐ Deploying <n>%` LEADS the chips band (cancellable; clicking sends a
// cancel intent), and the rail section "Deploy" counts the steps with the
// verbatim row "Step <n> of 10. Click the chip to cancel." The figure draws
// step 3.

emit({
  name: "deploy-progress",
  alt: "The DropTerm window with the deploy-progress plugin running: the chip ◐ Deploying 30% leading the chips band, and the rail's Deploy section counting Step 3 of 10 with a note that clicking the chip cancels.",
  opts: {
    chips: [["◐ Deploying 30%", "c-fg"], ["○ zsh", "c-dim"], ["⌂ ~/dropterm4", "c-fg"], ["⎇ main", "c-fg"], ["⧗ build 2:41", "c-fg"], ["◷ 12:34", "c-fg"]],
    rail: ({ x0, y0, title, text }) => {
      const out = [title("Deploy")];
      // the row wraps in the rail's width; lay it out in two lines
      out.push(text(x0 + 14, y0 + 58, "Step 3 of 10. Click", { size: 12, cls: "c-fg" }));
      out.push(text(x0 + 14, y0 + 78, "the chip to cancel.", { size: 12, cls: "c-fg" }));
      return out.join("");
    },
  },
});
