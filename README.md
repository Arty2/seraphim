# ꙮ SERAPHIM

See every connected monitor live, with what each one reports about itself.
Arrange, tune and save display setups — a small Rust app for Windows 11.

Status: milestone M0 (scaffold) — the window, toolbar, bottom bar, settings, tray and
logging are in place; monitors are read from M1 on. See [PLAN.md §8](PLAN.md#8-milestones).

- [Technical plan](PLAN.md)
- [UI mockups](design/mockups/README.md)

## Building

```
cargo run -p seraphim-app            # debug build of seraphim.exe
cargo build --release -p seraphim-app
cargo test --workspace
```

Seraphim targets Windows. The UI also builds and runs on Linux for development (no tray,
no Windows calls); `seraphim-core` tests run anywhere.

Windows 11 24H2 or later · portable, no installer · never connects to the network · MIT licence

Project page: <https://heracl.es/seraphim>

*Dialectic Acheiropoieton of Heracles Papatheodorou and Claude*
