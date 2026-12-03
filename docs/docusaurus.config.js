// DropTerm's docs site on Docusaurus 3 (SPEC-docs-docusaurus.md).
// CommonJS, as create-docusaurus emits. Comments say why, not what.

// DD-7: one redirect list, generated from redirect_from frontmatter by
// scripts/gen_redirects.py — never hand-edited.
const redirects = require("./redirects.json");

// DD-4: a broken link or anchor fails the build. Wave runs "warn"
// and "ignore" here; this site does not. The markdown-link hook is a
// function rather than the string "throw" so a broken link's message
// names the file and the fix.
function onBrokenMarkdownLinks({ sourceFilePath, url }) {
  throw new Error(
    `Broken markdown link in ${sourceFilePath}: ${url}. ` +
      "Fix the link's target; this site never ships a broken link."
  );
}

// One Jekyll-era habit: pages — research records included — name the
// porting-architecture record by its file path, and Jekyll's
// relative-links plugin resolved that to the record's URL. The record
// ships as a static file now, so this remark plugin re-points such
// links the same way; no page's bytes change.
function resolveRecordLinks() {
  const recordFile = "porting-architecture.html";
  const recordUrl = "/docs/research/porting-architecture/";
  function visit(node) {
    if (node.type === "link" && typeof node.url === "string") {
      const [bare, hash = ""] = node.url.split("#", 2);
      if (bare === recordFile || bare.endsWith("/" + recordFile)) {
        node.url = recordUrl + (hash ? `#${hash}` : "");
      }
    }
    for (const child of node.children ?? []) {
      visit(child);
    }
  }
  return (tree) => visit(tree);
}

// The porting-architecture record is a standalone HTML visualization;
// Jekyll served it raw (layout: none). Docusaurus can neither compile
// .html as markdown (its MDX loader rule is /\.mdx?$/) nor count a
// static file as a valid link target, so the record keeps its URL
// through a real route — the placeholder page under src/pages — and
// this plugin, with no npm packages, copies the record's verbatim
// bytes over that route's emitted file once the build is done. What
// ships is the record itself, byte for byte.
function droptermPortingRecord(context) {
  const fs = require("fs");
  const path = require("path");
  const record = path.join(
    context.siteDir,
    "docs/research/porting-architecture.html"
  );
  return {
    name: "dropterm-porting-record",
    postBuild({ outDir }) {
      fs.copyFileSync(
        record,
        path.join(outDir, "docs/research/porting-architecture/index.html")
      );
    },
  };
}

const config = {
  title: "DropTerm",  tagline:
    "A native, Yakuake/Guake-style drop-down terminal for COSMIC, GNOME, X11, and macOS, written in Rust on GPUI.",
  // DD-1: GitHub Pages under a subpath. The separator keeps the
  // <title> shape Jekyll emitted ("Configuration · DropTerm").
  url: "https://l1br3-io.github.io",
  baseUrl: "/dropterm/",
  titleDelimiter: "·",
  // DD-1: every URL keeps the slash it has today.
  trailingSlash: true,
  // DD-4: a broken link or anchor fails the build. Wave runs "warn"
  // and "ignore" here; this site does not.
  onBrokenLinks: "throw",
  onBrokenAnchors: "throw",
  markdown: {
    // DD-3: .md stays CommonMark, .mdx is MDX, so no existing page is
    // parsed as JSX.
    format: "detect",
    hooks: {
      // The top-level onBrokenMarkdownLinks is deprecated since 3.9.
      onBrokenMarkdownLinks,
    },
  },
  favicon: "docs/assets/icon.svg",
  presets: [
    [
      "@docusaurus/preset-classic",
      {
        // No blog scaffold: the site never had one.
        blog: false,
        docs: {
          routeBasePath: "docs",
          sidebarPath: require.resolve("./sidebars.js"),
          // Classic's edit link points at the editor; the link today
          // pointed at the blob view of the same page on main. The
          // string form is concatenated with the doc path relative to
          // the content root, so it ends at the repo's docs/docs/.
          editUrl: "https://github.com/l1br3-io/dropterm/edit/main/docs/docs/",
          // Categories stay permanently expanded: today's sidebar has
          // six always-visible groups, not folders.
          sidebarCollapsible: false,
          remarkPlugins: [resolveRecordLinks],
        },
      },
    ],
  ],
  plugins: [
    droptermPortingRecord,
    [
      "@docusaurus/plugin-client-redirects",
      {
        redirects,
      },
    ],
  ],
  themeConfig: {
    colorMode: {
      // Site-parity ruling 2: dark default with a light toggle. The
      // OS preference does not override the default.
      defaultMode: "dark",
      disableSwitch: false,
      respectPrefersColorScheme: false,
    },
    navbar: {
      // The docs navbar today: wordmark, Docs, Download, GitHub.
      title: "DropTerm",
      items: [
        { to: "docs/", label: "Docs", position: "left" },
        { to: "download/", label: "Download", position: "left" },
        {
          href: "https://github.com/l1br3-io/dropterm",
          position: "right",
        },
      ],
    },
  },
};

module.exports = config;
