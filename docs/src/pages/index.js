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
        <title>DropTerm — a powerful, native, cross-platform Yakuake/Guake-style drop-down terminal written in Rust on GPUI</title>
        <meta name="description" content="A powerful, native, cross-platform Yakuake/Guake-style Drop-down terminal, written in Rust on GPUI — autocomplete, Plugins, and more." />
        <meta property="og:title" content="DropTerm — a powerful, native, cross-platform Yakuake/Guake-style drop-down terminal written in Rust on GPUI" />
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
                supplied, so the mock is the one visual. The mock draws
                the panel's own chrome — the tab strip up top, the core
                chips band along the bottom — over the default GitHub
                Dark scheme, not a generic terminal window. */}
            <div className="hero-visual">
              <div className="terminal" role="img" aria-label="A DropTerm session: the tab strip with Terminal 1 active, a prompt running dropterm commands, and the chips band showing the shell, the working directory, the git branch, the last command, and the clock">
                <div className="tab-strip">
                  <span className="tab tab-active">Terminal 1<span className="tab-close">&times;</span></span>
                  <span className="tab">Terminal 2<span className="tab-close">&times;</span></span>
                </div>
                <div className="terminal-body"><pre><code><span className="prompt">$</span>{" dropterm new-tab --profile \"ssh web-prod\"\n"}<span className="prompt">$</span>{" dropterm --is-visible\n"}<span className="out">true</span>{"\n"}<span className="prompt">$</span>{" systemctl "}<span className="cursor"></span><span className="ghost">status</span></code></pre></div>
                <div className="chips-band">
                  <span className="chip">○ zsh</span>
                  <span className="chip">⌂ ~/src/dropterm</span>
                  <span className="chip">⎇ main</span>
                  <span className="chip">⧗ cargo build --locked 4.1s</span>
                  <span className="chip">◷ 12:47</span>
                </div>
              </div>
            </div>
          </div>
        </section>

        {/* The feature blocks have no section heading, so this region
            remains a div rather than a section. */}
        <div className="feature-blocks">
          <div className="container">
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["panel-top-open"] }} />
              <h3 className="feature-title">A terminal you summon, not manage</h3>
              <p className="feature-text">Use your shortcut to summon the terminal, then hide it to return focus to your work. Your shell session stays alive while the terminal is hidden.</p>
            </article>
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["layers"] }} />
              <h3 className="feature-title">Tabs and profiles, ready when you are</h3>
              <p className="feature-text">Organize work in tabs and launch a profile like <code>ssh web-prod</code>. With session saving on, your tabs and titles return after a restart; running processes do not.</p>
            </article>
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["activity"] }} />
              <h3 className="feature-title">The chips band</h3>
              <p className="feature-text">See your foreground process, directory, git branch, last command and its cost, scrollback, and clock at a glance. Click most chips to copy their value.</p>
            </article>
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["sparkles"] }} />
              <h3 className="feature-title">Suggestions from your history</h3>
              <p className="feature-text">Set <code>input_mode</code> to <code>Rich</code> to see suggestions from the tab's own history. Press Right to accept a suggestion or Alt+Right to take one word; your shell's editing and history stay intact.</p>
            </article>
            <article className="feature">
              <span className="feature-icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: ICONS["braces"] }} />
              <h3 className="feature-title">Extend it in Lua</h3>
              <p className="feature-text">Write Lua 5.4 plugins for commands, tab titles, chips, dialogs, and panel views. Plugin edits reload when saved; plugins have full access to your system.</p>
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
                  <p className="grid-text">Use DropTerm on Linux and macOS, with features adapted to your desktop and differences documented.</p>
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
                  <p className="grid-text">Control DropTerm from scripts and other applications through a documented, stable D-Bus interface.</p>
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
