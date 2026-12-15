# Seraphim — English UI text.
# Other languages are drop-in files at assets/i18n/<lang>/seraphim.ftl with the same ids.

app-name = Seraphim
app-tagline = See every connected monitor live, and what each one says about itself.
app-tagline-2 = A show-control app for Windows 11 that embraces the desktop. Easy to use, yet capable.

## Toolbar

view-graphical = Layout
view-tabular = Table
view-switch-tip = Switch between the picture view and the table view
preview = Preview
preview-tip = Show live previews of the screens
interactive = Interactive
interactive-tip = Use the screens through their previews
fps-value = { $fps } FPS
fps-adaptive-value = { $fps } FPS ~
widget-fps-tip = How many times a second the widget's previews update
fps-tip = How many times a second the previews update. Adaptive slows down screens that don't change, and speeds up as soon as they do.
session-problems-tip = Since Seraphim started: { $errors } error(s) and { $warnings } warning(s). See them in Settings → Debug.
blackout-on-tip = Fade this monitor to black. Clicks still reach the windows under it. Double-click to do it at once.
blackout-off-tip = Fade this monitor back in. Double-click to do it at once.
blackout-others = Black Out All Other Screens
blackout-others-off = Show All Other Screens
blackout-paused-tip = Blackouts are hidden while Task Manager is open.
minimize-blocked-tip = You can't minimize onto a screen that is blacked out.
window-admin-tip = { $title } runs as administrator, so Seraphim can't move it or bring it to the front.
update-available = { $tag } is available
update-available-tip = { $tag } is available. Click to see what's new.
update-download = Update
update-page-tip = Open the release page on GitHub
update-downloading = Downloading…
update-downloading-pct = Downloading… { $pct }%
update-install = Install and Restart
update-retry = Try Again
update-restarting = Restarting…
update-manual = This release can't be installed from here. Download it from its page.
update-ready = Downloaded and checked: its hash and its build record match GitHub's. Install and restart? Your settings and the show are saved first, and the version you have now is kept to go back to.
update-refused-no-zip = This release has no download for this PC.
update-refused-network = The download failed. Check the connection and try again.
update-refused-hash = Refused: the download doesn't match the hash GitHub lists for it.
update-refused-no-attestation = Refused: GitHub has no build record for this download.
update-refused-other-builder = Refused: the download wasn't built by Seraphim's own release workflow.
update-refused-other-file = Refused: the build record is for another file.
update-refused-attestation = Refused: the download's build record doesn't check.
update-refused-truncated = Refused: the download is incomplete. Try again.
update-refused-zip = Refused: the download is damaged or holds something it shouldn't.
update-refused-folder = Seraphim's folder can't be written to, so it can't update itself here. Download the update from its page.
update-swap-failed = The update couldn't be put in place (a file may be in use). Nothing was changed.
update-did-not-start = The new version didn't start, so Seraphim went back to this one.
update-undo-failed = The new version didn't start, and its files couldn't all be put back. Download Seraphim again from its page.
update-rollback-failed = The previous version couldn't be put back.
update-rollback-restart = The previous version is back, but it didn't start. Start Seraphim again.
update-go-back = Revert to { $version }
update-go-back-tip = Puts the version you had before the last update back, and restarts into it.
set-previous-version = Previous Version
set-previous-version-sub = Stored locally by the last update.
set-previous-version-updated = Updated to { $tag }. The version before it is kept.
set-video-player = Video Player
set-video-player-mpv-sub = mpv plays videos, web links and cameras.
set-video-player-auto-windows-sub = mpv isn't found, so Windows' own player plays. With mpv, web links play too, and videos turn and play louder than 100%.
set-video-player-missing-sub = mpv isn't found, so Windows' own player plays until it is.
set-video-player-windows-sub = Windows' own player, even with mpv installed: web links don't play, and videos don't turn or play louder than 100%.
video-player-auto-mpv = Auto (mpv)
video-player-auto-windows = Auto (Windows)
video-player-mpv = mpv
video-player-mpv-missing = mpv (not found)
video-player-windows = Windows
set-mpv = mpv
mpv-place-beside = Found beside Seraphim.
mpv-place-folder = Found in { $folder }, beside Seraphim's folder.
mpv-place-path = Found on PATH.
mpv-place-none = Not found. Put mpv.exe beside seraphim.exe, unpack mpv into a folder beside Seraphim's, or install it so it's on PATH. Seraphim looks again when Settings opens, when you come back to it with Settings open, and when you open Video Player.
mpv-get = Get mpv
mpv-get-tip = Opens mpv's download page in your browser
set-check-updates = Check for Updates Automatically
set-check-updates-sub = Asks GitHub for the newest version once a day.
settings-tip = Settings
inspector-tip = Inspector
on-air-tip = { $count ->
    [one] One screen shows something. Click for the Show panel.
   *[other] { $count } screens show something. Click for the Show panel.
}
version-tip = What's new
minimize = Minimize
maximize = Maximize
restore = Restore
widget-mode = Widget mode
widget-mode-close-tip = Switch to widget mode (instead of closing)
widget-tip = Drag to move it. Double-click for the full window.
widget-exit-tip = Back to the full window. Ctrl+Shift+click quits Seraphim.
quit = Quit

## Bottom bar

