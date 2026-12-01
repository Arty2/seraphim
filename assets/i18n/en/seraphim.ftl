# Seraphim — English UI text.
# Other languages are drop-in files at assets/i18n/<lang>/seraphim.ftl with the same ids.

app-name = Seraphim
app-tagline = See every connected monitor live, with what each one reports about itself.
app-tagline-2 = A show-control app for Windows 11 that embraces the desktop: screens, windows, clocks and cues.

## Toolbar

view-graphical = Graphical
view-tabular = Tabular
view-switch-tip = Switch view (Ctrl+T)
preview = Preview
preview-tip = Show previews (Ctrl+P)
interactive = Interactive
interactive-tip = Interact through previews (Ctrl+I)
fps-value = { $fps } FPS
fps-adaptive-value = { $fps } FPS ~
widget-fps-tip = The widget's frame rate
fps-tip = Preview frame rate. Adaptive slows screens where nothing changes, and speeds up at the first change.
session-problems-tip = This session: { $errors } error(s), { $warnings } warning(s). Open Settings → Debug to see them.
blackout-on-tip = Fade this monitor to black (clicks pass through); double-click: at once
blackout-off-tip = Fade this monitor back in; double-click: at once
blackout-paused-tip = Blackouts are hidden while Task Manager is open
minimize-blocked-tip = Can't minimize onto a blacked-out screen
window-admin-tip = { $title } (runs as administrator: Seraphim can't move or focus it)
update-available = { $tag } is available
update-available-tip = { $tag } is available: click for what's new
update-download = Download
set-check-updates = Check for Updates
set-check-updates-sub = Asks GitHub once a day for the latest version; nothing else is sent
settings-tip = Settings
inspector-tip = Inspector (Ctrl+J)
version-tip = What's new
minimize = Minimize
maximize = Maximize
restore = Restore
widget-mode = Widget mode
widget-mode-close-tip = Widget mode (close button)
widget-tip = Drag to move · double-click for the full window
widget-exit-tip = Back to the full window
quit = Quit

## Bottom bar

identify = Identify
identify-tip = Identify displays: their numbers stay on the screens until you click again or press Esc
identify-off-tip = Stop identifying displays (Esc)
# Under the name on a duplicate queued to extend, over a map of where it goes.
identify-extends = Extends here after Apply
profile-placeholder = Profile
profile-tip = Profiles
save = Save
save-tip = Save profile
history = History
history-empty = Applied changes you keep show here, each with Undo.
history-not-applied = Not applied yet
history-applied-at = Applied { $when }
history-profile = Loaded profile “{ $name }”
history-more = { $first } · +{ $count } more
undo = Undo
undo-tip = Queue the settings from before this change
undo-step-tip = Undo (Ctrl+Z): the last queued change, then applied ones
redo-step-tip = Redo (Ctrl+Y)
discard = Discard
staged = Queue
apply = Apply
confirm = Confirm
apply-tip = Apply the queued changes; you'll have a few seconds to keep or revert them
keep-title = Keep these display settings?
exit-title = Save before quitting?
exit-body-changes = { $count ->
    [one] 1 change to “{ $name }” isn't saved.
   *[other] { $count } changes to “{ $name }” aren't saved.
}
exit-body-setup = This setup isn't saved in a profile yet.
exit-discard = Quit without saving
keep-body = Reverting to the previous settings in { $seconds } s.
keep = Keep Changes
revert = Revert
apply-off-tip = Applying is switched off in this build until it has been tested on real hardware. Queued changes are only previewed.
staged-tip = Review the queued changes
discard-tip = Discard every queued change
apply-will-change = Apply will change
staged-empty = Nothing queued
unstage-tip = Remove this change
staged-position = Display { $n } → position { $x }, { $y }
staged-primary = Display { $n } → primary display
staged-mode = Display { $n } → { $mode }
staged-orientation = Display { $n } → { $orientation }
staged-scale = Display { $n } → { $scale } %
staged-hdr-on = Display { $n } → HDR on
staged-hdr-off = Display { $n } → HDR off
staged-mirror = Display { $n } → duplicate of { $of }
staged-extend = Display { $n } → extend
before = PREVIOUS
    POSITION
scale-fixed-tip = Windows doesn't offer other scales for this display, or a custom scale is set.

## Canvas, table and inspector

units-pixels = Pixels
units-physical = Physical
units-tip = Draw monitors by pixels or by physical size
canvas-reading = Reading displays…
canvas-none = No active displays found.
canvas-error = Couldn't read the displays: { $error }
tab-settings = Settings
tab-specs = Specs
inspector-empty = Select a monitor to see its settings.
copy = Copy
copied = Copied
copy-settings-tip = Copy this monitor's settings as Markdown
copy-specs-tip = Copy all specs as Markdown
spec-search-tip = Search specifications on DuckDuckGo
primary-tip = Primary display
sec-role = Role
k-primary = Primary Display
k-audience = Audience Screen
primary-toggle-tip = Make this the primary display (queued, like the ☐ before its name)
primary-toggle-on-tip = The primary display; make another one primary to change it
primary-toggle-pass-tip = The primary display; switch off to make the other monitor the primary
audience-toggle-tip = A screen the audience sees: red border, and kept out of risky changes (the same as double-clicking the mark before its name)
make-primary-tip = Not the primary display
status-unsaved-setup = Unsaved setup
status-displays = { $count ->
    [one] 1 display
   *[other] { $count } displays
}

col-name = Name
col-mirror = Duplicate
col-model = Model
col-sound = Sound
copy-all-tip = Copy all monitors' specs
copy-as-text = Copy as Text
copy-as-markdown = Copy as Markdown
col-brand = Brand
col-size = Size
col-resolution = Resolution
col-refresh = Refresh
col-scale = Scale
col-orientation = Orientation
col-hdr = HDR
col-bit-depth = Bit Depth
col-audience = Audience screens
col-id = ID
col-brightness = Brightness
col-contrast = Contrast
col-port = Port
col-graphics-card = Graphics Card

## Inspector: Settings tab

sec-connection = Connection
sec-mode = Mode
sec-display = Display
sec-physical-size = Physical Size
sec-color = Color
sec-monitor-hw = Monitor
k-ddc = DDC/CI
k-brightness = Brightness
k-contrast = Contrast
k-input = Input
ddc-none = Not available
ddc-none-tip = This monitor doesn't answer DDC/CI (usual for laptop screens and some TVs, docks and DisplayLink adapters, or when DDC/CI is off in the monitor's menu).
ddc-readonly-tip = Read from the monitor over DDC/CI. Changing it from Seraphim comes later.
ddc-write-tip = Drag to change it on the monitor (DDC/CI)
inputs-tip = Inputs: { $list }
input-vga = VGA
input-dvi = DVI
input-composite = Composite
input-svideo = S-Video
input-tuner = Tuner
input-component = Component
input-displayport = DisplayPort
input-hdmi = HDMI
input-usb-c = USB-C
k-graphics-card = Graphics Card
k-output = Output
k-resolution = Resolution
k-refresh-rate = Refresh Rate
k-orientation = Orientation
k-scale = Scale
k-diagonal-in = Diagonal (in)
k-width-height-cm = Width × Height (cm)
k-hdr = HDR
k-sdr-brightness = SDR Brightness

