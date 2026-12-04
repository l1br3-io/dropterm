// The landing (DD-8): docs/index.html and the marketing layout,
// ported. The section order, class names, copy, the terminal mock,
// the three-column footer, and the link destinations are the Jekyll
// pages'; the stylesheet is landing.css, scoped the way the inline
// block was applied only to the marketing pages. The head bits are
// the old front matter, carried byte for byte. The hero's visual is
// the CSS-drawn mock: no screenshot is supplied, so the mock is the
// one visual (landing LD1). The nav — the theme toggle included — is
// the shared marketing chrome.
import React from "react";
import Head from "@docusaurus/Head";
import Link from "@docusaurus/Link";
import { ICONS } from "../components/Icon";
import { MarketingNav, MarketingFooter } from "../components/Marketing";
import "../css/landing.css";

const NAV = (
  <MarketingNav />
);

const FOOTER = (
  <MarketingFooter />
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
            <a href="https://github.com/l1br3-io/dropterm/blob/main/docs/docs/architecture.md" className="docs-link">Learn more &rarr;</a>
          </div>
        </section>

        <section className="prose-section">
          <div className="container">
            <h2>The terminal you don't organize</h2>
            <div className="prose">
              <p>The windowed terminal asks you to place it, switch to it, and clean it up. The drop-down pattern — Yakuake and Guake wrote it — says the terminal is one keypress away and never in the way: it drops over your work, takes input, and returns the screen when you're done.</p>
              <p>The pattern's implementations mostly ride on web views or tie to one desktop. DropTerm keeps the shape and rebuilds the stack natively per platform, so the panel behaves like the desktop's own surfaces: anchored to the work area, compositor-animated where the compositor animates, honest about what a desktop can't do. Sessions survive restarts, profiles carry the setup, and the everyday actions are CLI verbs over D-Bus.</p>
              <a href="https://github.com/l1br3-io/dropterm/blob/main/docs/docs/architecture.md" className="read-more">The module map &rarr;</a>
            </div>
          </div>
        </section>

        <section className="get-started" id="get-started">
          <div className="container">
            <h2>Get started</h2>
            <p className="subtitle">The release tarballs, the checksum steps, and a build from source.</p>
            <div className="cta-row">
              <Link to="/download/" className="cta">Install now &rarr;</Link>
              <a href="https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md" className="cta-quiet">The dev loop &rarr;</a>
            </div>
          </div>
        </section>
      </main>
      {FOOTER}
    </div>
  );
}