identify = Identify
identify-tip = Show each display's number on its screen. Click again or press Esc to hide them.
identify-off-tip = Hide the display numbers (Esc)
# Under the name on a duplicate queued to extend, over a map of where it goes.
identify-extends = Extends here after Apply
profile-placeholder = Profile
profile-tip = Profiles
save = Save
save-tip = Save profile
history = History
history-empty = Changes you apply and keep are listed here. Each one can be undone.
history-not-applied = Not applied yet
history-applied-at = Applied { $when }
history-profile = Loaded profile “{ $name }”
history-more = { $first } · +{ $count } more
undo = Undo
undo-tip = Queue the settings from before this change
undo-step-tip = Undo: first the last queued change, then the applied ones
redo-step-tip = Redo
discard = Discard
staged = Queue
apply = Apply
apply-tip = Apply the queued changes. You then have a few seconds to keep them or go back.
keep-title = Keep these display settings?
exit-title = Save before quitting?
exit-body-changes = { $count ->
    [one] 1 change to “{ $name }” isn't saved.
   *[other] { $count } changes to “{ $name }” aren't saved.
}
exit-body-setup = This setup isn't saved in a profile yet.
exit-discard = Quit without saving
keep-body = Going back to the old settings in { $seconds } s.
keep = Keep Changes
revert = Revert
apply-off-tip = Applying is turned off in this version until it has been tested on real monitors. Queued changes are only shown in the preview.
staged-tip = See the queued changes
discard-tip = Throw away all queued changes
apply-will-change = Apply will change
staged-empty = Nothing queued
unstage-tip = Remove this change
staged-position = { $n } → position { $x }, { $y }
staged-primary = { $n } → primary display
staged-mode = { $n } → { $mode }
staged-orientation = { $n } → { $orientation }
staged-scale = { $n } → { $scale } %
staged-hdr-on = { $n } → HDR on
staged-hdr-off = { $n } → HDR off
staged-mirror = { $n } → duplicate of { $of }
staged-extend = { $n } → extend
staged-forget = { $n } → out of “{ $profile }”
staged-relocate = { $n } → moved in “{ $profile }”
before = MOVED
    POSITION
scale-fixed-tip = Windows doesn't offer other scales for this display, or a custom scale is set.

## Canvas, table and inspector

units-pixels = Pixels
units-physical = Physical
units-tip = Draw the monitors by their pixels or by their real size
canvas-reading = Reading displays…
canvas-none = No active displays found.
canvas-error = Couldn't read the displays: { $error }
tab-settings = Settings
tab-specs = Specs
inspector-empty = Select a monitor to see its settings.
copy = Copy
copied = Copied
select-all = Select All
copy-settings-tip = Copy this monitor's settings as Markdown text
copy-specs-tip = Copy all of this monitor's details as Markdown text
spec-search-tip = Search for this model's details on DuckDuckGo
primary-tip = Primary display
sec-role = Role
k-primary = Primary Display
k-audience = Audience Screen
primary-toggle-tip = Make this the primary display. The change is queued, the same as ticking the box before its name.
primary-toggle-on-tip = This is the primary display. To change that, make another monitor the primary.
primary-toggle-pass-tip = This is the primary display. Switch this off to make the other monitor the primary.
audience-toggle-tip = The audience sees this screen. It gets a red border, and Seraphim asks before risky changes to it. Double-clicking the mark before its name does the same.
make-primary-tip = Not the primary display
status-unsaved-setup = Unsaved setup
status-displays = { $count ->
    [one] 1 display
   *[other] { $count } displays
}

toggle-on = On
toggle-off = Off
sort-tip = Sort by this column (click again to reverse)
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
ddc-none-tip = This monitor doesn't answer DDC/CI, the way Seraphim talks to a monitor. This is normal for laptop screens and some TVs, docks and USB display adapters. It can also be turned off in the monitor's own menu.
ddc-readonly-tip = Read from the monitor over DDC/CI. Changing it from Seraphim will come later.
ddc-write-tip = Drag to change it on the monitor (over DDC/CI)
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
link-direct = Graphics Card
link-usb-graphics = USB Graphics
link-usb-graphics-named = { $device } (USB graphics)
link-usb-tunnel = USB4 / Thunderbolt
link-converter = { $from } to { $to } Adapter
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
hdr-not-supported-tip = Windows says this screen can't show HDR. Windows' HDR video setting is different: it plays HDR video on screens like this one, converted to SDR.
vrr = VRR { $range }

orientation-landscape = Landscape
orientation-portrait = Portrait
orientation-landscape-flipped = Landscape (Flipped)
orientation-portrait-flipped = Portrait (Flipped)

output-vga = VGA
output-dvi = DVI
output-hdmi = HDMI
output-displayport = DisplayPort
output-edp = Integrated
output-usb-c = USB-C DisplayPort
output-internal = Integrated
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
reset-section-tip = Put this section's settings back to their defaults
reset-section-again-tip = Click again to confirm. This section's settings go back to their defaults.
close = Close
nav-preview = Previews
nav-canvas = Canvas
nav-safety = History
nav-general = Application
nav-appearance = Appearance
nav-app-windows = Interactive
nav-profiles = Profiles
nav-shortcuts = Shortcuts
nav-about = About
nav-mouse = Mouse
nav-show = Show
nav-debug = Debug

