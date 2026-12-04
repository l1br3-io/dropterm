// The docs home's seam (DD-7): the six approved cards, rendered
// straight from _data/docs_nav.json — the same file the sidebar
// reads, so the data stays one. The markup is the Jekyll layout's
// docs-home seam, ported: the screenshot slot renders nothing today
// because no screenshot is supplied. The six per-group page lists
// are gone (site-structure DS-2): the sidebar beside the page
// carries them, and at phone width the same list sits behind the
// menu button. Pure SSR: no browser API, no client JavaScript needed.
import nav from "../../_data/docs_nav.json";
import Link from "@docusaurus/Link";
import { ICONS } from "./Icon";

const routeOf = (pagePath) =>
  pagePath === "index.md" || pagePath === "index.mdx"
    ? "/docs/"
    : /(^|\/)README\.mdx?$/.test(pagePath)
      ? `/docs/${pagePath.replace(/(^|\/)README\.mdx?$/, "")}/`
      : `/docs/${pagePath.replace(/\.(md|mdx)$/, "")}/`;

export default function HomeSeam() {
  const labels = new Map(
    nav.groups.flatMap((group) => group.pages.map((page) => [page.path, page.label]))
  );
  return (
    <>
      <div className="docs-home-cards">
        {nav.home_cards.map((card) => (
          <Link className="docs-home-card" to={routeOf(card.path)} key={card.path}>
            <span dangerouslySetInnerHTML={{ __html: ICONS[card.icon] }} />
            <span className="docs-home-card-title">{labels.get(card.path) ?? card.path}</span>
            <span className="docs-home-card-blurb">{card.blurb}</span>
          </Link>
        ))}
      </div>
    </>
  );
}
