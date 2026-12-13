// DropTerm's docs site on Docusaurus 3 (SPEC-docs-docusaurus.md).
// CommonJS, as create-docusaurus emits. Comments say why, not what.

// DD-7: one redirect list. Generated once from redirect_from
// frontmatter (scripts/gen_redirects.py); since DS-6 stripped that
// frontmatter the list is maintained data, hand-edited — the three
// off-site entries at the end are DC-3's (contributor-pages), and the
// generator must not be re-run over it.
//
// DC-3 (contributor-pages): the plugin gets only the internal
// entries. Its collectRedirects pass normalizes every `to` through
// applyTrailingSlash, and the site pins trailingSlash: true (DD-1),
// which appends a slash to an external blob URL it must not carry
// (GitHub's blob view 404s on it); no config knob exempts an external
// to, and the postBuild hooks run under Promise.all, so no plugin can
// repair the emitted stubs after the fact. The six off-site stubs are
// therefore static source under docs/static/ — the redirects plugin's
// own pinned 3.10.2 template rendered with the exact redirects.json
// URLs, fragment forwarding kept — and Docusaurus copies them to the
// build root verbatim. The off-site entries stay in redirects.json,
// which the nav gate's rule 6 and the site checker read as their
// data.
const redirects = require("./redirects.json");
const siteRedirects = redirects.filter(
  (entry) => !entry.to.startsWith("https://")
);

// DD-9: the release data the download page renders from, read at
// config time — the one Node context the build always has, so the
// generated (just docs-release), gitignored file can be absent
// without breaking the build: the page renders its fallback.
const fs = require("fs");
const path = require("path");
const release = (() => {
  try {
    return JSON.parse(
      fs.readFileSync(path.join(__dirname, "_data", "release.json"), "utf8")
    );
  } catch {
    return null;
  }
})();

