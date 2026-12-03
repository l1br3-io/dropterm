// The docs home's seam (DD-7): the six approved cards and the six
// per-group page lists, rendered straight from _data/docs_nav.json —
// the same file the sidebar reads, so the data stays one. The markup
// is the Jekyll layout's docs-home seam, ported: the screenshot slot
// renders nothing today because no screenshot is supplied. Pure SSR:
// no browser API, no client JavaScript needed.
import nav from "../../_data/docs_nav.json";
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
          <a className="docs-home-card" href={routeOf(card.path)} key={card.path}>
            <span dangerouslySetInnerHTML={{ __html: ICONS[card.icon] }} />
            <span className="docs-home-card-title">{labels.get(card.path) ?? card.path}</span>
            <span className="docs-home-card-blurb">{card.blurb}</span>
          </a>
        ))}
      </div>
      {nav.groups.map((group) => (
        <section className="docs-home-group" key={group.title}>
          <h2>{group.title}</h2>
          <ul>
            {group.pages.map((page) => (
              <li key={page.path}>
                <a href={routeOf(page.path)}>{page.label}</a>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </>
  );
}
