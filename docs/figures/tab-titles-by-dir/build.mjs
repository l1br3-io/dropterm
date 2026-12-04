import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/tab-titles-by-dir): tab_title names each tab
// after its cwd's last segment (a manual rename always wins); tab_chips adds
// a badge per tab whose profile is set, badge text = the profile name, tip
// "Running the <profile> profile". The README's walkthrough dirs: projects,
// deploy, tmp, docs.

emit({
  name: "tab-titles-by-dir",
  alt: "The DropTerm window with the tab-titles-by-dir plugin's tabs in the strip: tabs named after their directories - dropterm4, docs and deploy - with one tab wearing its profile's name as a badge.",
  opts: {
    tabs: [
      { label: "dropterm4", active: true },
      { label: "docs" },
      { label: "deploy", badge: "remote" },
    ],
  },
});
