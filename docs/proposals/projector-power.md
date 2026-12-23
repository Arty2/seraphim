# Projector power over the network

| Status | Built (v0.5.5), after the diagnostic tool (v0.5.3); the tool has run on the real projector, the app not yet |
|---|---|
| Size | Medium (a protocol module, a credential store, a worker thread, an Inspector tab, a canvas button) |
| Depends on | nothing new: the Inspector's tabs, the disconnected outline, `MonitorPrefs`, profiles |
| Related | [device-control.md](device-control.md) (the umbrella: power for every kind of display; this is its PJLink part, and follows its button places), PR #37's DDC/CI Power row and confirm dialog, [remote-control.md](remote-control.md) (the other local-network feature) |
| Mockups | [`design/mockups/projector-power.html`](../../design/mockups/projector-power.html) |
| Breaks a rule | AGENTS.md "The only outgoing requests are the update check and the updater": this adds TCP connections to a projector on the local network, made only when the user acts or has the projector's Inspector open. No crate rule breaks (`std::net`, no HTTP or TLS). |

## Why

A projector such as the Epson EB-PU1008B sits on the ceiling, its remote lost and its own
buttons out of reach. Today it is switched on and put in standby with Epson's own tool,
from a PC on the same network, with the projector's password. Seraphim already shows that
projector, as a tile while it's on and as a dashed "DISCONNECTED" outline while it's off.
Switching it on from that outline, and to standby from its Inspector, saves opening a second
tool at the start and end of every event.

## What the real projector does (2026-12-23)

`seraphim-cli projector` on the owner's EB-PU1008B, on the same network through a switch:

- With PJLink off in its menu, the connection times out (no refusal), while its web page
  works. Once on, it asks for a password and accepts the login; class 2.
- It answers in about 4 ms, `INF2` in 260 ms. `SNUM` gives a serial; `RLMP` is `ERR1`.
- **Standby:** accepted, `cooling` at once, one `ERR3` to `POWR ?`, `standby` after 6 s. In
  standby it still answers `POWR` and `LAMP`; `AVMT` is `ERR3`.
- **On:** accepted at once, then `POWR ?` gets `ERR3` for up to 18 s, then no answer for 20 to
  25 s; a new connection at 27 s says `warming up`, and `on` comes at 56 s.
- Its EDID maker code is `SEC` (Seiko Epson), as every Epson's; `EPS` is another company.
  Samsung's laptop panels say `SEC` too, so a built-in panel is never taken for an Epson.
  With `EPS`, the tool found no Epson display, so the serial is still not compared.

So the app shows "Warming up…" from the click, takes `ERR3` and silence as normal while it
switches, and gives up after 180 s.

## Changed while building (owner, 2026-12-23)

These replace what "Decided" says where they differ:

- The tab is called **PJLink**, after the protocol, and is on **every display**: a projector
  behind a switcher or an adapter may not say what it is.
- The lock shows only once connected (green, open). The password's name in Credential Manager
  is a hash of the **address**, so two displays can be the same projector.
- Power is a **switch at the top of the PJLink tab**, not a dropdown under Hardware. While the
  projector is off, a yellow **Power On** (label, then icon) is in the middle of its outline and in the
  Inspector's header; while it's on, the header says **Standby** (`design/mockups/power-label.html`).
  Standby always asks. While it switches, a row says "Warming up… 0:23"; the outline says so
  in place of DISCONNECTED. No bar.
- **A/V mute follows the blackout** (`AVMT 31` / `30`): once the screen is all black (at the end
  of a fade, or at once), and off as soon as the blackout starts to go. Taken from the
  blackouts themselves, so any way of setting one counts. It is also turned off before
  Seraphim quits, by the next run after a crash (`projector_muted`, set until the projector
  says its picture is back), and before Forget; if the
  projector won't, the tab says so. While it's on and the projector is the sound output,
  the sound button shows muted. One that's off or warming up is muted once it can be, if the
  blackout is still there. Not tried on the real projector.
- Standby's dialog is its title and buttons only. The setup hints and the note on Credential
  Manager are in the README, not the tab. The password is typed in plain sight: only the
  operator sees the window. **Projector Name** is the one set in the projector itself.
- "Switch on with this setup" (**On with Setup**) is saved in the setup at once. It acts when a
  person or `profile load` picks the setup, not when a setup is put back by itself as a
  display connects.

## The diagnostic tool (v0.5.3)

