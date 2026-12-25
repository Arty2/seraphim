# Plan: v0.6.0

Asked for by the owner on 2026-12-24, with two runs of the test scripts on v0.5.12. Nothing
here is built yet. The parts are in the order to build them; each ends with the checks in
AGENTS.md, a line in `status.md` and its TESTING.md steps.

## The two test runs (v0.5.12, Windows)

| Run | Passed | Failed | Skipped |
|---|---|---|---|
| Real displays | 120 of 120 | 0 | 0 |
| Demo | 153 of 154 | 1 | 1 |

| Found | How sure | Where |
|---|---|---|
| `focus off` leaves `state` saying a section for 150 ms (the failed check) | Proven: a unit test fails the same way | `core/focus.rs`, `told()` |
| After the widget, the window comes back at its smallest size (640 × 420, from 1176 × 716). No check looks at it; the two pictures of the app show it | Seen in the pictures; cause read in the code | `app/keys.rs` `exit_widget`, `app/min_size.rs` `keep_min_size` |
| The Show panel stays detached after the widget | Seen; cause read in the code | `enter_widget` detaches it, nothing docks it again |
| The detached panel flashes see-through | Reported by the owner; cause not proven (part 1) | `views/pattern_window/mod.rs` |
| The pictures of the app show the terminal in front of it | Seen | `Save-AppShot` copies the screen |
| Setups: queue and validate skipped, none was saved | Seen | part 2 |

Not faults: the Sync picture is still and reads `000 0000` (`screenshot` draws it so); "screenshot
not saved, file exists" in the logs is a check that expects the refusal.

## 1. Fixes

- **`focus off`** is told at once. The failing unit test stays.
- **Leaving the widget** brings back the size and place from before, and docks the panel if it
  was docked. `keep_min_size` waits until the window has the size asked for. The rule goes
  in core with a test; the demo script checks the size before and after.
- **The flashing panel.** Likely cause: a detached panel's title has the running timer in it, so
  it changes every second, and Windows may paint its own caption on a borderless window when
  the title changes. Fits what was seen: it starts with the timer checks. Second suspect: the
  panel going on top and back as blackouts come and go.
  Fix for the first: the title keeps the display's name, without the time. If the flashing stays,
  log each change of level and look at the second.

## 2. Tests and the download

- **`seraphim-cli profile save <name>` and `profile delete <name>`**: new. Save refuses a name
  that's taken unless `--replace` is given. Help, completions and CLI tests too.
- The demo script saves a setup, lists, queues, validates and loads it, deletes it, and checks
  that it's gone, in a data folder of its own (`--data`), never the user's. No skip.
- `TESTING.md` and both scripts go in `testing/` beside the app. The scripts look for
  `seraphim-cli.exe` one folder up. The updater doesn't remove files a new release lacks, so it
  learns to take these three old ones out of the app's folder, and to put them back on a rollback.
- The report's folder is deleted once its zip is there and opens; if zipping fails it stays.
- Pictures of the app are of its own window, whatever is in front (`PrintWindow`), and a
  check fails when the window's size is wrong.
- **No `.sha256` or `SHA256SUMS.txt` in releases.** The app's updater doesn't read them: it uses
  the digest GitHub reports, and the attestation. CI checks the zip between its jobs
  against that digest instead. Changes: `ci.yml`, the release notes' text, `assets/dist/README.txt`,
  `TESTING.md`, `scripts/demo-video/setup.sh`. Older versions' updaters never read them either.

## 3. Small UI

- **Changelog out of the app.** In Settings → About the version is a link to its release on
  GitHub (`…/releases/tag/<tag>`; a build without a tag opens the list). The title bar's version
  still opens About. The text and its drawing code go; AGENTS.md, CHANGELOG.md's intro and
  `gates.sh` say so.
- **Wording:** Desktop Too → Virtual Desktop. Mirrors → Duplicate of, everywhere.
- **Inspector**, below the model and connection, in the accent color: "Duplicate of 2" or
  "Joined with 3". Windows' duplicates and virtual ones the same.
- **Demo:** CONTROL → OPERATOR (`core/demo.rs`, `TESTING.md`, the scripts).
- **Seam Line:** the canvas draws it only when it's on, and it's off by default. Off, joined
  tiles have no line between them, but for an overlap's two. The tip that says "always shows it" goes.
- **Sketch:** a double click on empty canvas starts it, as the right click does. Drawing a
  diagonal shows both of the rectangle's; only the drawn one has end dots.
- **Disconnected displays:** the tile's border, the number's square, the icon and every label
  have one gray, from one constant, on the canvas and in the Inspector.

## 4. Virtual screens and remotes

- **Header** as other displays': the same function, the pencil renaming in place; no main
  display button. The "Choose which…" text goes.
- **Browser and address** where a display has its model and connection ("Chrome · 192.168.1.20"),
  for remote controls too, in place of "Remote Control". Kept in memory only: never saved,
  logged or sent to other devices. Several devices on one screen: the first, and "+2".
- **Mode** as other displays' (see Decisions for Join).
- **Orientation**: the same four-way list (Landscape, Portrait, both flipped) replaces Portrait and
  the quarter turns. **Resolution**: the same list, with 1280 × 720 and 1920 × 1080. Setups and
  settings saved before are read and converted, with a round-trip test.
- **A duplicate** stands above or below the display it copies, as Windows' duplicates do.
- **Disconnected:** a click on its disconnected icon deletes it, as for displays.

## 5. Windows leave a disconnected display

- When a display goes, the windows that were on it move to another one, each at the same
  relative place and no larger than the work area; maximized stays maximized. Seraphim's own
  output windows are left alone. The move waits for the disconnect grace, so a cable that
  blinks moves nothing. Which window goes where is worked out in core, with tests.
- Windows 11 has a setting of its own that minimizes them instead ("Minimize windows when a
  monitor is disconnected"): those are restored on the other display.
- **Demo:** a way to disconnect and reconnect a pretend display, in the canvas's menu and
  `seraphim-cli` (demo only), so the script checks it: its windows are on another display
  afterwards.

This is the riskiest part and can only be proven on real hardware, so it's last.

## Decisions (the owner, 2026-12-24)

1. Windows of a disconnected display go to the main display and return when it reconnects,
   except those moved by hand since. If Windows has returned them already, Seraphim does
   nothing. A setting turns all of it off.
2. A virtual screen's Mode shows Join disabled, without a tip.
3. Whether the panel flashes with a hand-started timer can't be checked now: fix the title, and
   log the panel's level for the second suspect.
4. All five parts, in order, on one branch.

## Release

Version 0.6.0: `Cargo.toml` and the lock file, a `v0.6.0` section in `CHANGELOG.md`. The pull
request, the build and the tag wait for the owner.
