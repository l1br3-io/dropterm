// The download page (DD-9): docs/download.html, ported. Everything
// the reader can act on renders from the normalized latest release,
// read at build time — the config lifts _data/release.json into
// customFields, the one Node context the build always has, so an
// absent file is a fallback line, not a build failure. This file
// carries no version, no file name, no size, and no download URL.
// The one-command installer appears only against a release with
// signed checksums; until one exists, the section says so and points
// at the tarballs. The platform emphasis (DL5) runs in an effect: it
// reorders and labels only — it hides nothing, creates nothing, and
// changes no text, so with scripts off both buttons stand as links
// and every row shows.
import React, { useEffect } from "react";
import Head from "@docusaurus/Head";
import Link from "@docusaurus/Link";
import useDocusaurusContext from "@docusaurus/useDocusaurusContext";
import { detectPlatform } from "../lib/detectPlatform";
import { MarketingNav, MarketingFooter } from "../components/Marketing";
import "../css/landing.css";

// The Liquid size arithmetic: whole MiB when there is one, else the
// size in whole KiB.
function fileSize(size) {
  const mib = Math.floor(size / 1048576);
  return mib > 0 ? `${mib} MiB` : `${Math.ceil((size * 1.0) / 1024)} KiB`;
}

function PlatformEmphasis() {
  useEffect(() => {
    const platform = detectPlatform(
      navigator.userAgent || "",
      navigator.userAgentData || null,
    );
    // Linux matches on the architecture; macOS matches on the
    // operating system — the release's macOS build is Apple-silicon
    // only, so the one button serves every Mac.
    const want =
      platform.os === "Linux" && platform.arch
        ? platform.arch
        : platform.os === "macOS"
          ? "macos"
          : null;
    if (!want) {
      return;
    }
    const buttons = document.querySelectorAll(".dl-actions [data-arch]");
    let mine = null;
    for (const button of buttons) {
      if (button.getAttribute("data-arch") === want) {
        mine = button;
        break;
      }
    }
    if (mine && mine.parentNode) {
      mine.parentNode.insertBefore(mine, mine.parentNode.firstChild);
      for (const button of buttons) {
        if (button !== mine) {
          button.classList.add("dl-secondary");
        }
      }
    }
  }, []);
  return null;
}

function CodeBlock({ children }) {
  return (
    <div className="code-block">
      <div className="code-header"><span className="code-lang">sh</span></div>
      <pre className="code-body"><code>{children}</code></pre>
    </div>
  );
}

