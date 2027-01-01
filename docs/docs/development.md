# Development

How to work on DropTerm itself: the dev launcher loop, the agent-built feature loop, and running without a shortcut. The manual test checklist lives in [testing](testing.md), the module map in [architecture](architecture.md).

The reasoning behind non-trivial design decisions - peer surveys, recommendations, rejected alternatives - lives in the research records; start from the [decision log](research/README.md).

## Development launcher

Don't point the shortcut at `cargo run`: COSMIC spawns a custom shortcut from the compositor's working directory (not this repo), cargo can't find `Cargo.toml`, and every keypress pays a build check on top. Install a launcher that always runs the current debug build:

```sh
just dev-install
```

`just dev-install` builds the debug profile and installs `~/.local/bin/dropterm-dev`, a launcher script that starts the dev image `target/debug/dropterm-dev-image` (a copy of the dev-identity build that only the `just dev*` recipes ever rewrite) under the memory fence below. Set the development shortcut's Command to `dropterm-dev` once. The `-dev` suffix keeps it separate from an installed release (`sudo just install` or a release tarball): plain `dropterm` on PATH is always the installed copy.

The dev build's runtime identity is `io.github.l1br3_io.dropterm.Dev`, selected by the `dev-identity` cargo feature the dev recipes build with: its own single-instance slot, bus name, config file, state directory, and wayland namespace. A dev instance and an installed release run at the same time: launching one while the other runs never forwards to it, and each answers only its own launcher and keybind. `just dev` (via `dev-reload`) kills only the dev instance before starting the new build; an installed release keeps running untouched, and `just act` / `just toggle` always drive the dev instance.

