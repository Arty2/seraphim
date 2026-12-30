# Status

Current handoff: what works, how it was checked, and what's next. Keep it current; history
lives in Git and `CHANGELOG.md`.

## Now

**v0.6.7: three reviews of the whole app** found faults in saving (settings, shortcuts, setups), in updates cut short,
and in what waits in Next (`take_media_back`, `ScreenEdit::OnScreen`). Fixed, with tests where Linux can run them; the
Preview switch with another picture in Next, and `timer pause` with one waiting, want a try on Windows.

**v0.6.7: a device can name itself, until the PC names it** (`POST /name`, `Devices::rename_itself`, `me.may_rename`; core's and
remote's tests on Linux, clippy for Windows, Ophanim's Monitors panel against the `demo` server on Linux; **not run on Windows**). The
devices' own page has no field for it yet. A device also says how it stands (`POST /stand`,
`Devices::stand`), and the virtual screen only it shows turns with it (`Show::stand`, `core/remote/turns.rs` says for which device; `turn_screens` in `app/remote.rs`, which only
clippy checked). Next: rename Ophanim in Devices on a real PC, and turn one of its monitors. For a minute after
devices are turned on, all with a screen count as there, so none turns a shared one just by being first back.

**v0.6.5, for the pre-release `v0.6.5-beta`: what was v0.6.4 (never released), a new logo, the UI following Windows' text size, and
the Devices window reworked (pin, On / Off, New PIN with a new certificate; sharing devices named on the canvas)** (core and remote
tests on Linux, clippy for Windows; **not run on Windows**). Next: TESTING.md, the lines on Devices.

**v0.6.4, in v0.6.5-beta: a device's camera turns by quarters, from Devices' Shares row** (`Layout::turns`; the
page shows its own as it is)**, the sharing page shows less, and a day's log has a most** (`logcap.rs`; core's and remote's tests on
Linux, clippy for Windows, the page in Chromium and its film in mpv; **not run on Windows or a phone**). Next: TESTING.md, "The camera turned".

**Ophanim is a device that only mirrors** (`Device::mirrors_only`, by its `User-Agent`): Share and Control are off for it, and with no
display for the audience it gets a virtual screen of its own instead of showing as disconnected, which duplicates
the first display marked for it (`Remote::waiting`, not kept over a restart). A device given Share or Control now
drops its screen. Core's tests on Linux, clippy for Windows, Ophanim drawing from the `demo` server on Linux; **the Devices window not
seen, not run on Windows**. Next: join Ophanim to it on a real PC, over TLS.

**v0.6.3, for the pre-release `v0.6.3-beta`: devices that share their camera or their screen, a nickname on the devices' PIN page,
a security audit's two fixes, and three reviews of the whole app** ([device-camera.md](proposals/device-camera.md); core, remote and
CLI tests on Linux, clippy for Windows, the page in Chromium against the demo, and its film in mpv on Linux; **not run on Windows, a phone,
Safari, Firefox or Wi-Fi**). Next: TESTING.md, "Test now: v0.6.3", and "Devices", from "Share a camera" on.
- Each device is Mirror, Share or Control, and its open page goes over to another role at once. A computer's camera
  can be with its shared screen: in a corner, side by side, or large, as chosen on the PC. The nickname isn't asked for by the QR code's link.
- The reviews: message boxes are shown by `shell::tell`, on a thread of their own and topmost, never on the UI thread; Setups' Import and
  Export All use the other file dialogs' worker (`ask_file`), and an export that fails says so; `utc_offset_secs` is negative west of
  UTC (`os::utc_offset`), so Debug on a device has the right date; a setup renamed between Load and Apply has its new name in
  History; a synced video paused in the middle of a nudge no longer plays on at the nudged speed.
- A DLL planted beside the exe could run. Three ways in, each closed (architecture.md, "Libraries come from
  System32"): linked libraries, those dependencies load by name, and `dxcompiler.dll`, which wgpu looked for at every start.
- Debug's report hides the name of the user's folder too, where it isn't the user name.

**v0.6.1, for the pre-release `v0.6.1-beta`: v0.6.0-beta, the devices' page redrawn, Debug on every device, and
the reviews marked "in v0.6.1" below** (checked as v0.6.0 was; **not run on Windows**). Next: as under v0.6.0.

**v0.6.2, for the pre-release `v0.6.2-beta`: videos in sync, subtitles, and the command line's missing parts** ([video-sync.md](proposals/video-sync.md), decided
with the owner; core, remote and CLI tests on Linux, clippy for Windows, and the steering itself (`core/video_sync.rs`) with
real mpv on Linux, measured there; **not run on Windows**). Next: TESTING.md, "Test now: v0.6.2".
- Groups are made anew every frame (`app/video_sync.rs`); a member that differs from its group's clock is what
  someone changed, and goes to the others. So any way to pause or loop one works, without knowing of groups.
- A round of questions lasts one picture, and the furthest ahead of its answers counts: mpv tells the time of the picture it shows.
- Not in it: virtual screens and devices, links, cameras, Windows' player. Devices pause and seek a group through
  one of its displays; they have no button for Play in Sync yet.
- Reviewed five times and audited twice, by reading and by the tests; found and fixed: a video played beside a paused one that
  stopped at once; subtitles picked for Next that reached the live one; a pause of one member undone by the
  next one in the list; a display put back that took the others to its start; a film's long track list, or a title that isn't
  text, that ended mpv's control pipe; Stop's other displays brought back for another video; a missing subtitle file showing the
  film's own track; Sync Settings and a joined pair heard twice; a file on a network folder looked for on the window's thread.
- A device that pauses a display pauses those in sync with it, also ones not open to devices, as with Sync Settings.
- mpv no longer picks subtitles by itself (`--sub-auto=no`, `--sid`).

