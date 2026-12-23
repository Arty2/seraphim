# Companion: run the show from a Stream Deck

| Status | Designed. The Companion module's connection and core controls are built in its own repository, not yet tried with the app on Windows; nothing is built here |
|---|---|
| Size | Small here (a device's name, the protocol written down); the module is separate. What's under Later is Medium to Large |
| Depends on | The Devices server ([remote-control.md](remote-control.md), built) |
| Related | [remote-control.md](remote-control.md) (the server, roles and requests it uses), [plan-gaps.md](../plan-gaps.md), "C. Connections" (OSC) |
| Mockups | none: phases 1 to 3 add no UI |
| Breaks a rule | Phases 1 to 3: none. Later: announcing Seraphim on the network and pressing Companion's buttons both send something out, which AGENTS.md doesn't allow; to be decided on purpose |

## Why

[Bitfocus Companion](https://bitfocus.io/companion) puts the controls of a show's devices on
one Stream Deck. Someone who runs the switcher, the lights and the slides from it should be
able to black out a screen or start the speaker's countdown there too, with buttons that light
by what the screens really show. `seraphim-cli` does part of this, but on the same PC only,
and a button has to ask to know what's on.

## Options weighed

| | Wins | Trade-offs |
|---|---|---|
| **A module that joins as a device** | Works on the same PC and over the network; told of every change; the PIN, TLS and what a device may do are there already | Devices has to be on; the page's protocol gets a second reader |
| A module that runs `seraphim-cli` | No server, no PIN | Same PC only; needs Companion's permission to start programs; `watch show` asks twice a second |
| OSC in (plan-gaps, C1) | Any show tool can send it | Nothing comes back, so buttons can't light; no password. Still worth it for other tools |
| Companion's Satellite protocol: its buttons inside Seraphim | Companion's whole grid on a screen | Does the opposite: Seraphim as a control surface. Much UI, little of it about the screens |

## Decided

By the owner, 2026-12-23:

1. **Companion runs Seraphim,** not the other way round.
2. **On the same PC or another one,** through the Devices server.
3. **It may do what a Control device may,** and no more: displays marked for the audience,
   and virtual screens; no setups, settings or display changes. No new role.
4. **The module has its own public repository,**
   [companion-module-seraphim](https://github.com/Arty2/companion-module-seraphim) (MIT, as
   Companion's modules are). It isn't in Bitfocus's list for now.
5. **The module is paused** at 0.1.0. What's left in it is in its `PLAN.md`; what's left in
   Seraphim is here.

## As built, in the module

- It joins with the PIN as a remembered device, keeps its session token, and comes back
  with it. It takes the certificate it meets on joining, then checks its fingerprint before
  it sends anything.
- `GET /events` gives it the state, `GET /time` the PC's clock, and `POST /do` takes its
  requests. It works out the timers' faces itself, and agrees with `web/vectors.json`.
- Actions, feedbacks and variables for the panic button, blackout, timers, messages, Preview
  and Live, Clear, the soundboard, the waiting music and the volume.
- Tested on Linux: against `seraphim-remote`'s `demo` example (v0.5.5), in its CI too, and
  loaded in Companion.

What a second reader of the protocol ran into:

- It's listed as "Device", as its `User-Agent` is no browser's (`devices::name_from_agent`).
  It can be renamed under Devices.
- Until the app first publishes the show, the server sends a default `State`, whose
  `version` is 0.
- `remote::state::VERSION` counts on the page and the app being the same Seraphim. A module
  is updated on its own, so that no longer holds for every reader.

## How it fits the code

- **Name:** `serve::Join` gains an optional `name`, passed through `devices::clean_name` as a
  rename is. Without one, the name comes from the browser as now. An older Seraphim ignores
  the field, so the module can send it to any.
- **Protocol:** a page in `docs/` on joining, the events, the requests a device may make and
  their answers, and what each version means: a field may be added within a version; one
  removed, or changed in meaning, makes a new version.
- **Test cases:** `tests/vectors.rs` also writes requests as JSON, each with whether
  `remote::check` allows it, so the module's tests (and the page's) can check against them.

## Phases

| | What | Checked by |
|---|---|---|
| 1 | The module tried with the app on Windows: TLS, starting timers, restarts, sleep, another PC | a person on Windows; the list is in the module's `PLAN.md` |
| 2 | A device says its name when it joins | `tests/server.rs`; the module shows as "Companion" |
| 3 | The protocol written down, with its test cases | `tests/vectors.rs`, the module's CI |
| Later | What's under Still open | — |

## Still open

- Whether the default state should be held back until the app has published one, rather than
  have every reader skip version 0.
- **Finding Seraphim without typing its address.** Companion looks for devices over mDNS;
  Seraphim would announce itself while Devices is on. Weigh with the same question for NDI
  ([virtual-screens.md](virtual-screens.md)).
- **A trusted role,** given on the PC, that may also load setups and name `all` or
  `audience`.
- **Pressing Companion's buttons,** such as when a countdown ends or with a Run of Show
  step. Companion takes OSC and HTTP, so OSC out (plan-gaps, C2) may be enough.
- **Bitfocus's list:** offering the module there, once it has been used at real shows.
