# Device control: switch on the screens Seraphim knows

| Status | Idea |
|---|---|
| Size | Medium to Large: a power button in place, then one way of reaching each kind of device (DDC/CI, PJLink, serial) |
| Depends on | nothing; the placeholder it starts from is built (v0.4.15) |
| Related | [projector-power.md](projector-power.md) (its PJLink part: Authentication tab, decided places, the `seraphim-cli projector` diagnostic), [remote-control.md](remote-control.md) (the same button from a phone), the canvas's disconnected outlines (`canvas::disconnected_header`) |
| Mockups | none yet: `design/mockups/device-control.html` |
| Breaks a rule | PJLink talks to projectors over the local network (TCP 4352): a new outgoing connection, local only, not HTTP. To be decided on purpose. |

## Why

A projector or a TV is often off, so Windows doesn't see it: on the canvas it's a
disconnected outline of the current profile. To get it on the wall, someone walks to it
or finds its remote. Seraphim knows which device it is and where it belongs; it could
switch it on, and the screen then connects and takes its place in the profile.

## Where it goes

A disconnected display's header has, where a connected tile has its number, an empty
square: its border only, no number (v0.4.17; dashed before). That square becomes the device's **power button** when
Seraphim can reach it: on a disconnected projector, a click switches it on; the square
shows it warming up, then the display connects and gets its number. A connected device
Seraphim can reach gets the same power control in the Inspector (and, off, its tile goes
back to the dashed outline).

## Ways to reach a device (to weigh)

- **DDC/CI power mode** (VCP 0xD6): displays that are connected but asleep or in standby.
  Seraphim already reads and writes DDC/CI. Doesn't reach one Windows can't see.
- **PJLink** (class 1, TCP 4352, optional password): most business and install
  projectors; on, off, input, lamp hours, errors. Needs the projector's address,
  stored with the profile's display.
- **Serial / RS-232 or network serial**: older and pro projectors, TVs with a service
  port. Per-model commands: a list to keep, or the user pastes them.
- **HDMI-CEC**: rarely reachable from a PC's graphics output; likely not.
- **Smart plugs**: off the list (cloud services, accounts).

## Still open

- Which first: PJLink alone covers most venues' projectors.
- Where the address lives: the profile's display (per venue) or Settings (per device).
- Off as well as on, and a confirm for off on an audience screen (it's the panic
  button's job to blank, not to switch off).
- The CLI: `seraphim-cli power <monitor> on|off`, by number or, for a disconnected one,
  by its id.