export default function Download() {
  const { siteConfig } = useDocusaurusContext();
  const r = siteConfig.customFields.release ?? null;
  const tarballs = r ? Object.entries(r.tarballs) : [];
  const macos = r ? (r.macos_tarball ?? null) : null;
  const example = r
    ? r.tarballs.x86_64 ?? Object.values(r.tarballs)[0]
    : null;
  return (
    <div className="landing">
      <Head>
        <title>Download DropTerm</title>
        <meta name="description" content="Prebuilt Linux and Apple-silicon macOS tarballs, the checksums to verify them, and the source path for every other system — the latest release, resolved at build time." />
        <meta property="og:title" content="Download DropTerm" />
        <meta property="og:description" content="Prebuilt Linux and Apple-silicon macOS tarballs, the checksums to verify them, and the source path for every other system." />
        <meta property="og:type" content="website" />
      </Head>
      <MarketingNav />
      <main>
        <PlatformEmphasis />
        <section className="dl-hero">
          <div className="container">
            <h1>Download DropTerm</h1>
            {r ? (
              <p className="dl-meta">
                {"DropTerm "}
                {r.version}
                {" · published "}
                {r.published_at.slice(0, 10)}
                {" · tarballs for "}
                {tarballs.map(([arch], i) => (
                  <React.Fragment key={arch}>
                    {i > 0 ? " and " : ""}
                    {arch}
                  </React.Fragment>
                ))}
                {" · "}
                <Link to="/docs/releases/">release notes</Link>
              </p>
            ) : (
              <p className="dl-meta">
                This build has no release information — see the{" "}
                <a href="https://github.com/l1br3-io/dropterm/releases">releases page</a>
                {" "}on GitHub for the current files.
              </p>
            )}
            {r && (
              <div className="dl-actions">
                {tarballs.map(([arch, f]) => (
                  <a className="cta" href={f.url} data-arch={arch} key={arch}>
                    {`Download for Linux ${arch} (${fileSize(f.size)})`}
                  </a>
                ))}
                {macos && (
                  <a
                    className="cta"
                    href={macos.url}
                    data-arch="macos"
                    key="macos"
                  >
                    {`Download for macOS, Apple silicon (${fileSize(macos.size)})`}
                  </a>
                )}
              </div>
            )}
            <p className="dl-note">
              {macos
                ? "Prebuilt packages are published for Linux and Apple-silicon macOS. On Windows, build from source below."
                : "Prebuilt packages are published for Linux only. On macOS or Windows, build from source below."}
            </p>
          </div>
        </section>

        {r && (
          <section className="dl-section">
            <div className="container">
              <h2>One command</h2>
              {r.signed ? (
                <div className="dl-panel">
                  <p>
                    {macos
                      ? "One command, on Linux and an Apple-Silicon Mac:"
                      : "One command:"}
                  </p>
                  <CodeBlock>{"curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh | sh"}</CodeBlock>
                  <p>Inspect before running:</p>
                  <CodeBlock>{"curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh -o install.sh && less install.sh && sh install.sh"}</CodeBlock>
                  <p>
                    {"It resolves the latest release, verifies the checksums file's "}
                    {"SSH signature and the tarball against the verified checksums, "}
                    {"and installs the "}
                    <code>usr/</code>
                    {" tree into "}
                    <code>~/.local</code>
                    {" — no sudo. Knobs ("}
                    <code>DROPTERM_VERSION</code>
                    {", "}
                    <code>DROPTERM_PREFIX</code>
                    {", "}
                    <code>DROPTERM_NO_MODIFY_PATH</code>
                    {") and the exact file list are in the script header."}
                  </p>
                  {macos && (
                    <p>
                      {"On a Mac the same command installs the macOS build — "}
                      {"Apple silicon only, no "}
                      <code>.app</code>
                      {" bundle — and seats the optional completions file "}
                      {"under "}
                      <code>
                        ~/Library/Application Support/io.github.l1br3_io.dropterm/
                      </code>
                      {"."}
                    </p>
                  )}
                </div>
              ) : (
                <div className="dl-panel">
                  <p>
                    {"The one-command installer runs only against a release with "}
                    {"signed checksums. The latest release has none, so there is "}
                    {"nothing it could verify — use a tarball from “From a release” "}
                    {"below."}
                  </p>
                </div>
              )}
            </div>
          </section>
        )}

        {r && (
          <section className="dl-section">
            <div className="container">
              <h2>From a release</h2>
              <div className="dl-panel">
                <table className="dl-files">
                  <tbody>
                    {tarballs.map(([arch, f]) => (
                      <tr key={f.name}>
                        <td>{f.name}</td>
                        <td>{fileSize(f.size)}</td>
                        <td><a href={f.url}>{`Download for Linux ${arch}`}</a></td>
                      </tr>
                    ))}
                    {macos && (
                      <tr key={macos.name}>
                        <td>{macos.name}</td>
                        <td>{fileSize(macos.size)}</td>
                        <td>
                          <a href={macos.url}>
                            Download for macOS (Apple silicon)
                          </a>
                        </td>
                      </tr>
                    )}
                    {r.checksums && (
                      <tr>
                        <td>{r.checksums.name}</td>
                        <td>{fileSize(r.checksums.size)}</td>
                        <td><a href={r.checksums.url}>SHA-256 checksums</a></td>
                      </tr>
                    )}
                    {r.signature && (
                      <tr>
                        <td>{r.signature.name}</td>
                        <td>{fileSize(r.signature.size)}</td>
                        <td><a href={r.signature.url}>Signature</a></td>
                      </tr>
                    )}
                    {r.source_archive && (
                      <tr>
                        <td>{r.source_archive.name}</td>
                        <td>{fileSize(r.source_archive.size)}</td>
                        <td><a href={r.source_archive.url}>Source archive</a></td>
                      </tr>
                    )}
                    {r.vendor_tar && (
                      <tr>
                        <td>{r.vendor_tar.name}</td>
                        <td>{fileSize(r.vendor_tar.size)}</td>
                        <td><a href={r.vendor_tar.url}>Offline-rebuild snapshot</a></td>
                      </tr>
                    )}
                  </tbody>
                </table>
              </div>
              <div className="code-wrapper">
                <CodeBlock>
                  {[
                    `curl -LO ${example.url}`,
                    `curl -LO ${r.checksums.url}`,
                    ...(r.signed
                      ? [
                          `curl -LO ${r.signature.url}`,
                          "curl -LO https://raw.githubusercontent.com/l1br3-io/dropterm/main/keys/allowed_signers",
                          "ssh-keygen -Y verify -f allowed_signers -I dropterm-release -s sha256sums.sig -n file < sha256sums",
                        ]
                      : []),
                    "sha256sum -c --ignore-missing sha256sums",
                    `tar -xzf ${example.name}`,
                    "sudo cp -a usr/. /usr/",
                  ].join("\n")}
                </CodeBlock>
                {r.tarballs.aarch64 && (
                  <p className="dl-note">ARM machines take the aarch64 asset instead.</p>
                )}
              </div>
            </div>
          </section>
        )}

        <section className="dl-section">
          <div className="container">
            <h2>From source</h2>
            <div className="code-wrapper">
              <CodeBlock>
                {`git clone https://github.com/l1br3-io/dropterm && cd dropterm\ncargo build --locked        `}
                <span className="comment">{"# target/release/dropterm"}</span>
                {"\n\n"}
                <span className="comment">{"# or the release binary and its platform assets:"}</span>
                {"\njust build-all"}
              </CodeBlock>
              <a href="https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md" className="docs-link">The dev loop &rarr;</a>
            </div>
          </div>
        </section>

        <section className="dl-close">
          <div className="container">
            <p>
              {"Installed? Give DropTerm a key — "}
              <Link to="/docs/howto/">Common tasks</Link>
              {" shows how to bind "}
              <code>dropterm</code>
              {" to a keystroke."}
            </p>
          </div>
        </section>
      </main>
      <MarketingFooter />
    </div>
  );
}
