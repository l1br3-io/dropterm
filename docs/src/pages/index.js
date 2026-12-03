// The landing (DD-8): docs/index.html and the marketing layout,
// ported. The section order, class names, copy, the terminal mock,
// the three-column footer, and the link destinations are the Jekyll
// pages'; the stylesheet is landing.css, scoped the way the inline
// block was applied only to the marketing pages. The head bits are
// the old front matter, carried byte for byte. The hero's visual is
// the CSS-drawn mock: no screenshot is supplied, so the mock is the
// one visual (landing LD1). The theme toggle drives Docusaurus's own
// color mode — the one mechanism the site has — and stays hidden
// until the page has hydrated, so scripts off leave no dead control.
import React, { useEffect, useState } from "react";
import Head from "@docusaurus/Head";
import Link from "@docusaurus/Link";
import { ICONS } from "../components/Icon";
import "../css/landing.css";

function Icon({ name }) {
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
  const [choice, setChoice] = React.useState("dark");
  useEffect(() => {
    // The js class gates the script-built control: with scripts off
    // there is no dead toggle.
    document.documentElement.classList.add("js");
    setChoice(
      document.documentElement.getAttribute("data-theme-choice") ?? "dark"
    );
  }, []);
  const flip = () => {
    const next = choice === "dark" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", next);
    document.documentElement.setAttribute("data-theme-choice", next);
    try {
      window.localStorage.setItem("theme", next);
    } catch {
      // Private modes refuse storage; the attribute still flips.
    }
    setChoice(next);
  };
  return (
    <button
      type="button"
      id="theme-toggle"
      className="theme-toggle"
      aria-label={choice === "dark" ? "Switch to light theme" : "Switch to dark theme"}
      onClick={flip}
    >
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" focusable="false"><circle cx="8" cy="8" r="6.25" fill="none" stroke="currentColor" strokeWidth="1.5"/><path d="M8 1.75a6.25 6.25 0 0 1 0 12.5Z" fill="currentColor"/></svg>
    </button>
  );
}

const NAV = (
  <nav className="site-nav">
    <div className="container nav-inner">
      <Link to="/" className="wordmark">dropterm</Link>
      <Link to="/docs/" className="nav-link">Docs</Link>
      <Link to="/download/" className="nav-link">Download</Link>
      <a href="https://github.com/l1br3-io/dropterm" className="github-link" aria-label="GitHub repository">
        <svg width="20" height="20" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.63 7.63 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8z"/></svg>
      </a>
      <ThemeToggle />
    </div>
  </nav>
);

