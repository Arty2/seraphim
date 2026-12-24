# Display controls: safer DDC/CI, laptop brightness, speaker volume

| Status | Built in part (v0.5.4: A and B); C and D planned; E: fixes built in v0.5.7, the rest open |
|---|---|
| Size | Medium: a guard and better errors in the DDC/CI worker, a WMI path for laptop screens, one more slider, CLI words; plus the widget and Table work redone from an old branch |
| Depends on | PR #48 (v0.5.3), then `claude/adoring-mayer-rrb2jw` (freeze and Apply fixes), both in `main` first |
| Related | [device-control.md](device-control.md) and [projector-power.md](projector-power.md) (power, in the same Inspector rows) |
| Mockups | [`design/mockups/monitor-controls.html`](../../design/mockups/monitor-controls.html): A; C and D to draw before they're built |
| Breaks a rule | none: WMI comes from the `windows` crate already used; no new crate, no network |

## Why

PowerToys' Power Display does what Seraphim's Display section does (brightness, contrast,
input and power over DDC/CI), on far more PCs. Its code (at PowerToys `dfb6a5a`) records
what went wrong on real displays. The most serious: **on a few displays with a malformed
capabilities string, reading that string triggers a Windows bug that blue-screens the PC.**
Seraphim reads it from every display that answers, by default, and tries again every 8
seconds while it fails (`win/ddc.rs`, `POLL`).

## What was compared

| Power Display | Seraphim v0.5.3 | Here |
|---|---|---|
| A lock file round the capabilities read; found at the next start, the module turns itself off | An unclean exit is noticed (`crash::RUNNING`), not tied to DDC/CI | A1 |
| A built-in list of displays never to touch | None | A2 |
| Three tries for the string, then none until displays change | A failed read is tried again at every poll, without end | A3 |
| Failures sorted: try again, not supported, display gone | Every failure is "no value" | B1 |
| Remembers the last good reading | One missed brightness read hides the whole section | B2 |
| A range with maximum 0 is refused | Kept: its slider then writes 0 | B3 |
| Reads code lists without spaces (`101262`) | Drops them, and with them the inputs | B4 |
| Looks again when the displays wake | Doesn't notice; polls while they're off | B5 |
| Laptop screens through WMI | "Not available" | C1 |
| Speaker volume | None | C2 |
| CLI: `get`, `set`, `up`, `down`; a flag to turn a display off | `brightness` and `contrast` set a value | C3 |

## Decided

By the owner, 2026-12-23.

1. **v0.5.4 has A and B,** with the fixes branch and the bugs two code reviews found; C
   and D come in a later version. (First: everything in one version. Changed the same day,
   so the guard doesn't wait.)
2. **Order:** PR #48 is merged; the fixes branch is updated to `main` (it conflicts in
   `CHANGELOG.md` and `docs/status.md` only) and merged; this work starts from there.
3. **A guard and a block list,** not DDC/CI off by default.
4. **Laptop brightness, speaker volume, CLI up / down, volume and input.** Setups save and
   restore the speaker volume. The input is still saved and not switched on load.
5. **Input and power stay as they are in the Inspector** (asked first).
6. **`claude/confident-cori-j2jh01` is redone** on today's code (D). Two other leftover
   branches can be deleted; "Branches" below has their commits.

Built that way without being asked: Turn On Again lasts until the PC goes down during
that read once more.

Not chosen: linked brightness (one slider for all displays), color presets, turning the
capabilities read into a button.

Not copied: the wheel over the tray icon (a system-wide mouse hook), waiting 300 ms before
a slider's value is sent (Seraphim's ten a second follows the hand), theme switching.

## What to build

### A. Safety (built in v0.5.4)

- **A1 Guard.** Before a capabilities read, write a small file naming the display and the
  time, flushed to disk; delete it after. At the start, a file left behind from before
  Windows last started means the PC went down during that read: DDC/CI is turned off for
  that display's model, and the Inspector's Display section says so and offers Turn On
  Again (no separate notice). Seraphim closing or being ended without a restart doesn't count.
  - Narrower than Power Display, which turns everything off: the worker reads one display
    at a time, so the file knows which one. By model, not by single display: the fault is the
    model's, and the file then names no one's device. All are turned off only when the
    list of what's off can't be read.
  - The file is whole and flushed before the read, with an end mark: one cut short was
    never followed by a read, and doesn't count.
  - Closing Seraphim, Ctrl+C and Windows shutting down in the middle of a read clear the
    file. Left: ended by the Task Manager in that second or so, then a restart.
  - The choice is saved before the file is deleted, so a second crash can't lose it.
  - `seraphim-cli displays --ddc` reads in its own process (`ddc::read_now`): it uses the
    same guard and respects what's turned off.
- **A2 Block list,** in core, by maker and product: `LTM2C02` and `GSM7714` (PowerToys
  issues 47556 and 47968). Never opened over DDC/CI; the Inspector says why.
- **A3 Three tries** for the string, then none until the display reconnects.

### B. Reliability (built in v0.5.4)

