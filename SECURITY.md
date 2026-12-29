# Security

## Reporting a problem

Please don't open a public issue for a security problem. Report it privately through
GitHub instead: the repository's **Security** tab → **Report a vulnerability**. Say what
you found, which version (Settings → About), and how to reproduce it. You'll get an answer
within a week, and credit in the release that fixes it unless you'd rather not.

## What counts

Seraphim runs on your own computer with your own rights, and is careful about what it
touches. A security problem is anything that breaks one of these:

- **Network.** On its own, Seraphim only asks `api.github.com` for updates (it can be turned
  off in Settings → Window & Tray). When you ask for it, it also: downloads an update from
  this repository's releases, talks to a projector you connected (PJLink, addresses on the
  local network only; PJLink itself isn't encrypted), and has mpv or yt-dlp play or download
  a link you gave it. Nothing else should reach the network.
- **Devices.** The remote listens only while it's switched on, answers only addresses on the
  local network, over HTTPS with a certificate of its own (which is why browsers warn), and
  only serves devices that joined with its PIN. A device watches until you let it control,
  and then reaches only the screens open to devices. One you let share sends its camera or its
  screen, once its user agrees in its browser; mpv decodes it. It isn't recorded, and shows on a
  display only once you pick it.
- **Control.** `seraphim-cli` talks to the running Seraphim through a named pipe that
  refuses other computers and that only the same Windows user (and administrators) can
  write to.
- **Other programs.** Seraphim starts `mpv.exe` and `yt-dlp.exe` for video when it finds
  them beside itself or on PATH, never from the current folder, and starts them in their own
  folder. yt-dlp still reads its own and your user settings files.
- **Displays.** Display settings change only when you ask for it, never on their own.
- **Privacy.** Settings → Debug's report and the logs leave out names, serial numbers,
  device ids and paths under your user folder.
- **Files.** Seraphim reads pictures, videos, sounds, playlists and SVG patterns you give
  it, and its own settings and profiles. A file that makes it crash, run code or write
  outside its own folders is a security problem.
- **Downloads.** Every release lists the SHA-256 of its files, and builds carry a signed
  provenance attestation (`gh attestation verify <file>.zip --repo Arty2/seraphim`). The
  updater installs only a zip whose hash and attestation check, and whose attestation names
  it as the version the release says.

## Supported versions

Only the latest release gets fixes.