## Inspector: Specs tab

sec-identity = Identity
sec-panel = Panel
sec-color-capability = Color Capability
sec-link = Link
k-manufacturer = Manufacturer
k-model = Model
k-product-code = Product Code
k-serial = Serial
k-manufactured = Manufactured
k-size = Size
k-pixel-density = Pixel Density
k-native-mode = Native Mode
k-refresh-range = Refresh Range
k-bit-depth = Bit Depth
k-panel-bit-depth = Panel Bit Depth
k-color-space = Color Space
k-luminance = Luminance
k-gamut = Gamut
k-hdr-formats = HDR Formats
k-adapter = Adapter
k-monitor-input = Monitor Input
k-through = Through
link-direct = Straight to the graphics card (as far as Windows can tell)
link-usb-graphics = A dock or USB display adapter (USB graphics)
link-usb-graphics-named = { $device } (USB graphics)
link-usb-tunnel = USB4 or Thunderbolt: a dock, hub or USB-C cable
link-converter = A { $from } to { $to } adapter, or a dock port that converts
k-device = Device
k-color-format = Color Format
k-bits-per-channel = Bits per Channel
k-dsc = DSC
raw-edid = Raw EDID · { $bytes } bytes · v{ $version }
raw-edid-cta = Raw EDID · { $bytes } bytes · v{ $version } + CTA-861
raw-edid-none = No EDID available
manufactured-week = { $year }, week { $week }
model-year = Model year { $year }
not-reported = Not reported
unknown = Unknown
on = On
off = Off
not-supported = Not supported
vrr = VRR { $range }