- **B1** Sort errors by Windows' code: bus and framing errors are tried up to three times,
  100 ms apart; "not supported" is final; a dead handle stops that display's round.
- **B2** Keep the last values through a few missed polls. Read contrast, input and power
  when the capabilities list them, even if brightness didn't answer.
- **B3** Ignore a range whose maximum is 0. A test first: today `set_ddc` would send 0.
- **B4** Read code lists without spaces, in pairs. A test first.
- **B5** Follow Windows' display on / off notice (`GUID_CONSOLE_DISPLAY_STATE`): no reads
  while the displays are off, a fresh one shortly after they wake.

### C. Controls (later)

- **C1 Laptop brightness** through WMI (`WmiMonitorBrightness` and its methods), on a
  worker. WMI is asked first and keeps every display it lists; the rest go to DDC/CI. The
  connector isn't used to decide: some laptops report their own screen as external
  (PowerToys issue 48587). Setups then save and restore the laptop's brightness too.
  - WMI's entries are matched by the full device instance (`InstanceName` without its last
    `_0`), not by model: two built-in screens can share one. An entry with no active
    display is skipped (WMI can keep one), and the block list goes first.
- **C2 Speaker volume** (VCP `0x62`), a third slider, only on displays that list it. Named
  Speaker Volume, so it isn't taken for the PC's. Saved in setups as `volume`, with its
  writer, reader and round-trip test. `set_ddc` treats any code but brightness as contrast
  today: it needs a proper match first.
- **C3 CLI,** done by the running Seraphim:
  - `brightness | contrast | speakers <display>` reads; `… <0-100>` sets;
    `… up | down [step]` moves each display from its own value (step 5 unless given).
  - `speakers`, because `volume <0-100>` is already the PC's.
  - `input <display>` lists the inputs and the current one; `input <display> <name>
    --confirm` switches. Without `--confirm` it's refused (exit 5).

### D. The widget and Table work, redone (later)

From `8038864` (15 December, on v0.4.13). It conflicts in 8 files, so it's written again
against today's code, not merged. Each part is checked against what was built since:

- Widget: each display's ★ or audience mark and nickname (shortened) after its number; the
  number lit on the display the pointer is on, red for the audience's; neighbours'
  borders side by side.
- Table: the displays' layout in small, sharing one drawing with Manage Setups
  (`widgets::mini_layout`). Built in v0.5.7, over the table's bottom left
  ([mockup](../../design/mockups/table-inspector.html)).
- Show panel: its number lit while its display is selected.
- Number squares: the dock's cut corner at the bottom right (built in v0.5.5, the Show panel's
  number too; from v0.5.11 the cut corner is a remote screen's instead).

### E. From a second look at Power Display (2026-12-23)

Built in v0.5.7, by the owner's choice:

- **E1** A setup's brightness and contrast wait for a display that hasn't answered yet.
- **E2** A display is opened only while it's still where it was listed.
- **E3** Capabilities strings in capitals, or with a space after a name.

Not decided:

- **E4 Send between reads.** One thread reads every display in turn, and a capabilities
  read can take seconds: a slider on another display waits for it. Sending what's waiting
  between two displays shortens that, and the guard still knows which one is being read.
- **E5 Remember capabilities by model,** in a file of their own: no such read at every
  start, so less of the risk A is about, and the inputs are there when a read fails after
  waking (the three tries aren't given back then).

Not copied: brightness that follows the room's light (an audience display mustn't change
during a show).

## Phases

| | What | Checked by |
|---|---|---|
| 0 (done) | Branches in order; version 0.5.4 in `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md` | `scripts/gates.sh` |
| 1 (built) | A: guard, block list, three tries | Core tests of the guard's file and the list; a stand-in reader; on Windows, a guard file made by hand |
| 2 (built) | B: errors, last values, zero range, parser, wake | Core tests with a stand-in reader; on Windows, sleep and wake |
| 3 | C1, C2, C3 | Round-trip and CLI tests with `--demo`; on Windows, a laptop and a display with speakers |
| 4 | D | `--demo` against the mockup |
| 5 | Changelog, architecture, PLAN.md §5, TESTING.md, status | The owner's Windows run |

To test A and B on Linux, the retry and guard decisions live in core, behind a small
reader trait; `seraphim-win` only makes the calls.

## Branches (2026-12-23)

| Branch | What it holds | Now |
|---|---|---|
| `claude/admiring-planck-gb7zj3` | v0.5.3, PR #48 | Contained in v0.5.4's branch |
| `claude/adoring-mayer-rrb2jw` | Freeze and Apply fixes, agent skills; another session's | Contained in v0.5.4's branch |
| `claude/confident-cori-j2jh01` | Widget and Table work (`8038864`) | Redone in D; delete once built |
| `claude/ecstatic-faraday-5txhuz` | The README without its logo (`0de7b4c`), as `main` has it | For the owner to delete |
| `design/audio` | November's audio mockups (`bf28176`); the notes the code cites are in `main` at `7dfb656` | For the owner to delete |

## Still open

- Power from the CLI (`power <display> on | standby`): left to
  [device-control.md](device-control.md), which names it.
