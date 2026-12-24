# Contributing to Seraphim

Thank you for helping. Bug reports, tests on real hardware and pull requests are all
welcome.

## Reporting a bug

Open an issue with the **Bug** form. The most useful thing you can add is the report
from **Settings → Debug → Copy**: it describes your screens, graphics cards and Seraphim's
recent log, and leaves out anything personal (names, serial numbers, device ids, paths).
If Seraphim crashed, add the `crash-*.txt` file from `%LOCALAPPDATA%\Seraphim\logs`.

A security problem is not a bug report: see [SECURITY.md](SECURITY.md).

## Testing on real hardware

Most of Seraphim can only be checked on Windows with real displays, and most changes are
written on machines that have neither. A run of the test scripts on your setup is one of
the most useful contributions there is: [TESTING.md](TESTING.md) says how.

## Pull requests

- Read [AGENTS.md](AGENTS.md) first. It holds the project's rules (code style, saved
  files, the changelog, versions) for people and coding agents alike, and
  [docs/architecture.md](docs/architecture.md) says where to start for common changes.
- Open the pull request as a **draft**, and mark it ready for review when you want it
  merged. Every push runs the checks: the project's rules (`scripts/gates.sh`), format,
  lints, tests and the dependency audit. Marking it ready builds `seraphim.exe` on
  Windows once, unless a beta already built that commit; later pushes don't rebuild it
  unless a maintainer asks (the `build` label). After merging, `main` is checked again only
  when its files differ from what passed.
- Fill in the template in plain words: what it does and why, what changes in use, and what
  you tested. Say plainly whether it ran on Windows or was only checked on Linux.
- A change users will notice goes in `CHANGELOG.md`, and in this README or the README in
  the download when it changes how Seraphim is used.

## Build it

You need this to run the hardware tests ([TESTING.md](TESTING.md), section 2) or to
rebuild after a change. You need a Windows 11 24H2 PC, about 10 GB free and about 30
minutes, mostly downloads. Use PowerShell; only the Build Tools installer asks for
administrator rights.

1. Install Git, the Visual Studio 2022 Build Tools (C++ workload: the MSVC linker, the
   Windows 11 SDK and `rc.exe`) and Rust:

   ```powershell
   winget install --id Git.Git -e
   winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   winget install --id Rustlang.Rustup -e
   ```

   If you already have Visual Studio 2022, add its **Desktop development with C++**
   workload instead of the Build Tools.

2. Close PowerShell and open a new one, then set up Rust:

   ```powershell
   rustup default stable-x86_64-pc-windows-msvc
   rustup component add clippy rustfmt
   ```

   On an ARM64 PC use `stable-aarch64-pc-windows-msvc`, and also tick
   **MSVC ARM64 build tools** in the Visual Studio Installer.

3. Get the code and build it (the first build takes 3–10 minutes):

   ```powershell
   git clone https://github.com/Arty2/seraphim
   cd seraphim
   cargo build -p seraphim-app
   ```

4. Run the tests. The second command runs the hardware tests: it lists your displays,
   captures a frame from each and reads the audio state.

   ```powershell
   cargo test --workspace
   cargo test -p seraphim-win -- --ignored --nocapture
   ```

5. Run it with `cargo run -p seraphim-app` (add `-- --demo` for the demo).

To test a pull request, run `git checkout <branch>` after cloning. If a step fails, see
[TESTING.md](TESTING.md), section 1.6.