orientation-landscape = Landscape
orientation-portrait = Portrait
orientation-landscape-flipped = Landscape (Flipped)
orientation-portrait-flipped = Portrait (Flipped)

output-vga = VGA
output-dvi = DVI
output-hdmi = HDMI
output-displayport = DisplayPort
output-edp = Built-in (eDP)
output-usb-c = USB-C DisplayPort
output-internal = Built-in
output-miracast = Miracast
output-indirect = USB / Indirect
output-virtual = Virtual
output-other = Other

## Settings window

settings-title = Settings
settings-search = Search settings
settings-search-clear = Clear the search
settings-search-none = No setting matches.
changelog-show = Show the changelog
changelog-hide = Hide the changelog
settings-saved = Changes save automatically
reset-defaults = Reset Defaults
reset-defaults-again = Click Again to Reset
close = Close
nav-preview = Preview
nav-canvas = Canvas
nav-safety = Safety
nav-window = Window & Tray
nav-profiles = Profiles
nav-shortcuts = Shortcuts
nav-about = About
nav-find-mouse = Mouse
nav-show = Show
show-windows-heading = Other Apps' Windows
nav-debug = Debug

set-background = When Seraphim Is in the Background
set-background-sub = When another window is in front, or Seraphim isn't the active window
bg-keep = Keep Frame Rate
bg-drop = Drop to 1 fps
bg-pause = Pause
set-pause-hidden = Pause When Minimized or in Tray
set-quality = Preview Quality
set-quality-sub = Higher uses more of the graphics card
quality-low = Low
quality-balanced = Balanced
quality-high = High
set-cursor = Pointer in Previews
set-cursor-sub = Larger draws it as big as it is over a window; Actual shrinks it with the preview
cursor-larger = Larger
cursor-actual = Actual
cursor-off = Off
set-overlays = Overlays on Previews
set-overlays-sub = A screen's pattern, clock, picture or mask on its tile: see-through, so the windows behind show, or solid
overlays-translucent = Translucent
overlays-opaque = Opaque
set-widget-fps = Widget Mode Frame Rate
set-snap = Snap to Edges and Centers
set-snap-sub = Monitors always touch; this also lines up their edges and centers
set-guides = Show Alignment Guides While Dragging
set-nudge = Nudge Step with Shift
set-nudge-sub = Arrow keys move a monitor 1 px; with Shift, this far
px-value = { $px } px
set-countdown = Keep-or-Revert Countdown
set-countdown-sub = At least 15 s
seconds-value = { $s } s
set-confirm-scale = Confirm Before Changing Scale
set-confirm-scale-sub = Changing the scale uses a Windows feature that Microsoft doesn't document
set-confirm-disable = Confirm Before Disabling a Display
set-history = Keep Applied Changes for Undo
history-last = Last { $n }
history-off = Off
set-clear-history = Clear History on Exit
set-warn-audience = Ask Before Moving a Window onto an Audience Screen
set-warn-audience-sub = For screens marked as audience screens. Hold Shift as you drop to skip the question.
confirm-send-title = Onto an audience screen?
confirm-send-body = The audience will see this window.
confirm-send = Move It There
confirm-apply-title = Change an audience screen?
confirm-apply-body = Applying changes a screen the audience sees: it may go blank for a moment, or move.
set-autostart = Start with Windows
set-autostart-sub = Seraphim starts in the tray, out of the way
set-remember-geometry = Remember Size and Position
set-hide-capture = Hide from Screen Captures
set-hide-capture-sub = Leave Seraphim out of screenshots and screen recordings
check-updates = Check for Updates
check-updates-tip = Check now for a newer version
check-updates-off-tip = Update checks are off (Window & Tray)
update-checking = Checking…
update-up-to-date = Up to Date
set-fade = Fade Time
set-fade-sub = How long fades take: new patterns and pictures, a click on an eye, mute, and volume changes
fade-secs = { $s } s
set-close-widget = Switch to Widget Instead of Closing
set-accent = Accent Color
set-accent-sub = Seraphim's cyan, or the color Windows uses
accent-cyan = Cyan
accent-windows = Windows
set-folder = Settings Folder
set-folder-sub = Where seraphim.conf and profiles\ are kept
open-folder = Open Folder
import = Import…
export-all = Export All…
set-store-ddc = Save Monitor Brightness and Contrast
set-store-ddc-sub = The default for new profiles
set-store-input = Save Monitor Input
set-match-by = Match Monitors By
match-model-serial = Model + Serial
match-model = Model Only
shortcuts-global = Global
shortcuts-app = In Seraphim
sc-toggle-widget = Toggle Widget Mode
sc-identify = Identify Displays
sc-find-mouse = Find My Mouse
sc-panic = Black Out the Audience Screens
sc-blackout-here = Black Out the Screen Under the Pointer
sc-clock-start = Start / Pause the Countdown
sc-clock-reset = Reset the Countdown
sc-clock-sub = Works on the Show panel's monitor. Use Ctrl, Alt or Win with a key; leave it empty for none.
sc-clock-same = Start / Pause and Reset need different keys.
sc-not-a-shortcut = Not a shortcut: it needs Ctrl, Alt or Win and a key
find-mouse = Find My Mouse
find-mouse-sub = Shows a ring on the previews where the pointer is. A click or any key hides it. Its shortcut is under Shortcuts.
find-mouse-ctrl = Double-Tap Ctrl
find-mouse-ctrl-off = Off
find-mouse-left-ctrl = Left Ctrl
find-mouse-right-ctrl = Right Ctrl
find-mouse-shake = Shake to Locate
find-mouse-shake-sub = Shake the mouse back and forth to show the ring.
find-mouse-distance = Shake Distance
find-mouse-distance-sub = Lower reacts to smaller shakes. Too low, and ordinary quick moves show the ring.
find-mouse-px = { $px } px
find-mouse-screen = On the Screen
find-mouse-screen-sub = Also show a ring around the real pointer when you can't see the previews.
find-mouse-when-hidden = When Seraphim is hidden
find-mouse-never = Never (previews only)
mouse-edges = Mouse Assist
mouse-edges-sub = Where monitor edges don't line up, the pointer gets stuck. This moves it to the nearest point on the next monitor instead.
mouse-edges-off = Off (stop at the edge)
mouse-edges-bridge = Carry across
mouse-edges-wrap = Carry across and wrap around
window-keys = More Keystrokes
window-keys-sub = Shown in a window's right-click menu, after F11, Shift+F5 and Ctrl+L.
window-keys-bad = Not keystrokes: { $keys }
window-run-on-send = Run It When Sent to Another Monitor
window-run-on-send-sub = When you drop a window on another tile, send its app's double-click keystroke there.
window-apps = Apps and Their Keystrokes
window-apps-sub = What a double-click on an app's window does: send a keystroke, or maximize the window.
window-apps-remove = Remove (its windows then maximize on double-click)
window-apps-add = Add
window-apps-presets = Add Presets
window-apps-presets-tip = Put back the known apps you removed, keeping your own keystrokes
sc-view = Graphical / Tabular
sc-preview = Toggle Previews
sc-interactive = Toggle Interactive
sc-inspector = Toggle Inspector
sc-blackout-tile = Black Out the Screen Under the Pointer
sc-timer-start = Start / Pause the Countdown Under the Pointer
sc-timer-reset = Reset It
sc-timer-adjust = +10, −5, +1, −1 Minutes
sc-pin = Pin on Top
sc-widget-esc = Widget ↔ Full Window
sc-widget-toggle = Widget Mode and Back
sc-quit = Quit (asks first when something's unsaved)
sc-quit-click = Quit from the Widget or Close Button
sc-send-unasked = Move a Window onto an Audience Screen Without Asking
sc-sounds = Play a Soundboard Sound
shortcut-edit-tip = Click, then press the new keys (Esc cancels)
shortcut-press = Press keys…
shortcut-reset-tip = Back to the default
shortcut-needs-modifier = Needs Ctrl or Alt, so other apps keep their keys
shortcut-bad-key = Use a letter, digit, F-key, Enter, Space, Tab or an arrow
shortcut-taken = { $keys } is already used
sc-apply = Apply Queued Changes
sc-undo = Undo
sc-redo = Redo
about-changelog = Changelog
about-licences = GNU GPL v3 · IBM Carbon Icons (Apache-2.0)
about-offline = Seraphim uses the network only to check for new versions.
about-credit = Dialectic Acheiropoieton of Heracles Papatheodorou and Claude
debug-sub = Details for bug reports. Nothing here leaves this computer unless you copy it.
debug-copy-tip = Copy debug information
debug-show-usage = Show Seraphim's CPU and Memory Use
debug-show-usage-sub = Two small lines in the toolbar, after the gear.
usage-tip = Seraphim's own use: CPU (share of all cores) and memory
usage-cpu = CPU { $pct }%
usage-ram = RAM { $mb } MB

## Profiles

save-as-tip = Save as a new profile
no-profiles-menu = No saved profiles yet
manage-profiles = Manage Profiles…
status-matches-profile = Current layout matches profile
status-unsaved-changes = { $count ->
    [one] 1 unsaved change
   *[other] { $count } unsaved changes
}
status-profile-missing = { $count ->
    [one] 1 monitor of “{ $name }” isn't connected
   *[other] { $count } monitors of “{ $name }” aren't connected
}
save-profile-as = Save Profile As
profile-name = Name
profile-save-failed = Couldn't save the profile “{ $name }”
profile-delete-failed = Couldn't delete the profile “{ $name }”
cancel = Cancel
manage-profiles-title = Manage Profiles
duplicate = Duplicate
delete = Delete
delete-again = Click again to delete
update-from-current = Update from Current
load-profile = Load Profile
load-profile-later = Loading a profile arrives with editing
profile-all-connected = { $count ->
    [one] The monitor in this profile is connected
   *[other] All { $count } monitors in this profile are connected
}
profile-n-missing = { $count ->
    [one] 1 monitor in this profile isn't connected
   *[other] { $count } monitors in this profile aren't connected
}
profile-desc = { $count ->
    [one] 1 display
   *[other] { $count } displays
}
profile-desc-current = current
profile-desc-missing = { $count } missing
stored-settings = Stored settings
stored-layout = Layout & Primary
stored-mode = Resolution & Refresh
stored-orientation = Orientation
stored-scale = Scale
stored-hdr = HDR & SDR Brightness
stored-ddc = Monitor Brightness & Contrast
stored-input = Monitor Input
displays = Displays
col-bright-contrast = Bright / Contrast
not-connected = not connected
no-profiles-yet = No saved profiles yet. Save the current setup with Save in the bottom bar.

## Nicknames and physical size

nickname-tip = Set a nickname
nickname-hint = Nickname (empty for the model name)
size-reset-tip = Back to the size the monitor reports

## Test patterns
pattern-window-title = [ { $n } ] { $name }
pattern-pin-tip = Keep the Show panel above other windows
pattern-unpin-tip = Let other windows cover the Show panel
pattern-pin-docked-tip = Float the Show panel in a window of its own, above other windows
show-panel-pick-tip = Another monitor (it's selected, and the panel follows)
show-stage = Preview
show-live = Live
show-waiting-tip = In Preview: { $what }
show-black = Black
show-paused = PAUSED
show-stage-tip = Preview: set this section up without it showing (Shift+Space over the section)
show-live-tip = Live: the screen shows this section (Shift+Space over the section)
show-stage-all-tip = Put every section in Preview: the screen shows none of them
show-live-all-tip = Put every section Live
show-live-off-tip = Live: click to put every section back in Preview
show-black-tip = Fade this screen to black
show-black-on-tip = This screen is black: click to fade back
pattern-dock-tip = Dock beside the Inspector
pattern-float-tip = Float in a window of its own
pw-clock = Timer
pw-start = Start
pw-pause = Pause
pw-reset = Reset
pw-message-hint = A message under the numbers
pw-media = Media
pw-typed-hint = 15 or 18:30
pw-typed-bad = Up to 3 digits for minutes, or 4 for a 24-hour time (1830)
typed-minutes = { $n } min — Enter to start
typed-until = Until { $time } — Enter to start
typed-bad = { $typed } — minutes (up to 3 digits) or a time (4 digits)
pw-stop-tip = Stop: the screen fades to black, then the video comes off it
pw-loop-tip = Loop (videos)
pw-mute-tip = Mute (videos)
pw-video-volume-tip = The video's own volume: 100 % as it is, up to 200 % for a quiet one (with mpv; Windows' own player stops at 100 %). Changes fade over the Fade Time.
pw-play-tip = Play the video (Space on its screen)
pw-pause-tip = Pause the video (Space on its screen; ← → seek, with Shift further)
fit-stretch = Stretch
pw-scale-tip = The picture's size, percent of its fit (double-click: 100 %)
pw-no-camera = No Camera
pw-camera-tip = A camera's picture as the media (played by mpv)
pw-camera-mpv-tip = Cameras play with mpv: put mpv.exe beside Seraphim (or on PATH)
pw-cameras-looking = Looking for cameras…
pw-cameras-none = No cameras found
pw-link-hint = Paste a video link (YouTube …), then Enter
pw-link-tip = A web video as the media, by its link: played by mpv through yt-dlp
pw-link-mpv-tip = Links play with mpv: put mpv.exe beside Seraphim (or on PATH)
pw-link-ytdlp-tip = Links need yt-dlp: put yt-dlp.exe beside Seraphim or mpv (or on PATH)
pw-link-bad = A link starts with https:// and names a site
pw-rotate-tip = Turn it a quarter turn clockwise (right-click: back). Windows' own video player doesn't turn videos; mpv does
pw-offset-tip = Moved from the center, in the screen's pixels (double-click: centered)
drop-here = Show it here
sound-empty = Empty: click to choose a sound, or drop one here
sound-tip = { $name } (Ctrl+{ $n }; Ctrl+Shift+{ $n } stops; Ctrl+0 stops any)
sound-playlist-tip = Playlist { $name } (Ctrl+{ $n }: start, then next; Ctrl+Shift+{ $n }: back, a stream stops; Ctrl+0 stops any)
sound-now = Playing: { $entry }
sound-playlist-not-text = { $name } isn't a playlist Seraphim can read: it isn't text
sound-playlist-empty = { $name } has nothing to play: no files or streams are listed in it
sound-playlist-unread = { $name } couldn't be read: { $error }
sound-stream-stopped = The stream stopped: { $name }
sound-failed = Can't play { $name }: { $error }
sound-no-start = { $name } didn't start playing
sound-not-saved = { $name } couldn't be added: Seraphim can't write to { $folder } ({ $error }). Move the Seraphim folder somewhere you can write to, such as Documents
sound-volume-tip = The soundboard's volume
pw-masks = Masks
pattern-file-not-svg = { $name } isn't an SVG: it's a { $found } file inside. This pattern shows black until it's replaced
pattern-file-unknown = { $name } isn't an SVG (its contents aren't a drawing). This pattern shows black until it's replaced
media-not-picture = { $name } isn't a picture Seraphim can show: it's a { $found } file inside
media-not-video = { $name } isn't a video Seraphim can play: it's a { $found } file inside
media-unknown-content = { $name }: its contents aren't a picture or video Seraphim knows, whatever its name says
media-unreadable = { $name } couldn't be shown: { $error }
pw-patterns = Patterns

