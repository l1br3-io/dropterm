// DC-2 (contributor-pages): the research records are immutable — no
// record's bytes change — and seven of them carry relative links into
// development.md, testing.md, and architecture.md, the three
// contributor pages the build excludes. DD-4 would fail the build on
// those links. This plugin re-points exactly those links — only in
// docs/docs/research/, only the ../<file>.md forms, any #anchor kept
// — to the GitHub blob URLs DC-3's redirects carry. It is wired as
// beforeDefaultRemarkPlugins, ahead of the link resolver, so DD-4
// never sees these links; every other broken markdown link still
// throws. The form matches what a reader gets on GitHub: the raw
// markdown, where the repository file is the page.
const GITHUB_BLOB =
  "https://github.com/l1br3-io/dropterm/blob/main/docs/docs/";
const OFFSITE = /^(\.\.\/)(development|testing|architecture)\.md$/;

function resolveOffsiteLinks() {
  function visit(node, filePath) {
    if (node.type === "link" && typeof node.url === "string") {
      const [bare, hash = ""] = node.url.split("#", 2);
      const posixPath = filePath.replace(/\\/g, "/");
      const inResearch = /\/docs\/docs\/research\//.test(posixPath);
      const match = inResearch ? OFFSITE.exec(bare) : null;
      if (match) {
        node.url = GITHUB_BLOB + match[2] + ".md" + (hash ? `#${hash}` : "");
      }
    }
    for (const child of node.children ?? []) {
      visit(child, filePath);
    }
  }
  return (tree, file) => {
    const filePath = file.path ?? file.history?.[0] ?? "";
    visit(tree, filePath);
  };
}

module.exports = resolveOffsiteLinks;
