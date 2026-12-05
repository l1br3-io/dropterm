# README sponsor-section patterns
**Question:** How do OSS READMEs present Support/Sponsor sections, and what image assets can DropTerm embed for its Buy Me a Coffee link?
**Date:** 2026-12-05

## Findings
### Buy Me a Coffee serves stable, publicly readable button images on its CDN
BMC's official brand page, "Buy Me a Coffee Brand, Buttons and Widget" (https://buymeacoffee.com/brand), tells creators: "Download Buy Me a Coffee brand assets such as the logo, generate a 'Buy Me a Coffee' button or a widget for your website or socials". The generator itself is login-gated (https://buymeacoffee.com/login?redirect=https://studio.buymeacoffee.com/button-and-graphics), but its output images live on cdn.buymeacoffee.com and resolve publicly without auth. Verified by fetch on 2026-12-05:

- https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png — HTTP 200, image/png, 545x153, 4.4 KB, `cache-control: max-age=31536000`
- https://cdn.buymeacoffee.com/buttons/v2/default-blue.png — HTTP 200, image/png
- https://cdn.buymeacoffee.com/buttons/default-orange.png — HTTP 200, image/png

Warning: the widely-circulated legacy paths (https://www.buymeacoffee.com/assets/img/custom_buttons/orange_button.png, .../grey_button.png) now return 404 after a redirect — do not use them.

### Concrete README patterns (all read from raw READMEs)
- One BMC image linked to the BMC page, near the top (lencx/ChatGPT, https://raw.githubusercontent.com/lencx/ChatGPT/main/README.md): `<a href="https://www.buymeacoffee.com/lencx" target="_blank"><img src="https://cdn.buymeacoffee.com/buttons/v2/default-blue.png" alt="Buy Me A Coffee" style="height: 40px !important;width: 145px !important;" ></a>` — GitHub-compatible inline sizing.
- Ko-fi standalone button (FlareSolverr, https://raw.githubusercontent.com/FlareSolverr/FlareSolverr/master/README.md): a row of shields.io badges, then `[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/ngosang)` on its own; the SVG verified HTTP 200, image/svg+xml.
- shields.io badge only (Fastify, https://raw.githubusercontent.com/fastify/fastify/main/README.md): `[![Open Collective backers and sponsors](https://img.shields.io/opencollective/all/fastify)](https://github.com/sponsors/fastify#sponsors)` in the top badge row, plus a prose "Sponsors" section near the bottom.
- Prose + badge (Linkwarden, https://raw.githubusercontent.com/linkwarden/linkwarden/main/README.md): a "Support <3" section of plain prose and bullets, complemented by an Open Collective shields badge in the header row.
- Badge syntax catalog (alexandresanlim/Badges4-README.md-Profile, https://raw.githubusercontent.com/alexandresanlim/Badges4-README.md-Profile/master/README.md): `https://img.shields.io/badge/Buy_Me_A_Coffee-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black` and `https://img.shields.io/badge/sponsor-30363D?style=for-the-badge&logo=GitHub-Sponsors&logoColor=#white`.

### FUNDING.yml and README buttons coexist
Per GitHub Docs (https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/displaying-a-sponsor-button-in-your-repository), `buy_me_a_coffee: USERNAME` in `.github/FUNDING.yml` on the default branch powers the sidebar "Sponsor this project" button, enabled via Settings → Features → Sponsorships — DropTerm already has this. Linkwarden shows both in practice: its FUNDING.yml (https://raw.githubusercontent.com/linkwarden/linkwarden/main/.github/FUNDING.yml) contains `buy_me_a_coffee: daniel31x13` while its README still carries support imagery. lencx/ChatGPT and FlareSolverr have no FUNDING.yml at all — the README button is their only funding UI.

## Recommendation
Under DropTerm's existing "## Support" heading, keep the prose short and add the sized yellow button (BMC's signature color, aspect-correct 145x40, URL verified above; markup copied from lencx/ChatGPT's README, whose inline style renders on GitHub):

```markdown
<a href="https://www.buymeacoffee.com/l1br3" target="_blank"><img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Buy Me A Coffee" style="height: 40px !important; width: 145px !important;"></a>
```

The FUNDING.yml sidebar button stays as the complement; a `https://img.shields.io/badge/Buy_Me_A_Coffee-...` badge in the header badge-row is a lighter alternative.

## Sources
- https://buymeacoffee.com/brand — BMC's official brand/buttons/widget page.
- https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png — verified image asset (headers and bytes fetched).
- https://raw.githubusercontent.com/lencx/ChatGPT/main/README.md — BMC CDN button snippet proven in a major repo.
- https://raw.githubusercontent.com/FlareSolverr/FlareSolverr/master/README.md — ko-fi standalone button pattern.
- https://raw.githubusercontent.com/fastify/fastify/main/README.md — shields.io Open Collective badge + prose Sponsors section.
- https://raw.githubusercontent.com/linkwarden/linkwarden/main/README.md — prose Support section + badge.
- https://raw.githubusercontent.com/linkwarden/linkwarden/main/.github/FUNDING.yml — FUNDING.yml and README imagery coexisting.
- https://raw.githubusercontent.com/alexandresanlim/Badges4-README.md-Profile/master/README.md — sponsor/BMC shields badge syntax.
- https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/displaying-a-sponsor-button-in-your-repository — FUNDING.yml behavior.

## Unverified
- BMC has no public policy statement explicitly licensing hotlinking of cdn.buymeacoffee.com assets. Hotlinking is de facto universal — the brand page itself notes "Over 13 million web pages link to a Buy Me a Coffee page" — and the CDN serves with 1-year cache headers, but no first-party terms text was found.
- The full set of v2 button color/font URLs (e.g. arial-orange.png) comes from a community gist surfaced in search, not BMC's own docs; the generator is login-gated, so the combos could not be enumerated anonymously.