pattern-tip = Open the Show panel: a test pattern, picture, timer or mask
show-button-tip = Show panel: the timer, media, masks and patterns of the selected screen
show-square-tip = What this screen shows (click for the Show panel)
pattern-on-tip = Test pattern: { $name } (click to change or close)
pattern-none = None
pattern-bars = Color Bars
pattern-white = White
pattern-black = Black
pattern-grey = Gray 50%
pattern-grid = Grid
pattern-outline = Outline
pattern-sync = Sync
pattern-no-image = No picture chosen
pattern-choose = Choose…
pattern-reveal = Show the picture or video in its folder
pw-media-show-tip = Show it on the screen
pw-media-hide-tip = Take it off the screen
pw-mask-same-tip = The screen already has this shape
pw-mask-custom-hint = 1.85:1
pw-mask-custom-tip = A shape of your own (like 1.85:1 or 21:9); Enter applies it
pw-mask-black-tip = The bars are black: click for white
pw-mask-white-tip = The bars are white: click for black
pw-bells-off-tip = Time's Up: ring the three bells when the countdown reaches zero
pw-bells-on-tip = The three bells ring when the countdown reaches zero (click to stop that)
pw-chime-off-tip = Heads Up: ring the ding when the countdown turns orange
pw-chime-on-tip = The ding rings when the countdown turns orange (click to stop that)
pw-fade-on-tip = At zero the screen fades to black and the count stops (click: count on in overtime instead)
pw-set = Set
pw-clear = Clear
pw-clear-tip = Take the timer away, and type a new one
pw-set-tip = Minutes (15), or a time to count down to (1830 or 18:30); Enter sets it too
pw-mode-timer = Timer
pw-mode-timer-tip = A countdown shows; click for the clock
pw-mode-clock = Clock
pw-mode-clock-tip = The clock shows; click for the countdown
pw-heads-up = Heads Up
pw-times-up = Time's Up
pw-overtime = Overtime
pw-fade-out = Fade Out
pw-overtime-tip = At zero the countdown goes on, in red (click: fade the screen to black instead)
pw-more-tip = { $min ->
    [one] One minute more
   *[other] { $min } minutes more
}
pw-less-tip = { $min ->
    [one] One minute less
   *[other] { $min } minutes less
}
pw-message-send = Send
pw-message-send-tip = Show this message under the numbers (Enter)
pw-message-hide = Hide
pw-message-hide-tip = Take the message off the screen
fit-tile = Tile
fit-fit = Fit
fit-cover = Cover