set-background = When Seraphim Is in the Background
set-background-sub = When another window is in front, or Seraphim isn't the active window
bg-keep = Keep Frame Rate
bg-drop = Drop to 1 fps
bg-pause = Pause
set-quality = Preview Quality
set-quality-sub = Higher uses more of the graphics card.
quality-low = Low
quality-balanced = Balanced
quality-high = High
set-cursor = Pointer in Previews
set-cursor-sub = Larger draws the pointer at its real size. Actual shrinks it with the preview.
cursor-larger = Larger
cursor-actual = Actual
cursor-off = Off
set-overlays = Overlays on Previews
set-overlays-sub = How a screen's pattern, clock, picture or mask shows on its tile. See-through lets the windows behind show. Solid covers them.
overlays-translucent = Translucent
overlays-opaque = Opaque
set-widget-fps = Widget Mode Frame Rate
set-snap = Snap to Edges and Centers
set-snap-sub = Monitors always touch. This also lines up their edges and centers.
set-guides = Show Alignment Guides While Dragging
set-nudge = Nudge Step with Shift
set-nudge-sub = The arrow keys move a monitor 1 pixel. With Shift, they move it this far.
px-value = { $px } px
set-countdown = Keep-or-Revert Countdown
set-countdown-sub = At least 15 seconds.
seconds-value = { $s } s
set-confirm-scale = Confirm Before Changing Scale
set-confirm-scale-sub = Seraphim changes the scale through a Windows feature that Microsoft doesn't document.
set-confirm-disable = Confirm Before Disabling a Display
set-history = Keep Applied Changes for Undo
history-last = Last { $n }
history-off = Off
set-remember-actions = Remember Recent Actions
set-remember-actions-sub = The action search lists the last { $n } actions run from it first.
set-music-kept = Waiting Music Kept
set-music-kept-sub = How many pieces the waiting music's popup lists: the ones played, the one playing and the next ones.
music-kept-n = { $n } pieces
set-clear-history = Clear History on Exit
set-clear-history-sub = The changes applied, the messages sent to screens and the actions searched for.
set-warn-audience = Ask Before Moving a Window onto an Audience Screen
set-warn-audience-sub = For screens marked as audience screens. Hold Shift while you drop the window to skip the question.
set-video-preview = Play Videos and Cameras in the Show Panel
set-video-preview-sub = The Show panel's Media picture plays the video, or shows the camera, in time with the screen, without sound. To do this, Windows reads a second copy while the picture is in view, which uses some processor time. When off, the picture shows a single frame.
confirm-send-title = Onto an audience screen?
confirm-send-body = The audience will see this window.
confirm-send = Move It There
confirm-apply-title = Change an audience screen?
confirm-apply-body = This changes a screen the audience sees. It may go blank for a moment, or move.
set-autostart = Start with Windows
set-autostart-sub = Seraphim starts in the tray, out of the way.
set-remember-geometry = Remember Size and Position
set-hide-capture = Hide from Screen Captures
set-hide-capture-sub = Leave Seraphim out of screenshots and screen recordings.
set-widget-transparent = Widget Transparent Until Hovered
set-widget-transparent-sub = Requires a restart.
check-updates = Check for Updates
check-updates-tip = Look for a newer version now
check-updates-off-tip = Update checks are turned off (Settings → About)
check-updates-dev-tip = This build is not a release, so it never checks for updates.
update-checking = Checking…
update-up-to-date = Up to Date
update-none-published = No release published yet
update-failed = Could not check for updates. Check the internet connection.
set-fade = Fade Time
set-fade-sub = How long fades take: new patterns and pictures, a click on an eye, mute, and volume changes.
fade-secs = { $s } s
set-close-widget = Switch to Widget Instead of Closing
set-accent = Accent Color
set-accent-sub = Selections, lit buttons and what's chosen: Seraphim's cyan, your Windows accent color, or one of your own.
accent-cyan = Cyan
accent-windows = Windows
accent-custom = Custom
set-preview-color = Next Color
set-preview-color-sub = What waits in Next: its switch, picture and outlines. Green, as vision mixers mark what comes next.
set-live-color = Live Color
set-live-color-sub = What's on the screen: its switch, picture and outlines. Red, as vision mixers mark Program.
color-reset-tip = Back to the default color
set-folder = Profiles Folder
set-folder-sub = Where your saved profiles are kept.
open-folder = Open Folder
import = Import…
export-all = Export All…
set-match-by = Match Monitors By
match-model-serial = Model + Serial
match-model = Model Only
shortcuts-global = Global
shortcuts-show = Global, for the Show Panel
shortcuts-app = In Seraphim
shortcuts-fixed = In Seraphim, Fixed
set-update-channel = Update Channel
update-channel-stable = Stable
update-channel-prerelease = Pre-release
update-channel-development = Development (no updates)
set-app-folder = Application Folder
set-app-folder-sub = Where this instance is.
set-config-folder = Configuration Folder
set-config-folder-sub = Settings and profiles.
sc-toggle-widget = Toggle Widget Mode
sc-identify = Identify Displays
sc-find-mouse = Find My Mouse
sc-panic = Black Out the Audience Screens and Mute
sc-blackout-here = Black Out the Screen Under the Pointer
sc-clock-start = Start / Pause the Countdown
sc-clock-reset = Reset the Countdown
sc-clear-screen = Clear the Screen
sc-clock-sub = Works from any app, on the monitor shown in the Show panel. No keys at first.
shortcut-clash-tip = Another app already uses this shortcut, so it does not work in Seraphim. Choose different keys.
find-mouse = Find My Mouse
find-mouse-sub = Shows a ring on the previews where the pointer is. A click or any key hides it. Set its shortcut under Shortcuts.
find-mouse-ctrl = Double-Tap Ctrl
find-mouse-ctrl-off = Off
find-mouse-left-ctrl = Left Ctrl
find-mouse-right-ctrl = Right Ctrl
find-mouse-shake = Shake to Locate
find-mouse-shake-sub = Shake the mouse quickly left and right to show the ring.
find-mouse-distance = Shake Distance
find-mouse-distance-sub = A lower number reacts to smaller shakes. If it's too low, ordinary quick moves show the ring too.
find-mouse-px = { $px } px
find-mouse-screen = On the Screen
find-mouse-screen-sub = Also show a ring around the real pointer when the previews can't be seen.
find-mouse-always = Always
find-mouse-when-hidden = When Seraphim is hidden
find-mouse-never = Never (previews only)
mouse-edges = Mouse Assist
mouse-edges-sub = Where the edges of two monitors don't line up, the pointer can get stuck. This moves it to the nearest point on the next monitor.
mouse-edges-off = Default (Windows)
mouse-edges-bridge = Carry across
mouse-edges-wrap = Carry across and wrap around
window-keys = More Keystrokes
window-keys-sub = Shown in a window's right-click menu, after F11, Shift+F5 and Ctrl+L.
window-keys-bad = These aren't keystrokes: { $keys }
window-run-on-send = Run It When Sent to Another Monitor
window-run-on-send-sub = When you drop a window on another tile, Seraphim also sends the app's double-click keystroke.
window-apps = Maximize Apps
window-apps-sub = For each app, what a double-click on its window does: send a keystroke (such as F11 for full screen) or maximize the window.
window-apps-remove = Remove. Its windows then maximize on double-click.
window-apps-add = Add
window-apps-presets = Add Presets
window-apps-presets-tip = Add back the known apps you removed. Your own keystrokes stay.
sc-palette = Search Actions
sc-select = Select Monitor 1 … 9
sc-deselect = Clear the Selection
sc-view = Layout / Table
sc-preview = Toggle Previews
sc-interactive = Toggle Interactive
sc-inspector = Toggle Inspector
sc-show-panel = Toggle Show Panel
sc-blackout-tile = Black Out the Screen Under the Pointer
sc-timer-start = Start / Pause the Countdown Under the Pointer
sc-timer-reset = Reset It
sc-timer-adjust = +10, −5, +1, −1 Minutes
sc-pin = Pin on Top
sc-widget-esc = Widget ↔ Full Window
sc-widget-toggle = Widget Mode and Back
sc-quit = Quit (asks first if something isn't saved)
sc-quit-click = Quit from the Widget or Close Button
sc-send-unasked = Move a Window onto an Audience Screen Without Asking
sc-sounds = Play a Soundboard Sound
sc-music = Generative Chiptune, On or Off
sc-stop-sounds = Stop Every Sound
shortcut-edit-tip = Click, then press the new keys. Esc cancels. Hover over the right end and click × to remove the key.
shortcut-press = Press keys…
shortcut-reset-tip = Go back to the default keys
shortcut-reset-taken-tip = Go back to the default keys. "{ $action }" uses { $keys } now, so it would lose that key.
shortcut-needs-modifier = Needs Ctrl or Alt, so other apps keep their own keys.
shortcut-bad-key = Use a letter, a digit, an F key, Enter, Space, Tab or an arrow key.
shortcut-taken-by = { $keys } is already used by "{ $action }".
shortcut-fixed = { $keys } is one of Seraphim's fixed keys.
shortcut-add-tip = Add another key for this action. One action can have up to 3.
shortcut-none = None
sc-apply = Apply Queued Changes
sc-undo = Undo
sc-redo = Redo
about-changelog = Changelog
about-licences = GNU GPL v3 · IBM Carbon Icons (Apache-2.0)
about-credit = Dialectic Acheiropoieton of Heracles Papatheodorou and Claude
debug-sub = Details for bug reports. Nothing here leaves this computer unless you copy it.
debug-copy-tip = Copy debug information
debug-show-usage = Show Seraphim's CPU and Memory Use
debug-show-usage-sub = Two small lines in the toolbar, after the gear.
usage-tip = How much Seraphim itself uses: CPU (a share of all cores) and memory
usage-cpu = CPU { $pct } %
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
save-as-new = Save as New Profile
profile-save-tip = Save the current setup into this profile
load-profile = Load Profile
load-profile-current = Already the current setup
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
displays = Displays
col-arrangement = Arrangement
profile-extend-at = Extend · { $x }, { $y }
profile-duplicate-of = Duplicate of { $name }
profile-duplicate = Duplicate
not-connected = not connected
# A dashed placeholder on the canvas: the current profile's monitor that isn't connected.
canvas-disconnected = DISCONNECTED
canvas-disconnected-move-tip = Drag to move it in the profile: Apply puts it there for when it's connected again
canvas-forget-tip = Take it out of this profile (in the Queue until you Apply)
no-profiles-yet = No saved profiles yet. To save the current setup, click Save in the bottom bar.

## Nicknames and physical size

nickname-tip = Set a nickname
nickname-hint = Nickname (leave empty for the model name)
size-reset-tip = Go back to the size the monitor reports

## Test patterns
pattern-window-title = { $timer }{ $n } { $name }
pattern-pin-tip = Keep the Show panel above other windows
pattern-unpin-tip = Let other windows cover the Show panel
pattern-pin-docked-tip = Float the Show panel in its own window, above other windows
show-panel-pick-tip = Choose another monitor. It gets selected, and the panel follows it.
show-stage = Next
show-live = Live
show-waiting-tip = Up next: { $what }
show-paused = PAUSED
show-stage-tip = Next: set this section up without showing it on the screen (Shift+Space, or Ctrl+Shift+Enter, over the section)
show-live-tip = Live: show this section on the screen (Shift+Space, or Ctrl+Enter, over the section)
show-live-empty-tip = Live: nothing is set in this section yet, so there's nothing to show
show-clear-section-tip = Clear this section and put it back in Next. With nothing waiting in Next, it takes the section off the screen
show-clear-all = Clear All
show-clear-all-tip = Clear this screen: every section emptied and back in Next, whatever waits in Next too. Black stays.
show-clear-all-none-tip = Nothing to clear on this screen.
show-clear-all-direct-tip = Clear this screen: every section emptied, the whites back to black. Black stays.
show-ftb = FTB
show-preview-on-tip = Turn Next on: set things up out of sight, then put them Live. Off, every change shows at once.
show-preview-off-tip = Turn Next off: every change then shows at once.
show-preview-held-tip = Turn off Next. Anything waiting in Next is discarded, and from then on every change shows on the screen at once.
show-preview-off-half-tip = Next is off. Turn it on with the split-screen button beside it to set things up out of sight.
show-live-direct-tip = Everything is Live: Next is off.
show-stage-all-tip = Put every section in Next. The screen shows none of them.
show-live-all-tip = Put every section Live
show-live-off-tip = Live. Click to put every section back in Next.
show-black-tip = Fade this screen to black; double-click for black at once. Right-click to black out every other screen.
show-black-on-tip = This screen is black. Click to fade it back in; double-click to bring it back at once. Right-click to black out every other screen.
pattern-dock-tip = Dock beside the Inspector
pattern-float-tip = Float in its own window
pw-clock = Timer
pw-start = Start
pw-pause = Pause
pw-freeze = Freeze
pw-reset-tip = Set the timer back to its starting time
pw-start-tip = Start or pause the timer
pw-start-new-tip = Start a { $min }-minute countdown
pw-reset = Reset
pw-message-earlier-tip = Messages sent before
pw-message-hint = Public Message
pw-media = Media
pw-typed-hint = 15, 7m30 or 18:30
pw-typed-bad = Use minutes (15), minutes and seconds (7m30, 90s), a time of day (1830 or 18:30), or 0 for a stopwatch.
typed-minutes = { $n } min — Enter to set, Enter again to start
typed-until = Until { $time } — Enter to set, Enter again to start
typed-stopwatch = Stopwatch — Enter to set, Enter again to start
typed-bad = { $typed }: use minutes (up to 3 digits), a time of day (4 digits), or 0 for a stopwatch
pw-stop-tip = Stop: the screen fades to black, then the video is taken off it
pw-loop-tip = Loop (videos)
pw-mute-tip = Mute (videos)
pw-video-volume-tip = The video's own volume. 100 % plays it as it is. Up to 200 % makes a quiet video louder (with mpv only; Windows' own player stops at 100 %). Changes fade over the Fade Time.
pw-play = Play
pw-play-tip = Play the video. Space does the same over the Media section or on the screen.
pw-pause-tip = Pause the video. Space does the same over the Media section or on the screen. On the screen, ← and → jump back and forward; with Shift they jump further.
pw-freeze-tip = Freeze the camera on the frame it shows. Space does the same over the Media section or on the screen.
fit-stretch = Stretch
pw-scale-tip = The picture's size, as a percentage of its fitted size. Double-click for 100 %.
pw-no-camera = No Camera
pw-camera-tip = Show a camera's picture as the media. mpv plays it if installed; otherwise Windows does.
pw-camera-toggle-tip = Turn the camera on or off as the media. mpv plays it if installed; otherwise Windows does.
pw-camera-size-mpv-tip = Without mpv, a camera always sends its native size. To choose another size, put mpv.exe next to Seraphim or in a folder on PATH.
pw-cameras-looking = Looking for cameras…
pw-cameras-none = No cameras found
pw-link-hint = https://...
pw-link-download-tip = Download: keep a copy of the video with yt-dlp. It plays from the web until the copy is done, then the copy takes an empty media place.
pw-link-downloading = { $count ->
    [one] Downloading 1 video…
   *[other] Downloading { $count } videos…
}
pw-camera-size-own = Native
pw-camera-size-tip = The picture size to request from the camera. An asterisk (*) marks the camera's native size. If the camera cannot send the chosen size, nothing shows; choose Native instead.
pw-link-tip = Show a web video as the media, from its link. mpv plays it with the help of yt-dlp.
sound-still-copying = Still copying the last sound onto this button. Choose again once it's done.
file-dialog-sound = Choose a Sound for the Soundboard
file-dialog-media = Choose a Picture or Video
pw-mpv-off-tip = This needs mpv, and Settings → Show → Video Player is set to Windows.
pw-link-mpv-tip = Links play with mpv. Put mpv.exe beside Seraphim, or in a folder on PATH.
pw-link-ytdlp-tip = Links need yt-dlp. Put yt-dlp.exe beside Seraphim or mpv, or in a folder on PATH.
pw-link-bad = A link starts with https:// and then a website's name.
err-download-start = yt-dlp couldn't be started: { $detail }
err-download-failed = The video couldn't be downloaded: { $detail }
pw-rotate-tip = How far it's turned clockwise, in degrees: drag, or type any angle, such as 90 or -45, and press Enter. Double-click for 0°. Videos turn only with mpv (Windows' own player can't turn them).
pw-rotate-mpv-tip = Only mpv can rotate a video; Windows' own player cannot. Install mpv to rotate videos.
pw-offset-tip = How far it is moved from the center, in the screen's pixels. Double-click to center it.
drop-here = Show it here
sound-empty = Empty. Click to choose a sound, or drop one here.
sound-tip = { $name }. Ctrl+{ $n } plays it, Ctrl+Shift+{ $n } stops it, and Ctrl+Shift+0 stops every sound.
sound-playlist-not-text = { $name } isn't a playlist Seraphim can read, because it isn't a text file.
sound-playlist-empty = { $name } has nothing to play. No files or streams are listed in it.
sound-playlist-unread = { $name } couldn't be read: { $error }
sound-stream-stopped = The stream stopped: { $name }
sound-failed = { $name } can't be played: { $error }
sound-no-start = { $name } didn't start playing.
sound-copying = Copying it in…
sound-not-read = { $name } couldn't be read: { $error }
sound-not-saved = { $name } couldn't be added, because Seraphim can't write to { $folder } ({ $error }). Check that the disk isn't full, and that you are allowed to write to that folder.
music-seed = Piece { $seed }. To hear it again: seraphim.exe --music-seed { $seed }
music-failed = The music couldn't play. Is a sound device connected? The log has the details.
sound-menu-replace = Replace…
music-name = Generative Chiptune
music-seed-field-tip = The piece's seed. Type another and press Enter to play it.
# A piece of waiting music in four words: its style, what plays the tune, what plays
# the chords, and its tempo (beats a minute).
music-words = { $style } · { $lead } · { $chords } · { $bpm } BPM
music-style-pop = Pop
music-style-lounge = Lounge
music-style-swing = Swing
music-style-noir = Noir
music-lead-marimba = Marimba
music-lead-vibes = Vibes
music-lead-flute = Flute
music-lead-trumpet = Trumpet
music-comp-piano = Piano
music-comp-organ = Organ
music-comp-both = Piano, Organ
music-comp-voice = Choir
music-comp-rhodes = Rhodes
music-comp-horns = Horns
popup-back = Back
popup-play = Play
popup-pause = Pause
popup-stop = Stop
popup-next = Next
popup-loop-off = Loop: off
popup-loop-one = Loop: this track
popup-loop-all = Loop: the whole list
popup-loop-music = The music loops its piece until you change it.
popup-keys-music = Ctrl+0 on or off · Ctrl+Shift+0 stops every sound
popup-keys-sound = Ctrl+{ $n } plays · Ctrl+Shift+{ $n } stops
popup-keys-playlist = Ctrl+{ $n } next · Ctrl+Shift+{ $n } back
sound-volume-tip = The soundboard's volume
pw-masks = Masks
pattern-file-not-svg = { $name } isn't an SVG drawing. It's a { $found } file inside. This pattern shows black until the file is replaced.
pattern-file-unknown = { $name } isn't an SVG drawing. This pattern shows black until the file is replaced.
media-not-picture = { $name } isn't a picture Seraphim can show. It's a { $found } file inside.
media-not-video = { $name } isn't a video Seraphim can play. It's a { $found } file inside.
media-unknown-content = { $name } isn't a picture or a video that Seraphim knows, whatever its name says.
media-unreadable = { $name } couldn't be shown: { $error }
pw-patterns = Patterns

