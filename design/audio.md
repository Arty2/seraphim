# Audio controls (future improvement)

Branch: `design/audio`. Not part of v1 (milestones M0–M8 in `PLAN.md`); to be scheduled
once the core app works.

## UI

- **Where:** bottom-right corner of the Graphical canvas, mirroring the Pixels / Physical button
  in the bottom-left. Not shown in Tabular view or widget mode.
- **Mute toggle:** icon-only button, 34 × 34. Carbon `volume--up` when sound is on,
  `volume--mute` with the active (accent outline) style when muted.
- **Volume dropdown:** shows the current level, e.g. `65 %`. Opens upwards with 100 % … 0 %
  in 10 % steps; the current value is ticked and listed even if it isn't a multiple of 10.
  Greyed out (but still showing the level) while muted.
- Mockups: `png/13a-audio-muted.png` (`?v=j&mute=1`) and `png/13b-audio-volume-menu.png`
  (`?v=j&vol=open`); every other Graphical screen shows the unmuted default.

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
| Default device changed | `IMMDeviceEnumerator::RegisterEndpointNotificationCallback` → re-bind |

All via the `windows` crate (`Win32_Media_Audio`, `Win32_Media_Audio_Endpoints`), in a new
`seraphim-win::audio` module on its own COM (MTA) worker thread.

## Possible follow-ups

- Per-monitor audio: monitors with speakers (HDMI / DisplayPort audio) could show a small
  speaker icon in their header and a "Make Default Output" action.
- Scroll-wheel over the volume button to step ±5 %.
- Include the default output device in profiles (e.g. "Gaming" switches to the monitor's
  speakers).
