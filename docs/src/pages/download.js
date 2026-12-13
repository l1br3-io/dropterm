// The download page (DD-9): docs/download.html, ported. Everything
// the reader can act on renders from the normalized latest release,
// read at build time — the config lifts _data/release.json into
// customFields, the one Node context the build always has, so an
// absent file is a fallback line, not a build failure. This file
// carries no version, no file name, no size, and no download URL.
// A build the release carries renders wherever the Linux tarballs do:
// the macOS tarball, and the Windows pair — the installer and the zip
// — each absent for a release without it; the hero's platform sentence
// is built from the same facts, and says nothing when there is no
// release to build it from. The one-command installer renders against
// any release. Against one predating signed checksums it says so,
// naming the verification the release cannot carry; the script prints
// the same downgrade when it runs. The platform emphasis (DL5) runs in
// an effect: it reorders and labels only — it hides nothing, creates
// nothing, and changes no text, so with scripts off every button
// stands as a link and every row shows.
import React, { useEffect } from "react";
import Head from "@docusaurus/Head";
import Link from "@docusaurus/Link";
import useDocusaurusContext from "@docusaurus/useDocusaurusContext";
import { detectPlatform, emphasizedButton } from "../lib/detectPlatform";
import { MarketingNav, MarketingFooter } from "../components/Marketing";
import "../css/landing.css";

// The Liquid size arithmetic: whole MiB when there is one, else the
// size in whole KiB.
function fileSize(size) {
  const mib = Math.floor(size / 1048576);
  return mib > 0 ? `${mib} MiB` : `${Math.ceil((size * 1.0) / 1024)} KiB`;
}

// The hero's platform sentence, built from what the release carries:
// the systems with a prebuilt package, then the rest, sent to the
// source path below. A Linux tarball is always one of them — the
// normalizer refuses a release without one — so Linux always leads.
function platformSentence(macos, windows) {
  const prebuilt = ["Linux"];
  if (macos) {
    prebuilt.push("Apple-silicon macOS");
  }
  if (windows) {
    prebuilt.push("Windows");
  }
  const elsewhere = [];
  if (!macos) {
    elsewhere.push("macOS");
  }
  if (!windows) {
    elsewhere.push("Windows");
  }
  const list =
    prebuilt.length === 1
      ? "Linux only"
      : prebuilt.length === 2
        ? `${prebuilt[0]} and ${prebuilt[1]}`
        : `${prebuilt[0]}, ${prebuilt[1]}, and ${prebuilt[2]}`;
  const rest = elsewhere.length
    ? `On ${elsewhere.join(" or ")}, build from source below.`
    : "On any other system, build from source below.";
  return `Prebuilt packages are published for ${list}. ${rest}`;
}

// The Windows install note, in README's words: the ways to install the
// halves the release carries, the unsigned warning and its way
// through, and the Windows versions the build runs on.
function WindowsNote({ installer, archive }) {
  if (!installer && !archive) {
    return null;
  }
  const both = Boolean(installer && archive);
  return (
    <p className="dl-note">
      {installer ? (
        both ? (
          <React.Fragment>
            {"On Windows, run the installer for a per-user install with a Start-menu entry and no password, or unzip the zip and run "}
            <code>dropterm.exe</code>
            {" from anywhere. "}
          </React.Fragment>
        ) : (
          "On Windows, run the installer for a per-user install with a Start-menu entry and no password. "
        )
      ) : (
        <React.Fragment>
          {"On Windows, unzip the zip and run "}
          <code>dropterm.exe</code>
          {" from anywhere; nothing is installed. "}
        </React.Fragment>
      )}
      {both ? "Both are unsigned: " : "It is unsigned: "}
      {"the first run meets Windows' \"Windows protected your PC\" warning, which wants "}
      <strong>More info</strong>
      {", then "}
      <strong>Run anyway</strong>
      {". Runs on Windows 10 from version 1809 and on Windows 11, 64-bit."}
    </p>
  );
}

function PlatformEmphasis() {
  useEffect(() => {
    const platform = detectPlatform(
      navigator.userAgent || "",
      navigator.userAgentData || null,
    );
    // The reading names the one button it matches, or none and the
    // page stays as it renders.
    const want = emphasizedButton(platform);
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
  const windows = r ? (r.windows_installer ?? null) : null;
  const windowsZip = r ? (r.windows_zip ?? null) : null;
  // Either half of the Windows pair makes Windows a prebuilt system.
  const onWindows = Boolean(windows || windowsZip);
  const example = r
    ? r.tarballs.x86_64 ?? Object.values(r.tarballs)[0]
    : null;
  return (
    <div className="landing">
      <Head>
        <title>Download DropTerm</title>
        <meta name="description" content="Prebuilt packages for Linux, Apple-silicon macOS, and Windows, the checksums to verify them, and the source path for every other system — the latest release, resolved at build time." />
        <meta property="og:title" content="Download DropTerm" />
        <meta property="og:description" content="Prebuilt packages for Linux, Apple-silicon macOS, and Windows, the checksums to verify them, and the source path for every other system." />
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
                {windows && (
                  <a
                    className="cta"
                    href={windows.url}
                    data-arch="windows"
                    key="windows"
                  >
                    {`Download for Windows, 64-bit (${fileSize(windows.size)})`}
                  </a>
                )}
              </div>
            )}
            {r && (
              <p className="dl-note">
                {platformSentence(Boolean(macos), onWindows)}
              </p>
            )}
            <WindowsNote installer={windows} archive={windowsZip} />
          </div>
        </section>

        {r && (
          <section className="dl-section">
            <div className="container">
              <h2>One command</h2>
              <div className="dl-panel">
                <p>
                  {macos
                    ? "One command, on Linux and an Apple-Silicon Mac:"
                    : "One command:"}
                </p>
                <CodeBlock>{"curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh | sh"}</CodeBlock>
                {r.signed ? (
                  <p>Inspect before running:</p>
                ) : (
                  <p>
                    {"The current release predates signed checksums: the installer "}
                    {"verifies the tarball against the release's sha256sums, fetched "}
                    {"over HTTPS, and prints that the checksums file itself could not "}
                    {"be signature-verified. Inspect before running:"}
                  </p>
                )}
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
                  <code>DROPTERM_APP_DIR</code>
                  {", "}
                  <code>DROPTERM_NO_MODIFY_PATH</code>
                  {") and the exact file list are in the script header."}
                </p>
                {macos && (
                  <p>
                    {"On Apple-silicon Macs the same command installs "}
                    <code>DropTerm.app</code>
                    {" into "}
                    <code>~/Applications/</code>
                    {" (no sudo, no Terminal window on launch), symlinks "}
                    <code>~/.local/bin/dropterm</code>
                    {" for CLI verbs, and seats the optional completions file "}
                    {"under "}
                    <code>
                      ~/Library/Application Support/io.github.l1br3_io.dropterm/
                    </code>
                    {". The bundle is unsigned: on first launch, right-click "}
                    <code>DropTerm.app</code>
                    {" and choose Open (or allow it in Privacy & Security)."}
                  </p>
                )}
              </div>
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
                    {windows && (
                      <tr key={windows.name}>
                        <td>{windows.name}</td>
                        <td>{fileSize(windows.size)}</td>
                        <td><a href={windows.url}>Download for Windows (64-bit installer)</a></td>
                      </tr>
                    )}
                    {windowsZip && (
                      <tr key={windowsZip.name}>
                        <td>{windowsZip.name}</td>
                        <td>{fileSize(windowsZip.size)}</td>
                        <td><a href={windowsZip.url}>Download for Windows (64-bit zip)</a></td>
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
