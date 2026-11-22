# Changelog

## v0.1.0 · unreleased

### Added
- Audio controls: volume slider and menu, sound output menu (monitor speakers and other devices), mute; follows changes made elsewhere in Windows
- On the canvas, a link from the sound output's monitor to the mute button, or a badge with an activity equalizer when sound plays elsewhere
- Tabular view: Name, Mirror and Sound columns, icon headers for brightness and contrast, copy-all button, Audio bar; Interactive and frame rate are hidden there
- Mirrored displays: the mirroring monitor's header floats above its source with a cable between the badges; "Mirrored on N" under the source
- Live previews of every monitor (Windows.Graphics.Capture), at the toolbar's frame rate; HDR screens are tone-mapped
- Previews slow to 1 fps or pause in the background, and pause when minimized or in the tray (Settings → Preview)
- Seraphim's own window shows in previews as an outline with ꙮ, since capture leaves it out
- Tabular view thumbnails update at 1 fps
- Every connected monitor, read from Windows: layout, mode, scale, orientation, HDR, port, graphics card and EDID
- Graphical canvas drawn to scale in pixels or physical size; Tabular view
- Inspector with Settings and Specs tabs: identity, panel, colour capability, link and raw EDID, with Copy
- Identify shows each monitor's number on its screen
- Spec search link opens a DuckDuckGo search in the browser
- Updates by itself when monitors are plugged in, unplugged or changed
- Settings window: preview, canvas, safety, window and tray, profiles, shortcuts, About, and Debug with a copyable report
- Start with Windows
- App window with custom title bar, toolbar and bottom bar; tray icon; logs in %LOCALAPPDATA%\Seraphim\logs

### Known issues
- Editing, profiles and DDC/CI aren't built yet; their controls are shown disabled
- Interactive mode isn't built yet
- Widget mode isn't built yet: the widget button hides the window to the tray
