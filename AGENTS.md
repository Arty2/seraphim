# Agent instructions

Seraphim is a Windows 11 app, in Rust and egui, that shows, arranges and tunes connected
displays. Read this file, [`docs/status.md`](docs/status.md) and the part
of [`docs/architecture.md`](docs/architecture.md) for the code you're changing before you
edit. Scope, decisions and milestones are in [`PLAN.md`](PLAN.md); big features for later are
proposals in [`docs/proposals/`](docs/proposals/README.md), one file each. The UI as built is
what `seraphim.exe --demo --screenshots <dir>` saves, one PNG per view (CI takes none; the
README's pictures are such PNGs from a real-PC run of `scripts/seraphim-demo-test.ps1` or a
one-off Windows runner, or under Wine when the owner asks, copied unrenamed into `docs/screenshots/`; `remote-*.png` are `seraphim-remote`'s `demo` example in Chromium); new UI is proposed in
[`design/mockups/`](design/mockups/README.md) first.

## Boundaries

- `seraphim-core`: pure Rust, no FFI, builds on any OS. Domain types, maths, files.
- `seraphim-win`: every Windows API call and all `unsafe`, behind safe functions.
- `seraphim-remote`: the remote's server and web page, std only; builds on any OS.
- `seraphim-app`: egui UI; owns `AppState` on the UI thread, never blocks on I/O.
- The app's `apply` feature (Apply, scale and DDC/CI writes) is on by default, by the
  owner's decision (2026-12-11). Don't switch it off by default. Every display change
  still goes through keep-or-revert.
- The only outgoing requests: the update check; when the user asks, the updater's zip and attestation
  from GitHub (WinHTTP); PJLink (CLI `projector`, the PJLink tab), to a local address only. The remote's
  server listens on the local network only while on. No HTTP/TLS crates (`deny.toml`), no telemetry.
- Find where to start for common changes in docs/architecture.md, "Where to start".
- Words: users read **display** for the device (UI, README, CLI, files), never monitor; screen
  is what the audience sees. Code keeps `Monitor` and `show::Screen`; don't rename them.
- A virtual (remote) screen has a letter in a square with a cut corner, and can never be the main display.

## Data

- User files, all TOML: `seraphim.conf.toml`, `seraphim.keys.toml`, `seraphim.show.toml`,
  `seraphim.history.toml`, `seraphim.devices.toml`, `profiles\*.toml`. Write them only with `settings::write_atomic`. Each has a `schema_version`.
- Never overwrite a file the app couldn't read or understand: move or copy it aside
  first, or don't save (`LoadOutcome::may_overwrite`, `history::Loaded`).
- When a saved struct gains a field, update its writer, reader and round-trip test in the
  same change. No compatibility with pre-v0.1.0 formats is needed yet.
- Settings → Debug must leave out anything personal (names, serials, device ids, paths).

## Work

- `git status` first; keep unrelated changes. One task at a time; reproduce bugs in tests first.
- Put every question and suggestion to the person in the question tool, never only in a reply.
- Expected failures return `Result`; no `unwrap`/`expect` on fallible paths outside tests.
- User-facing text goes in `assets/i18n/en/seraphim.ftl`; error types' `Display` is for
  the log, and `app/src/messages.rs` maps them to Fluent. The Debug report and logs stay
  English on purpose (bug reports), and so is `seraphim-cli` (help, error messages):
  its users are scripts and agents reading JSON. Visual tokens come from
  `theme.rs`, shared controls from `widgets.rs`.
- UI changes: check them in `--demo`, against the agreed proposal.
- Icons are IBM Carbon, from `assets/icons/carbon/`. Never the open-folder icon
  (`folder--open`): a plain `folder` shows a folder, `folder--add` picks a file (Media's button has `video` or `image`, for what's in the place).
- `CHANGELOG.md` starts each GitHub release's notes and is written for users: under `### New` and
  `### Fixed`, what's new, the fixes that matter (crashes, lost work, something that
  didn't work at all) and `seraphim-cli` changes scripts depend on. One line groups
  related changes; at most 15 lines a release (`scripts/gates.sh` checks). Other fixes
  stay in git. Plain text and `code` only.
- The full app is built only when a person asks for it: never mark a pull request ready
  for review (or open one as ready), add the `build` label, start Run workflow, push a
  tag or run `cargo build -p seraphim-app` on your own.
- Every new build bumps the patch version first (0.3.1 → 0.3.2): marking a pull request
  ready for review (unless its commit is built, by a beta say; later pushes don't build), the
  `build` label and each push to a labelled one, Actions → Run workflow, and a tag.
  Change `version` in the root `Cargo.toml` and its two workspace dependency lines, run
  `cargo update -w` so `Cargo.lock` follows, and rename the top `CHANGELOG.md` heading
  to the new version (`## v0.3.2 · unreleased`). Unreleased changes stay in that one section; a release
  gives it its date. `scripts/gates.sh` checks they agree.
- Pull requests open as drafts, with the template filled in, in plain words.
  CI checks and builds the same files once (`scripts/ci-plan.sh`); a beta needs all of main.
- Watch a pull request (its CI, its comments) only when asked; never start following one
  or schedule check-ins on your own initiative.
- Scripts, screenshots and notes made to check something go in a scratch folder outside
  the repository. Read `git status` before `git add -A`; commit nothing you didn't write
  on purpose.
- A number in docs or comments is read off the code when written, or better, names the
  constant instead: prose that quotes a number from memory drifts from the code.

## Rust style

Follows Microsoft's [Pragmatic Rust Guidelines](https://microsoft.github.io/rust-guidelines/)
and the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/checklist.html),
as they fit a Windows desktop app. The workspace lints (`Cargo.toml`) enforce much of it.

- **Docs.** Every module has `//!` docs; every public item a `///` summary of one short
  line (about 15 words), then detail. `# Errors` / `# Panics` / `# Safety` where they
  apply. Document what is, not how it came to be: no design journals or "moved from X"
  in code or docs (history belongs in commits).
- **Types.** Strong types over primitives where a mix-up is plausible (keys, revisions,
  units). Public types derive `Debug` (an opaque manual `Debug` for ones holding handles,
  threads or anything sensitive), and `Display` where people read them. One public path
  per item; no glob re-exports, no preludes.
- **Errors and panics.** Expected failures are `Result`. Libraries (`core`, `win`, `cli`)
  use `thiserror` enums; the app uses `anyhow`. A panic means a bug: no panics for
  errors, every `expect`/`assert!` in production code says what went wrong.
- **Unsafe.** Only in `seraphim-win`, only for FFI, each block with a `// SAFETY:` comment
  (`undocumented_unsafe_blocks`). No `unsafe impl Send` or transmute tricks.
- **Lint overrides** use `#[expect(lint, reason = "…")]`, not `#[allow]` (generated
  code, like `build.rs`'s icon list, may `#[allow]` with a reason saying it's generated).
- **Magic values** are named constants with a comment: why this value, what changing it
  does, which external thing it follows.
- **Tests** check behaviour or properties, never restate a constant or mirror the code.
  Tests of a public surface go in `tests/` (see `seraphim-cli`); system calls sit behind a
  small trait or enum so tests can stand in (`seraphim_cli::Source`).
- **Logs.** New `tracing` events use fields (`tracing::warn!(path = %p.display(), "…")`)
  over formatted strings, and never log personal data (names, serials, paths under the
  user folder unredacted).
- **Performance.** Collections built with a known size use `with_capacity`/`collect`;
  no work per frame that can be done on change. The x64 build targets x86-64-v2
  (`.cargo/config.toml`), the baseline Windows 11 24H2 itself needs.
- **Not adopted, on purpose:** mimalloc (needs a C build that breaks checking the Windows
  target from Linux, and the app isn't allocation-bound; revisit with a profile);
  x86-64-v3 (would crash on supported PCs); the full `clippy::pedantic` set (noise for
  now); backtrace-carrying error structs in `core`/`win` (only this app uses them).

## Verify

Development sessions usually run on Linux, where only the core builds and tests natively:

```
bash scripts/gates.sh
cargo fmt --all --check
cargo test -p seraphim-core -p seraphim-cli -p seraphim-remote --locked
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc --all-features -- -D warnings
```

Dependencies: `cargo deny check advisories bans licenses` (known vulnerabilities, no network
crates, allowed licences; CI runs it).
PowerShell scripts: `pwsh -NoProfile -File scripts/lint-ps1.ps1` parses them (CI runs it
in PowerShell 5.1 and 7; 5.1 refuses newer syntax).

On Windows (and in CI): `cargo test --workspace --locked`, plus
`cargo test -p seraphim-win -- --ignored` on real hardware. Report what you couldn't run;
never call the app tested on Windows when only clippy ran.

## Handoff

Update docs/status.md (what works, evidence, what's left, next action) and any contract
you changed (architecture, PLAN.md decisions) in the same change. Don't weaken tests or CI
to get green.