## Audio

speakerless-tip = This monitor says it has no speakers: the sound may go nowhere.
audio = Audio
audience-tip = Mark as a screen the audience sees: double-click its number or its mark
audience-on-tip = The audience sees this screen; double-click its number or its mark to unmark
audience-hold-tip = Double-click to mark it as a screen the audience sees; hold to make it the primary display
audience-hold-off-tip = An audience screen: double-click to unmark; hold to make it the primary display
panic-all-tip = Fade every screen to black (double-click: at once)
panic-audience-tip = Fade the audience screens to black (double-click: at once)
panic-off-tip = Fade every screen back in (double-click: at once)
bring-windows-here = Bring All Windows Here
minimize-all = Minimize All
restore-all = Restore All
win-front = Bring to Front
win-back = Send to Back
win-maximize-restore = Maximize / Restore
win-send-keys = { $keys }
win-preferred-tip = What a double-click does for this app
win-borderless = Borderless
win-restore = Restore
win-on-top = Always on Top
win-maximize = Maximize
win-minimize = Minimize
win-close = Close
hint-interactive = Drag to move / Click to focus / Double-Click to maximize
volume-tip = Volume (← → to adjust, Shift for 10 %)
volume-value = { $pct } %
output-tip = Sound output
mute-tip = Mute
unmute-tip = Unmute
out-monitors = Monitors with Speakers
out-others = Other Audio Devices
monitor-speakers = Monitor speakers
bluetooth = Bluetooth
external-output-tip = Sound plays on { $name }
monitor-output-tip = Sound plays on this monitor
monitor-has-speakers-tip = Has speakers (not the current output)