`seraphim-cli projector <address> [probe|status|on|standby|send <request>]` talks PJLink
to the projector and prints every line sent and received, with timings and what each
answer means (`--format table` for people). It answered
most of the open questions on the real EB-PU1008B: whether it asks for a
password, its class, whether `SNUM` matches the EDID serial (`probe` lists the connected
Epson displays and says), how long `on --wait` takes. The password comes from
`--password-stdin`, `SERAPHIM_PJLINK_PASSWORD`, or a prompt with echo off; neither it nor
its digest is ever printed. The protocol is `core/pjlink.rs`, the command
`cli/projector.rs`; the app uses the first through `core/projector.rs`.

## Options weighed

- **PJLink (chosen).** A published standard (JBMIA), TCP port 4352, one line per command:
  `%1POWR 1`, `%1POWR 0`, `%1POWR ?` (standby, on, cooling, warming up). Its password is
  never sent: the projector sends a random value and the PC answers with a hash of it and
  the password. Epson, NEC, Panasonic, Sony and others speak it, so later brands cost
  little. Needs MD5 (the `md-5` crate, RustCrypto, the family of the `sha2` core already
  uses).
- **ESC/VP.net.** Epson's own, port 3629, more commands. Its password travels as plain
  text in the connection's header, and it ties the feature to one brand. Not used.
- **Epson Web Control.** HTTP with digest login: an HTTP client is ruled out (`deny.toml`),
  and Epson has published several weaknesses in it (CVE-2020-6091, CVE-2025-64310).
- **DDC/CI power (VCP D6).** Already in Seraphim for monitors, but projectors over HDMI
  rarely answer DDC/CI, and a projector in standby has dropped its picture link anyway.
- **HDMI-CEC.** PCs' graphics cards don't expose it.

PJLink's own weakness: anyone who can watch the network can try passwords against the hash
offline, and the commands aren't encrypted. Seraphim can't change that; it can make sure the
password never leaks from the PC (Decided 5). The projector's own settings (a password set,
its network kept separate from guests') matter more than anything here, and the
PJLink tab says so.

## Decided

1. **Only for a projector Seraphim can drive.** The Inspector shows a third tab,
   **Authentication**, only on a display whose EDID says it's a projector Seraphim knows:
   an Epson (`EPS`) first. A monitor's Inspector is as today. (Other PJLink brands: Still
   open 2.)
2. **All its configuration is in that tab.** Address and PJLink password, Connect, and the
   answers: refused, no answer, not this display, not a projector Seraphim can drive. It is
   set up while the projector is selected (connected, or its disconnected outline, which
   PR #37 made selectable).
   Copy is hidden on this tab, and turns icon-only on the others to make room for three
   tabs in the Inspector's width.
3. **Authenticated, then its features appear, in PR #37's places** (owner, 2026-12-16).
   The tab's lock opens (green) once the projector has answered with the password and said
   what it is. Only then: **the Power row PR #37 added** to the Settings tab's Monitor
   section (the same dropdown, On and Standby, its choices from PJLink rather than DDC/CI),
   with "Warming up…" or "Cooling down…" **left of the dropdown** while it changes, and
   light-source hours in a plain row under it; and **Power On in the dashed number square**
   of its disconnected outline's header (device-control.md's place), where other
   disconnected monitors have their take-out button. For an authenticated projector the
   take-out button is in its Inspector only. "Switch on with this group" (7) is a
   checkbox under the Power row.
4. **Standby asks with PR #37's dialog; Power On doesn't ask.** Standby goes through the
   same Turn Off? dialog and Settings → Safety → Confirm Before Turning a Monitor Off as a
   DDC/CI monitor's; it is greyed out while the projector is the main display (unless
   one that stays on duplicates it) or the only one. Power On loses nothing, so it has no confirmation. While warming up, the square
   and the outline's dashes turn yellow, and the outline shows a bar (it only says busy:
   projectors don't report progress) with the time since the click; the tile returns when
   Windows sees the display.
