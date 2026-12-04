# Plugin figures — the DropTerm window

Flat 2D figures of the example plugins for the docs gallery and each example's
README. Each figure is the DropTerm window itself — tab strip, pane, chips
band, right rail — with the plugin's own surface as the one lit accent,
wearing the plugin's colors at the app's default scheme. One shared renderer,
configured per figure. Design record: `PLAN.md`.

## Layout

| Path | What |
|---|---|
| `scripts/` | The capture tool (vendored from the anatomy skill). Do not edit. |
| `lib/theme.mjs` | Accent tokens (true scheme hexes) and the injected `<style>`. |
| `lib/terminal.mjs` | The shared window renderer. |
| `lib/emit.mjs` | Output plumbing shared by the builds. |
| `<name>/build.mjs` | One build per figure. Writes the SVGs. |
| `shots/` | Gitignored verification artifacts (pages, PNGs). |

## Outputs (written by each build)

- `plugin-kit/examples/<name>/figure.svg` and `figure-light.svg` — embedded in
  the example's README via `<picture>` + `prefers-color-scheme`.
- `docs/static/docs/assets/figures/<name>.svg` and `<name>-light.svg` —
  embedded in the gallery page, swapped by `data-theme` CSS.

## Rebuild one figure (both themes) and verify

```sh
cd docs/figures/pomodoro
node build.mjs                  # writes the three artifacts
node build.mjs --light
node ../scripts/capture.mjs ../shots/pomodoro.html --out ../shots/pomodoro-2d.png
node scripts/capture.mjs shots/pomodoro-light.html --out shots/pomodoro-2d-light.png
```

Always read the PNGs — dark and light. Gallery integration lives in
`docs/docs/plugin-gallery.md`; the theme swap keys on the alt prefix
("The DropTerm window") in `docs/src/css/custom.css`.