## Duplicating

mirrored-on = Duplicated on { $n }
mirror-at = DUPLICATE @ { $n }
k-mirror = Duplicate
k-join = Join With
k-overlap = Overlap
k-gap = Gap
k-seam = Seam Line
k-desktop-overlap = Desktop Too
join-tip = Treat this monitor and the one beside it as one screen: windows maximize across both, and patterns, pictures, clocks and masks cover both. Only monitors that touch along a whole edge (the same height side by side, or the same width stacked) are listed. Windows still sees two monitors.
join-none-tip = No monitor touches this one along a whole edge with the same height (side by side) or width (stacked).
overlap-tip = For projectors that blend their edges: how much picture both show at the seam, in pixels or as a percentage of the two screens together. 0 for a plain join.
gap-tip = For monitors with frames: how much picture lies hidden behind the two frames at the seam, in pixels or as a percentage of the two screens together, so the picture carries on straight across them. Measure the frames, or turn it up until a line across the seam looks straight. 0 for a plain join.
seam-tip = A dashed line at the seam on the screens themselves (the canvas always shows it). Off by default, as the audience would see it.
desktop-overlap-tip = The desktop and apps carry across the seam too, as Seraphim's own pictures do: the second screen (right or lower) shows a live copy of the desktop moved over by the overlap (its first strip repeating the first screen's last) or by the gap (the strip behind the frames left out). Its own far strip goes unseen or black. Apps run once; on that screen, the pointer and clicks are where Windows has them, the overlap's or gap's width away from the picture.
joined-with = JOINED @ { $n }
mirror-none = None

