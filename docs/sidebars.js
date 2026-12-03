// DD-6: the one docs navigation keeps its data in _data/docs_nav.json
// (order is order on screen). This file only reshapes it into classic's
// category form; labels and order are the data file's, never duplicated.
// Files it does not name — the research records — build but stay out of
// the sidebar (DD-8).
const nav = require("./_data/docs_nav.json");

const items = nav.groups.map((group) => ({
  type: "category",
  label: group.title,
  items: group.pages.map((page) => ({
    type: "doc",
    id: page.path.replace(/\.(md|mdx)$/, ""),
    label: page.label,
  })),
}));

module.exports = { sidebar: items };