pattern-tip = Open the Show panel: a test pattern, a picture, a timer or a mask. Hold to clear what waits in Next.
show-button-tip = Show panel: the timer, media, masks and patterns of the selected screen
show-square-tip = What this screen shows. Click to open the Show panel; hold to clear what waits in Next (what shows stays).
pattern-on-tip = Test pattern: { $name }. Click to change it or turn it off.
pattern-bars = Color Bars
pattern-white = White
pattern-black = Black
pattern-grey = Gray 50 %
pattern-grid = Grid
pattern-checkerboard = Checkerboard
pattern-sync = Sync
pattern-noise = Noise
pattern-extra = Your Pattern
pattern-choose = Choose…
pattern-reveal = Show the picture or video in its folder
pw-media-show-tip = Show it on the screen
pw-media-hide-tip = Take it off the screen
pw-media-slot-tip = Click to use it, double-click to show it Live. Drag to move it.
pw-media-slot-empty-tip = An empty place: click it, then Choose… to fill it.
pw-choose-tip = Choose a picture or video for the place picked
pw-choose-replace-tip = Choose a picture or video to put in this place, in place of this one
pw-flip-none-tip = Not mirrored. Click to mirror it left to right.
pw-flip-h-tip = Mirrored left to right. Click to mirror it top to bottom instead.
pw-flip-v-tip = Mirrored top to bottom. Click to show it as it is.
pw-flip-moving-tip = A moving picture can't be mirrored.
pw-flip-mpv-tip = Videos mirror only with mpv (Windows' own player can't mirror them).
pw-mask-same-tip = The screen already has this shape
pw-mask-tip = { $shape }: { $what }. Bars cover the rest of the screen. Double-click to put it Live.
pw-mask-use-16-9 = the shape of HD video and most screens
pw-mask-use-4-3 = the shape of older TVs and slides
pw-mask-use-wide = the wide shape of cinema films
pw-mask-use-1-1 = a square, as for social media video
pw-mask-custom-hint = 1.85:1
pw-mask-custom-tip = A shape of your own, such as 1.85:1 or 21:9. Press Enter to use it.
pw-mask-black-tip = The bars are black. Click to make them white.
pw-mask-white-tip = The bars are white. Click to make them black.
pw-media-black-tip = Where the picture doesn't reach, the screen is black. Click to make it white.
pw-media-white-tip = Where the picture doesn't reach, the screen is white. Click to make it black.
pw-timer-black-tip = The timer is on black. Click to put it on white, in black digits (over media: black digits on the picture).
pw-timer-white-tip = The timer is on white, in black digits (over media: black digits on the picture). Click to put it on black.
pw-bells-off-tip = Time's Up: ring the bell when the countdown reaches zero
pw-bells-on-tip = The bell rings when the countdown reaches zero. Click to turn this off.
pw-chime-off-tip = Heads Up: ring the ding when the countdown turns orange
pw-chime-on-tip = The ding rings when the countdown turns orange. Click to turn this off.
pw-fade-on-tip = At zero the screen fades to black and the count stops. Click to keep counting in overtime instead.
pw-set = Set
pw-clear = Clear
pw-lap = Lap
pw-lap-tip = Count a lap: the time since the last one shows above the stopwatch. Space pauses it.
pw-clear-tip = Take the timer away, so you can type a new one
pw-set-tip = Minutes (15), minutes and seconds (7m30, 90s), a time of day to count down to (1830 or 18:30), or 0 for a stopwatch. Enter sets it and starts it.
pw-mode-timer = Timer
pw-mode-timer-tip = A countdown shows. Click to show the clock.
pw-mode-clock = Clock
pw-mode-clock-tip = The clock shows. Click for the stopwatch.
pw-mode-up = Stopwatch
pw-mode-up-tip = A stopwatch counts up from 0:00. Click for the countdown.
pw-heads-up = Heads Up
pw-times-up = Time's Up
pw-overtime = Overtime
pw-fade-out = Fade Out
pw-overtime-tip = At zero the countdown keeps going, in red. Click to fade the screen to black instead.
pw-more-tip = { $min ->
    [one] One minute more
   *[other] { $min } minutes more
}
pw-less-tip = { $min ->
    [one] One minute less
   *[other] { $min } minutes less
}
pw-adjust-stopwatch-tip = A stopwatch counts what happened: it can't be moved
pw-message-send = Send
pw-message-send-tip = Show this message under the numbers (Enter)
pw-message-hide = Hide
pw-message-hide-tip = Take the message off the screen
fit-tile = Tile
fit-tile-video-tip = Tile: only for pictures. A video can't be tiled.
fit-fit = Fit
fit-cover = Cover

