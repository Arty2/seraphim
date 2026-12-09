# Audio controls

Designed on branch `design/audio`; implemented after M2 (see `PLAN.md` → Status).
Differences from the sketch below:

- External changes come from `RegisterControlChangeNotify` and `IMMNotificationClient`
  callbacks. Whether anything plays is polled every 200 ms instead of
  `IAudioSessionEvents`, and only while the equalizer could be on screen.
- While Seraphim's window has focus, the keyboard's Volume Up / Down (1 %, Shift 10 %, and
  unmute) and Mute keys control it instead of Windows (a low-level hook, `volume_keys.rs`).
- Bluetooth outputs are recognised by their endpoint names ("Bluetooth", "Hands-Free",
  "A2DP"); Windows has no form factor for them.

## UI

- **Where:** bottom-right corner of the Graphical canvas, opposite the Pixels / Physical button.
  In the Tabular view the same controls get their own **Audio** bar above the profile bar,
  aligned to the right. The table also gains a last column, **Sound**, showing the
  accent-coloured activity equalizer (same as the canvas badge: animated while playing, flat
  dots when silent; `volume--mute` when muted) in the row of the monitor that is the output, a grey `volume--mute` for other monitors that have speakers but are not the output, and nothing for
  monitors without audio.
  Not shown in widget mode.
- **Controls, left to right:**
  1. **Volume slider** (~90 px).
  2. **Volume dropdown** — e.g. `65 %`; opens upwards with 100 % … 0 % in 10 % steps.
  3. **Output dropdown** — the master (default) audio output. Grouped into *Monitors*
     (monitors with HDMI / DisplayPort audio, listed by number and name) and *Other Devices*
     (speakers, headsets, Bluetooth…), each with a Carbon icon and a grey subtitle
     (`screen`, `audio-console`, `headphones`, `bluetooth`). Opens upwards, right-aligned.
  4. **Mute toggle** — Carbon `volume--up`; `volume--mute` with the active outline when muted.
     Muting greys out the slider and volume dropdown.
- **Keyboard:** with the slider or volume dropdown focused, ← → or ↑ ↓ change the volume
  (1 % per press, 10 % with Shift).
- **Output link on the canvas:**
  - If the output is a **monitor**, a smooth accent-coloured S-curve starts from a closed arrowhead on the
    bottom edge of that monitor's tile (pointing into it), just in from its bottom-right corner, drops down, runs
    across, and drops into the top of the mute button. It is drawn behind the tiles; the arrowhead
    sits on top.
  - The link is drawn in neutral grey (like other inactive UI), with a plain mute button.
    When the output monitor is **selected** on the canvas, it switches to the accent colour:
    the curve becomes thicker with a soft glow, the arrowhead gets a halo, and the mute button takes
    the accent outline (compare `01-graphical-interactive`, Display 1 selected, with
    `06f-cursor-locator`, Display 3 selected). The external-device badge stays grey.
  - While **muted**, the curve or line is drawn dashed instead of solid.
  - If the output is **another device**, a round badge (1.5 px border), the same 34 px size as the square buttons, sits just above the
    mute button, joined to it by a short vertical line, showing that sound goes elsewhere.
- Mockups (`../mockups/seraphim.html`; the rendered PNGs were removed, as they no longer match the app — see the CI screenshots):
  - `13a-audio-muted` (`?v=j&mute=1`)
  - `13b-audio-volume-menu` (`?v=j&vol=open`)
  - `13c-audio-output-menu` (`?v=j&out=open`)
  - `13d-audio-external-device` (`?v=j&outdev=hs`)
  - `13e-audio-tabular` (`?v=u`)
  - `13f-audio-external-muted` (`?v=j&outdev=hs&mute=1`)
  - `13g-audio-external-idle` (`?v=j&outdev=hs&idle=1`)
  - Every other Graphical screen shows the default: output = Display 1, curve visible.

- **Activity equalizer:** the external-output badge shows four small bars instead of a
  speaker icon. While anything is playing on that device the bars, centred in the circle, grow and shrink from their middle with a randomised,
  decorative animation; when nothing is playing they sit flat as four dots. The bars do not
  reflect actual levels.

## Behaviour

- Controls the **default playback device** (the one Windows' own volume flyout controls).
- Changes apply live (like DDC/CI brightness) — not staged, no countdown.
- Mute and volume follow external changes (keyboard media keys, Windows flyout) so the
  controls never show stale values.
- Not stored in profiles and not in `seraphim.conf`; Windows remains the source of truth.

## Implementation sketch

| Need | API |
|---|---|
| Default output device | `IMMDeviceEnumerator::GetDefaultAudioEndpoint(eRender, eMultimedia)` |
| Read / set volume | `IAudioEndpointVolume::GetMasterVolumeLevelScalar` / `SetMasterVolumeLevelScalar` |
| Read / set mute | `IAudioEndpointVolume::GetMute` / `SetMute` |
| Follow external changes | `IAudioEndpointVolume::RegisterControlChangeNotify` (callback → UI event) |
| List outputs | `IMMDeviceEnumerator::EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)` + `PKEY_Device_FriendlyName` |
| Match an output to a monitor | endpoint's container ID / `PKEY_Device_ContainerId` vs the monitor's device container (display audio endpoints share it) |
| Set master output | `IPolicyConfig::SetDefaultEndpoint` (undocumented COM interface used by Windows' own sound settings; isolated like the scale API) |
| Is anything playing? (on/off only) | `IAudioSessionManager2::GetSessionEnumerator` on the output; any session in `AudioSessionStateActive` → animate. Watch with `IAudioSessionNotification` / `IAudioSessionEvents::OnStateChanged`. No level metering. |
| Default device changed | `IMMDeviceEnumerator::RegisterEndpointNotificationCallback` → re-bind |

All via the `windows` crate (`Win32_Media_Audio`, `Win32_Media_Audio_Endpoints`), in a new
`seraphim-win::audio` module on its own COM (MTA) worker thread.

## Possible follow-ups

- Scroll-wheel over the volume button to step ±5 %.
- Include the default output device in profiles (e.g. "Gaming" switches to the monitor's
  speakers).
