# ꙮ SERAPHIM

**Seraphim** is a small program for Windows 11. It shows every screen connected to the
computer, with a live picture of each one and the details each screen reports about
itself. It can also arrange screens and save setups.

Seraphim is being tested. For now it doesn't change display settings (arranging and
profiles only stage changes), doesn't change monitor brightness over DDC/CI, and doesn't
change scaling. See [what works](docs/status.md).

## Use

Download the zip, unpack it, and run `seraphim.exe`. There is no installer.
To look around without real screens, run `seraphim.exe --demo`.

Seraphim needs Windows 11 24H2 or later. It only uses the network to check for new
versions, and this can be turned off.

## More

- [How to test it](TESTING.md)
- [Plan](PLAN.md)
- For contributors and coding agents: [AGENTS.md](AGENTS.md),
  [architecture](docs/architecture.md)
- [Project page](https://heracl.es/seraphim)

Copyright © 2026 Heracles Papatheodorou. Seraphim is free software: you can redistribute
it and/or modify it under the terms of the [GNU General Public License, version 3](LICENSE).
It comes with no warranty. Bundled icons: IBM Carbon (Apache-2.0).

*Dialectic Acheiropoieton of Heracles Papatheodorou and Claude.*