## Audio

speakerless-tip = This monitor says it has no speakers, so the sound may not be heard.
audio = Audio
audience-tip = Mark this as a screen the audience sees: double-click its number or its mark
audience-on-tip = The audience sees this screen. Double-click its number or its mark to unmark it.
audience-hold-tip = Double-click to mark it as a screen the audience sees. Hold to make it the primary display.
audience-hold-off-tip = An audience screen. Double-click to unmark it. Hold to make it the primary display.
audience-hold-primary-tip = Hold or double-click to mark it as a screen the audience sees.
audience-hold-primary-off-tip = An audience screen. Hold or double-click to unmark it.
panic-all-tip = Fade every screen to black and mute the sound. Double-click to do it at once. With Shift, the screens only: the sound stays as it is.
panic-audience-tip = Fade the audience screens to black and mute the sound. Double-click to do it at once. With Shift, the screens only: the sound stays as it is.
panic-off-tip = Fade the screens back in, and the sound if this muted it. Double-click to do it at once. With Shift, the screens only: the sound stays as it is.
bring-windows-here = Bring All Windows Here
minimize-all = Minimize All
restore-all = Restore All
pointer-here = Move Pointer Here
pointer-here-tip = Moves the mouse pointer to this spot on the screen.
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
hint-interactive = Drag to move / Click to focus / Double-click to maximize / Right-click for more
volume-tip = Volume. ← → change it; with Shift, in steps of 10 %.
volume-value = { $pct } %
output-tip = Sound output
mute-tip = Mute
unmute-tip = Unmute
out-monitors = Monitors with Speakers
out-others = Other Audio Devices
monitor-speakers = Monitor speakers
bluetooth = Bluetooth
monitor-output-tip = Sound plays on this monitor
monitor-has-speakers-tip = Has speakers, but isn't the current sound output