// DD-4: a broken link or anchor fails the build. Wave runs "warn"
// and "ignore" here; this site does not. The markdown-link hook is a
// function rather than the string "throw" so a broken link's message
// names the file and the fix — with two tolerated exceptions, both
// scoped rewrites whose return value replaces the link's URL:
// the research records name ../../llms.txt, the Jekyll-root copy the
// cutover retired (DD-11) and the owner's main merges then deleted
// (6bb6c7c7) — so leaving the link as written no longer resolves at
// build time, and the hook re-points it at the served copy's site
// root, where the rendered page lands in the browser either way.
// And the same
// records link development.md, testing.md, and architecture.md
// relatively (DC-2, contributor-pages): those pages are excluded from
// the build, so resolution fails, and the hook re-points exactly
// those links — exactly from docs/docs/research/ — to their GitHub
// blob URLs, fragment kept. Every other broken markdown link throws.
// (The rewrite first lived in a remark plugin ahead of the link
// resolver; the plugin provably runs in Docusaurus's server/worker
// compile path yet the resolver still sees the raw URL there, so the
// hook — config data both bundles share — is the rewrite's home.)
function onBrokenMarkdownLinks({ sourceFilePath, url }) {
  const posixSource = sourceFilePath.replace(/\\/g, "/");
  if (url === "../../llms.txt") {
    return `${SITE_ROOT}/llms.txt`;
  }
  // The path's shape varies with the compile path — the content
  // root's docs segment is collapsed in some (docs/research/x.md,
  // observed) and not in others (docs/docs/research/x.md) — so the
  // scope is the segments both shapes share.
  const offsite =
    posixSource.includes("docs/research/") &&
    /^(\.\.\/)(development|testing|architecture)\.md(#[\w-]+)?$/.exec(url);
  if (offsite) {
    return (
      "https://github.com/l1br3-io/dropterm/blob/main/docs/docs/" +
      offsite[2] +
      ".md" +
      (offsite[3] ?? "")
    );
  }
  throw new Error(
    `Broken markdown link in ${sourceFilePath}: ${url}. ` +
      "Fix the link's target; this site never ships a broken link."
  );
}

// One Jekyll-era habit: pages — research records included — name the
// porting-architecture record by its file path, and Jekyll's
// relative-links plugin resolved that to the record's URL. The record
// ships as a static file now, so this remark plugin re-points such
// links the same way; no page's bytes change. The same habit carries
// the llms.txt links: nine research records name ../../llms.txt, the
// file is deleted from the Jekyll paths (DD-11), and its content
// serves from static/ at the site root — the absolute form names the
// same URL the Jekyll page's relative link resolved to, and scheme'd
// links are external to the link checker.
const SITE_ROOT = "https://l1br3-io.github.io/dropterm";
function resolveRecordLinks() {
  const recordFile = "porting-architecture.html";
  const recordUrl = "/docs/research/porting-architecture/";
  function visit(node) {
    if (node.type === "link" && typeof node.url === "string") {
      const [bare, hash = ""] = node.url.split("#", 2);
      const relative = !bare.startsWith("/") && !/:\/\//.test(bare);
      if (bare === recordFile || bare.endsWith("/" + recordFile)) {
        node.url = recordUrl + (hash ? `#${hash}` : "");
      } else if (
        relative &&
        (bare === "llms.txt" || bare.endsWith("/llms.txt"))
      ) {
        node.url = `${SITE_ROOT}/llms.txt` + (hash ? `#${hash}` : "");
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
    "A powerful, native, cross-platform Yakuake/Guake-style Drop-down terminal, written in Rust on GPUI — autocomplete, Plugins, and more.",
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
    // Mermaid fences (development.md, architecture.md, the
    // portability-plan record, autosuggestions.md) render as diagrams,
    // not code blocks; the theme below must be loaded for this flag
    // to matter.
    mermaid: true,
    hooks: {
      // The top-level onBrokenMarkdownLinks is deprecated since 3.9.
      onBrokenMarkdownLinks,
    },
  },
  favicon: "docs/assets/icon.svg",
  customFields: { release },
  presets: [
    [
      "@docusaurus/preset-classic",
      {
        // No blog scaffold: the site never had one.
        blog: false,
        docs: {
          routeBasePath: "docs",
          sidebarPath: require.resolve("./sidebars.js"),
          // DC-2 (contributor-pages): development, testing, and
          // architecture are repository files now. The build excludes
          // them; redirects.json sends their old URLs to GitHub, the
          // six stubs are static source, and the DD-4 hook re-points
          // the research records' relative links into them.
          exclude: [
            "**/development.md",
            "**/testing.md",
            "**/architecture.md",
          ],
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
        // DD-6: the tokens and fonts are the site's own.
        theme: {
          customCss: require.resolve("./src/css/custom.css"),
        },
      },
    ],
  ],
  plugins: [
    droptermPortingRecord,
    [
      // Local, offline search (lunr): the index builds at build time and
      // queries run client-side, so the site keeps shipping with no
      // external service, no account, and no data leaving the browser —
      // what Algolia DocSearch would need an application and a hosted
      // crawler for. 0.54.1 is the newest release without the
      // open-ask-ai peer dependency (an AI Q&A widget bound to an
      // external AI service); pinned exact like the rest of the
      // toolchain. The bar mounts itself in the navbar; indexPages
      // stays off so the placeholder routes under src/pages (whose
      // bytes the porting record overwrites postBuild, in unspecified
      // order) never enter the index.
      "@easyops-cn/docusaurus-search-local",
      {
        docsRouteBasePath: "docs",
        language: ["en"],
        // "filename", not true: docusaurus serve 3.10.2 treats a URL as
        // an asset only when its last characters look like a short file
        // extension, and appends a trailing slash to everything else,
        // so the `?_=<hash>` form 302s to `search-index.json/?_=<hash>`,
        // a 404, and the bar spins on the failed load under just
        // docs-preview. A hashed filename is also the form a cache can
        // key on: the URL changes when the index does, and no host has
        // to honor a query string.
        hashed: "filename",
        highlightSearchTermsOnTargetPage: true,
      },
    ],
    [
      "@docusaurus/plugin-client-redirects",
      {
        redirects: siteRedirects,
      },
    ],
    // mermaid 11.17's exports map the bare specifier to the slim
    // mermaid.core build, whose tooltip code calls d3's
    // selection.transition() without ever loading d3-transition —
    // hovering a diagram node threw "tooltipElem.transition is not a
    // function". This plugin pins the theme's import to the full
    // build of the same version, the entry mermaid shipped for
    // years. The exact-match alias leaves mermaid's own subpath
    // imports alone; a mermaid bump that renames the file fails the
    // build loudly. A function, because Docusaurus validates plugin
    // entries and takes no bare objects.
    function mermaidFullBuild() {
      return {
        name: "mermaid-full-build",
        configureWebpack() {
          return {
            resolve: {
              alias: {
                "mermaid$": require.resolve("mermaid/dist/mermaid.esm.min.mjs"),
              },
            },
          };
        },
      };
    },
  ],
  // Renders the mermaid fences (see markdown.mermaid above). Same
  // version line as core, so the bundled mermaid matches.
  themes: ["@docusaurus/theme-mermaid"],
  themeConfig: {
    colorMode: {
      // Site-parity ruling 2: dark default with a light toggle. The
      // OS preference does not override the default.
      defaultMode: "dark",
      disableSwitch: false,
      respectPrefersColorScheme: false,
    },
    // The fences (autosuggestions.md, plugins.md, development.md,
    // architecture.md, the portability-plan record) keep mermaid's
    // default palette otherwise: yellow diamonds, pink and blue boxes
    // - colors this muted site never uses, at a scale where the only
    // thing they say is "a theme was left on". The theme NAME sits
    // under theme.dark/theme.light (the client spreads it over
    // options.theme): "base" for dark, wearing this site's dark
    // tokens below; "neutral" for light, because themeVariables are
    // shared by both modes and cannot vary per mode, and mermaid's
    // greyest stock theme is nearer the light tokens than these dark
    // literals could be. Mermaid computes tints from variable values,
    // so they must be literals - var() tokens throw "Unsupported
    // color format". A fence can pin its own colors with classDef,
    // whose !important rules beat every variable; autosuggestions.md's
    // did, in yellow and pink, and that block was removed with this
    // change. Quiet by design: panels, hairline borders, mono text.
    mermaid: {
      theme: { dark: "base", light: "neutral" },
      options: {
        // 11.17's flowchart default look is "neo", whose yellow/pink/blue
        // palette ignores themeVariables; "classic" is the look the
        // variables bind to.
        look: "classic",
        themeVariables: {
          fontFamily:
            '"JetBrains Mono", ui-monospace, "Cascadia Code", Menlo, monospace',
          fontSize: "16px",
          primaryColor: "#111113",
          primaryTextColor: "#fafafa",
          primaryBorderColor: "#27272a",
          lineColor: "#27272a",
          // The surface-shared greys are translucent rather than
          // literals, the same trick edgeLabelBackground rides: a
          // 12%-of-#7f7f7f wash over the dark bg lands on ~#181818,
          // the panel grey these literals used to pin, and over
          // white it lands on ~#ededed, neutral's own node grey -
          // so the cluster slabs sit quietly on both surfaces
          // (opaque #18181b rendered as black boxes on the light
          // record). Opaque literals would need themeVariables to
          // vary per mode, and the shared config cannot.
          secondaryColor: "rgba(127, 127, 127, 0.12)",
          secondaryTextColor: "#a1a1aa",
          secondaryBorderColor: "#27272a",
          tertiaryColor: "rgba(127, 127, 127, 0.12)",
          tertiaryTextColor: "#a1a1aa",
          tertiaryBorderColor: "#27272a",
          edgeLabelBackground: "rgba(127, 127, 127, 0.25)",
          clusterBkg: "rgba(127, 127, 127, 0.12)",
          clusterBorder: "#27272a",
          // Faint on the light cluster wash (~2.2:1); the accepted
          // cost of one shared variable set (owner ruling,
          // 2026-12-05).
          titleColor: "#a1a1aa",
        },
        // mermaid's default useMaxWidth squeezes a diagram into the
        // article column: the keystroke flowchart's natural 1740px
        // rendered at 47%, its configured 16px text at ~8px. At the
        // natural size the text keeps its configured size, and the
        // column scrolls a wide diagram horizontally
        // (.docusaurus-mermaid-container in custom.css).
        flowchart: {
          useMaxWidth: false,
          nodeSpacing: 30,
          rankSpacing: 35,
          padding: 8,
        },
      },
    },
    // DD-6: the code colours are site.css's five code tokens — the
    // same values the checker gates at 4.5:1 on --bg-code in both
    // modes. Docusaurus 3 renders code blocks with prism-react-
    // renderer, so the token colours are a theme object here, not a
    // stylesheet; names and punctuation keep the plain colour, the
    // way Rouge's body colour did.
    prism: {
      theme: {
        plain: { color: "#18181b", backgroundColor: "#f4f4f5" },
        styles: [
          { types: ["comment", "prolog", "doctype", "cdata"], style: { color: "#6b6b75" } },
          { types: ["keyword", "control", "directive", "unit", "boolean", "important", "atrule", "rule"], style: { color: "#2f6b3a" } },
          { types: ["string", "char", "attr-value", "regex", "template-string"], style: { color: "#3d5a80" } },
          { types: ["number", "constant", "symbol"], style: { color: "#6d28a8" } },
          { types: ["operator", "entity", "url"], style: { color: "#3f3f46" } },
        ],
      },
      darkTheme: {
        plain: { color: "#fafafa", backgroundColor: "#18181b" },
        styles: [
          { types: ["comment", "prolog", "doctype", "cdata"], style: { color: "#8a8a93" } },
          { types: ["keyword", "control", "directive", "unit", "boolean", "important", "atrule", "rule"], style: { color: "#7cb987" } },
          { types: ["string", "char", "attr-value", "regex", "template-string"], style: { color: "#a8c8ec" } },
          { types: ["number", "constant", "symbol"], style: { color: "#d3a6ff" } },
          { types: ["operator", "entity", "url"], style: { color: "#d7d7dc" } },
        ],
      },
    },
    navbar: {
      // The docs navbar today, after reactnative.dev's appbar: the
      // icon and the wordmark hold the left edge together, and one
      // right-hand run carries Docs, Download, Contributing, Plugin
      // Gallery, Releases, the GitHub icon, the color-mode toggle,
      // and the search bar, in that order (the toggle and the bar
      // are the theme's and the search plugin's, appended after
      // these items). The logo is the app icon the site already
      // serves at docs/assets/; Infima sizes it at 2rem like RN's.
      title: "DropTerm",
      logo: {
        alt: "The DropTerm icon",
        src: "docs/assets/icon.svg",
        // The icon's dark tile drowns on the dark bar; the variant
        // lifts it (static/img/icon-dark.svg), the site's established
        // theme-paired-figure pattern.
        srcDark: "img/icon-dark.svg",
      },
      items: [
        { to: "docs/", label: "Docs", position: "right" },
        { to: "download/", label: "Download", position: "right" },
        {
          href: "https://github.com/l1br3-io/dropterm/blob/main/CONTRIBUTING.md",
          label: "Contributing",
          position: "right",
        },
        { to: "docs/plugin-gallery/", label: "Plugin Gallery", position: "right" },
        { to: "docs/releases/", label: "Releases", position: "right" },
        {
          // The icon the default item cannot draw: an href-only
          // navbar item renders an empty anchor, so the octocat rides
          // an html item, the same svg the marketing nav carries.
          type: "html",
          position: "right",
          value: `<a class="navbar-github-link" href="https://github.com/l1br3-io/dropterm" aria-label="GitHub repository"><svg width="20" height="20" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" focusable="false"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.63 7.63 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8z"/></svg></a>`,
        },
      ],
    },
  },
};

module.exports = config;
