# Contributing to DropTerm

Thanks for taking an interest. Issues and pull requests are both welcome; this file covers the bar they are held to.

## Contributor pages

The three contributor pages are repository files, read here on GitHub; they are not published on the docs site.

- [Development](docs/docs/development.md) - how to work on DropTerm itself: the dev launcher loop and running without a shortcut.
- [Testing](docs/docs/testing.md) - how DropTerm is verified: headless unit tests, and the manual test checklist for everything that needs a real desktop.
- [Architecture](docs/docs/architecture.md) - how the codebase is laid out: the module inventory and the load-bearing seams.

## Reporting a bug

- Search [the issue tracker](https://github.com/l1br3-io/dropterm/issues) and [known issues](docs/docs/known-issues.md) first - what you found may already be documented with a workaround.
- Include the DropTerm version, the desktop environment and compositor, and how to reproduce. Terminal-content cases (escape sequences, shell integration) ideally name the sequence emitted.
- Anything you believe is exploitable goes through [SECURITY.md](SECURITY.md), not the public tracker.

## Scope: what we will (probably) not merge

There are few hard-and-fast rules, but we typically do not merge - modeled on Zed's will-not-merge list:

- Capabilities the plugin system exists to provide. [Plugins](docs/docs/plugins.md) cover script commands, tab titles, status segments, terminal events, dialogs, and panel views - a core patch that duplicates one of those belongs on the plugin path instead. Changes to the plugin surface itself (the Lua API, the manifest schema) need a prior maintainer discussion.
- Giant refactorings.
- Features whose complexity outweighs their benefit.
- Self-certified runtime rows: a PR adds to [Testing](docs/docs/testing.md) any rows its change needs and leaves them unticked - the walk and the tick belong to the maintainers.

## Features: confirm before you build

- New features need a maintainer-confirmed issue before the PR: open an issue describing the behavior and why, and a maintainer comment on the issue confirming DropTerm wants it is the green light to implement. A PR for an unconfirmed feature is likely to be closed without review, so get the confirmation first.
- One PR per confirmed issue, and the PR links it (the template's Linked-issue field).
- Bug fixes, docs, and small enhancements go straight to PR - no confirmation needed.
- Not sure whether it is a feature or just an idea? Open the feature-proposal template and let triage sort it out - an unconfirmed proposal costs nothing.
- A maintainer-confirmed issue is a design DropTerm intends to accept: implementing it faithfully carries a high degree of certainty of being merged.

## Development setup

The [Development](docs/docs/development.md) page is the full guide; the short version:

- Rust stable via [rustup](https://rustup.rs/) and `just` itself; `just deps` checks and installs the build prerequisites through the system package manager.
- `just dev-install` plus the `dropterm-dev` launcher gives you the dev loop with a fully isolated dev identity - config, state, and D-Bus name never touch an installed release (see [Development](docs/docs/development.md)).
- `just check` is the bar: fmt-check, clippy, tests, the extension gate, and the docs link checker. It is silent on green; a failed gate prints what failed.
- Runtime behavior is only testable on real Wayland desktops; the manual checklist in [Testing](docs/docs/testing.md) is walked by the maintainers on release trees. Unit tests cover what runs headless - write them for your change, inline in `#[cfg(test)] mod tests`.

## Pull requests

- Small and atomic: one logical change per PR, with conventional commit subjects (`feat:`, `fix:`, `docs:`, `chore:`) - the release tooling reads them to derive versions.
- Every shipped feature carries its docs: a `docs/` page or section linked from README's Documentation index, and any new config key documented in `docs/docs/configuration.md` (a test enforces the latter; `just check` catches it).
- The `SPEC.md`/`tasks/` planning set referenced in some history is local working state and gitignored; PR descriptions carry their own context, and reviewers should not ask for the set.
- Contributions are licensed under the project's license, GPL-3.0-only. Opening a PR is agreement to that, under GitHub's standard terms - there is no CLA or DCO beyond it.

## Review and merging

- Opening a PR does not guarantee a merge.
- Non-trivial changes without tests will not be merged; unit tests are inline in `#[cfg(test)] mod tests` (see Development setup above) and [Testing](docs/docs/testing.md) is the contract runtime behavior answers to.
- Manually test your change before opening the PR: `just check` green is the floor, and for anything runtime-visible you walk the [Testing](docs/docs/testing.md) rows it touches and report the outcome in the PR - the maintainer re-walks and ticks those rows before merge. The PR template asks for the `just check` result plus one concise reproduction instruction.
- Performance changes carry before-and-after numbers for whatever the change moves (`just mem-churn` is the memory-churn probe); visual changes carry screenshots or video.
- Reviews take as long as they take; pings do not raise a PR's priority.

## AI policy

AI-assisted contributions are welcome, with the same bar as any change: a human in the loop who genuinely understands the work. Adapted from [Zed's AI policy](https://github.com/zed-industries/zed/blob/main/CONTRIBUTING.md#ai-policy), which adapts ripgrep's:

- LLMs may help write code, but you submitted the PR, so you own it - every line, why it is there, and what the tests cover. "The model wrote it" is not an answer to a review question.
- No fully autonomous agents. PRs that look like unattended agent output - nobody able to explain the change, bulk-generated commit trails, multi-feature dumps - may be closed without notice.
- Write your own communications. PR descriptions, issue comments, and review replies are the conversation with the maintainer; keep them your words.
- Machine translation is fine for non-native English speakers: put the translation in a quote block and keep your original-language text after it.
- Sharing LLM chat context as evidence in an issue: quote only the relevant part, say it is AI-generated, and add your own note on why it matters.