## Duplicating

mirrored-on = Duplicated on { $n }
mirror-at = DUPLICATE @ { $n }
k-mirror = Duplicate
dup-other-adapter = This screen is on a different graphics card from the screen it copies. Windows usually cannot duplicate a screen across two graphics cards.
dup-through-usb = This screen is connected through a USB display adapter or dock. Such adapters often cannot duplicate a screen that is on the graphics card.
dup-refresh = The two screens have different refresh rates. When duplicated, both run at the same rate, or this screen skips frames.
dup-hdr = HDR is on for one screen but not the other. When duplicated, one screen loses HDR or shows a converted picture.
dup-shape = The two screens have different shapes. On this screen, the picture has black bars or is stretched.
color-ycbcr-note = This screen receives its signal as YCbCr, which is often sent in limited range. In limited range, blacks look gray and colors look faded. The usual fix is to set the output to RGB, full range, in the graphics card's control panel (NVIDIA or AMD).
k-join = Join With
k-overlap = Overlap
k-gap = Gap
k-seam = Seam Line
k-desktop-overlap = Desktop Too
join-tip = Treat this monitor and the one beside it as one screen. Windows then maximize across both, and patterns, pictures, clocks and masks cover both. Only monitors that touch along a whole edge are listed: the same height side by side, or the same width one above the other. Windows itself still sees two monitors.
join-none-tip = No monitor touches this one along a whole edge, with the same height side by side or the same width one above the other.
overlap-tip = For projectors that blend their edges: how much of the picture both of them show at the seam. In pixels, or as a percentage of the two screens together. Use 0 for a plain join.
gap-tip = For monitors with frames: how much of the picture is hidden behind the two frames at the seam, so lines carry on straight across them. In pixels, or as a percentage of the two screens together. Measure the frames, or turn it up until a line across the seam looks straight. Use 0 for a plain join.
seam-tip = Draw a dashed line at the seam on the screens themselves. The canvas always shows it. It's off by default, because the audience would see it.
desktop-overlap-tip = The desktop and apps also carry across the seam, as Seraphim's own pictures do. The second screen (the right or lower one) shows a live copy of the desktop, moved over by the overlap or the gap. Its far strip is not seen, or is black. Apps still run only once. On that screen, the pointer and clicks are where Windows places them, which is off from the picture by the width of the overlap or gap.
joined-with = JOINED @ { $n }
mirror-none = None

