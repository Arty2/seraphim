# The Devices protocol

What Seraphim's Devices server says and takes, for a program that joins as a device
([Companion's module](proposals/companion.md) is one). Seraphim's own page
(`crates/seraphim-remote/web/`) uses the same. The code is
`crates/seraphim-remote/src/serve.rs`; the types are in `seraphim-core`,
`remote/state.rs` and `control.rs`, and their doc comments say what each field is.

## Connecting

HTTPS (TLS 1.2) on port 7420, or the one set in Seraphim. The certificate is Seraphim's own,
so no authority vouches for it: check its SHA-256 fingerprint against the one Devices shows,
or keep the one met on joining and refuse any other. There is one address per network the PC
is on, and Devices has to be on.

One address may have 16 connections open at once. A request's headers and its body may each be
8 KB.

A `POST` needs `Content-Type: application/json`. An `Origin` header, if sent, has to be the
server's own address. Otherwise the answer is 403.

## Joining

`POST /join`

```json
{ "pin": "1234", "name": "Companion" }
```

- `name` (optional, since v0.5.7): what Devices lists it as, at most 40 characters. Without
  one the name comes from the `User-Agent`. Older versions ignore it. It's only for the first
  time: a device that joins again keeps the name it has, which may have been changed on the PC.

| Answer | Means |
|---|---|
| 200 | In. `Set-Cookie: seraphim=<token>` is the device's way in: send it back as `Cookie` with every request, and keep it as you would a password |
| 400 | Not JSON of this shape |
| 403 `{"blocked": true}` | Disconnected on the PC, or at the address of a device that was: the PIN wasn't looked at. Ask `/me` again now and then |
| 403 `{"wait": 0}` | A wrong PIN; `wait`: seconds before the next try is looked at. A 403 without JSON is about the headers, above |
| 429 `{"wait": 20}` | Too soon after wrong ones; the PIN wasn't looked at |
| 503 `{"full": true}` | The list of devices is full |

A device joins as **Watch**: it's told of one screen, and can ask for nothing. Someone at the PC
makes it **Control**.

One whose `User-Agent` starts with `Ophanim/` only mirrors: it stays Watch, and gets a screen of its
own when no display is marked for the audience.

`POST /name` with `{ "name": "Lectern" }` changes what the device is listed as, for one of any role (since
v0.6.7), until someone at the PC names it: that name stays, and the device can't change it any more. `me` in
[Events](#events) says the name and whether it may still be changed, also right after it was changed on the PC.

| Answer | Means |
|---|---|
| 200 | Changed; the next `state` has it, made tidy |
| 400 | Not JSON of this shape, or a name with nothing to show |
| 401 | The token isn't good (any more) |
| 403 `{"named": true}` | The PC named it |

`POST /stand` with `{ "portrait": true }` says that the device stands upright, taller than wide, or with
`false` that it doesn't (since v0.6.7). The virtual screen that only it shows is turned with it, and `state` says so.
While several devices show it, it stays as it is; one that's been gone for a minute doesn't count.
One that was turned on the PC stays that way until the device is turned again. 200, 400 or 401, as above.

`GET /network` tells a device that joined which network the PC has on the address the device came to:
`name` (Windows' name for it, or null), `wifi`, and `speed` in bits a second, or null; `{}` when it's not
known. A browser never tells a page its own network.

`GET /me` answers 200 while the token is good, 403 `{"blocked": true}` while the device is kept
out, else 401. A device disconnected on the PC keeps its token: once it's let in there, `/me` is
200 again, and it's **Watch**. `POST /leave` with `{}` ends the session and forgets the device.

A token stays good, over Seraphim's restarts too, until the device leaves or is forgotten on the PC.
Seraphim keeps 64 devices: with that many, a new one takes the place of the one gone longest, if that's
30 minutes or more.

## Events

`GET /events` is a stream of server-sent events, open for as long as the device stays. The
device counts as connected while it has one open.

| Event | Data |
|---|---|
| `state` | Everything the device may know, whole, on connecting and after each change |
| `ping` | `{}`, after 5 seconds with nothing else. Take three missed ones for a lost connection |
| `gone` | `{"blocked": true}`: disconnected on the PC, and kept out until it's let in there. `false`: forgotten, so the token no longer works |

`state` is `{ "me": …, "show": … }`. `me` has `name` (what Devices lists it as, which the PC may change at any time), `may_rename` (`false` once the PC
did; older versions leave it out, and have no `/name`), `role` (`watch`, `share` or `control`: the PC
may change it at any time, and the device goes over to it), `live` (it shares, and a display has its picture), `layout` (how a page that shares its screen and its camera puts them together: `place`,
`top-left`, `top-right`, `bottom-left`, `bottom-right` or `side`, `swapped`, and `turns`, how many quarters clockwise the camera is turned, also when it's shared by itself: only in what the page sends), `remembered` (always true), `address` (its own, as the PC sees it), `server` (Seraphim's version) and `flash`, a count that goes up at each
Reveal on the PC: the device then shows which one it is, by its screen's letter and its address,
and beeps. `show` is `remote::state::State`:

- `version`: see [Versions](#versions). **0 is a server the app hasn't told of the show yet: wait
  for the next event.**
- `screens`: each has a `key` (a display's number, or `V1` for a virtual screen, which
  people see as A, `V2` as B), which is how
  requests name it. One with `open: false` isn't the audience's: a device is told that it's
  there and nothing else, and can't change it.
- In a screen, `live` is what it shows; `staged` says which sections wait in Preview, and `own`
  what they hold. `blackout` is black whatever `live` says.
- A display says `at`, where its top left corner is on the PC's desktop, `[x, y]` in its pixels:
  with `width` and `height`, the layout. A Watch device isn't told.
- A virtual screen may say `fit` (`cover` or `stretch`; the whole picture, with bars, when it
  isn't there) for a device of another shape and for the desktop in it, and `turned_deg` (90,
  180 or 270) for how it stands, clockwise. At 90 and 270 its picture is upright, taller than
  wide: turn it by as much on a device wider than tall, by 90 less on one held upright. A
  display never says it.
- A clock isn't sent every second: work it out from `clock`, `utc_offset_secs` (local time less UTC, negative west of it) and the PC's time.

`GET /time` gives the PC's clock, `{"ms": 1766527200000}` since 1970, to measure how far off your
own is. `GET /picture/<id>`, `/video/<id>` and `/live/<id>` are the stills, video files and live
desktop that `state` names, for as long as it does. A video answers `Range`, and `If-Range` with its
`ETag`. A live desktop sends pictures all the time: nothing for a few seconds is a lost link.

`GET /thumb/<id>/<fps>`, with the `<id>` of a live desktop, is a small still of it (a JPEG about 320
pixels wide) for a layout of the displays. Ask again as often as `<fps>` says, 1 to 10; the PC
captures it only while devices ask, and stops 3 seconds after the last. Send its `ETag` back as
`If-None-Match`: 304 is a display that stands still, 204 one whose first picture isn't there yet.

## Requests

`POST /do`, for a Control device: `version` 1, `command`, and what the command takes, as
`seraphim-cli` sends them inside the PC.

```json
{ "version": 1, "command": "timer", "target": { "number": 1 }, "timer": { "do": "start", "secs": 900 } }
```

`target` is one screen: `{ "number": 1 }` or `{ "id": "V1" }`. `all`, `audience` and `focused` are
refused. `hold: true`, where a command takes it, leaves the section in Preview or Live as it is;
without it the change goes Live.

`requests` in [`vectors.json`](../crates/seraphim-remote/web/vectors.json) has an example of each,
with why it's `refused`, or `null` when it's allowed. Allowed: `timer`, `blackout`,
`blackout_others`, `live`, `clear`, `pattern`, `mask`, `media`, `media_set`, `sync_screens`,
`preview`, `panic`, `sound`, `music`, `music_shuffle`, `cue`, `volume`, `mute`. Nothing that
changes the displays, their setups or Seraphim's settings.

| Answer | Means |
|---|---|
| 200 | The app answered. Look at `ok`: `false` comes with `error`, a kind (`not_found` or `failed`) and why |
| 400 | Not a request, or another `version` |
| 401 | The token isn't good (any more) |
| 403 | Refused: a Watch device, a request devices may not make, a value out of range, or a screen that isn't open |
| 503 | No answer from the app within 2 seconds, or it's closing. It won't be carried out later |

Refusals that `vectors.json` can't show depend on the show: a screen with `open: false`;
`sync_screens` while any screen isn't open; `panic` while no display is marked for the audience
and any screen isn't open.

The reasons are for a log. They may be worded differently in another version.

## Versions

The state and the requests each have a version, both 1 now. Within one:

- a field, an event, a command or a value may be **added**. Skip what you don't know, and take a
  missing field as its default;
- one that's **removed**, or means something else, makes a new version. A reader that meets a
  state with a higher version than it knows should say it needs updating, not guess.

## Checking a reader

`vectors.json` is written by the app's own code (`crates/seraphim-remote/tests/vectors.rs`):
timers' faces, masks, what a screen shows, what's typed for a timer or a shape, and the requests.
`cargo run -p seraphim-remote --example demo` runs a server with a made-up show, without
Windows.