The identity reaches the desktop integration: `just dev-install` also writes `~/.local/share/applications/io.github.l1br3_io.dropterm.Dev.desktop` (hidden from the app grid, like the release's own entry), so the window switcher labels the dev build's anchor window "DropTerm (Dev)" instead of "unknown", and a hidden-tab bell notification from the dev build says "DropTerm (Dev)" as its app name - with both instances running you can tell which one rang.

The separation reaches the files: the dev build reads and writes `~/.config/io.github.l1br3_io.dropterm.Dev.ron` and `~/.local/state/io.github.l1br3_io.dropterm.Dev/`, so config-schema churn on main cannot migrate the daily driver's settings. To develop against your real settings, copy them over once:

```sh
cp ~/.config/io.github.l1br3_io.dropterm.ron \
   ~/.config/io.github.l1br3_io.dropterm.Dev.ron
```

A copy, not a share - dev experiments never write back to the real config.

Caveat: the launcher runs the dev image, whose identity only the `just dev*` recipes can change. A plain `cargo build` (or `cargo test`, `just check`) refreshes the *shared* debug bin `target/debug/dropterm` without the `dev-identity` feature - the launcher ignores it. Running that shared bin directly (`cargo run`, `just run`) is still a release-identity launch that forwards to (and tugs at) the installed copy; the dev loop goes through the launcher or the `just dev*` recipes.

The edit-build-see loop is one command:

```sh
just dev
```

`just dev` rebuilds, refreshes the launcher, kills any running instance and starts the new binary - killing first matters, since a plain relaunch only toggles the already-running process, still the pre-edit code. `just dev-reload` does just the restart; `just dev-install` just the build plus launcher. Builds are silent on success; `V=1 just dev` shows the output.

Every local launch rides a memory fence: the `just dev*` recipes, the `dropterm-dev` launcher itself (so a COSMIC shortcut, `just act` / `just toggle` cold starts, and manual runs are fenced too), and `just run` all start the app inside a systemd-run scope (`MemoryMax=4G`, `MemoryHigh=3G`, no swap by default; `DROPTERM_DEV_MEM_MAX` / `DROPTERM_DEV_MEM_HIGH` override for a session that legitimately needs more). The instance and every shell it spawns stay inside the cap: a runaway dies at the cgroup instead of OOM-ing the host. The `just mem-churn` probe's hard-pinned, smaller cap is the same fence sized for the test process alone. Outside the fence: raw `cargo run` / `cargo test` outside just, and the installed release copy - fencing the release is an in-app concern, not the justfile's.

To skip the manual step, `just dev-watch` reruns that loop whenever a file under `src/` (or `Cargo.toml`) changes:

```sh
just dev-watch
```

Needs [`cargo-watch`](https://github.com/watchexec/cargo-watch) (`cargo install cargo-watch`). Each save rebuilds and restarts the overlay; a failed build prints the compiler error, and the next save that compiles brings it back.

## Command map

Which recipe targets what, in one table:

| Recipe | Target |
| --- | --- |
| `just dev`, `dev-reload`, `dev-install`, `dev-watch` | Development - the debug build under the `.Dev` identity, launched as `dropterm-dev`, plus its (app-grid-hidden) desktop file |
| `just act …`, `toggle`, `show`, `hide`, `new-tab …` | The dev instance - the verbs ride the `-dev` launcher and the dev instance executes them |
| `just dev-uninstall` | Development - removes the `-dev` launcher and the dev desktop file |
| `just deps` | Prerequisites - checks the C toolchain, `pkg-config`, the system libraries, and cargo, installing what is missing via the distro's package manager (apt/dnf/pacman/zypper) or rustup; on macOS it verifies Xcode's tools, the Metal Toolchain component, and the rustc 1.98 floor instead (verifies and instructs, never installs); on Windows it verifies cargo, the `x86_64-pc-windows-msvc` rustc host, and the MSVC C++ toolset (`cl.exe`/`link.exe` on PATH, else vswhere) and instructs via winget when something is missing (never installs). The build and install recipes run it first; a silent no-op when everything is present |
| `just build-all` + `sudo just install` | Installed - the release build into `/usr`; a release tarball's `usr/` tree lands in the same places, and `sudo just uninstall` removes it |
| `just check` | The gate - fmt + clippy + test across the workspace, each package also once under `dev-identity`, then the docs link check and the extension gate below |
| `just ci` | The GitHub CI replayed locally, Linux only (the macos and windows jobs gate on their own runners and refuse here) - ci.yml's check and validate jobs in step order: the desktop-file and AppStream validators, then `just check`'s gates (the extension gate included) plus the release build. The suite runs under `RUST_TEST_THREADS=4` (the runner's four vCPUs) with CI's one-retry flake wrapper, and a rustc drift against ci.yml's pin warns |
| `just ext-check` | The GNOME Shell extension's gate: Biome's lint and format check and the extension's `node --test` tests over `gnome-extension/`. Runs inside `just check`; it alone needs Node 22 or later on `PATH` |
| `just check-windows` | Windows cross-check from Linux: compiles the whole workspace and every test target for `x86_64-pc-windows-gnu`. Not part of `just check`, so the Linux gate never needs the cross tools |
| `just bench` | The engine bench suite - criterion over the carried engine ([Benchmarks](#benchmarks)): corpus throughput, resize over a full scrollback, the completions tiers. An argument filters one bench; not a gate |
| `just vendor` / `build-vendored` | Release machinery - the offline dependency snapshot and the offline build proof |

## Making a feature

The loop itself ships with the repo: the skills under `.agents/skills/`, the shared checklists under `.agents/references/`, the slash commands under `.opencode/commands/` (mirrored to `.zcode/commands/`), the review personas under `.opencode/agents/`. A fresh clone carries the whole procedure, and an agent working here reads [AGENTS.md](https://github.com/l1br3-io/dropterm/blob/main/AGENTS.md) before anything else - its intent → skill mapping is the one table of what loads when. This section is the loop that table serves; the table stays AGENTS.md's, and this page never copies it.

The loop runs in six stages - sharpen, spec, plan, build, gate, review - and the first is not writing. An ask that arrives vague goes through `interview-me` - one question at a time until the intent underneath is recovered - because a spec drafted from a half-understood ask is a spec for the wrong feature; an idea still soft goes through `idea-refine` before it hardens.

```mermaid
flowchart TD
    Ask(["Intent arrives"]) --> Sharp{"Vague, soft, or firm?"}
    Sharp -->|"vague"| Interview["interview-me<br/>one question at a time"]
    Sharp -->|"soft"| Refine["idea-refine"]
    Sharp -->|"firm"| Spec
    Interview --> Spec
    Refine --> Spec
    Spec["/spec<br/>SPEC.md + one SPEC-module.md"] --> Approve{"Owner approves?"}
    Approve -->|"no"| Spec
    Approve -->|"yes"| Plan["/plan<br/>ordered chunks<br/>tasks/module.md"]
    Plan --> Build["/build one chunk<br/>TDD: the test first<br/>staying-inside-the-task"]
    Build --> Left{"Chunks left?"}
    Left -->|"yes"| Build
    Left -->|"no"| Simplify["/code-simplify"]
    Simplify --> Check{"just check"}
    Check -->|"red"| Build
    Check -->|"green"| Rows{"Runtime rows touched?"}
    Rows -->|"yes"| Walk["Contributor walks and reports<br/>agent asks first, never runs or ticks<br/>maintainer re-walks and ticks"]
    Rows -->|"no"| Review
    Walk --> Review["/review, /ship<br/>code-reviewer, security-auditor, test-engineer"]
    Review --> PR["PR<br/>confirmed issue, conventional commits<br/>one logical change"]
    PR --> Merged(["Merged"])

    classDef endpoint fill:#E6E6FA,stroke:#333,stroke-width:2px,color:darkblue
    classDef stage fill:#90EE90,stroke:#333,stroke-width:2px,color:darkgreen
    classDef decision fill:#FFD700,stroke:#333,stroke-width:2px,color:black

    class Ask,Merged endpoint
    class Interview,Refine,Spec,Plan,Build,Simplify,Walk,Review,PR stage
    class Sharp,Approve,Left,Check,Rows decision
```

`/spec` turns the confirmed intent into the planning set ([spec-driven-development](../../.agents/skills/spec-driven-development/SKILL.md)): the capability map in `SPEC.md`, one `SPEC-<module-id>.md` per module, and the rule that nothing is implemented whose spec the owner has not approved. `/plan` ([planning-and-task-breakdown](../../.agents/skills/planning-and-task-breakdown/SKILL.md)) breaks an approved spec into ordered chunks under `tasks/<module-id>.md`, one file of scoped work per module. The set is local working state - gitignored, regrown per checkout - so a PR carries its own context and a reviewer never asks for it.

`/build` executes one chunk at a time ([incremental-implementation](../../.agents/skills/incremental-implementation/SKILL.md)), and `/test` runs the same loop for a lone fix ([test-driven-development](../../.agents/skills/test-driven-development/SKILL.md)): thin, verifiable slices, the test written before the code it proves. `staying-inside-the-task` is the fence around each slice: a chunk is done by what its text asks, and by that alone - no drive-by fixes, no scope the chunk never named. The mapping rides along (Rust through `rust-best-practices`, untrusted input through `security-and-hardening`, a suspected regression through `performance-optimization`); `/code-simplify` clears what the slices left behind, and the standing checklist in [definition-of-done.md](../../.agents/references/definition-of-done.md) is the bar a change clears before it counts as done.

The automated gate is `just check` - fmt, clippy and the tests, each also once with the `dev-identity` feature, then the docs link check and the extension gate - silent on green, loud on red. What it cannot reach are the runtime rows: walks, the live-session checks a headless run cannot give. The agent asks before it builds one and never runs or ticks one; the contributor walks the rows their change touches and reports the outcome in the PR; the maintainer re-walks and ticks before merge - a self-certified row does not merge. [testing](testing.md) is the contract all of it answers to.

`/review` puts a fresh reviewer on the diff; `/ship` fans it out to the personas - `code-reviewer`, `security-auditor`, `test-engineer` - one role each, which never invoke each other. Then the PR meets [CONTRIBUTING](https://github.com/l1br3-io/dropterm/blob/main/CONTRIBUTING.md)'s bar: a maintainer-confirmed issue for a feature, conventional commits, one logical change per PR, `just check` green, and the runtime rows it touched reported for the maintainer's re-walk.

The roles differ by one line: a contributor runs this same loop from a confirmed issue, the same committed toolkit in their clone, while the releases stay the maintainers' to cut. The constant underneath is CONTRIBUTING's AI policy: a human owns every line - what it does, why it is there, what its test covers - whatever wrote it.

## Running locally without a shortcut

Without a COSMIC shortcut configured, open and dismiss the overlay from a local run:

- `just dev` builds, installs the launcher, and restart-launches the overlay under the dev identity; plain `cargo run` (or `just run`) launches the release identity - it forwards to an installed copy's instance if one is running.
- `Ctrl+Shift+Q` hides it.
- Clicking another window leaves it open (`hide_on_focus_loss` defaults to `false`, so the terminal shares keyboard focus like a normal window); write `true` for the drop-down that hides on a click-away.
- Running the command a second time still toggles.

## Testing

Runtime behavior is only testable on real COSMIC hardware; the manual test checklist every change answers to lives in [testing.md](testing.md). Headless concerns stay in `#[cfg(test)]` module tests - `just test` runs them, and `just check` (format, clippy, test, the docs link check, and the GNOME Shell extension's gate) is the change Definition of Done. While building, `just test <path>` narrows the run to what a file touches: a source path becomes its module's libtest filter (`just test dropterm/src/core/terminal/suggest.rs` runs `terminal::suggest`) and a `dropterm/tests/*.rs` path becomes its `--test` target. A plain word is still a libtest substring filter, and paths and filters cannot be mixed in one call. `just fmt <path>` narrows formatting the same way - the named file, or every `.rs` file under a directory - and leaves the whole workspace to bare `just fmt`; a path outside `dropterm/` is refused, because `cargo fmt --all` never formats the carried sources.

## Benchmarks

`just bench` runs the criterion suite in `dropterm/benches/engine.rs` over the engine seam: the carried `Term`'s corpus throughput (ASCII, SGR, CJK, scroll), resize across a scrollback at its cap, and the completions tiers' parse, merge, and token carve. The benches assert the release profile, build their corpora from fixed seeds in-file, and run serially, so two revisions compare by running the suite twice on the same machine - never two machines, and never two runs at once. Criterion scores each run against its saved baseline (`target/criterion`); wall time drifts around a tenth across invocations on a loaded desktop, so a before/after pair is one invocation apart or `BENCH_MEASUREMENT=foreground-instructions just bench`, which scores retired instructions instead (the counters need `perf_event_paranoid` 2 or `CAP_PERFMON`). The numbers are this machine's, under its compositor and kernel; the peers' own records show the same tool ranking two terminals in opposite directions across environments, so a benchmark answers "how fast, measured how", never "faster than which other terminal".

## Building on macOS

The crate builds from source on macOS (aarch64 primary, x86_64 cross-checked), and its toolkit-neutral core tests run there - the [macOS initiative](research/portability-plan.md) pulled the platform ahead of the X11/GNOME phase, and the binary boots the real drop-down frontend there. The release workflow builds the macOS tarball, `dropterm-<version>-aarch64-macos.tar.gz` (the same `usr/` shape as the Linux ones: the binary and the optional completions file, nothing beside); `install.sh` installs it on an Apple-Silicon Mac. A tag publishes it only while the repository variable `MACOS_RELEASE` reads `true`; a dry run assembles it regardless. No `.app`, no DMG, no signing or notarization.

Prerequisites (nothing from Homebrew):

- **Xcode Command Line Tools** - `xcode-select --install` if `xcodebuild` is missing.
- **The Metal Toolchain component** - Xcode 26+ ships it as a separate download (`xcodebuild -downloadComponent MetalToolchain`), and the GPUI pin's macOS backend compiles Metal shaders in its build script.
- **Rust 1.98 or newer** - the macOS floor (the linux gate's 1.97 does not compile the apple backend; `rustup update stable` if `just deps` says so).

`just deps` verifies all three (and downloads the Metal component if missing); then:

```sh
cargo build --locked          # the arm64 binary
cargo test --locked           # core tests green on the Mac
rustup target add x86_64-apple-darwin
cargo check --locked --target x86_64-apple-darwin   # the second arch
```

CI runs the same shape on a `macos-latest` runner beside the ubuntu jobs.

`just dev` works here too: the launcher at `~/.local/bin/dropterm-dev` is a plain exec wrapper (the memory fence has no macOS counterpart), the dev desktop file and the un-suffixed completions seat are Linux-only (there is no release install on macOS for the completions walk to fall back to - the dev identity seats only its own `.Dev` file, under `~/Library/Application Support`), and `dev-reload` captures the instance's output under `target/dropterm-dev.log` instead of the journal. `run`, `mem-churn`, `stop-stale-release`, and the vm-* recipes stay Linux's own (systemd fences, `/proc`, libvirt).

## The COSMIC validation VM

The checklist's runtime rows in [testing.md](testing.md) need a live COSMIC session; the validation VM is where they walk without spare hardware. The guest is a Pop!_OS 24.04 COSMIC image under virt-manager/QEMU - `/dev/kvm`, virtio-gpu with virgl: cosmic-comp renders GLES and the GPUI frontend draws on the same GL stack (the [gpui-spike](research/gpui-spike.md) walked this VM on llvmpipe fallback), so no guest Vulkan is needed (cosmic-epoch#3831/#3844). One-time guest setup: install `qemu-guest-agent` (the harness's only channel in - no SSH), auto-login via greetd so reboots return to the desktop unattended, snapshot the stock state and name it; every walk rewinds to it first.

The harness is `scripts/vm.sh` behind `just vm-*` recipes:

- `just vm-status` - the preflight doctor (agent, session, disk headroom, snapshots). Run it first, always.
- `just vm-list` - the libvirt domains on this host with their state and guest users - the targets any recipe accepts and the candidates for `VM_USER`.
- `just vm-exec` / `just vm-exec-user` - run a command in the guest as root, or as the desktop user inside the session env (runtime dir + session bus + Wayland socket), so the CLI toggles behave exactly as from a guest terminal.
- `just vm-put` - transfer a file in, sha256 verified on both sides.
- `just vm-screenshot` - capture the display for evidence.
- `just vm-snapshot` / `just vm-restore` - clean points around each leg.
- `just vm-push` - build both artifacts host-side, stage the `usr/` tree as release CI does, and transfer the tarball into the guest (left at `/root/dropterm-vm.tar.gz`; nothing the guest runs changes yet).
- `just vm-install` - unpack the last pushed tarball over `/`, refresh the desktop database, and stop processes still running a replaced binary (the guest-side half of `stop-stale-release`). Re-running it needs no rebuild; `vm-push` again only for a new build.

Every recipe targets the `PopOs24` domain by default (the value `VM_NAME` names, if set; `just vm-list` shows the choices). To target another libvirt domain, pass it as an optional argument - `just vm-push OtherVm`, `just vm-exec 'pgrep -a cosmic-comp' OtherVm` - or set the variable with `VM_NAME=OtherVm just vm-push` (or `just vm-name=OtherVm vm-push`; the assignment precedes the recipe). Recipes that use the guest user take it next - `just vm-status OtherVm alice` - or read `VM_USER` (`VM_USER=alice just vm-status`, `just vm-user=alice vm-status`).

### When `vm-push` fails with "guest could not download"

The preflight probes the transfer server from the host over loopback, so it passes while the guest still can't reach the host; the guest's `curl -sf`/`wget -q` then swallow the real error. Get it:

    just vm-exec 'curl -v --max-time 5 -o /dev/null http://192.168.122.1:8000/dropterm-vm.tar.gz'

- Instant `Permission denied` (EACCES) = **guest MAC** rejecting the agent's outbound `connect`.
- Hang/timeout = **host firewall** dropping guest-to-host traffic.

**Host firewall** (ufw/firewalld/nftables): the transfer port must accept the guest subnet on the bridge. Pop!_OS ships none; enabling one after it worked breaks this silently. ufw:

    sudo ufw allow from 192.168.122.0/24

**Guest MAC** (SELinux on Fedora/RHEL/openSUSE; AppArmor the analog on Ubuntu/Debian): the agent runs confined and its `guest-exec` children inherit that, so the guest's own `curl` is denied. Confirm with `just vm-exec 'id -Z'` (confined = `virt_qemu_ga_t`, not `unconfined`). On SELinux the `virt_qemu_ga_run_unconfined` boolean does **not** unconfine plain `guest-exec`; make the domain permissive instead, from the guest:

    sudo semanage permissive -a virt_qemu_ga_t

Install `policycoreutils-python-utils` first if `semanage` is missing. AppArmor needs the same outcome (agent profile unconfined or its connect rule added); no verified recipe yet, so none is recorded. Permissive persists across reboots.

The walk, in order:

1. Rewind to the stock snapshot; install the native terminal from the published release tarball - `sha256sum -c sha256sums`, copy `usr/` over `/usr`, reboot (auto-login returns it).
2. Drive the rows. Scripted input goes through QEMU's monitor: `virsh send-key` for keys, `input-send-event` for the pointer. Pointer quirks that matter: absolute moves go to the USB tablet (axis 0-32767 across the screen), the guest display runs 1280×800, and a batched move+click **drops the button** - send the move, then the press, then the release as three separate commands.

What the VM cannot prove: real-hardware timing (GPU throughput, scanout), and the two GUI steps a script should not fake - the Settings → Panel listing and the custom-keybind press belong to a human at the SPICE console.

## Checking Windows code from Linux

Windows is not supported yet, but the crate and every test target compile for Windows from Linux, so platform gates stay checked on every change. The cross-check compiles only; it does not run the binary or its tests.

Install the cross tools once per machine:

```sh
rustup target add x86_64-pc-windows-gnu
sudo apt install gcc-mingw-w64-x86-64
```

Then run the recipe (not part of `just check`, so Linux builds never need the cross tools):

```sh
just check-windows
```

It runs:

```sh
cargo check --workspace --all-targets --locked --target x86_64-pc-windows-gnu
```

If either tool is missing, `just check-windows` prints both install commands and exits 1 without installing anything. Once warm, a check takes about a second. Artifacts under `target/x86_64-pc-windows-gnu` take about 780 MB for the library and program alone (about 2.1 GB after `--all-targets` checks, about 5.7 GB after a full debug cross build).

Verify that no Linux-only Wayland or clipboard crate enters the Windows dependency graph (must print `0`):

```sh
cargo tree --target x86_64-pc-windows-gnu -e normal,build \
  | grep -c -E 'wayland|xkbcommon|wl-clipboard'
```

A debug cross build also links on this setup into `target/x86_64-pc-windows-gnu/debug/dropterm.exe`:

```sh
cargo build --locked --target x86_64-pc-windows-gnu
```

That MinGW cross build is evidence only for quick checks, never the shipped Windows binary.

## Building on Windows

DropTerm runs on Windows: the app boots into the drop-down, PowerShell talks to it, the tray sits in the notification area. The justfile is a bash script, so run it from Git Bash (MSYS2 works too). With bash on PATH, `just deps` is the prerequisite gate here as well: it verifies cargo, the `x86_64-pc-windows-msvc` rustc host, and the MSVC C++ toolset (`cl.exe`/`link.exe` on PATH, or machine-wide via vswhere), and a machine missing any of them gets the exact winget or rustup line to run - it verifies and instructs, never installs the Build Tools. The direct route skips `just` entirely and runs the same cargo commands as CI's `windows` job:

```powershell
cargo build --locked
cargo test --locked
cargo clippy --all-targets --workspace --locked -- -D warnings
cargo clippy --all-targets -p dropterm --locked --features dev-identity -- -D warnings
```

The tests that start a real Linux shell are skipped on Windows, each with its reason in the test list.

The release build of `dropterm.exe` is a GUI program: no console window follows it, and a launch that carries a verb or `--is-visible` attaches to the parent's console first, so the CLI keeps its output and exit codes - in cmd.exe, write `start /wait dropterm.exe --is-visible` (PowerShell waits when it captures the output). On GitHub, CI's `windows` job builds on `windows-latest`, runs the build, both clippy gates, the tests, and the registration probe, and uploads `target/debug/dropterm.exe` as an artifact for the walk sessions.

The release workflow builds the Windows pair on the runner: the release build above, then the installer - Inno Setup 6 compiles `res/packaging/windows/dropterm.iss` with the version define (`/DDropTermVersion=<version>`) into `DropTerm-Setup-<version>.exe` - and the zip of `dropterm.exe`, the note, and `data/completions-extended.toml` as `dropterm-<version>-x86_64-windows.zip`. To compile the installer on a Windows machine, install Inno Setup 6 and run the same `iscc` line. A dry run assembles the whole artifact set without publishing: the owner starts it after pushing main with `gh workflow run Release --ref main -f dry-run=true`, and the run's artifacts show the two Linux tarballs, `vendor.tar`, and the Windows pair.

## Releasing

A release is one recipe and a push: `just release X.Y.Z` cuts and tags locally, the push publishes (release.yml fires on the tag).

The whole sequence is driven by `/release` (the `dropterm-release` skill, adapted from cosmic-ext-airlock's release ritual): it derives the version from the commits since the last tag, drafts the curation for approval before anything is written, and runs the recipe that commits locally and never pushes. Before the tag push it offers a full-pipeline dry-run rehearsal - you push main alone, it dispatches release.yml's dry-run (assembles the artifact set, publishes nothing) - and the tag goes up only once two gates are green: the assembled set, and the walk - [testing](testing.md)'s checklist run end-to-end on the cut tree (validation VM or hardware). The walk is a gate, not a record: no green walk, no publish; a red row is fixed on main before the tag moves (owner ruling, 2026-11-11: end-to-end green before any release). After the push it watches release.yml through its jobs and verifies the published asset set, re-printing the flight checklist at every gate. Everything that reaches the public world is typed by you, every time - the two pushes. The steps below are what the command does; they remain the manual path.

1. **Curate the release content** (uncommitted or committed, the recipe takes either):
   - [releases.md](releases.md) - a `## vX.Y.Z (date)` section for today, house style; the "Next (unreleased)" pointer, if any, is consumed by it
   - the `res/*.metainfo.xml` - a `<release version="X.Y.Z" date="…">` entry
   - [README.md](https://github.com/l1br3-io/dropterm/blob/main/README.md) - the Status line and every `releases/download/v…` install URL re-pointed at the new version
   - [testing.md](testing.md) - the release-walk rows re-versioned
2. **`just release X.Y.Z`** - verifies all of the above exists for today's date, bumps the crate's version (the GNOME extension's `version-name` follows it), refreshes `Cargo.lock`, runs `just check` plus the appstream validation CI enforces, commits everything as one release-hygiene commit, and tags `vX.Y.Z`. It never pushes - the push is the publish.
3. **Walk the cut tree** - the [testing](testing.md) checklist runs end-to-end on the release bits (`just build-release` output in the validation VM, or hardware) before any push. End-to-end green before any release; a red row is fixed on main and the cut re-made.
4. **Publish**: `git push origin main && git push origin vX.Y.Z`. [release.yml](https://github.com/l1br3-io/dropterm/blob/main/.github/workflows/release.yml) runs the test suite on the release bits, builds the per-arch tarballs, `vendor.tar`, and the Windows pair - `DropTerm-Setup-<version>.exe` and `dropterm-<version>-x86_64-windows.zip` - proves the vendored offline build, guards tag against `Cargo.toml`, and publishes the GitHub release with `sha256sums` - signed as `sha256sums.sig` by the ed25519 SSH key in the `RELEASE_SIGN_KEY` secret. A tag push without the secret fails the signing step rather than publishing unsigned, and so does a signature that does not verify against `keys/allowed_signers` at the checked-out commit, the file the one-command installer checks it against; a dry-run without it assembles the set unsigned, with a notice. The macOS tarball, `dropterm-<version>-aarch64-macos.tar.gz`, is built and assembled the same way and reaches a published release only while the repository variable `MACOS_RELEASE` reads `true`; until then the assemble step drops it with a notice, and a dry run still assembles it. The Release run ends with a `rebuild the download page` job: `gh release create` runs with the workflow's own token, and an event that token creates starts no workflow run, so pages.yml's `release` trigger cannot reach a release the workflow publishes (v0.6.0's page stayed on v0.3.1); the job sends pages.yml a `release-published` dispatch instead. A red there means the release itself is out and only the page is stale, and `gh api --method POST repos/l1br3-io/dropterm/dispatches -f event_type=release-published` repeats it by hand.
5. **Keep winget current** - a release that ships `DropTerm-Setup-<version>.exe` has a manifest to submit, and you type it on Windows. The first time: `wingetcreate new https://github.com/l1br3-io/dropterm/releases/download/v<version>/DropTerm-Setup-<version>.exe`, editing the `PackageIdentifier` it offers to `l1br3-io.DropTerm`. Every release after: `wingetcreate update l1br3-io.DropTerm --urls <the same URL> --version <version> --submit`. The token is given at the tool's prompt. Nothing is committed here: the manifest set lives in `microsoft/winget-pkgs`.

The signing key is set up once, not per release: [keys/README.md](https://github.com/l1br3-io/dropterm/blob/main/keys/README.md) has the commands - generate the ed25519 key with the `dropterm-release` principal, commit `keys/release.pub` and `keys/allowed_signers`, store the private half as the `RELEASE_SIGN_KEY` secret. Users verify `sha256sums` against `allowed_signers` with the command printed in README's install section.

The version is semver: additive features take the minor, fixes the patch. A failed gate mid-recipe leaves the version bumps uncommitted in the tree; fix and re-run.

## Carried patches

Private source copies that replace a published crate through the root manifest's `[patch.crates-io]` - never public forks. The ledger, and each entry's retirement path:

| # | Crate | Carries | Retirement |
|---|---|---|---|
| 1 | `vte` 0.15.0 (git fork, branch `dropterm-osc133d`) | the OSC 133;D status-exit passthrough upstream logs away - parsed into a default-no-op `Handler` method | upstream PRs (the root manifest's patch comment names them) |
| 2 | `alacritty_terminal` 0.25.1 (git fork, branch `dropterm-osc133d`) | `Event::PromptExit(code)` implementing that parse on `Term` | same |
| 3 | `gpui-component` 0.9.1 (path copy, `carried/gpui-component/`) | one const: the Linux `SHADOW_SIZE` in `src/window_border.rs` zeroed - Root's auto-border inflated every layer surface 2×20 px (a 1280×320 drawer negotiated 1320×360, no opt-out at this pin) | an upstream per-window border opt-out; [kit-root-border](research/kit-root-border.md) is the durable record and the standing reminder |
| 4 | `accesskit_macos` 0.26.3 (path copy, `carried/accesskit-macos/`) | one file: AccessKit PR #835's `src/subclass.rs` - the adapter `Drop` stopped un-subclassing a content view AppKit's Touch Bar support has KVO-subclassed, which ended the macOS walks in an uncaught `_NSTouchBarFinderObservation` NSRangeException (SIGABRT ~18 s after launch, no app frame in the backtrace) | gpui-pre's mac backend on `accesskit_macos >= 0.27.2` (or off `SubclassingAdapter`); the mechanism, the why-not-0.27.2, and the owner-run Touch Bar simulator walk live in `carried/accesskit-macos/UPSTREAM.md` |
| 5 | `gpui-pre-linux` 0.3.12 (path copy, `carried/gpui-pre-linux/`) | one file: Zed PR #61368's `src/linux/wayland/window.rs` - keeps compositor-assigned 0-size layer-shell requests separate from the positive internal drawable bounds, so an early `wp_fractional_scale_v1.preferred_scale` at any non-100% scale (such as 125%) no longer sends `wp_viewport.set_destination(0, 0)` and kills the Wayland connection | a `gpui-pre` bump carrying Zed commit `20c5486`; details and retirement live in `carried/gpui-pre-linux/UPSTREAM.md` |
| 6 | `cosmic-text` 0.19.0 (path copy, `carried/cosmic-text/`) | one two-line move: `"Noto Color Emoji"` in `src/font/fallback/unix.rs` up from last to second in the Unix common fallback list (pop-os/cosmic-text PR #328's diff) - the bundled Noto Sans Mono has no emoji, so every emoji takes the fallback path, and the families ahead of the color font served them monochrome (😀 from DejaVu Sans, ✅ from FreeSans, 🔥 from FreeMono, 👍 from Noto Sans Symbols2) | a `cosmic-text` release whose `unix.rs` carries PR #328 or a presentation-aware fix; the why-second-not-first, the measured cost (text-default symbols turn color too), and retirement live in `carried/cosmic-text/UPSTREAM.md` |

### The gpui-component upgrade ritual (entry 3)

On every Kit bump - and any time the border is questioned:

1. Replace `carried/gpui-component/`'s sources with the new release (the copy keeps the published layout: manifest, `src/`, `locales/`, `build.rs`).
2. Re-apply the one-const change: `src/window_border.rs`, the `#[cfg(target_os = "linux")]` `SHADOW_SIZE` arm, to `px(0.0)`. The `dropterm` crate's `the_carried_copy_is_the_patched_kit` test fails `just check` if this is forgotten.
3. Check the release for a public border opt-out (changelog, `Root` docs, the `window_border` constant). If one exists: drop the copy, depend on the real crate again, re-run the verification below, and retire the entry - kit-root-border's row is marked retired in the index.
4. Re-run the verification on the sway-headless rig and the COSMIC validation VM (the walk routes are the ones above):

   ```sh
   DROPTERM_CHECK=kit-c2b DROPTERM_EXIT_AFTER_MS=9000 dropterm
   ```

   The pass rows, in the log: every cadence height echoes back exactly (`kit resize #3 requested 1280x320` followed by `kit frame … drew size=1280x320` - any 2×20 px inflation means the carried const regressed), `kit popover open_changed` absent (the overlays survived the full cadence), and the event loop exits cleanly. Hold one screenshot per compositor beside the log.

The vte/alacritty forks (entries 1-2) re-apply their one arm on their own bump; each branch is cut from the exact crates.io publish commit, so the patched sources stay the lockfile's versions plus the one arm.

The cosmic-text carry (entry 6) re-applies its two-line move on its own bump: replace `carried/cosmic-text/`'s sources with the new release, then move the `"Noto Color Emoji"` entry in `src/font/fallback/unix.rs` to second place - after `"Noto Sans"`, ahead of every other family, and never first (pop-os/cosmic-text#68: first, the emoji font serves the digits and the space wherever the primary font is not installed). The `dropterm` crate's `the_carried_text_shaper_tries_the_color_emoji_font_before_the_monochrome_families` test fails `just check` if the move is missing. Before re-applying, read the release's `unix.rs` for PR #328 or a presentation-aware fix; if either landed, retire the entry instead (`carried/cosmic-text/UPSTREAM.md`).

## Architecture

The module map - the two crates, the module inventory, the load-bearing seams, and where the reasoning lives - is in [architecture.md](architecture.md).

### The panel containers

`src/panels.rs` is the host-owned panel container model (the panel-containers spec): the edge rails, the bands, the overlay panels, and the floating Panels the shell declares and positions - never a script's own layout. A band is the one kind a plugin may declare, and only by a row in its manifest (`bands`): the shell seats and positions it, and the model merges the scan's declarations with what `panels.ron` remembers (`BandSet`). The overlays carry the open door with its focus-return claim and the armed-pair-dies-on-close rule; the rails carry the shared per-edge size memory (one memory per edge, not per consumer) with no close door - each rail stands by its own config gate (`panel_rail_enabled` for the right, `left_rail_enabled` for the left, both default off); the bands carry the user's hide, edge, and height, one memory per band. The shell owns every transition: the model pins them headless, the shell's images panel is the first overlay consumer, and the rails are the seams `panel-slot` docks plugin views into, the one a view's `container` word names. Adding a container kind is an additive ruling (the spec's ask-first line), never a local addition. The floating Panel is that ruling given (the owner's ruling of 2026-11-28, [panels](plugins.md#panels)): declared by nobody, since a plugin declares only the grouping of its sections into Panels and the host owns the container. `src/panel_float.rs` draws the window on the Kit's parts; the shell owns every move (float, dock, drag, resize, raise), which `dropterm.panels` asks for and never makes; the two section painters serve the rail and the window alike, and `panels.ron` remembers each Panel's geometry beside the bands'.