## Changelog

changelog-older = Older Releases

## Tray

tray-tip = Seraphim
tray-open = Open Seraphim
tray-widget = Widget Mode
tray-minimize = Minimize
tray-settings = Settings…
tray-exit = Exit

## Errors

unsupported-windows-title = Seraphim
unsupported-windows = Seraphim needs Windows 11 24H2 or later. This PC is running build { $build }.

## Messages for errors and file dialogs (app/src/messages.rs)
filter-pictures = Pictures
filter-videos = Videos
filter-media = Pictures and videos
filter-sounds = Sounds
video-failed = This video can't play
video-failed-detail = Neither mpv nor Windows could play it. Windows plays MP4 (H.264) on its own, and HEVC, VP9 or AV1 once their codec extensions are installed from the Microsoft Store. For everything else, install mpv (mpv.io) and put mpv.exe on PATH or beside seraphim.exe.
err-no-data-folder = Seraphim couldn't find your application data folder.
err-no-window = Seraphim couldn't open its window.
filter-profiles = Seraphim profiles
err-profile-json = This isn't a Seraphim profile ({ $detail }).
err-profile-newer = A newer Seraphim made this profile. Update Seraphim to open it.
err-profile-in-the-way = A file for this profile name is already there and can't be read (perhaps a newer Seraphim's). Move it away or pick another name.
err-apply-query = Couldn't read the display setup ({ $detail }).
err-apply-invalid = Windows can't use this setup (error { $code }).
err-apply-failed = Windows couldn't apply the setup (error { $code }).
err-apply-missing = A display is no longer connected.
err-apply-topology = This duplicate setup isn't possible (a duplicate of a duplicate, or no free source).
err-apply-cross-adapter = Windows can't duplicate across two graphics cards.
bits-value = { $n }-bit