**v0.6.0, for the pre-release `v0.6.0-beta`: the owner's list and three code reviews** ([plan-v0.6.0.md](plan-v0.6.0.md); core, remote and CLI tests on
Linux, clippy for Windows, `--demo` under Wine, by hand and by `--screenshots`, and the devices' page in Chromium with made-up shows; **not run on Windows**). Next: the
demo script on Windows, then TESTING.md, "Test now: v0.6.1".
- Windows of a disconnected display (`core/leaving.rs`, `win/leaving.rs`, `app/leaving.rs`): a thread notes
  where the windows are every 2 s, since Windows has moved them by the time the loss is heard of. They go to
  the main display after the disconnect delay, and return 2 s after the display does, so Windows can put its
  own back first; one that stands elsewhere than where it was put was moved by hand and stays,
  unless it only moved along with its display (that Windows does so when the main display returns isn't checked).
  In the demo a display disconnects from its menu or by `seraphim-cli demo-display 2 off`.
- Virtual screens have a `Rotation` (old files with `portrait` and `turned_deg` still read), and the server
  keeps each connected device's browser and address in memory only: not saved, logged or sent to devices.
- A device's live picture (`web/live.js`): the last picture stays until the next film has one, or 4 s; a
  capture goes on 3 s unwatched (`LINGER`); a film described anew goes on (`remote/live.rs` in core took the
  encoder's own description for the first picture and the picture's for later ones, so where they differ
  every film ended at its second key picture, 2 s in). That this is what flashed on the owner's device isn't
  proven; the page's Debug counts the starts and says why the last one ended.
- A browser on this PC may show the display it's on, itself within itself: the owner's choice. The capture's own
  limits hold there too; not tried on Windows.
- The number of a display joined to the one on its left is a square with a point towards it, a quarter of its
  side (`widgets::JOINED_POINT`); the square keeps its place, but in the widget, where it moves right to make room.
- Wireless displays: `win/display.rs` asks Windows for the target's base type too, since the path names the output
  the receiver reports, which may be HDMI. Windows says nothing here of the connection's quality. Not tried with a receiver.
- `win/leaving.rs` waits `RETRY_EVERY` while an overdue move can't be made; it looped without a pause.
  Not checked: on Windows 10 with the taskbar at the top or left, whether a maximized window's stored place
  (`rcNormalPosition`, counted from the work area) returns off by the taskbar's size.
- Devices' window (`views/devices.rs`; it and Settings share `dialogs/window.rs`): each device has a tile's
  header, renamed as in the Inspector (`inspector::typed_over`), Mirror (`virtual_screens::shows_menu`, the Inspector's
  Duplicate, with the other virtual screens after it, so two devices can share one) and Control. Each device that mirrors
  gets a virtual screen (`Show::screen_for_device`, by `give_screens`): a free one as it is, unless something the audience
  isn't meant to see is on it or it duplicates a display they don't see, else a new one that duplicates the first audience display; with none there, nothing. As it
  takes Control, is disconnected or gets another, one nobody set up goes. A disconnected device is kept out by its token and
  its address (`Devices::keeps_out`, in the devices' file apart from the others), until the link lets it in or Forget
  removes it. Every device that joins gets in again by itself until then; when 64 are kept, the one gone longest,
  30 minutes at least, makes room (`MAKES_ROOM_AFTER_SECS`).
  Debug on a mirroring device has a QR code of its text, made on the device (`web/qr.js`), so it's there with the link lost too, alone on black in the middle of the screen, at a button. The text is YAML (`web/debug.js`), the same on the screen, in the code and copied; its times are the PC's, or the device's until it's told them. It's on the PIN, disconnected and no-PC screens too, where it asks `/me` every 5 s whether the PC answers. `web/worker.js` keeps the page for when the PC is gone; tried in Chromium on Linux only, which runs it with a trusted certificate and refuses it with a clicked-through one ("works offline" in Debug says which). The PC's network comes from `seraphim-win/src/network.rs` through `GET /network`, when Debug opens. Reveal is the protocol's `flash`: letter, name and address held still for 3 s with a tone that lasts as long, which a browser may refuse until a touch. The canvas names the devices on a virtual screen, and shows one that shares as Sharing (with no screen, on a card under the main display). The Devices window pins, asks twice before turning devices off, and hides the PIN once a device is in; none of this has run on Windows. Tried in the demo only, whose
  two devices are made up (`remote::MadeUp`), with no server behind them until Devices is switched off and on.
  Not decided: a device count in the toolbar and a wireless
  mark ([devices.html](../design/mockups/devices.html)), the joined shape on
  the devices' page.
- A tablet's layout: each display says where it is (`ScreenState::at`), and `/thumb/` has a still of its desktop
  (`remote/src/thumbs.rs`, `web/thumbs.js`, `app/thumbs.rs`: a capture of its own, 320 px, only while devices ask, a
  JPEG only when something changed). Requests, 304s and stopping are tested in Chromium and in `tests/server.rs`;
  the capture isn't run on Windows, nor its CPU measured.
- A mirroring device's buttons (`touch` in `web/app.js`) come only by a touch, a key or a pointer that really moved, for 4 s;
  Debug covers the picture, dimmed, the date and time on a line over
  its button, as large as the text's headings. All but a controlling device is black
  and white (the variables under `body:not([data-view="control"])`), the dashed frame of a lost link too.
  Its QR code is made only once its button, beside Debug's, is pressed, and is off again when Debug closes. Audio says why there's
  no sound, by the page's `AudioContext`, which is there after the first touch; what a video's file has isn't told by every browser.
  Tried in Chromium, not on a phone or TV.
- The toolbar: Settings, then Devices, after the version; with the Show panel docked, at its right side, and the
  rest from the canvas's left edge (`chrome.rs`).
- A joined pair is one choice under Mirror and Duplicate (`SeraphimApp::followable`), and a device gets the pair's whole
  picture: its live desktop is both displays' in one (`Span::desktop_places`, `remote::live::Whole`, `win/live.rs`), a half
  the audience doesn't see, or that's black, left black. When the half a virtual screen follows is the one unmarked, it
  follows the other (`follow_seen_halves`). Not run on Windows.
- Five code reviews and four security audits of Devices (the server, joining, requests, the page's reads, TLS, the updater):
  Settings and Devices, with its PIN, are kept out of screen captures as Seraphim's window is (they showed in the live
  picture and in OBS), as are the widget's menus, from the frame after they open; a request waiting when its device loses Control, or its screen is closed to devices, isn't carried
  out; hidden and direction characters are left out of devices' names; a letter's next screen isn't an earlier device's, nor after the
  show's file was deleted.
- The logo while something is live is its seven eyes as dots (`assets/icon/seraphim-live.svg`), each on its eye.
- The canvas always shows an overlap's two dashed lines; Seam Line is for a plain seam, and for the displays themselves.
- The widget draws see-through frames before Windows takes its frame away (`CLEARED_FRAMES`), not after.
- Devices moved from the Show panel's title bar to the toolbar (`views/devices.rs`); the virtual screens' settings
  are only in the Inspector. The README's pictures were taken of v0.6.1 under Wine, built for
  `x86_64-pc-windows-gnu`, with Selawik (Microsoft's free font of Segoe UI's widths) for Segoe UI.
- The detached Show panel's top edge was two lines, Windows' and ours; ours is gone.
- The detached Show panel that flashed: the cause isn't proven. Its title no longer ticks, and the log
  says when its level among the windows changes. If it still flashes, read that first.

**Seven code reviews and two security audits of the devices' page and its server** (in v0.6.1; tests on Linux and the page
in Chromium; **not run on Windows, a phone, a tablet or a TV**). Read: all of `web/`, `seraphim-remote`, core's `remote`, the
app's `remote.rs`, `live.rs` and `thumbs.rs`, and `seraphim-win`'s TLS handshake. Fixed:
- Older browsers (a TV's): the page used `AbortSignal.timeout` and never joined without it (`within` in `web/thumbs.js`);
  upright, every section showed at once, for `@media not (…)`.
- Control: what's typed or started for one screen could reach another when that one closed or was changed meanwhile; a typed
  shape went when anything else changed; a sound button drawn anew under a finger opened its menu; Debug couldn't be copied
  with the link lost; the seek bar took Live's length for a waiting video; marks of what's live stayed with no screen left.
- Both: requests had no time limit, so a link gone without a word held them for minutes; a device put out stayed awake.
- Control: quick taps on − and + of the media's size add up; a keyboard's place stays when buttons are drawn anew.
- Security: other sites can't load the page's files (`Cross-Origin-Resource-Policy`); a device that's out, or one outside the
  local network, could fill the log by asking again and again (`Shared::says`: once a minute).

**Five code reviews and a security audit of the whole app** (in v0.6.1; core, remote and CLI tests on Linux,
the app's and `seraphim-win`'s under Wine, clippy for Windows; **not run on Windows**). Read: most of `seraphim-win`, the app's
core, the views and dialogs, the CLI, the server and its page, and core but for `settings`, `patterns`, `composer`, `layout`,
`voices`, `crash`, `ddc` and `ddc_guard`. Not read this time either: app `demo`, `widget`, `devices`, `soundboard`; win `pattern`, `display`,
`apply`; cli `table`. Identify's places and the long menus have tests; the other fixes have none.
- Sound: a mute still fading when the output changes, or Seraphim ends, is finished there (`settle_sound`), and the next
  output keeps its level. A sound resumed after Pause isn't taken for ended (`sound.rs`). A reset sets the volume of what plays too.
- Displays: Identify's labels stay on their own screen (`overlay::place`). Blackouts put up by Stop follow a display that gets
  another number, so Play lifts them. A drag on the canvas doesn't take the place an earlier, broken-off one left.
- Requests: a device can't switch Preview off while something waits on a disconnected display it may not see.
- Views: menus longer than the window scroll (`widgets::menu_scroll`); the detached Show panel opens only where its header is
  on a connected display; the message field follows a message set elsewhere; Esc in a setup's name gives up the rename.
- Security: Explorer is started by its full path (`shell::reveal`): by its bare name, one in the current folder could have run
  in its place. An Arabic letter mark in a link is shown as `�`, as the other direction characters are. `cargo deny` wasn't run here; CI does.
- Next: TESTING.md, "The whole app's reviews".

**v0.5.12, for the pre-release `v0.5.12-beta`**: the sections below marked "in v0.5.12". Next: the demo
script on Windows, then TESTING.md, "The six reviews' fixes".

**v0.5.10, for the pre-release `v0.5.10-beta`: recovery, from the Rust review** (core and remote
tests on Linux, clippy for Windows; the pipe and job tests run in CI on Windows; **not run on
Windows by a person**). Next: TESTING.md, "v0.5.10, recovery".
- The pointer comes back when Seraphim crashes with Find My Mouse's big arrow up
  (`pattern::show_cursor_after_crash`, from the panic hook, the crash filter and a thread that
  waits for the filter), and isn't hidden for an arrow dismissed already.
- Previews and the joined displays' overlap make their graphics device again after a driver
  reset (`Gpu::lost`, looked at once a second while they run; waits from `core/backoff.rs`).
  Videos in Windows' own player aren't covered.
- The control pipe lets go of a client that doesn't read its reply (`REPLY_WAIT`).
- mpv is in a job object that ends with Seraphim (`win/job.rs`). Whether it stayed before was
  never seen; the job does no harm if it didn't.
- Smaller: pipe clients open with identification only; a poisoned lock is taken all the same
  (`core/locks.rs`); the remote's stop can't be missed; the updater's files are on the disk
  before its journal says so; the canvas's px / cm button is square.

**Two security audits** (in v0.5.12; one of what comes from outside: the remote, the updater, PJLink,
pipes, links; one of what's local: FFI, files, child processes, logs, CI, dependencies. Core,
remote and CLI tests on Linux, clippy for Windows; **not run on Windows**). Fixed:
- The updater ties the attestation to the version: its subject must be named as the release's
  zip (`names_the_file` in `core/update/attest.rs`), so an old attested zip can't pass as new.
- yt-dlp read a `yt-dlp.conf` from the current folder and from the download folder, and one can
  run commands (seen with yt-dlp 2026.12.12 on Linux, as is that the new arguments stop it). mpv
  and yt-dlp start in their own folder (`in_own_folder` in `win/video.rs`), and the download
  folder is in the file name's template (`core/video.rs`, `download_args`), not in `-P`.
- CI's actions are pinned to commits; `scripts/gates.sh` checks.
- The log no longer holds a setup's name, an undone change's description, the path of a file or
  folder that couldn't be opened, or a monitor's device path (this one only at debug level).
- A video frame's size is checked without wrapping round (`bgrx_to_rgba`).
- SECURITY.md says what Seraphim does today. `cargo deny` found nothing.
- Known and kept: the PIN has four digits, so it rests on its waits and on new devices only
  watching; PJLink isn't encrypted.
- Next: TESTING.md, "Links after the security audit"; the next update from a release.

**Six code reviews: the CLI, the app's displays, keys and setups, the devices' page** (in v0.5.12; core,
remote and CLI tests on Linux, clippy for Windows; the test script's CLI-only checks in PowerShell 7 on
Linux. **Not run on Windows**: the script's demo and real checks, and every fix in the app and
`seraphim-win`).
- The CLI's fixes have tests in `cli/tests/cli.rs`; one checks that `seraphim-demo-test.ps1` calls every
  command, and that each literal call parses unless it expects exit code 2.
- Displays: a reading that fails keeps the last good one and is tried again (`watcher.rs`, 5 times, a
  second apart); before, blackouts, staged changes and joins went. Output windows whose display didn't
  change stay open (`relayer_screens`, `PatternWindow::put_back`); before, each display change started
  every video over.
- Keys: a key held down counts once, but for Undo, Redo and the arrows (`app/keys.rs`, `press_once`).
  Ctrl+Enter held after Apply reverted it in the Keep dialog.
- Setups: taking out the displays that aren't connected keeps a connected one that duplicated one of them; HDR the
  display no longer offers isn't a difference. Both have tests.
- Maximizing another app's window from its preview no longer leaves it always on top
  (`winlist::leave_topmost`, as sending a window to a display already did).
- Noise's hiss starts again on the current sound output after its device goes; an `update` whose caller
  was told there was no answer no longer installs later.
- The remote's server and page had nothing to fix.
- Next: `scripts\seraphim-demo-test.ps1` on Windows, then TESTING.md, "The six reviews' fixes".

**Two more security audits and a code review** (in v0.5.12; core, remote and CLI tests on Linux,
clippy for Windows; **not run on Windows**, and none of the four fixes has a test that ran: they're
in window and display code, and the ruler's test only runs in Windows CI).
- The audits (the scripts, CI and the release job, the updater's install and unzip, the devices'
  page; then `apply`, `pattern`, `tls`, `credentials`, `snap`, the settings files, media decoding
  and the control pipe) found nothing to fix.
- The review read the views, core `layout` and `settings`, win `display`, `apply`, `pattern`. Fixed:
  a layer that opens moving stood still until the next change (`time_next_frame` in `pattern.rs`);
  a video paused over 30 s left the previews after the next change of its screen (`sync_capture`);
  Undo of an Apply left HDR and scale when Windows refused the modes (`apply::restore`); a straight
  ruler line's typed length was cut to a display's biggest side (`views/measure.rs`).
- Known and kept: the updater's Install doesn't say so when putting the old copy back fails too.
- Next: TESTING.md, "The code review's fixes".

**Virtual screens: resolution, fit and turn** (in v0.5.12; core and remote tests on Linux, the page in
Chromium at every fit and turn, clippy for Windows; **not run on Windows: neither the settings' look nor
the encoder at 1080p**). Next: TESTING.md, "Virtual screen's picture".
- `VirtualScreen::resolution`, `fit`, `turned_deg`; the page's part is `dressStage` in `web/video.js`.
- A 720p and a 1080p device on one display are two films, each captured and encoded.
- Only for virtual screens: a device put on a display itself gets 720p, whole and upright.

**Streaming to devices, three reviews** (in v0.5.12; remote tests on Linux, the page in Chromium with the
demo behind a proxy that goes silent, clippy for Windows; **not run on Windows, through Schannel
or on a phone, tablet or TV**).
- A link lost without a word is noticed and asked for again: the live desktop (`QUIET_MS` in
  `web/live.js`), and a video that waits for bytes (`STUCK_MS` in `web/video.js`; seen for one lost before
  its first byte, not for one lost while it plays).
- A late device skips to the newest picture that stands on its own (`LATE` in `remote/src/live.rs`).
- A hidden page lets go of the live desktop, so the PC stops encoding it.
- Safari's whole-file way no longer takes an error's text for the video, and stops reading when
  another is shown: not tried in Safari.
- Videos have an `ETag` and answer `If-Range`: one replaced under its name isn't mixed with the old.
- Pictures for the encoder are resized by `fast_image_resize` and turned to NV12 by `yuv`
  (`Nv12` in `core/remote/live.rs`): about 3 ms instead of 6 for 1080p to 720p, on Linux.
- Next: TESTING.md, the live desktop and a video on a real phone, with its Wi-Fi off and on again.

**The app and the devices' page, three more reviews** (in v0.5.12; the page in Chromium against the old
one, core, remote and CLI tests on Linux, clippy for Windows; **the app's part has no test and wasn't run
on Windows**).
- Sounds go on in the tray and minimized: playlists, loops, the waiting music's ducking
  (`sound_events`, `sound_lengths_step`, `music_step` are in `logic`, not `ui`).
- A virtual screen that follows a duplicate gets its live desktop; one that follows a display
  that's away no longer asks for a video that isn't served.
- Media whose file isn't there is refused (`can_show`); before, the screen's last media went Live.
- Play lifts only the black Stop made, also after the panic button or Blackout Others.
- Apply from its question starts Undo at the newest History entry, as plain Apply does.
- The page: a screen's button isn't replaced under a finger, one event stream however often it starts.
- Next: a playlist started from a phone with Seraphim in the tray; `seraphim-cli media 1 2` with that file moved away.

**v0.5.11, for the pre-release `v0.5.11-beta`: `--demo` shows a hall, and apps' maximize fills
a joined pair** (core and CLI tests on Linux,
clippy for Windows, `--demo --screenshots` of a debug build under Wine; **not run on
Windows**: the maximize watcher has only been compiled). Next: TESTING.md, "Maximize across".
- The demo: two EB-PU1008B projectors (100" each, the audience's) at 2016 × 1200 joined with
  192 px of overlap (one picture 3840 × 1200); under their middle CONTROL (21") and
  CONFIDENCE (32", with the timer), full HD panels run at 1600 × 900 so the canvas draws them
  smaller than the projectors. BACKSTAGE duplicates CONFIDENCE but isn't connected (the setup
  "Hall" has it); FOYER is a virtual screen (A) that follows the projectors, TABLET one (B)
  that follows CONFIDENCE with no device on it; REMOTE is a device in control. The copies are
  only drawn: a real virtual screen's tile shows no desktop, and a display that copies the pair
  is a proposal, [virtual-duplicate.md](proposals/virtual-duplicate.md).
- Each kind has its look on the canvas: a display, a number in a square; a virtual screen, a
  letter with the bottom right corner cut (`widgets::letter_badge`; docks have no mark now);
  one that's off, disconnected or a virtual screen no device shows, the icon, dashed and
  see-through; a duplicate, a card by its source's labels with no line, disconnected ones of
  the setup too; the devices that control the show, a card under the main display.
- The sound's link leaves the button and meets the tile upright, with smooth corners
  (`audio::link`), with an open arrowhead. Volumes are one field (`widgets::volume_field`),
  with no presets. The ꙮ is all in the Live color while something is live,
  on a virtual screen too.
- Its media are a close-up and a video of the same film (`demo::load_media`), the video drawn on the canvas as the
  demo opens no output windows (`demo::film_texture`).
- Its video player plays 12 pictures of Big Buck Bunny (`assets/demo/`), and is full screen
  when maximized or double-clicked. Scenes 28 to 32 show the rest.
- One projector starts in standby, linked over PJLink, with Power On on its tile. The canvas
  now shows that for any connected display that's off (`widget::power_on`), and fades the
  joined partner's picture over the overlap (`canvas::seam_fade`, `Join::fade`, on by default).
  Fade is only drawn on the canvas and in the widget, never on the screens. A tile that's off
  has no fill, joined or not; so has a disconnected one's in the widget, see-through too.
- Virtual screens have a letter, on the devices' page too. `seraphim-cli` takes it (`timer A 5`); ids in files, `state` and the protocol stay `V1`.
- The canvas's seam is one dashed line, the border's color and width. The one on the screens
  themselves (Seam Line) is still white and black.
- `win/maximize.rs` resizes a window Windows maximized on one half and leaves it maximized.
  To see on Windows: whether its frame shows on the display beside the pair, and how apps
  that draw their own title bar take it, and whether windows go across again after a taskbar
  change or a projector's drop-out (`MaximizeAcross::stop` hands them to the next watcher).
- Three code reviews found eleven bugs; ten are fixed. Left: a display whose DDC/CI power mode
  says off while it's on loses its preview on the canvas (`SeraphimApp::is_off`), as the
  canvas shows nothing on one that's off. The last answer may also be a few seconds old.
- Found on the way: a joined tile squeezed to nothing crashed the canvas, and
  captions of overlapping tiles fell on each other.
- To see on Windows too: Win+Shift+arrow on a window that's across the pair. It goes across
  again when it lands on the other half than the one it was maximized on, else it stays there.

**The demo video** can be made again from [`scripts/demo-video/`](../scripts/demo-video/README.md):
a narrated 1080p film of `--demo` under Wine, with its SRT. Made with a build of v0.5.9 on
Linux: it needs that version's displays; `record.py`'s places don't fit the demo as it is now.

**Captions on the canvas no longer overlap each other** (core tests on Linux, clippy for
Windows; **not run on Windows or in `--demo`**). `core::layout::label_slots` kept a display's
labels clear of other displays, not of their labels: in the demo, in pixels, display 4's specs
were drawn over display 2's. Now they go inside display 4. Next: `--demo`, the canvas in
pixels, in a window about 1300 × 720 points. Left: a duplicate's floating box isn't counted.

**CI does the same work once** (`scripts/ci-plan.sh`, its rules in `ci-plan.test.sh`). The beta
and merge paths have run on GitHub (2026-12-24, v0.5.10-beta and the merge of PR #59): both
took an earlier pass and skipped Check. A beta takes
the pull request's pass, or waits for it, and is refused from a branch behind main; marking
ready builds only a commit without a build; main is checked only when a merge or push made
files that haven't passed.

**v0.5.8, for the pre-release `v0.5.8-beta`: the widget's badges, borders, Power On and frame**
(core tests on Linux, clippy for Windows; **not run on Windows or in `--demo`**). Next:
TESTING.md, "Widget mode", the shadow first: earlier fixes for it were never confirmed on
Windows.
- Badge rows go where `layout::label_slots` finds room, as the canvas's headers; the widget is
  taller by a row when one goes below (`layout::header_goes_below`).
- Borders are inside each tile, so touching ones sit side by side.
- Power On in a tile (`PowerButton::waking`): a disconnected projector, a connected one that
  says it's off (`Projectors::watch` takes several, all the widget's), or a display asleep
  over DDC/CI (`ddc::is_asleep`). No standby there: its question has no room in the widget.
- The shadow: rounded corners bring one of their own, and winit wrote the frame's styles back
  on each change of level. Hidden, the corners are square and the main window's subclass keeps
  the styles off (`snap::set_frame_hidden`). See-through drawing itself is unchanged.

**v0.5.7, for the pre-release `v0.5.7-beta`: the Table's Inspector, small layout and Add Planned Display row** (core
and CLI tests on Linux, clippy for Windows; **not run on Windows or in `--demo`**; mockup
`design/mockups/table-inspector.html`). Next: TESTING.md, the Table lines.
- The Table opens the Inspector, open or closed apart from Layout's (`ui.table_inspector`;
  use `UiState::inspector_open`, not `ui.inspector`, for the one in view).
- Over its bottom corners: the small layout (`layout_corner`, sharing `widgets::mini_layout`
  with Manage Setups; it doesn't drag, on purpose: a point is about 70 px) and the
  Inspector's toggle.
- Its last row adds a planned display to the current setup (`add_planned`, queued; Manage
  Setups' button is gone).
- The panic button is in the Table's Audio bar, always shown; Stop is above the waiting music.
- Standby / Power On (`views/power.rs`, mockup `power-label.html`; **not seen running**): a label
  and icon in the Inspector's header (no eye or Show square there), over PJLink or DDC/CI
  (`ddc::power_toggle`), and in the middle of an off projector's outline. The number square of
  every disconnected display takes it out of the setup. Next: `--demo`, scenes 26 to 29.
- Companion, phases 2 and 3 ([companion.md](proposals/companion.md)): `/join` takes a `name`;
  the protocol is in [devices-protocol.md](devices-protocol.md), its example requests in
  `web/vectors.json`. Next: phase 1, the module with the app on Windows; it doesn't send
  `name` yet.

**v0.5.7: fixes from three code reviews of v0.5.5 to v0.5.7** (core tests on Linux, clippy for
Windows; **not run on Windows, in `--demo` or with a projector**). Next: TESTING.md, "after
the code reviews".
- `core/projector.rs`: following a switch outlasts silence once the projector has answered, and
  odd answers once it took the order; a mute is tried until it's done or taken back. Left: a
  projector switched off and on during a blackout, after it was muted, isn't muted again.
- `Profile::rekey` swaps two keys instead of making a duplicate; `settle_match` carries out a
  queued match when its projector is connected.
- `apply_staged` says whether the layout is as staged; On with Setup waits for it.
- Planned displays that no setup got are forgotten on exit, their projector password too
  (`drop_unsaved_planned`).
- A DDC/CI write that finds the monitor gone midway is tried again (`Written::NotThere`).

**v0.5.7: three DDC/CI fixes found by comparing with PowerToys' Power Display**
(core tests on Linux, clippy for Windows; **not run on Windows**). Next: TESTING.md,
"DDC/CI", the two reconnect and layout checks, and the `--ignored` test in `win/ddc.rs`.
- A loaded setup's brightness and contrast wait up to a minute for a display that hasn't
  answered (`core/ddc.rs`, `Waiting`); before, they were dropped without a word.
- A display is opened only while its device path is at its place (`ddc_guard::same_place`,
  `win/ddc.rs`, `paths_at`); a write that doesn't find it is tried again for a few seconds.
  If Windows' two lists name a display differently, it reads "Not available": the
  `--ignored` test checks that.
- Capabilities strings are read in any case, and with spaces after the names.
- Left for later: [monitor-controls.md](proposals/monitor-controls.md), part E.

**v0.5.5, for the pre-release `v0.5.5-beta`: projectors over PJLink in the app** (core, CLI
and app checks on Linux, clippy for Windows, and `--demo --screenshots` of a debug build under
Wine; **not run on Windows, and the app hasn't talked to a real projector**). Next:
TESTING.md, "PJLink in the app".
- The CLI tool on the owner's EB-PU1008B (2026-12-23): works; what it said is in
  [projector-power.md](proposals/projector-power.md), "What the real projector does".
- `core/projector.rs`: a thread per address; ERR3, dropped connections and silence are normal
  while it switches (180 s limit). Tests replay the real projector's timings, shortened.
- `win/credentials.rs`: Credential Manager. Its test is `--ignored` and hasn't run.
- `app/projectors.rs`, `views/projector.rs`: the PJLink tab with its power switch, the button
  on a disconnected outline, On with Setup (`ProfileDisplay::power_on`).
- Seiko Epson's EDID code is `SEC`, not `EPS`: the CLI never recognized a real one.
- A/V mute with blackouts (`app/projectors.rs`, `mute_with_blackouts`), tested against a fake
  projector only.
- Canvas ruler (`views/measure.rs`): planning a display works without a current setup (one is
  saved) or an open Inspector (it opens); an X for the pointer where a click clears;
  its size is typed over too, capped (`PLANNED_MAX_PX`, `SIZE_MM`).
- `seraphim-demo-test.ps1` no longer tests on the main display when another is connected. Not
  run: no PowerShell here.

**v0.5.4, for the pre-release `v0.5.4-beta`: a DDC/CI guard, the freeze and Apply fixes, and
what two code reviews found** (contains v0.5.3 and the fixes branch; built and tested by CI,
not run on real displays by a person). Next: TESTING.md, "DDC/CI" (the guard's hand-made file,
sleep and wake) and "Ended during the countdown"; then parts C and D of
[monitor-controls.md](proposals/monitor-controls.md).
- DDC/CI guard (`core/ddc_guard.rs`): a flushed note names the model round each capabilities
  read; one left from before Windows started turns that model off (`seraphim.ddc.toml`), and
  `LTM2C02` and `GSM7714` are never opened. A clean exit, Ctrl+C and `WM_ENDSESSION` close it
  (`win::ddc::leave`). The app and the CLI both use it.
- DDC/CI reads (`core/ddc_read.rs`): three tries for bus errors, the last values kept for
  three missed rounds, a range up to 0 left out, unspaced code lists read, nothing asked
  while Windows has the displays off (`watcher.rs`).
- From the reviews: a second Apply after a refused Revert keeps the first one's earlier setup
  (`History::begin`); `projector --wait` goes on when connecting again fails, and `on` without
  it succeeds once accepted; a video replaced under its name has its length read again when it
  starts on a virtual screen (`Counted::starts`).

**v0.5.3, for the pre-release `v0.5.3-beta`: v0.5.2-beta, the widget's fix from `main` (PR #47) and the projector tool** (Linux-checked
only: gates, fmt, core, CLI and remote tests, clippy for Windows). `seraphim-cli projector` since
worked on the owner's EB-PU1008B (above).
- `seraphim-cli projector <address> [probe|status|on|standby|send <request>]`, a
  diagnostic for projector power (docs/proposals/projector-power.md): PJLink over
  `std::net` to a local address only (`pjlink::is_local`), every line in the reply's
  `transcript` with its time, the digest shown as `[md5 digest]`, the password never.
  `probe` lists the connected Epson displays and whether their EDID serial matches
  `SNUM`. Password: `--password-stdin`, `SERAPHIM_PJLINK_PASSWORD`, or
  `win/console.rs`'s prompt with echo off. A failure prints its transcript with the
  error (exit 4).
- `core/pjlink.rs`: greeting, digest (checked against the specification's example),
  request and reply parsing, power, error status, lamps; tests with a scripted stream.
  `cli/tests/projector.rs` runs the command against a fake projector on loopback
  (password, wrong password, class 1 and 2, `on --wait` through warming up, nothing
  listening, public address refused).
- The app is unchanged: no tab, no buttons, no stored password. AGENTS.md and PLAN.md
  §11.1 record the new outgoing connection (owner's decision).
- `on` / `standby --wait` keeps to its limit when the projector hangs up over and over
  (`follow`): each new connection waits its turn and counts towards it.

- v0.5.4, freeze reports: the UI thread is resumed after its stack is read (`Suspended` in
  `win/freeze.rs`; before, its handle was closed first and it stayed suspended). The test
  `a_walked_thread_runs_on` failed before the fix and passes after it, under Wine. Its first run on Windows (CI) found
  another fault: the thread's registers were read into a CONTEXT aligned to 8 bytes, which
  Windows refuses, so reports had no stack; now aligned to 16.
- v0.5.4, Apply: saved in Windows' database on Keep only (`win::apply::save`), and the
  earlier setup waits in `seraphim.history.toml` (`unconfirmed`) until then; a start that
  finds it stages it (`offer_interrupted`). The file's part is tested; the rest is only
  type-checked. **Try on Windows** (TESTING.md, "Ended during the countdown"): that Keep
  doesn't flicker and lasts a restart, and what ending the process mid-countdown leaves.

**v0.5.2, released as the pre-release `v0.5.2-beta`** (0.5.1 was only built for testing).
Not run on Windows by a person. Next: TESTING.md, "Devices and virtual screens", the live
desktop first.

**v0.5.0 (beta, 2026-12-22): remote devices, virtual screens, media per screen, polish, ChArUco, pointer colours** (Linux-checked only: gates, fmt,
core and CLI tests, clippy for Windows with the default and all features; OpenCV 4's
ChArUco detector on rendered screens; not run on Windows or in `--demo`). See
[plan-next.md](plan-next.md) 0d (fourth pass), 0e and B:
- v0.5.2 (Linux-checked only): `seraphim-cli watch show` asks the app for its
  `state` twice a second and prints it when it changes, digits aside (`watch_show`, tested
  against a stand-in app; not against the real one); `state` has each clock's `ends_at`
  and `paused_at`; the remote's page says when the device list is full.
- v0.5.3: the widget opens at its own size, not the full window's width: its fit waits for
  the window to take the size asked for (`seraphim_core::resizing`). Checked on a GitHub
  Windows runner: 420 points wide in three `--demo` runs of three (v0.5.0 gave 1600), and
  `cargo test --workspace` passed. Not tried on a real PC, nor from a maximized window.
- v0.5.2, video on devices (Linux-checked: core and server tests; the page in Chromium with
  WebM and H.264 clips from the demo, in step to a few hundredths of a second, with pause,
  seek, loop, mute and a clip it can't play; clippy for Windows): the app's part
  (`remote_videos`, `count_videos`) and the way through Schannel haven't run, and no real
  phone, tablet or TV has played one. Safari may refuse to stream from Seraphim's own
  certificate; the page then reads a file of up to 256 MB whole (`web/video.js`), which is
  untested.
- v0.5.2, the desktop live on devices, and only audience displays and virtual screens for
  them (Linux-checked: the MP4 writer and server tests; the page in Chromium with ffmpeg's
  H.264, 0.1 s behind; clippy for Windows). **Not run:** the capture and Windows' encoder
  (`seraphim_win::live`; its test runs in Windows CI where the encoder is there), how much
  of the processor they take, and `app/live.rs`. Cameras and web videos stay stills.
- v0.5.2, the small ones of plan-gaps.md (Linux-checked: core and CLI tests, the page in
  Chromium, clippy for Windows; **nothing run on Windows**): Timer Warning
  (`Show::set_warning` gives it to every clock, so output windows and the page have it);
  Keep Awake While Live (`os::keep_awake`, `SetThreadExecutionState` from the UI thread;
  a blackout counts as showing); the Show panel's focus as state (`core/focus.rs`),
  `seraphim-cli focus`, the word `focused`, `state`'s `show_panel`; the remote's colors
  (`State::colors`) and Preview / Live keys. Next: the panel model and tabs in a short
  panel (plan-gaps.md, F).
- v0.5.2, review fixes (Linux-checked only; try them on Windows): with a section
  in Preview, Esc, ← → and Stop on a screen, and Fade Out at 0:00, change what the screen
  shows and not what waits (`Screen::window_closed`, `set_shown_pattern`,
  `take_off_screen`, `shown_clock_mut`); Esc takes the message off too; `clear all` clears
  once with Sync Settings on or displays joined; an Update and Restart whose download is
  refused at once no longer restarts after a later Download; the remote's page lets go of
  pictures it no longer shows.
- A ChArUco board replaces the Checkerboard (`seraphim_core::charuco`, OpenCV's
  `DICT_4X4_1000`; number 06, `checkerboard` reads as `charuco`; no text); each extended
  screen has its own block of marker ids (`marker_block`). Every marker decodes to its
  square in a core test, and OpenCV's `CharucoDetector` found every corner on five screen
  shapes.
- The previews' larger pointer and Find My Mouse's arrows in the pointer's own colours
  (`seraphim_core::pointer`, `seraphim_win::pointer`); with a show on the screen, the
  previews' pointer is edged Live where the audience sees it, Preview where an output
  window hides it (`pointer_seen`).
- A disconnected display keeps its place for 3 s (Settings → General → `disconnect_grace_s`,
  0 for off), and Settings → Debug logs each disconnect and reconnect (`grace.rs`). Back
  by then, it has its staged edits again (`Staging::stage_again`); a blackout always
  returns with its display.
- Media per screen: what it is, fit, size, offset, turn, and pause, loop, volume, mute.
  The Show panel's fields are its screen's; the others' are in `app/screen_media.rs` and
  `seraphim.show.toml`. Sync Settings (right of Send Next to Live, `ui.sync_screens`) sets every
  screen's sections together, matching at once when switched on, and at start matching
  the last edited one (if it's connected; `Show::last_edited`; when it leaves while
  Seraphim runs, one that matches it stands for it); a display that connects then, or stops
  being a duplicate, matches too (a planned display's own sections give way to it).
- Camera effects (Windows Studio Effects) in the Media section, several at once. Whether
  they reach a camera mpv plays is unknown until tried on a PC with an NPU. A live camera
  preview that ended is dropped and retried every 2 s instead of staying frozen.
- In cm / in the canvas fits as big as in Pixels and shows snap guides; a matched
  display's staged settings have a dot.
- Fixes: a closed window in `restack` no longer warns; Find My Mouse's on-screen arrow
  stays above the overlays; sharper pattern-file miniatures; the Show panel keeps its
  width when Windows snaps it.
- The updater verifies v0.4.19-beta's real attestation (checked here, not in a test).

- **Devices and virtual screens**, media, masks and patterns from a device included (Linux-checked: core, CLI and server tests over real
  sockets, the page in Chromium at phone and tablet size against a made-up show, clippy for
  Windows). **Not run:** the app's own part (Devices, Settings → Remote, virtual screens on
  the canvas) hasn't been seen drawn; TLS (`seraphim_win::tls`) has only been compiled, as
  Wine has no ECDSA keys: its handshake test runs in Windows CI. No real phone has joined.

Next: run the TESTING.md items these touch (Devices, Find My Mouse, Patterns, the demo script's
ChArUco check) on Windows; `pwsh scripts/lint-ps1.ps1` (no PowerShell here).

**v0.4.21, built when PR #38 was marked ready, not released** (PR #38's v0.4.17 work merged with main's v0.4.18–v0.4.20; Linux-checked only: gates, fmt, core and CLI tests, clippy for
Windows with the default and all features; not seen in `--demo` or on Windows). Since v0.4.16:
- Canvas corners: panic bottom-left (`panic_corner`), Pixels / Physical top-left, all
  `CORNER` (= the Inspector's `HEADER_INSET`, 14) in; the soundboard's top margin matches.
- Ruler (`views/measure.rs`): background right clicks snap to grid dots (a left click
  or Esc drops a half-drawn line); lines kept in egui
  memory in world units (never saved, cleared on a Pixels / Physical switch); Physical
  measures in `canvas.measure_units` (cm / in, `layout::measured`), Pixels in pixels. A
  diagonal draws its dashed rectangle, reads in inches (″; in Pixels by the density of the
  monitor under it, else 96 dpi) and puts the rectangle's size under its bottom-left
  corner (design/mockups/canvas-dimensions.html). Clicking a length types a new one in
  place (the line keeps its first point and direction). The units button reads px, cm or in.
- Profiles are called setups in every text (Manage Setups, Load Setup, Save Setup As;
  default name Setup); the code, files and `seraphim-cli`'s words keep `profile`.
- Anticipated monitors (docs/proposals/anticipated-monitors.md): the diagonal's monitor
  button queues `Change::Plan` (a `planned` `ProfileDisplay`, Full HD in Physical); a
  newly connected unknown monitor is matched by `profiles::planned_for` (name / nickname
  cue first, then resolution or size): one silently (`Change::Match`, the number
  square's dot and an Inspector note until saved), several through a dialog. Apply /
  Save hands the placeholder's show, role and nickname over (`Show::hand_over`). Save
  over the current setup now keeps its disconnected monitors (`keeping_disconnected`).
  From main's version: Add Planned Display (now the Table's last row; 24″
  Full HD beside the others), the Inspector's Match With for a planned display
  (`Command::MatchPlanned`), Physical Size for disconnected displays, and the
  remove-not-connected button (`Profile::remove_not_connected`, planned ones too). The
  widget draws disconnected displays through `stand_ins` (`gone_tile`).
- Settings for a disconnected or anticipated monitor (`views/prepare.rs`): staged as
  `Change::Prepare` (`Staging::prepare`, a copy of the setup's entry), written by Apply
  with `apply_on_connect`; when it connects, `stage_prepared_on_connect` stages them
  (`Staging::stage_prepared`, mode by `model::nearest_mode`, also used by Load Setup)
  and applies at once if nothing else was queued. Match Displays dialog
  (design/mockups/screen-settings.html); the matched line takes DISCONNECTED's place.
  Mark clicks (`widgets::mark_clicks`): click = audience, double-click / hold = primary.
- Monitor → display in every word users read (UI, README, TESTING, PLAN, proposals, CLI
  help); `seraphim-cli displays`, JSON contract version 2 (`displays`, `display`,
  `display_input`, watch event `displays`); settings file `[displays."…"]`, not migrated (owner's
  call). Code keeps `Monitor` / `show::Screen` (AGENTS.md "Words"); this file and
  architecture.md stay in code terms. Inspector sections: Scale & Layout (`sec-display`),
  Hardware; Role rows Main Display (Operator), Audience; a scheduled main display reads
  On (Scheduled).
- Disconnected monitors: solid number square, role mark (double-click: audience), Role
  rows, eye and Show square in the Inspector; drag by header and footer; in the widget.
  Tiles drag in Physical (canvas points converted by each monitor's px per mm).
- On Top colour (`window.on_top_color`) for topmost-window outlines; `covered_by_others`
  restacks a pinned widget every 500 ms. Borderless removed (docs/proposals/borderless-windows.md).
- Keys: Ctrl+Shift+0 (stop sounds) caught by the volume-key hook while focused; `Action::Mute`
  (Ctrl+Shift+Alt+0, in-app). Ctrl+Shift held shows × on the widget button (main window and widget).
- Find My Mouse ring on screen when the pointer is over Seraphim; previews skip the
  Larger pointer while its arrow shows. FTB in previews follows `blackout_level`.
- Settings' red / yellow fringes round text (seen in demo too, so not a capture write):
  preview pixels in the font atlas, suspected wgpu / DX12 driver; not fixed.

**v0.4.15, released as the pre-release `v0.4.15-beta`** (Linux-checked only: gates, fmt, core and CLI
tests, clippy for Windows with the default and all features and a `--no-default-features`
check; not seen in `--demo` yet). Since v0.4.14:
- Disconnected monitors of the current profile: their outlines drag in Pixels (snapped
  to the monitors and each other), staging `Change::Relocate` (`Staging::relocate`, an
  offset from the profile's place); Apply moves them in the profile (`forget_staged`), so
  they're there when connected again. With one monitor left, dragging it moves the
  disconnected ones the other way. A header over each outline as a tile's, without a
  number: nickname (from Settings) or the profile's name, then model and brand. The
  outline where a moved monitor is now reads MOVED, sparsely dotted where
  DISCONNECTED's is dashed (`outline_word`). Not tried on Windows.
- A disconnected monitor's header has a dashed square where the number goes, no number:
  the place for a device's power button (docs/proposals/device-control.md).
- The Inspector and the Show panel follow their monitor through a display change, not
  its number (`model::follow`: the same key, else the same make, model and serial when
  an identical monitor's arrival added the port to its key).
- FTB fades to the Live colour in the fade's time while the screen fades to black, and
  back as it fades in (`blackout_level`, `Btn::blend`); a double-click switches at once.
- FPS labels have two digits at least ("05 FPS"); the toolbar's button is as wide as a
  three-digit one, the widget's as a two-digit one, so the measured rate never moves them.
- Logo (`assets/icon/`): `seraphim.svg` (light on dark), `seraphim-light.svg` (smaller holes:
  tray and window icon on a light taskbar), `seraphim-live.svg`; `seraphim-app.svg` is the
  source of `seraphim-256.png` and `seraphim.ico` (rendered in Chromium).
- Windows' text size enlarges the whole UI (egui zoom, `placement::ui_zoom`, `follow_text_size`);
  window geometry is saved unzoomed. Checked by clippy and core tests only, not run on Windows.
- Settings: About's licence line wraps (it widened the page past the window); the window
  narrows on a display under its width.
- About: Application Folder and Configuration Folder above the update rows; the
  changelog box keeps its `CHANGELOG_H` inside the scrolling page (`min_scrolled_height`;
  egui shrank it to what was left of the view).
- Restart (action search, `seraphim-cli restart`): saves as a handover does, starts a
  new copy with the same arguments (less `--tray`) and quits (`updater::restart`; the
  CLI's is done a frame after its answer). Check for Updates and Update and Restart in
  the action search, and `seraphim-cli update check` / `update` (`Request::UpdateCheck`,
  answered when the check is: `update_waiters`, `update_checked`); Update and Restart
  carries the check on to the download and install (`update_then_restart`). Refused in
  the demo, a development build, or with update checks off. Not tried on Windows.
- `seraphim-cli` takes `quit`, `identify [on|off|toggle]`, `window show|hide|widget`,
  `setting [<name> [<value>]]` (`control::SETTINGS`: switches, the update channel, the
  fade), `brightness|contrast <monitor> <0-100>` (DDC/CI, `Command::SetDdc`), and
  `update --wait` (asks `state` until its `version` is the new one, 5 minutes at most).
  `state` gains `version` and `update` (`latest`, `step`). `completions powershell`
  prints a `Register-ArgumentCompleter` script (`src/completions.ps1`: commands, their
  words, monitor numbers and profile names from the CLI itself); an unknown command
  says the nearest one ("did you mean monitors?"). The script isn't run here (no
  PowerShell); the app's answers not tried on Windows.
- Media in Next: picking another picture or video while a screen's Media waits in Next
  changes only what waits; the screen keeps the one it shows. `Media::path` names it
  (`Show::media_picked`), the app keeps that picture (`held_images`, `picture_of`,
  `video_of`) until no screen shows it (`Show::media_held`). Before, one picked picture
  stood for every screen, so the click put it Live. Fit, scale and turn are still one
  for all.
- Security pass on this batch: the CLI talks only to a control pipe served by a process
  of its own user (`served_by_this_user`: another user could make
  `\\.\pipe\Seraphim.<session>` first and read requests or forge replies), and the app
  takes the pipe only as its first instance (`FILE_FLAG_FIRST_PIPE_INSTANCE`). The
  PowerShell completion quotes any profile name that isn't plain letters, digits, dots,
  dashes and underscores (an imported profile named `x;calc` ran calc on Tab, Enter).
  A media name from the show file plays only if the recent list would take it
  (`media_name_ok`). `Media`'s Debug leaves its path out (it now holds one). Not tried
  on Windows.
- `seraphim-cli` with no arguments prints the help; opened by a double-click (its console
  its own: `os::console_of_its_own`, `GetConsoleProcessList` is 1) it waits for Enter
  before the console closes. Never from a terminal, nor with input or output redirected.
- Second security pass: SVGs (patterns, media, Seraphim's own) are read with
  `media::svg_options`, which opens no file or share an `<image href>` names (a UNC path
  would make Windows sign in to that server as the user); embedded `data:` pictures
  still draw. `--format table` shows control characters as "�" (an EDID or imported
  profile name can't send escape sequences to the terminal). mpv's control pipe has an
  unguessable name, is used only when served by a process of this user, and its lines
  are read at most 64 KiB long. mpv and yt-dlp are never looked for in the current
  folder (an empty or relative PATH entry). Not tried on Windows.
- Waiting music popup: the seed field is the header row's height, its middle on the
  title's line (a field's button height put it low), its digits centred.
- Next/Live, from a review: fit, scale, offset and turn changed for Next, and a section's
  white, no longer reach the screen until Live; `timer|media … off`, `pattern … none`,
  Alt+0 and No Pattern take the section off the screen while it waits in Next
  (`Screen::switch_off`). `update --wait` takes a test release's tag (`v0.4.15-beta`) as
  done by `v0.4.15`; `state`'s `version` is the build's tag when it has one. Request::Ddc
  compiles without Apply again (CI's `--no-default-features` check).
- Widget Transparent Until Hovered (Settings → Application; "Requires a restart."): the windows present through a DirectComposition
  visual (`gpu_options`), as DirectX 12's HWND swapchain has no alpha (egui warned
  "Transparent window was requested…" for each window). Not tried on Windows.
- Test script (`seraphim-demo-test.ps1`): noise among the patterns and checked to be
  black and white pixels about half each; media 0 and 5 refused; in the demo, places 1-4
  go Live or are not found; checks by eye for this batch's UI. Parsed in PowerShell 7
  here, not run (no Windows).
- Low-level hook threads (Find My Mouse, Mouse Between Screens, volume keys) run at
  `THREAD_PRIORITY_TIME_CRITICAL` and out of power throttling (`hook_thread::favour_current`):
  Windows waits on them for every pointer move, and a starved or EcoQoS-throttled one made
  the pointer slow and choppy (Find My Mouse's shake hook is on by default). The edges
  hook skips `GetCursorPos` for moves that stay on a monitor. Not measured on Windows.
- Undo ignores a whole-desktop shift (`staging::normalized` compared in `edit`): a lone
  monitor dragged and snapped back is no step.
- Find My Mouse shows a big inverted arrow (Windows' arrow, black with a white edge) where
  the pointer is, on the previews (`views/find_mouse::arrow`) and over the real pointer
  (`patterns::find_mouse_arrow`, the layered window's top-left `ARROW_PAD` up and left of
  the pointer so the tip sits on it). Shake distances 1200–4800, 2400 by default; 600 and
  900 load as 1200; settings schema 3 lifts an older file's distance to 2400 once, and turns
  the usage lines on once in a beta.
- Sound popups: every header row `HEADER_H` tall (cue, playlist, music); the seed field
  and Replace centred in it. Settings tips cut down to a line each where they could be.
- Inspector: the nickname button and the spec-search icon centred on their text's
  capitals. Manage Profiles: room under the displays table for the floating scroll bar.
- Disconnected monitors: the dashed number square stays empty. The status bar's
  "monitor not connected" is a warning (yellow, ⚠).
- No drawn resize grip; the bottom-right corner still resizes.
- Waiting music: `COMMON_BPM` is 90, 100, 110, 120, 124 (pop and swing 120 or 124, lounge
  110, noir 90).
- Logo: 28 points (`chrome::LOGO`, the largest on a tile's preview); the gaps between
  the rings are filled by triangles through their edge midpoints (no antialiasing seam;
  `seraphim.ico` and `seraphim-256.png` rendered again from `seraphim-app.svg`). Live
  painted the centre eye red (all of it since v0.5.11).
- Settings key caps `BUTTON_H` tall, keys and Carbon × centred.
- `show_usage` defaults on in pre-release builds.

**v0.4.16, released as the pre-release `v0.4.16-beta`** (Linux-checked only):
- Find My Mouse hides the real pointer while the big arrow stands in for it
  (`pattern::hide_real_cursor`: every `OCR_` shape blank through `SetSystemCursor`;
  `SPI_SETCURSORS` puts the user's own back). A marker file in the temp folder brings it
  back at the next start, or when Find My Mouse stops, if Seraphim stopped while hidden.
- Widget: the readout after the frame rate; Windows' border and shadow only while
  hovered (`shell::set_frame_shown`); its shape kept to the monitors' while resized
  (`snap::Aspect` on `WM_SIZING`) and set tight once the mouse is up
  (`layout::tight_size`, `views::widget::tight`). Its tiles may now scale past 0.3.
- Disconnected monitors: the take-out button in the dashed number square (a double-click
  on the outline: audience, red and still dashed); no background on the button,
  as the eye. The resolution is under the outline. Their eye and Show square work
  through a stand-in (`ProfileDisplay::stand_in`, display name `profiles::STAND_IN` +
  show id): `screen_id` gives its id, so the Show panel's edits and the eye
  (`flip_disconnected_blackout`) change its saved show; nothing opens on the desktop. The
  panel stays on a stand-in (`pattern_target`) until another monitor is selected.
  `relayer_screens` opens a returning screen's blackout; its outputs and masks already
  came back from the saved show.
- Layout: the soundboard is on the left with the Show panel docked beside it (the show's
  things left, the Inspector's right). The panic button tops the soundboard; the Show
  panel's toggle is the canvas's top-left corner, across from the Inspector's (in
  Tabular, under the panic button). The sound popups open to the right. The logo is
  centred over the soundboard (`chrome::LOGO_INSET`). Bottom bar: Identify, icon only,
  centred under the soundboard; History left of Undo.
- Disconnected monitors can be selected (a click on the outline, or their row): the
  Inspector shows the stand-in (`selected_stand_in`), its nickname editable, the rest
  read-only, with the take-out button in a dashed square for the number and no eye or
  Show square. The selection outlines it in the accent and stays through a display
  change while the active profile has the monitor. The table lists them after the
  connected ones, dimmed (`table::cells` with a stand-in).
- DDC/CI power mode (VCP 0xD6) and input (0x60) in the Inspector's Monitor hardware:
  dropdowns (`choice_row`), sent through `Ddc::set` (`Command::SetDdcChoice`). Off,
  Standby or Suspend, or another input, asks first while Settings → Safety → Confirm
  Before Turning a Monitor Off or Switching Its Input is on (the old, unused
  `confirm_disable`). `ddc::power_choices` never offers 5 (the power button's off).
  A monitor in standby that answered before is asked its power mode alone.
- Profiles are called groups in every text the user reads (Manage Groups, Load Group,
  Save Group As; a new one's default name is Group), so they aren't taken for Windows'
  color or monitor profiles. The code, files, settings keys and `seraphim-cli`'s words
  (`profiles`, `profile load`) keep `profile`.
- Bottom bar over the Inspector: Queue always has room for a two-digit count
  (`queue_room`); Discard keeps its label when Queue and Apply at their own widths leave
  room, the rest widening Queue and Apply alike (`over_inspector`).
- With previews off a disconnected monitor's header and resolution sit inside its
  outline, as every tile's then.
- See-through widget: the white rectangle from its top-left corner was the window's GDI
  redirection surface under the DirectComposition visual. The patched winit now makes a
  transparent window with `WS_EX_NOREDIRECTIONBITMAP` and no blur-behind region
  (`vendor/winit/SERAPHIM.md`). Not yet seen on Windows.
- The Inspector's header matches the Show panel's: a `HEADER_BADGE` (`BUTTON_H`) number
  square in `header_badge_font`, the same `BADGE_GAP` and `MARK_GAP`, the Show square
  and eye centred on it.

**v0.4.14, released as the pre-release `v0.4.14-beta`** (Linux-checked only: gates, fmt, clippy for Windows with the
default and all features; not seen in `--demo` yet). From the owner's v0.4.13 test runs
(both passed every check):
- Noise's miniatures (pattern tiles, swatches, tiles' layers, the Show panel's pictures)
  move and are at the screen's scale: `patterns::paint_noise` lays one shared texture
  (`NOISE_TEXTURE` square, repeated, nearest) at a texel per physical pixel, made again
  each `NOISE_FRAME`, with a repaint asked for while one is drawn.
- Show panel section rows: the Preview half is never narrower than its label at
  `SMALLEST` plus `SECTION_EDGE` either side (it overlapped its border); the section
  titles shrink together when that leaves the widest too little room. A line in
  `theme::LINE` divides the two halves whether or not one is lit.
- The stage once called Preview reads Next in every text (`show-stage` and the tips; the
  code, settings keys and `seraphim-cli`'s `preview` words keep their names, as scripts
  use them). The test script's check names follow.
- Start with no timer set starts `ClockMode::DEFAULT_COUNTDOWN` (`DEFAULT_COUNTDOWN_SECS`),
  running: `ScreenEdit::StartPause` makes it, so the button, Page Up and the global
  shortcut agree; its tip is `pw-start-new-tip`. `seraphim-cli timer pause|reset|lap`
  skips screens with no clock, so it never makes one.
- Pattern tiles: `Pattern::sounds` (Sync, Noise) puts `Icon::VolumeUp` before the name.
- Section rows: the Next half keeps `SECTION_EDGE` (= `SIDE_ROOM`) either side of its
  label; the titles shrink no smaller than `SMALLEST`. The lines between sections run
  edge to edge, under the floating scroll bar.
- Title bar: the name takes only the width it needs, so ▾ follows it instead of sitting
  with Pin and Dock.
- Moving miniatures (Noise, Sync) make frames and ask for repaints only while in view.
- The header's Live half is never outlined: lit, its label and ring are red, over its
  usual `theme::LINE` border (the Next half keeps its green outline).

**v0.4.12, unreleased** (Linux-checked only: gates, fmt, core and CLI tests, clippy for
Windows with the default and all features). From the owner's v0.4.11 test runs (both
scripts passed every check; their only warning, `screenshot not saved`, is the check that
a screenshot never replaces a file):
- The main window's smallest size follows what's open (`app::min_size`): the soundboard,
  the docked Show panel and the Inspector, plus `CANVAS_MIN` for the canvas, capped by the
  monitor; set again when that changes, and a smaller window (Windows shrank it on
  undocking) grows to it. The widget keeps `WIDGET_MIN`. Not yet tried on Windows:
  undock a laptop with the window open, and drag its edges with each panel open.
- Show panel sections: Clear (an icon, `Btn::tint` in `theme::preview` while enabled),
  then the Preview | Live switch to its right: its Live half `column` wide, under the
  header's Live; its Preview half what the widest of `SECTION_TITLES` leaves. Titles
  at the wordmark's size (`header::section_title`), `TEXT3`. Timer: field · Set / Clear (`PromptSession`, `UpdateNow`) · black / white;
  Send / Hide are `SendAlt` / `NotSent`. The Inspector's toggle shows
  `Icon::RightPanelClose` while it's open (the action search too).
- Bottom bar: over the Inspector, Discard keeps its label when Queue and Apply still fit
  their halves beside it (`over_inspector`); otherwise an icon, as before.
- Inspector: the Native Mode row's label starts with `edit::NATIVE_MARK`.
- Window resizing (`chrome::resize_edges`): edges registered first, the corners
  (`RESIZE_CORNER`) over them, the bottom-right grip (the only one drawn) last; the
  edges used to take each corner's outer 5 points.
- Action search: each row's icon (`palette::icon_of`, from the command it runs) in a
  column of `ICON_COL`, left empty for rows without one.
- Disconnected monitors: `Profile::disconnected` lists the active profile's displays
  with no connected monitor and their saved place; the canvas draws each (Pixels only)
  as a dashed `disconnected_outline` under the tiles, labelled `canvas-disconnected`.
  Manage Profiles shows `Icon::Unlink` (Carbon `unlink.svg`) in the list row, the
  summary and the display's # column. Check in the demo with a profile saved, then a
  monitor gone (real mode: unplug one). In Physical units the placeholders go through
  `layout::physical` after the monitors, with no size of their own (their pixels at the
  others' density). The list's small layout dashes them (`mini_layout`'s `missing`).
- `seraphim-cli screenshot` refused for an existing file (no `--replace`) logs at info,
  not as a warning (`control::NotSaved::exists`): it's what the test script checks, and
  it was the only entry under Recent warnings in Settings → Debug.
- A placeholder can't be selected; its `Icon::ScreenOff` (where a tile has its Show
  square; not while the Queue is hidden) sends `Command::ForgetDisplay`, staged as
  `Change::Forget` (`Staging::forget`, undoable, in the Queue, dropped by Discard or by
  loading a profile). Each Apply that goes ahead (after the audience confirmation, if
  any) first runs `forget_staged`: the keys leave the current profile, which is saved
  (left staged if it can't be). Placeholders sit beside the connected monitors
  (`Profile::disconnected` moves them as far as a connected one moved), plus the
  staged shift.
  Once carried out, a removal leaves the Undo and Redo steps too (`take_forgotten`).
  A display change (`reconcile`) keeps removals, doesn't report them as dropped edits,
  and drops one whose monitor is connected again; the audience-screen confirmation
  ignores them (they change no screen).
- Manage Profiles: brightness and contrast are two columns headed by `Icon::Light` and
  `Icon::Contrast`, as in the table view.
- Tabular: the last (Sound) column is clipped. Unclipped, it kept the widest its header
  (Copy All, right to left, then 7 px) had been, so it grew on every repaint.
- Demo: the ultrawide's native mode read 22.80 Hz (its 144 Hz pixel clock overflowed the
  detailed timing's 16 bits); the demo EDID now writes the fastest of
  `DTD_FALLBACK_HZ` that fits, as real monitors do.
- Patterns: `Pattern::Noise` (number `NOISE_NUMBER` = 100, past your own 07–99), drawn
  by `patterns::noise` (xorshift64*, 64 pixels a draw), a new frame every `NOISE_FRAME`
  (`noise_seed(n)`; `render_whole` returns early with `next_in`). Its hiss
  (`sounds::hiss`, level `HISS`) plays through `noise_audio::Hiss`, one stream however
  many screens hold it; the output window holds it while it shows Noise and isn't covered
  (`PatternWindow::hush`, set each frame from the blackouts; covered, no frames either).
  Not heard or seen on Windows yet.
  Display order is `Pattern::ALL` (Grid, ChArUco, Color Bars, Sync, Black, White,
  Gray, Noise); `number()` stays each pattern's file and IPC id. The Show panel has no
  None tile.
- Media places: `test_pattern.recent` holds `MEDIA_SLOTS` (4) places in order, empty
  ones as empty names (`slots`, `put`, `remember(name, slot)`, `place_for_new`,
  `move_slot`, `moved_slot`); old five-long lists keep their first four. The app keeps
  the picked place (`media_slot`): a click on a filled one uses it, on an empty one
  only picks it; Choose… (and a link) fill or replace the picked place; drops and
  downloads take an empty place, never the one playing. Alt+1 … Alt+4 and
  `seraphim-cli media <monitor> 1-4` use places. Tiles drag to reorder (a line marks
  where). The camera row is above the places; no name under the big picture.
- Links shown short by `links::short_link`: the real host (`links::host`: after the
  last `@`, up to `/ ? # \`, IDN as `xn--` by our own Punycode, `www.` dropped),
  then `/…` and the `v=` or last path part; control and bidi characters become `�`.
  `parse_link` refuses a user name before the host and any backslash.
- Mirror: `test_pattern.flip` (`MediaFlip`), cycled by the button after R
  (`ReflectHorizontal` / `ReflectVertical`); pictures through `patterns::orient` on the
  turning worker (cached by turn and mirror), previews by flipped UVs in
  `canvas::turned_image`, mpv by `--vf` / the `vf` property (`video::mpv_flip`). Not
  for a video in Windows' player.
- Holding the primary's mark toggles the audience (with one monitor there's nothing to
  make primary). Identify draws the mark with GDI (`overlay::paint_mark`): a star, a red
  ring round a disc, or the star in the ring.
- Specs: Integrated (both `Internal` and eDP) with no Monitor Input row; Through says
  Graphics Card and short names; HDR's Not Supported explains Windows' HDR video
  setting (a laptop panel Windows reports without HDR can still play HDR video).
- Show panel title bar: badge `BUTTON_H` (as the panic button), mark, name and model
  placed as in the Inspector.
- Show panel focus: the section under the pointer (`focused_section`, kept in `ctx.data`)
  takes Ctrl+Enter (Live) and Ctrl+Shift+Enter (Preview) in `section_keys`, before the
  timer's keys and in place of Apply (`keys.rs` checks `any_section_focused`); only its
  switch has the coloured outline (`Fit::outline`), others colour the label. Live shows
  the dot-in-circle icon when it fits; Preview has none. Dividers stop at the right edge
  and leave the left margin.
- Floating Show panel: hidden from capture with Seraphim's window (Settings → Hide from
  Screen Captures, on by default; `windows_capture`). In the panel's header pictures,
  Preview outlines Seraphim's windows (`canvas::self_marker`); Live fills their places
  (when hidden from capture) and outlines them in white (`header::own_windows_live`).
  Not tried on Windows.

### Before

**v0.4.10, released as the pre-release `v0.4.10-beta`** (Linux-checked only: gates, fmt, core and CLI
tests, clippy for Windows with the default and all features). From the v0.4.8 and v0.4.9
test runs (both scripts passed but one check, a timing slip the script no longer
depends on):
- Sounds heard whole: the soundboard keeps a silent stream open on the output while a
  sound is likely (one played in the last `output_wake::LINGER`, a countdown whose bells
  are due, the waiting music), and a sound asked for on a quiet output waits
  `output_wake::WAKE_LEAD` for it to wake; a sound that ended is shut `sound::TAIL`
  later, so what's buffered plays. Not confirmed as the cause on the owner's PC: run
  `cargo test -p seraphim-win -- --ignored the_shipped_sounds_play_whole` there (it plays
  each shipped sound and records the output), and listen on monitor speakers after a
  quiet minute. `tests/shipped_sounds.rs` checks the files themselves are whole.
- After an update, the new copy tried the control pipe once while the old one still held
  it, and `seraphim-cli` couldn't reach it: it now tries until it's free
  (`control::CREATE_PATIENCE` before it warns).
- Keys kept in `[unknown]` no longer warn at every start (only when first found);
  `ui.patterns_docked` and the Screen 1–5 Timer shortcuts are retired.
- Settings → About: with an update, Check for Updates becomes the updater's button with
  the release's page to its right and one "is available" to its left; the changelog
  opens, the update's own notes first (its tag and day in the accent), in a box of
  `CHANGELOG_H` that scrolls. Release notes on GitHub start with the version's
  changelog, then a `---` rule (`update::Release::changelog` reads up to it).
- Generative Chiptune (button 0): `music::queue::Pieces` keeps the pieces played
  (up to `KEPT`) and `AHEAD` picked ahead; Back stops at the oldest. The popup lists all
  pieces or a playlist's entries, `ROWS_SHOWN` at a time with a scroll bar; a click
  plays a row, on the current one pauses or plays on. Every sound has a popup: a cue
  (built-in, or one of yours under `sound_popup::SHORT`) its name, Play and Stop; each
  popup ends with its keys (`popup-keys-*`).
- Sounds fade in and out (`FADE_MS`); built-in cues and sounds under
  `sounds::CUE_UNDER` start at once (`sounds::fades_in`). A file MFPlay won't open by its
  name (`MF_E_UNSUPPORTED_BYTESTREAM_TYPE`) is opened by its contents
  (`sound::open_by_contents`), started on a later step, its media source shut down
  with it.
- Layout: the panic button is top left of the canvas; the Inspector's toggle top right (its
  panel on the right) (with Shift, `Command::PanicScreens`: the screens only); the Show toggle tops the soundboard in both views, and closes the
  docked Show panel (it has no ×); the soundboard's volume is level with the canvas's
  audio row (`canvas::CORNER`).
  With the Inspector closed nothing is selected (a `Select` then retargets the Show
  panel). The selected tile's border is drawn again over the others; each Show square
  is its own widget (`patterns::SwatchAt`), and on previews it has no fill. The Show
  panel's sections keep to `WIDTH`; black / white buttons mirror their icon
  (`Btn::mirrored`). Settings has Application and Interactive pages (`nav-general`,
  `nav-app-windows`). At start the Show panel opens docked on the primary
  (`open_show_at_start`, also in the demo) and the Inspector is closed (`UiState`
  default); the panel's header has the tile's 30 px badge (`canvas::BADGE`) and
  `specs::identity` under the name. The Inspector's rename box is a child Ui, so the
  header keeps its height while it's open.
  The Show panel's header: Blackout (`canvas::panic_button`, shared with the canvas),
  FTB (this screen's Black, its right-click menu) and Clear All (`ScreenEdit::ClearAll`,
  `Screen::keep_only_blackout`; global shortcut `Action::ClearScreen`, no keys at first)
  over the pictures (`header::action_row`); under them the Preview toggle
  (`Icon::SplitScreen`) and Preview, then Live across its column. The panic button is the
  filled warning hexagon; the black / white toggles Carbon's color-switch.
  The Show panel's switches read PREVIEW and LIVE. Clear on a section in Preview with
  nothing waiting takes it off the screen (`Screen::clear`), the one way out when a
  section shows something while in Preview; `clear_preview` never does. A camera
  picked with Media in Preview waits there at once (`ScreenEdit::Media`), its picture
  showing without Play.
- Known: the real-mode test script ends a Seraphim it started with `Stop-Process`, so the
  next start logs "didn't close normally"; a `quit` command for `seraphim-cli` would let
  it close cleanly.

**v0.4.9, released as the pre-release `v0.4.9-beta`** from this branch (Linux-checked
only: fmt, core and CLI tests, clippy for Windows with the default and all features): the
waiting music's four styles, the next piece picked ahead, and the soundboard's popup (see
the bullets below). Needs checking on Windows: TESTING.md "This branch: the soundboard's
popup".

**v0.4.7, released as the pre-release `v0.4.7-beta`** (v0.4.6-beta was an earlier build of it) (Linux-checked only: fmt, core and CLI
tests, clippy for Windows with the default, all and no features): the fixes of the
2026-12-12 plan. The Show panel opens from the widget (a Show button) and floats there,
docked from the full window (`PatternWindowState::opened`; `ui.patterns_docked` is gone);
opening it for a monitor selects that monitor; menus size to their rows
(`widgets::fit_menu`, checked by `scripts/gates.sh`); Show panel tooltips wrap inside it;
previews keep their rate while the floating panel has focus; the floating panel's
largest height is finite (an infinite one reached Windows as -1 and the panel collapsed
on resize); overlays are put back in order once a second while a blackout is up over a
pattern, mask or picture; Play after Stop lifts Stop's black; the widget's preview menus
open in a window of their own (`widgets::context_menu`), with Move Pointer Here on the
desktop; a window maximized or sent F11 on Seraphim's screen is kept behind it for a
moment (`winactions::keep_behind`); a video waiting in Preview plays in the panel; and
Preview holds the next thing while the screen keeps what it shows (`Screen::on_air`).
Known limit: Media's picture is one for all screens, so choosing another while Media is
in Preview changes the screen's too. Messages, laps and PAUSED take the timer's color (`Band::rgb`; a message alone is white). Needs checking on Windows: TESTING.md "v0.4.7 fixes".

**v0.4.5, on `main`, released as the pre-release `v0.4.5-beta`.** Apply, scale and DDC/CI writes are in every build since
2026-12-11 (the `apply` feature is a default, by the owner's decision) and untested on
real monitors.

- **Last run on Windows by a person:** 2026-11-25 (build 65f7ca6): both test scripts
  passed (demo 31/31, real 29/29). Scripted runs on 2026-12-10 (build 4c147d4): demo
  66/66, real 18/20 (the two were skipped by mistake; the script was fixed since).
  Scripted runs on 2026-12-11 (v0.4.2, build 4352c56, `claude/show-panel-feedback`
  merged): demo 88/99, real 77/85. Every failure traced to two causes, both fixed since
  (Linux-checked only): `seraphim-cli` turned `preview` away as an unknown command (core
  parsed it, the CLI's list of control commands left it out; now a test checks every
  command in the help), which failed the Preview / Live / reset checks and, in the demo,
  left the grid Live over the paused-countdown check; and the script looked for
  `camera <name>` in a help that says `camera [<name>]`. The checks by eye were not
  reported.
- **Built since, checked on Linux only** (fmt, core and CLI tests, clippy for Windows
  with and without `apply`; CI green on Windows): the Show panel with Preview and Live
  per section, timers and the stopwatch, media, masks, patterns and Sync; the soundboard's
  Loop, playlists and the waiting music on button 0; monitor joins; Preview, Live and
  accent colours; the panic button muting the sound; Move Pointer Here; `seraphim-cli` on
  par with the app and starting it when needed; reacting to a deleted `seraphim.show.toml` or
  `seraphim.conf.toml`.
- **Branch `claude/show-panel-feedback`** (Linux-checked only: fmt, core and CLI tests,
  clippy for Windows with and without default features): fixes from the v0.3.5 test runs
  (`DT_NOPREFIX` for the message's `&`, the Iris Xe guard on more textures, `seraphim-cli
  preview`, the test script); a fading pattern kept in the stack; Preview off drops what
  waits (`Show::drop_previews`); per-section Reset (`Settings::reset_section`); Focus
  Timer shortcuts and clash signs; Timer keys (typed digits and the numpad in the Show
  panel, Ctrl+Alt+N selects); the Media grid; Maximize Apps; fixed volume widths;
  cameras through Windows' player without mpv (`media::camera_source`), the camera's
  Native size marked *; the Media picture playing a silent copy of a video or camera
  while in view (`media::VideoFrames`, `PatternWindow::video_position`,
  `ui.video_preview`); shortcuts in `seraphim.keys.toml` (`keymap::Keymap`: several keys
  per action, in-app ones configurable, unknown actions dropped, the old `[shortcuts]`
  section read once with its old defaults moved to Ctrl+Alt+Shift); settings this version doesn't
  know kept in `seraphim.conf.toml`'s `[unknown]` section (`Settings::unknown`); every data file TOML
  (`tomlfile`); Settings sections regrouped; `window.update_channel` (stable or
  pre-release, `update::parse_releases`); `seraphim-cli media <monitor> camera <name>` and
  `cameras` (`video::find_camera`, `media::camera_names`, `state`'s `media.camera`); `seraphim-cli reset [queue|preview|blackouts]` and
  `state`'s `queued`; CI
  parses the PowerShell scripts in 5.1 and 7 (`scripts/lint-ps1.ps1`).
- **Waiting music styles** (Linux-checked: fmt, core tests, clippy for Windows; listened
  to as rendered MP3s, its background noise measured): each seed picks one of four styles
  (`music::composer::Style`): the pop it was, a jazz-leaning lounge, electro swing and
  slow noir jazz, with a muted trumpet, Rhodes, upright bass, horn stabs, ride and
  brushes. Hear any with `cargo run -p seraphim-core --release --example waiting-music --
  <seed> 2 out.wav [pop|lounge|swing|noir]`.
- **Soundboard popup** (Linux-checked: fmt, core tests, clippy for Windows; not run):
  hovering or right-clicking button 0 or your own sound opens `views::sound_popup` in place
  of its tip and Replace menu: the tracks before and after with their lengths (`#EXTINF`, or
  read by Media Foundation off the UI thread: `sound::lengths`), Back, Play/Pause (the
  player pauses: `Sounds::pause`), Stop, Next, and Loop in three ways
  (`settings::LoopMode`, `[sounds] looping_one`). The music's rows read its pieces
  (`music::Piece`).
- **Needs checking on Windows:** TESTING.md "This branch" (CLI starts Seraphim among it); the
  display delay in `sync::seen_at` (laptop screen and speakers); the timer's red tint on
  Iris Xe; Move Pointer Here on scaled and rotated screens; the waiting music by ear and
  with a device unplugged; joined monitors on two touching screens.
- **Big features for later:** [proposals](proposals/README.md). Finished plans and old notes were removed; they are in git history (`docs/archive/` at 41ef908).

**In progress, v0.4.8 (plan-next §0; Linux-checked only: gates, fmt, core and CLI tests, clippy for Windows with default and all features):**
done so far: the Screen X timer shortcuts (`Action::FocusTimer`, `timer_focus`, their
saved keys now dropped as unknown) and About's `about-offline` note are gone; a gate in
`scripts/gates.sh` checks that every text id the code asks for exists in `seraphim.ftl`
and every id there is named in the code (it found the unused `show-black`, and it reads
an id on the line after `t_args(`). Show panel: header Pin, Dock / Float, ×; Media's fits
Fit, Cover, Stretch, Tile, with X, Y and S hidden in Stretch and R last, and Freeze for a
playing camera; the Timer's −1 / −5 off at 1:00 / 5:00 or less (`Clock::can_take_off`)
and Heads Up, Time's Up, Overtime off in Clock mode; a tile's Show square outlined
whenever it shows something. Black / white grounds for Media and the Timer
(`Screen::media_white`, `timer_white`, `background_rgb`, `ink`: white digits turn black on
white; a playing video's player takes the ground too, `VideoSpec::white`); Preview switched on puts the empty sections in Preview (`Show::preview_empty`);
undocking floats the panel on the main window's monitor, placed afresh each time
(`placement::float_panel`); a new mask color restacks its bars. Needs checking on
Windows: all of it, and whether masks still show under media or the timer. Widget: Show
squares and the audience's red border on its tiles; the buttons' band kept clear of the
tiles; transparent until hovered (`window.widget_transparent`, off by default, under App
Windows; the window is made see-through only when it's on at start); the exit tip names
Ctrl+Shift+click. Frame rates: 5 and 10 fps gone; the widget has Adaptive, its default
(`preview.widget_fps_adaptive`); a saved 5 or 10 reads as Adaptive. Canvas: a selected
audience monitor keeps its red border and its number square turns red; the main /
audience mark shows the hand; Pixels / Physical is an icon with its name in the tip; the
volume's ▾ has no hover background; soundboard volume changes glide
(`music::level::VOLUME_GLIDE_S`, sounds and music alike). Settings: Safety is now
History; Mouse comes before Shortcuts; Debug's warnings and the last crash come right
after the version lines; Pause When Minimized or in the Tray is gone (previews always
pause; `preview.pause_when_hidden` is retired); the update channel follows the build
(`update::BuildKind` from CI's `RELEASE_TAG`: a pre-release tag starts on Pre-release, a
release on Stable, an untagged build never checks and shows Development) until one is
picked by hand (`window.update_channel_picked`); Seraphim's folder with Open Folder under
it. The unfolded changelog scrolls in a box of its own and is brought to the top; Maximize Apps folds like it; toggles slide only just after a click (their id
is their place in the page, which shifted when the changelog opened, so a toggle slid
from another's state). Manage Profiles: Update from Current is gone; Save (into the
selected profile) left of Duplicate; Save as New Profile, the toolbar's + with a label,
where Update was; each display's Arrangement column says Extend and its position, or
Duplicate of another. Tooltips: the panic button, a tile's blackout eye, Quit and the widget
buttons end with their keys from the keymap (`tip_with_keys`); the Timer's Start and Reset
add a global key set for them in Settings. With one camera listed, the camera button
turns it on and off (no ▾, no list; the cameras are listed again on each click, the first
click still opens the list). The mute button already showed the waveform only while the
output's peak is above silence; the Table's Sound cell now shows the plain speaker, not
flat bars, when nothing plays. Holding a Show square (canvas or widget) clears what waits
in Preview on that screen (`Screen::clear_preview`: Reset on each section in Preview; the
Live ones and the screen stay). A playing playlist on the soundboard stops on a click and
goes to its next entry on a double-click (`playlist::press_by`); the keys are unchanged.
The click / double-click / hold timing is in core (`clicks::ClickTimer`, `HoldTimer`),
tested with timestamps; `widgets::single_or_double` and `long_press` use it. Combination
tests (`seraphim-core/tests/show_combinations.rs`): media (picture, video, camera), masks,
the timer and patterns together, in Preview and Live; masks over media and the timer,
a section's Clear leaving the others, Live swaps, the hold clear, and no screen changing
another's. The PREVIOUS POSITION outline carries the monitor's number, name, and model
and size; the bottom bar's queued count is a circle, Apply a plain button with an accent
outline, and History off with no history. Review fixes: a Pre-release channel saved by
an earlier version counts as picked by hand; Check for Updates is off in a development
build (its tip says why); a Show square's hold only works when something waits in
Preview. Bars: the bottom bar as tall as the toolbar (50); Graphical / Tabular one width;
the gear a real button. Notices there are one dot (`widgets::notice`): after the version, on the gear, on Devices. Bottom bar: Undo · Redo ·
Queue · Discard · Apply (over the Inspector, Discard an icon between Queue's and Apply's
halves), History centred under the soundboard; with the Inspector closed only Identify
and the status. The Inspector's header is laid out as the tile's (title font, mark and
`specs::identity` under the name); its line two reads port, then graphics card. Left of
§0 to build: nothing. Also built since: Seraphim's own window an outline and ꙮ on the
previews, no grey box, and the floating Show panel outlined too (`panel_rect`); the
floating panel let go against a monitor's side takes its full height
(`placement::snap_to_side`); a pinned panel keeps its preview rate, Seraphim in the
background or minimized; Media White round a playing video (`VideoSpec::white`). All of
§0 needs checking on Windows. Since: Settings → Show → Video Player (Auto, mpv, Windows;
`VideoPlayer`, `video::uses_mpv`), the choice saying what it ends up as ("Auto (mpv)",
"mpv (not found)") and an mpv row saying where it was found (`video::mpv_place`) with
its folder, or how to get it; mpv is looked for again on a worker a moment after
Settings opens and when Video Player is opened, and (only while it isn't found) when a
video, link or camera is chosen or the Show panel's Media section comes into view, and
when Seraphim comes back to the front with Settings open, and a playing video moves to the player
that applies (`VideoSpec::mpv`). The file dialogs run on a worker with
no owner window, so the main window and the Show panel stay usable while they're open;
the dialog is kept on top, and Choose again brings it forward.

**Also in v0.4.8, the updater (plan-next §A, built, Linux-checked only):** Update
in the update notice downloads the release zip over WinHTTP, checks GitHub's SHA-256 for
it, its build-provenance attestation (`update::attest`, offline against Sigstore's keys;
tested on v0.4.7-beta's real one) and the zip (`update::unzip`), and stages it;
Install and Restart swaps the release's files in (`update::install`, journalled, undone
if the new copy doesn't confirm within 60 s) and hands over; Settings → About offers Go
Back. Needs checking on Windows with two published releases (TESTING.md, Updater). Built
as v0.4.8 (the version bumped and its CHANGELOG written for the `v0.4.8-beta` build).

## Working

| Milestone | State |
| --- | --- |
| M0 Scaffold | Done |
| M1 Read-only inspector | Done (CCD + EDID + DXGI, canvas, table, specs, Identify, hot-plug); docks and adapters told from the connector, the EDID and the device tree — untested on Windows |
| M2 Live previews | Done (WGC, rate/size control; 8-bit for every screen, only changed regions read back and uploaded — untested on Windows) |
| M3 Editing | Staging, drag/snap/guides/nudge, inspector and table edits, history list and Undo (stages the earlier setup). **Apply and keep-or-revert are built but behind the app's `apply` feature, off by default**, untested on hardware. |
| M4 Hardware | DDC/CI read-only, no DDC writes. Scale: staged from the inspector, table and profiles, applied (Apply builds) through Windows' own DPI-scale request with keep-or-revert — untested on Windows. SDR white level read-only. |
| M5 / M5b | Profiles (save, load, manage, import/export, trash can in the bar; serial-first matching on any port; the active profile restored when its monitor reconnects — untested on Windows), nicknames, size override, test patterns, copy specs, mirroring read-only (changes only via Apply). Move-windows-on-apply not built. |
| M6 Window modes | Done (pin, widget, tray, global shortcuts, blackout) |
| M7 Interactive | Done in the Graphical view and the widget (widget untested on Windows); windows can be sent to another monitor |
| M8 Release | Settings, About, changelog, update check, CI zips with SHA-256 and provenance; GPL v3 (`licenses\LICENSE.txt`), `seraphim.exe--demo.bat` and `seraphim-cli.exe` in the download (one folder, no zip in a zip). No code signing, no v0.1.0 tag yet. |
| Extras | Crash and freeze reports (panics, unhandled exceptions with a watchdog, freezes of 5 s with the UI thread's stack, and Windows' own record for the rest, announced at the next start; untested on Windows), audio controls, demo mode (`--demo`, `--screenshots <dir>`), Find My Mouse, mouse between screens (low-level hook, only while on), own CPU/RAM readout, single instance — the last four untested on Windows. Start with Windows is a `Seraphim.lnk` in the user's Startup folder (no admin; removes the old HKCU Run value; written off the UI thread). Audio follows Windows' change callbacks (no polling; playback polled only while the equalizer shows), and the keyboard's volume keys step Seraphim's volume while it's focused (low-level hook, focus only) — all three untested on Windows |

Saved files: settings, history and profiles are never overwritten when they came from a
newer version, were unreadable, or couldn't be moved aside (docs/architecture.md,
"Persistence").

## Verification

- Development sessions run on Linux: `cargo test -p seraphim-core` and
  `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc`
  (with and without `--all-features`). The app and `seraphim-win` tests only run on Windows.
- CI (windows-latest) runs fmt, clippy (default features; a plain check without them), all tests and `cargo deny`,
  and on request builds the zip.
- Not verified: anything on real monitors since the last Windows run — see
  [`TESTING.md`](../TESTING.md).

## Remaining

- Test on Windows: demo mode first, then real monitors (TESTING.md checklist).
- Then switch Apply on (`apply` feature) and test it with care; then scale and DDC/CI writes.
- Move windows on apply; interactive mode in the widget; code signing. More EDIDs in the
  corpus as monitors turn up (TVs with HDMI 2.1 VRR, DisplayID-only).
- M9 automation: `seraphim-cli` (monitors [--ddc], watch [show], profiles, stage, validate, edid;
  JSON or `--format table`, exit codes
  2 usage / 3 not found / 4 failed / 5 refused; `--demo` tested on Linux, 10 tests) is in and
  ships in the zip. Untested on Windows: real monitors, DPI awareness, `validate` against
  SetDisplayConfig. No MCP server (dropped; PLAN.md, M9).

## Next action

Run the TESTING.md checklist on a Windows 11 machine, starting with
`seraphim.exe --demo`, then the real monitors, and record the results here. Then what's
left of the remote control's second release ([plan-next.md](plan-next.md) §2) is the one
feature left in the plan.