## Changelog


## Tray

tray-tip = Seraphim
tray-open = Open Seraphim
tray-widget = Widget Mode
tray-minimize = Minimize
tray-settings = Settings…
tray-exit = Exit

## Errors

unsupported-windows-title = Seraphim
unsupported-windows = Seraphim needs Windows 11 24H2 or later. This computer runs build { $build }.

## Messages for errors and file dialogs (app/src/messages.rs)
filter-pictures = Pictures
filter-videos = Videos
filter-media = Pictures and videos
filter-sounds = Sounds
video-failed = This video can't play
video-failed-detail = Neither mpv nor Windows could play it. Windows plays MP4 (H.264) by itself. It plays HEVC, VP9 or AV1 after you install their free video extensions from the Microsoft Store. For anything else, install mpv (mpv.io) and put mpv.exe beside seraphim.exe or in a folder on PATH.
err-no-data-folder = Seraphim couldn't find your application data folder.
err-no-window = Seraphim couldn't open its window.
filter-profiles = Seraphim profiles
err-profile-json = This isn't a Seraphim profile ({ $detail }).
err-profile-newer = A newer version of Seraphim made this profile. Update Seraphim to open it.
err-profile-in-the-way = A file with this profile name is already there, and Seraphim can't read it (it may be from a newer version). Move it away, or choose another name.
err-apply-query = Couldn't read the display setup ({ $detail }).
err-apply-invalid = Windows can't use this setup (error { $code }).
err-apply-failed = Windows couldn't apply the setup (error { $code }).
err-apply-missing = A display is no longer connected.
err-apply-topology = This duplicate setup isn't possible. A display can't duplicate a duplicate, and there may be no free output.
err-apply-cross-adapter = Windows can't duplicate a display across two graphics cards.
bits-value = { $n }-bit

# Ctrl+K action search
palette-hint = Search actions: a monitor, a pattern, a profile, a setting…
palette-none = Nothing matches
palette-forget-tip = Forget this one
palette-more = { $n } more: type to narrow them down
palette-profile = Load Profile: { $name }
palette-restart = Restart Seraphim
palette-update-restart = Update and Restart
palette-select = Select { $screen }
palette-blackout = Black Out { $screen }
palette-bring-back = Bring Back { $screen }
palette-show-panel = Show Panel for { $screen }
palette-pattern = { $pattern } on { $screen }
palette-no-pattern = No Pattern on { $screen }
palette-settings = Settings: { $section }

# What differs from the active profile (the bottom bar status's tip)
diff-title = Differs from { $name }:
diff-position = { $screen }: position
diff-primary = { $screen }: primary display
diff-duplicate = { $screen }: Duplicate
diff-mode = { $screen }: resolution or refresh rate
diff-orientation = { $screen }: orientation
diff-scale = { $screen }: scale
diff-hdr = { $screen }: HDR
diff-not-in-profile = { $screen }: not in the profile
diff-join = { $a } and { $b }: joined differently
