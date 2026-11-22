# ꙮ SERAPHIM

See every connected monitor live, with what each one reports about itself.
Arrange, tune and save display setups — a small Rust app for Windows 11.

Status: live previews, specs, audio, profiles, staged editing, widget mode, blackout and
interactive mode are built; applying display changes is switched off until it has been
tested on Windows. `seraphim.exe --demo` shows the whole UI with made-up monitors. See [PLAN.md §8](PLAN.md#8-milestones).

- [Technical plan](PLAN.md)
- [UI mockups](design/mockups/README.md)
- [How to test it](TESTING.md)

## Building

```
cargo run -p seraphim-app            # debug build of seraphim.exe
cargo build --release -p seraphim-app
cargo test --workspace
```

Seraphim is Windows-only: build and run it on Windows 11 24H2 or later. GitHub Actions
builds it on request (Actions → CI → Run workflow, or a PR labelled `build`): download
the zip (x64) from the run's **Artifacts**, or from Releases for tagged versions. Each
zip has a README.txt and is published with its SHA-256 (see
[TESTING.md](TESTING.md#verifying-a-download)).

Windows 11 24H2 or later · portable, no installer · never connects to the network · MIT licence

Project page: <https://heracl.es/seraphim>

*Dialectic Acheiropoieton of Heracles Papatheodorou and Claude*
