// The marketing pages' shared chrome (DD-8, DD-9): the nav — with the
// theme toggle, which the marketing layout carried for both pages —
// the footer, and the icon helper the landing and the download page
// both render. The markup is the marketing layout's, ported; the
// class names and link destinations are kept.
import React, { useEffect, useState } from "react";
import Link from "@docusaurus/Link";
import useBaseUrl from "@docusaurus/useBaseUrl";
import { ICONS } from "./Icon";

export function Icon({ name }) {
  return (
    <span
      aria-hidden="true"
      dangerouslySetInnerHTML={{ __html: ICONS[name] }}
    />
  );
}

function ThemeToggle() {
  // The classic theme's provider does not wrap a Layout-free page, so
  // the toggle speaks the same contract directly: the data-theme and
  // data-theme-choice attributes on <html> and the 'theme' storage
  // key the docs navbar's toggle reads — the one mechanism, whether
  // it is this button or that one doing the flipping. Storage access
  // is wrapped: private modes refuse it. The label lags until
  // hydration, the way Docusaurus's own color-mode state does.
  const [choice, setChoice] = useState("dark");
  useEffect(() => {
    // The js class gates the script-built control: with scripts off
    // there is no dead toggle.
    document.documentElement.classList.add("js");
    setChoice(
      document.documentElement.getAttribute("data-theme-choice") ?? "dark"
    );
  }, []);
  return (
    <button
      type="button"
      id="theme-toggle"
      className="theme-toggle"
      aria-label={choice === "dark" ? "Switch to light theme" : "Switch to dark theme"}
      onClick={() => {
        const next = choice === "dark" ? "light" : "dark";
        document.documentElement.setAttribute("data-theme", next);
        document.documentElement.setAttribute("data-theme-choice", next);
        try {
          window.localStorage.setItem("theme", next);
        } catch {
          // Private modes refuse storage; the attribute still flips.
        }
        setChoice(next);
      }}
    >
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" focusable="false"><circle cx="8" cy="8" r="6.25" fill="none" stroke="currentColor" strokeWidth="1.5"/><path d="M8 1.75a6.25 6.25 0 0 1 0 12.5Z" fill="currentColor"/></svg>
    </button>
  );
}

export function MarketingNav() {
  return (
    <nav className="site-nav">
      <div className="container nav-inner">
        {/* The app icon rides the wordmark, the docs navbar's logo
            treatment (landing.css's .nav-icon): both theme variants
            render and the stylesheet picks one — the landing page has
            no ThemedComponent wrapper to do it. Empty alt: the
            wordmark text names it already. */}
        <Link to="/" className="wordmark">
          <img
            className="nav-icon icon-light"
            src={useBaseUrl("/docs/assets/icon.svg")}
            alt=""
          />
          <img
            className="nav-icon icon-dark"
            src={useBaseUrl("/img/icon-dark.svg")}
            alt=""
          />
          dropterm
        </Link>
        <Link to="/docs/" className="nav-link">Docs</Link>
        <Link to="/download/" className="nav-link">Download</Link>
        <a href="https://github.com/l1br3-io/dropterm" className="github-link" aria-label="GitHub repository">
          <svg width="20" height="20" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.63 7.63 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8z"/></svg>
        </a>
        <ThemeToggle />
      </div>
    </nav>
  );
}

export function MarketingFooter() {
  return (
    <footer>
      {/* The footer in three columns (landing LD5): the spec's
          headings and links, the credit line and the GitHub icon the
          old footer's, unchanged. DropTerm has no Legal column and no
          community links: no such pages (SPEC-landing). */}
      <div className="container footer-columns">
        <div className="footer-col">
          <h2 className="footer-heading">Get started</h2>
          <ul>
            <li><Link to="/download/">Download</Link></li>
            <li><Link to="/docs/">Documentation</Link></li>
          </ul>
        </div>
        <div className="footer-col">
          <h2 className="footer-heading">Learn</h2>
          <ul>
            <li><Link to="/docs/">Introduction</Link></li>
            <li><Link to="/docs/howto/">Common tasks</Link></li>
            <li><Link to="/docs/faq/">FAQ</Link></li>
            <li><Link to="/docs/releases/">Release notes</Link></li>
          </ul>
        </div>
        <div className="footer-col">
          <h2 className="footer-heading">Contribute</h2>
          <ul>
            <li><a href="https://github.com/l1br3-io/dropterm">GitHub</a></li>
            <li><a href="https://github.com/l1br3-io/dropterm/blob/main/CONTRIBUTING.md">Contributing</a></li>
          </ul>
        </div>
      </div>
      <div className="container footer-inner">
        <p>Built by the <a href="https://github.com/l1br3-io/dropterm" target="_blank" rel="noopener noreferrer">DropTerm contributors</a> — a terminal that stays out of the way.</p>
        <a href="https://github.com/l1br3-io/dropterm" aria-label="GitHub" target="_blank" rel="noopener noreferrer">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 0C5.374 0 0 5.373 0 12c0 5.302 3.438 9.8 8.207 11.387.599.111.793-.261.793-.577v-2.234c-3.338.726-4.033-1.416-4.033-1.416-.546-1.387-1.333-1.756-1.333-1.756-1.089-.745.083-.729.083-.729 1.205.084 1.839 1.237 1.839 1.237 1.07 1.834 2.807 1.304 3.492.997.107-.775.418-1.305.762-1.604-2.665-.305-5.467-1.334-5.467-5.931 0-1.311.469-2.381 1.236-3.221-.124-.303-.535-1.524.117-3.176 0 0 1.008-.322 3.301 1.23A11.509 11.509 0 0 1 12 5.803c1.02.005 2.047.138 3.006.404 2.291-1.552 3.297-1.23 3.297-1.23.653 1.653.242 2.874.118 3.176.77.84 1.235 1.911 1.235 3.221 0 4.609-2.807 5.624-5.479 5.921.43.372.823 1.102.823 2.222v3.293c0 .319.192.694.801.576C20.566 21.797 24 17.3 24 12c0-6.627-5.373-12-12-12z"/></svg>
        </a>
      </div>
    </footer>
  );
}