5. **The password is in Windows Credential Manager, on this PC only** (owner, 2026-12-16). A generic credential
   (`CRED_PERSIST_LOCAL_MACHINE`, so it doesn't roam), its target named from a hash of the
   monitor's key so no serial shows in the list. Never in a TOML file, a profile, the
   Debug report, the log or Copy. Read on the worker thread only when connecting, and the
   buffer overwritten after. What this does and doesn't protect, said plainly in the
   docs: it keeps the password out of files that get synced, backed up, shared or attached
   to a bug report, and away from other Windows users on the PC. A program running as the
   same user can still ask Windows for it, as with every app's saved passwords; nothing
   short of asking for Windows Hello at each use stops that, and that would get in the way
   mid-event.
6. **The address is the monitor's, not the profile's.** It lives in `MonitorPrefs`
   (`seraphim.conf.toml`, beside the nickname), keyed by the monitor. The Debug report says
   only how many projectors are set up, never addresses.
7. **A profile keeps one thing: "Switch on with this profile".** `ProfileDisplay` gains
   `power_on: bool`. Applying such a profile switches on an authenticated projector that is
   off. A profile copied to another PC carries the wish, not the password: there it does
   nothing until that PC has authenticated the projector.
8. **Connections only on the local network, only when asked.** An address must be private
   (RFC 1918, link-local, IPv6 ULA) or a name that resolves to one. Seraphim connects on
   Connect, Power On, Standby, a profile's Apply, and every few seconds while this
   projector's Inspector is open (to show its state). Nothing listens; nothing runs in the
   background otherwise.
9. **Behind the `apply` feature,** like the other writes to hardware (DDC/CI): reading the
   state works in a build without it, the buttons don't show.

## How it fits the code

- **core** `pjlink`: the protocol as pure functions and a session over any
  `Read + Write` (greeting, `PJLINK 0` / `PJLINK 1 <random>`, the hash, commands, the
  `ERR1`–`ERR4` and `ERRA` answers, power states, class 1 and 2 queries such as `INF1`,
  `INF2`, `NAME`, `LAMP`, `SNUM`). Tested against the specification's examples and a fake
  projector on a loopback `TcpListener` (both build on Linux). The private-address check.
  `MonitorPrefs.projector` and `ProfileDisplay.power_on`, each with writer, reader and
  round-trip test.
- **win** `credentials`: `CredWriteW` / `CredReadW` / `CredDeleteW` behind safe functions,
  and a `ProjectorWorker` thread (as `ddc.rs`): requests in, answers out over channels,
  connect and read timeouts so a missing projector costs seconds, not a frozen UI.
- **app**: `InspectorTab::Authentication` (the tab exists only for projectors; a remembered
  tab falls back to Settings elsewhere); the tab's fields; PJLink feeding the Power row
  (`inspector::monitor_hardware`'s `choice_row`, the state text before its dropdown) and
  `dialogs/confirm.rs`'s power dialog; Power On in `canvas::disconnected_outline`'s number
  square (instead of `forget_button`) and the warming-up bar in the outline;
  commands for connect, power and forget; text in `seraphim.ftl`. `--demo` gets a projector
  that answers, so the screenshots show each state.
- **Icons:** Carbon `power`, `locked`, `unlocked` added to `assets/icons/carbon/`.

## Phases

| | What | Checked by |
|---|---|---|
| P1 | core `pjlink`: messages, hash, session, power states, errors; private-address check | Unit tests; a fake PJLink server on loopback, with and without a password, wrong password, `ERR3` while warming |
| P2 | win: Credential Manager wrapper; worker thread with timeouts | clippy for Windows; an `--ignored` test that writes, reads and deletes a test credential |
| P3 | app: the Authentication tab, `MonitorPrefs.projector`, Connect and its answers, Forget | `--demo` screenshots of each state against the mockup; round-trip test |
| P4 | The Power row fed by PJLink, its state text, hours, #37's confirm; Power On in the number square, warming up, no answer | `--demo`; on the owner's PC with the EB-PU1008B: on, standby, reconnect |
| P5 | `power_on` in profiles: the checkbox, Apply switches on | Round-trip test; Apply on the real projector |

## Still open

1. **Does the serial match?** PJLink class 2's `SNUM` might equal the EDID's serial, which
   would prove the address belongs to this display (the mockup's "Matches this display").
   Still unknown for the EB-PU1008B: v0.5.5 is the first that can compare them. If it doesn't, Connect shows the projector's name and model
   and the user confirms instead. Checked in P1 against the real projector.
2. **Other brands.** PJLink is the same everywhere and the tab is on every display, but only
   an Epson has been tried.
3. **Finding projectors without typing an address.** PJLink class 2's `SRCH` (UDP 4352
   broadcast) lists projectors on the network; it would also survive the address changing
   under DHCP (found again by serial). Recommended: later; for now the hint says to give
   the projector a fixed address.
4. **More features once authenticated** (each in PR #37's rows where one fits, input in
   its Input row): A/V mute (the shutter, a softer Blackout), input
   switching, freeze, error status (lamp, fan, temperature). Each is one PJLink command.
5. **Should applying a profile put projectors it leaves out in standby?** Recommended: no;
   switching off stays a deliberate act, confirmed.
6. **`seraphim-cli projector on|standby|status`** for scripts, reading the same stored
   password. Recommended: after P5, if asked for.
7. **Epson's own tool's password storage** couldn't be checked (its manuals don't say; its
   cloud product's security white paper wasn't reachable from the session that wrote
   this). Not needed for the design; worth reading for comparison.
