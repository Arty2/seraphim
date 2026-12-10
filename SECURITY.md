# Security

## Reporting a problem

Please don't open a public issue for a security problem. Report it privately through
GitHub instead: the repository's **Security** tab → **Report a vulnerability**. Say what
you found, which version (Settings → About), and how to reproduce it. You'll get an answer
within a week, and credit in the release that fixes it unless you'd rather not.

## What counts

Seraphim runs on your own computer with your own rights, and is careful about what it
touches. A security problem is anything that breaks one of these:

- **Network.** The only outgoing request is the update check, to `api.github.com`
  (it can be turned off in Settings → Window & Tray). Nothing else should reach the
  network. The remote control, once built, will listen on the local network only while
  switched on, and only to devices that joined with its PIN.
- **Control.** `seraphim-cli` talks to the running Seraphim through a named pipe that
  refuses other computers and that only the same Windows user (and administrators) can
  write to.
- **Other programs.** Seraphim starts `mpv.exe` and `yt-dlp.exe` for video when it finds
  them beside itself or on PATH.
- **Displays.** Release builds never change display settings: applying is compiled in
  only for test builds named `…-apply`.
- **Privacy.** Settings → Debug's report and the logs leave out names, serial numbers,
  device ids and paths under your user folder.
- **Files.** Seraphim reads pictures, videos, sounds, playlists and SVG patterns you give
  it, and its own settings and profiles. A file that makes it crash, run code or write
  outside its own folders is a security problem.
- **Downloads.** Every release lists the SHA-256 of its files, and builds carry a signed
  provenance attestation (`gh attestation verify <file>.zip --repo Arty2/seraphim`).

## Supported versions

Only the latest release gets fixes.