const FOOTER = (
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
          <li><a href="https://github.com/l1br3-io/dropterm/blob/main/ROADMAP.md">Roadmap</a></li>
          <li><Link to="/docs/research/">Research &amp; decision log</Link></li>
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

export default function Landing() {
  return (
    <div className="landing">
      <Head>
        <title>DropTerm — the drop-down terminal for Linux and macOS</title>
        <meta name="description" content="A native, Yakuake/Guake-style drop-down terminal built for COSMIC, GNOME, X11, macOS, and Windows. Written in Rust on GPUI." />
        <meta property="og:title" content="DropTerm — the drop-down terminal for Linux and macOS" />
        <meta property="og:description" content="Summon a full terminal at a keypress: tabs, profiles, rich input, and a Lua plugin system over a Rust/GPUI core." />
        <meta property="og:type" content="website" />
      </Head>
      {NAV}
      <main>
        <section className="hero">
          <div className="container">
            <h1>One keypress to your terminal.</h1>
            <p className="subtitle">DropTerm slides a full terminal over your work — tabs, profiles, rich input, and a Lua plugin system — on a Rust and GPUI core. Built for COSMIC, GNOME, X11, macOS, and Windows.</p>
            <div className="cta-row">
              <Link to="/download/" className="cta">Install now &rarr;</Link>
              <a href="https://github.com/l1br3-io/dropterm" className="cta-quiet">View on GitHub</a>
            </div>
            {/* The hero's visual slot (landing LD1): the owner-supplied
                screenshot when both the file and _data/screenshot.json
                exist, the CSS-drawn mock until then. No screenshot is
                supplied, so the mock is the one visual. */}
            <div className="hero-visual">
              <div className="terminal" role="img" aria-label="A DropTerm session: a chips band showing the directory, git branch, last command, and clock, above a prompt running dropterm commands">
                <div className="terminal-header">
                  <span className="terminal-dot"></span><span className="terminal-dot"></span><span className="terminal-dot"></span>
                  <span className="terminal-title">dropterm — summoned with F12</span>
                </div>
                <div className="chips-band">
                  <span className="chip"><b>~/src/dropterm</b></span>
                  <span className="chip"><b>main*</b></span>
                  <span className="chip">last <b>cargo build --locked</b> · 4.1s</span>
                  <span className="chip"><b>12:47</b></span>
                </div>
                <div className="terminal-body"><pre><code><span className="prompt">$</span>{" dropterm new-tab --profile \"ssh web-prod\"\n"}<span className="prompt">$</span>{" dropterm --is-visible\n"}<span className="out">true</span>{"\n"}<span className="prompt">$</span>{" systemctl "}<span className="ghost">status</span></code></pre></div>
              </div>
            </div>
          </div>
        </section>

        {/* The five feature blocks (landing LD2): the spec's block
            table, byte for byte. A div, not a section: the spec's rule
            that every section after the hero has a heading leaves this
            region no heading to carry, and inventing one is wording the
            spec does not approve. */}
        <div className="feature-blocks">
          <div className="container">
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["panel-top-open"] }} />
              <h3 className="feature-title">A terminal you summon, not manage</h3>
              <p className="feature-text">The panel anchors to a screen edge, stays out of Alt-Tab and the dock, and returns focus where it was when it hides. The session stays alive while it is hidden — only the surface goes.</p>
            </article>
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["layers"] }} />
              <h3 className="feature-title">Tabs, profiles, and sessions</h3>
              <p className="feature-text">Tabs, rename, drag reorder, profiles that respawn a tab under <code>ssh web-prod</code> in place. Open tabs and their titles save across restarts; restore is automatic.</p>
            </article>
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["activity"] }} />
              <h3 className="feature-title">The chips band</h3>
              <p className="feature-text">A slim narrating strip: foreground process, directory with git branch, last command and its cost, scrolled-back lines, clock. Most chips copy on click.</p>
            </article>
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["sparkles"] }} />
              <h3 className="feature-title">Rich input</h3>
              <p className="feature-text">Opt in with <code>input_mode</code> and the tab's own history ghosts the rest of your command. Right accepts, Alt+Right takes a word, and your shell's own editing and history stay intact.</p>
            </article>
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["braces"] }} />
              <h3 className="feature-title">Extend it in Lua</h3>
              <p className="feature-text">A plugin is a Lua 5.4 script in your config directory: commands for the keybindings editor, tab titles, chips, dialogs, panel views, state that survives restarts. Hot-reloaded, with the full-trust model stated plainly.</p>
            </article>
          </div>

          {/* The grid (landing LD3): the spec's card table, byte for
              byte, directly after the blocks, its final position. */}
          <section className="grid">
            <div className="container">
              <h2>Everything you need from a drop-down terminal</h2>
              <div className="grid-cards">
                <div className="grid-card">
                  <span className="grid-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["cpu"] }} />
                  <h3 className="grid-title">Rust on GPUI, no web view</h3>
                  <p className="grid-text">The render stack is GPUI over each platform's native surfaces. An always-on RAM log and a memory-diagnostics page ship in the box, so the footprint is published where you can read it.</p>
                </div>
                <div className="grid-card">
                  <span className="grid-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["monitor"] }} />
                  <h3 className="grid-title">The same key everywhere</h3>
                  <p className="grid-text">Layer-shell on COSMIC and Wayland; a GNOME Shell extension and an X11 window mode where layer-shell is missing; source builds on macOS, a Windows port under way. Where a desktop can't do something — the slide on GNOME — DropTerm switches it off and the docs say so.</p>
                </div>
                <div className="grid-card">
                  <span className="grid-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["folder-cog"] }} />
                  <h3 className="grid-title">Profiles</h3>
                  <p className="grid-text">Named presets — command, working directory, scheme, font, scrollback, environment. Switch a tab's profile in place from the context menu.</p>
                </div>
                <div className="grid-card">
                  <span className="grid-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["palette"] }} />
                  <h3 className="grid-title">Theming &amp; sessions</h3>
                  <p className="grid-text">Twelve built-in schemes, your own scheme files in RON, and sessions that save and restore across shutdowns.</p>
                </div>
                <div className="grid-card">
                  <span className="grid-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["plug"] }} />
                  <h3 className="grid-title">Scriptable over D-Bus</h3>
                  <p className="grid-text">A documented V1 contract: the address, both interfaces' members, the CLI verbs' wire encoding, and the stability promise. Drive it from anything.</p>
                </div>
                <div className="grid-card">
                  <span className="grid-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["git-branch"] }} />
                  <h3 className="grid-title">Open source, all local</h3>
                  <p className="grid-text">GPL-3.0-only, written in Rust. One keypress, four moving parts, all local, no daemon you administer.</p>
                </div>
              </div>
            </div>
          </section>
        </div>

        <section className="how">
          <div className="container">
            <div className="header">
              <h2>How it works</h2>
              <p className="subtitle">One keypress, four moving parts — all local, no daemon you administer.</p>
            </div>
            <div className="pipeline">
              <div className="stage"><span className="stage-label">Step 1</span><span className="stage-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["arrow-down-to-line"] }} /><h3>Summon</h3><p>A global key drops the panel from the edge: a layer surface on Wayland, the Shell extension or a plain window where a desktop lacks layer-shell.</p></div>
              <div className="stage"><span className="stage-label">Step 2</span><span className="stage-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["keyboard"] }} /><h3>Work</h3><p>Tabs, rename, drag reorder, profiles that respawn a tab under <code>ssh web-prod</code> in place. Rich input, once enabled, ghosts the rest of your command from the tab's own history.</p></div>
              <div className="stage"><span className="stage-label">Step 3</span><span className="stage-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["code-xml"] }} /><h3>Script</h3><p>Everyday actions are CLI verbs over D-Bus — <code>new-tab</code>, <code>switch-profile-tab</code>, <code>rename-tab</code> — and Lua plugins hear the terminal's events as they happen.</p></div>
              <div className="stage"><span className="stage-label">Step 4</span><span className="stage-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["corner-down-left"] }} /><h3>Return</h3><p>Focus loss hides the panel and hands focus back. Open tabs and their titles save across restarts; restore is automatic.</p></div>
            </div>
            <Link to="/docs/architecture/" className="docs-link">Learn more &rarr;</Link>
          </div>
        </section>

        <section className="prose-section">
          <div className="container">
            <h2>The terminal you don't organize</h2>
            <div className="prose">
              <p>The windowed terminal asks you to place it, switch to it, and clean it up. The drop-down pattern — Yakuake and Guake wrote it — says the terminal is one keypress away and never in the way: it drops over your work, takes input, and returns the screen when you're done.</p>
              <p>The pattern's implementations mostly ride on web views or tie to one desktop. DropTerm keeps the shape and rebuilds the stack natively per platform, so the panel behaves like the desktop's own surfaces: anchored to the work area, compositor-animated where the compositor animates, honest about what a desktop can't do. Sessions survive restarts, profiles carry the setup, and the everyday actions are CLI verbs over D-Bus.</p>
              <Link to="/docs/architecture/" className="read-more">The module map &rarr;</Link>
            </div>
          </div>
        </section>

        <section className="get-started" id="get-started">
          <div className="container">
            <h2>Get started</h2>
            <p className="subtitle">The release tarballs, the checksum steps, and a build from source.</p>
            <div className="cta-row">
              <Link to="/download/" className="cta">Install now &rarr;</Link>
              <Link to="/docs/development/" className="cta-quiet">The dev loop &rarr;</Link>
            </div>
          </div>
        </section>
      </main>
      {FOOTER}
    </div>
  );
}
