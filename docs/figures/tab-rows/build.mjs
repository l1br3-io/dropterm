import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/tab-rows): a tab running `ssh web-prod` is filled
// with rows — buttons ⧉ (duplicate) and ⇄ (copy host) ahead of the name — and
// the manifest styles tab.remote with background #331122, color #ff9999. The
// remote tab is inactive; the active tab keeps its own highlight.

emit({
  name: "tab-rows",
  alt: "The DropTerm window with the tab-rows plugin's remote tab in the strip: a dark maroon tab named web-prod wearing the manifest's colors, with two small buttons ahead of its name.",
  opts: {
    over: { rbg: "#331122", rt: "#ff9999" },
    tabs: [
      { label: "Terminal 1", active: true },
      { label: "web-prod", remote: true, chips: ["⧉", "⇄"] },
    ],
  },
});
