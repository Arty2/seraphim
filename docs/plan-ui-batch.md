# Plan: UI batch after v0.3.0 (queue)

Seen in the CI screenshots of build f218302. Items marked DONE are built; the rest are planned.

## Q1 Bottom bar when the window is narrow  [DONE]
There isn't room for the status. When the window is narrow, drop things in this order:
the Identify label (icon only), then the Save label (icon only). Make the profiles
drop-down narrower too; it doesn't need to be that wide.
- `views/bottom_bar.rs`: there's already a `narrow` flag (`theme::NARROW_W` = 980) and the
  profile combo's `min_width(if narrow { 170 } else { 220 })` (line ~175).
- Seen in 15-show-preview.png: Save's ▾ runs into Discard, and the status has no room.
- To decide: how far down it goes (more than one width step?), and tooltips on the
  icon-only buttons.

## Q2 Canvas tile header when the canvas is narrow  [DONE]
If there's no room for the title and the rest, the tile's number badge stays visible. The
eye (blackout) and the preview square must not cover it.
- `views/canvas.rs` `header()`: the eye and square are placed from the tile's right edge,
  whatever the badge's position, so on a narrow tile they cover the badge
  (15-show-preview.png: tiles 4, 5 and 3).
- To decide: on a tile too narrow for all three, hide the square first and then the eye,
  or move them.

## Q3 Show panel: no labels under the two pictures  [DONE]
No "Preview" and "Live" labels under the Preview and Live pictures in the header. Just
the buttons below them, as now.
- `views/pattern_window/header.rs` `composite()`: remove the `ui.label(...)` under each
  picture (and the `show-stage` string if nothing else uses it).

## Q4 Queue and Apply line up with the Inspector  [DONE]
The Queue button's left edge lines up with the Inspector's left edge, and the Apply
button's right edge lines up with the Inspector's right edge.
- `views/bottom_bar.rs`: the two are each `half` wide, with `INSPECTOR_GAP` after them.
  In 01-graphical.png Queue starts about 8 px left of the Inspector (661 vs 669) and Apply
  ends about 8 px short of it (970 vs 978). Take both edges from the Inspector panel's
  rect rather than from fixed sizes.

## Q5 The Settings tab's left margin matches the number square's  [DONE]
The left edge of the Settings tab label lines up with the left edge of the monitor's
number square in the Inspector header (683 vs 679 in 01-graphical.png).
- `views/inspector.rs` `tabs()` against `header()`.

## Q6 Connection moves into the Inspector header  [DONE]
Show the graphics card and the output (port) in the header, under the model and size line
("Dell U27 4K · 27"") (it can't be changed anyway). Remove the CONNECTION section from
Settings to free up space.
- `views/inspector.rs` `header()`. The CONNECTION rows are in the Settings body.
- Copy (Settings and Specs) includes the graphics card and output too. Check both copy
  texts, and the CLI's `state` if it uses the same text.
- Decided: one line, "Graphics Card (demo) · DisplayPort", cut with "…" when narrow and
  shown in full on hover.

## Q7 Canvas: specs always below the tile  [DONE]
When a tile is small, its specs ("3840 × 2160 · 60 Hz · 150 % / 10-bit · HDR") are drawn
over the desktop picture and cover most of it (tile 1 in 15-show-preview.png). Always put
them below the tile.
- `views/canvas.rs`: the specs lines (`at.specs_w`, `truncated`).

## Q8 Canvas: number keys select a monitor  [DONE]
Keys 1–9 on the canvas select that monitor, as a click on its badge does. Esc clears the
selection. Not while a text field has focus. Add them to Shortcuts (i18n).

## Q9 Queue list: names, not numbers  [DONE]
"Display 3 → position -2560, -200" becomes the badge and name ("3 PD27 → …"). A click on a
row selects that monitor.
- `views/bottom_bar.rs` `staged_list()`.

## Q10 Shortcuts in tooltips  [DONE: Undo, Redo, Apply, Identify]
The Undo, Redo, History, Apply and Identify tooltips show their keyboard shortcut
("Undo  Ctrl+Z"), taken from the same table Shortcuts uses so the two can't drift apart.

## Q11 Bottom bar: one fixed order for dropping labels (with Q1)  [DONE]
Discard loses its label before Save does today (05-staged.png). Labels go in one fixed
order across the whole bar: Identify → Save → Discard → Queue (count stays). Apply keeps
its label.

## Q12 Tabular: Name column wider  [DONE]
Names are cut short ("U27 ...", "EPS...") while Model repeats the name. Give Name the room;
make Model narrower.
- `views/table.rs`.

## Q13 Tabular: columns scroll sideways  [DONE: scrolls sideways; ID isn't held in place (egui_extras has no frozen columns)]
"Bit Depth" is cut off at the right and the columns after it can't be reached. Horizontal
scrolling, with ID (and the picture) kept in place.

## Q14 Tabular: click a header to sort  [DONE: ID, Name, Model, Brand, Resolution, Refresh, Scale, Graphics Card]
Click a column header to sort by it, click again to reverse. ID order is the default; the
sort isn't saved.

## Q15 Title bar: on-air dot  [DONE: a red dot after the version (there's no Show button in the title bar); a click opens the Show panel]
When any section on any screen is Live, a small red dot (`theme::LIVE_RED`) on the Show
button in the title bar, so it shows with the panel closed. Tooltip: how many screens are
Live.

## Q16 Right rail: one empty + slot  [DONE]
The rail shows five empty "+" circles. Show one "+" and add a slot only when one is filled.

## Q17 Demo: two profiles that differ (was: one "current" only)  [DONE]
The code is right: "current" shows only on a profile that matches. In the demo, both
profiles are saved from the same setup. Make the demo change something between the two
saves, so 09-profiles.png shows "current" on one only.
- `seraphim-app/src/demo.rs` "09-profiles".

## Q18 Manage Profiles: Load greyed when it already matches  [DONE]
Load Profile is disabled when the setup already matches the selected profile, with the tip
"Already the current setup".

## Q19 Settings: the clicked section's heading at the top  [DONE: jumps again until the heading is at the top]
A click in the side list scrolls so that the section's heading is at the top. Today the
end of the previous section still shows above it (07-settings.png).

## Q20 Settings: the side list follows the scroll  [DONE (it already did)]
While you scroll, the side list highlights the section in view (the topmost heading at or
above the top edge). It doesn't fight a click: right after a click, the clicked one stays.

## Q21 Canvas: selected tile on top  [DONE]
When tiles overlap at small sizes, the selected tile and its header are drawn above the
others (15-show-preview.png: tile 3's badge and tile 1's specs).
- `views/canvas.rs`: draw order, and hit testing in the same order.

## Q22 Ctrl+K command search  [DONE: `dialogs/palette.rs`, matching in `seraphim_core::search`; your own patterns aren't listed]
A small search box over the window that lists actions with their shortcuts, filtered as you
type: load a profile, a pattern on screen N, Identify, black out a screen, open Settings, and
so on. Enter runs, Esc closes. It's built on the same action table as Shortcuts and Q10
tooltips. It's the biggest item here, so it may go in a later batch.

## Q23 Profiles: one rule for "matches", and Duplicate counts  [DONE: `profiles::difference_list` (the count is its length), listed in the bottom bar status's tip; brightness and contrast are checked on their own for Load (`ddc_matches`)]
Loading a profile stages Duplicate (`mirror_of`), but `profiles::differences` doesn't
compare it. A profile that differs only in Duplicate reads "Matches profile" / "current".
- One core function, used by the bottom bar's status, Manage Profiles' "current", Q18's
  greyed Load and the CLI. It compares everything a Load would stage: layout, primary,
  mode, orientation, scale, HDR, SDR brightness, brightness/contrast, input, Duplicate and
  joins. It returns the list of differences (also what Q9's Queue lines and a later "diff
  before Load" need), not just a count.
- `matches_current` and the bottom bar's own sum go. Tests cover each kind of difference,
  Duplicate first (the bug).

## Q24 Profiles: no choice of what's saved  [DONE]
Drop STORED SETTINGS (the checkboxes in Manage Profiles and `profiles::Stored`). A profile
always holds everything. The reader ignores an old `stored` field; schema_version goes up,
and the writer, reader and round-trip test change together. No compatibility needed before
v0.1.0, but an old file must still load.

## Q25 Show state stays out of profiles  [DONE]
Audience Screen marks (and anything else from the Show) belong to the Show (`show.json`),
not to profiles. Profiles stop saving and loading audience marks. The status stops
counting them (`audience_differences` goes). The Inspector's Audience Screen toggle stays
and is kept in `show.json` only.
- Decided: audience marks only. Joins stay in profiles.

## Q26 Soundboard: copy a chosen sound off the UI thread  [DONE (commit on ccr-53c2a510-qo5z6q)]
`Folders::put_sound` reads and copies the whole file on the UI thread (Choose… or a drop
on a button). A large file freezes the app and can trip the 5 s freeze report. Copy on a
worker. The button shows that it's copying, and a failure is noted on the button as now.

## Q27 Drop unused strings  [DONE]
`changelog-older`, `external-output-tip`, `load-profile-later` and `pattern-no-image` are
in `seraphim.ftl`, but nothing uses them. Also `show-stage` and `show-live`, if Q3 leaves
them unused (check the header's other uses first).

## Q28 Stopwatch: no −1 +1 −5 +10  [DONE: app and core; the CLI has no adjust]
In Stopwatch mode the adjust buttons are disabled (with a tip), and their keys do nothing.
Core `Clock::adjust` ignores a stopwatch, and `seraphim-cli timer` adjust says it doesn't
apply to a stopwatch.

## Q29 CLI: profile commands  [DONE]
`seraphim-cli profile list` (names, and whether each matches, per Q23) and
`profile load <name>` (stages it, as the app does; Apply stays behind the `apply`
feature). JSON output, English, as the rest of the CLI.

## Q30 Throttle show.json  [DONE]
`save_show` runs every frame and isn't throttled. Dragging Media's X/Y offset or volume
rewrites show.json on every frame, on the UI thread. Write at most every 0.5 s, as
`persist` does for seraphim.conf. Volume is written once the drag ends. Always write on
exit.
- `app/show.rs` `save_show`, `app/mod.rs` (frame loop and exit).

## Q31 Bells and fade on time while a dialog is open  [DONE: clocks tick on their own window thread; late bells skipped]
The Heads Up / Time's Up bells and the fade at zero are checked in the UI loop
(`app/outputs.rs` `tick_clocks`). A modal file dialog (Choose…, Import…) stops that
loop, so they ring late, when it closes. Move the check to a thread that doesn't wait on
the UI (the overlay's or a small timer thread). At the least, don't ring a bell that's
more than a few seconds late.
- Check on Windows: does the countdown on the audience screen keep counting while a file
  dialog is open? The overlays run on their own thread, so it should.

## Q32 One table of actions  [DONE: tooltips and Ctrl+K read APP_SHORTCUTS (`shortcut_keys`); a test checks names and clashes]
Shortcuts, the tooltips' keys (Q10), the number keys (Q8) and Ctrl+K (Q22) all read one
table of actions: id, key, i18n name. A test checks that no two actions share a key and
that every action's string exists. Do this before Q8, Q10 and Q22.

## Q33 Long names in the demo walk  [DONE: scene 24-long-names; Inspector and Show panel titles cut with a tip]
One demo monitor and one profile get a 40-character name, so the CI screenshots show
cut-off text in the canvas, table, Inspector header, Show panel title and profile menu.
Check that each is cut with "…" and shown in full on hover.

## Q34 Timer: type a length with seconds  [DONE]
The field already takes `15` (minutes), `1830` or `18:30` (until a time of day), and `0`
(stopwatch). Add a way to type minutes and seconds.
- Decided: `7m30`, `90s` and `45m` for lengths with seconds; the colon stays for times of day.
  A hint under the field when it can't read what was typed.
- Core `show::parse_typed` plus tests. `seraphim-cli timer` takes the same text.

## Q35 Profile import off the UI thread  [DONE]
Import… reads the chosen JSON on the UI thread (`app/profile.rs` `import_profiles`). A
network drive can hang it. Read and parse on a worker, as the sound copy does (Q26), and
store the profiles when it's done.

## Q36 Show panel: drop media on the Media section  [DONE]
Dropping a picture or video on the Show panel's Media section puts it in that screen's
Preview media. Today a drop only works on canvas tiles. It uses the same import path
(`import_media`).

## Q37 Test: a clock frame asks for its next second  [DONE]
A test that a frame with a clock always sets `next_in` (≤ 1 s), and that a moving
picture's sooner frame wins, so the freeze during a file dialog can't come back unnoticed.
`render_whole` needs a seam (pure function for `next_in`) to be testable on Linux.

## Q38 The "too late to ring" limit in core  [DONE]
Move the 3 s `BELL_LATE_SECS` and the bell / fade decision from `app/outputs.rs`
`tick_clocks` into core (`show`), with tests: on time rings; 3 s late rings; 4 s late
fades but doesn't ring.

## Q39 Timer: first Enter sets, second Enter starts  [DONE]
In the timer field, the first Enter sets the typed length (as now). Enter again, with
nothing new typed, starts it. Same on a tile's typed digits. Hint text under the field
says so.

## Q40 Overtime in the window title  [DONE]
While a countdown is in overtime on any screen, the window's title (taskbar) reads
"+2:14 · Seraphim", so it's seen with Seraphim minimized. Back to "Seraphim" when none is.
With several, the longest overtime.

## Q41 Message presets  [DONE]
The message field remembers the last 5 messages sent (▾ beside it; a click fills the
field). Kept in settings, and cleared with Settings → Safety's clear-history option.

## Q42 Title bar: Snap Layouts on Maximize  [DONE in code: `seraphim-win/src/snap.rs` subclasses the main window; to check on Windows (test script, checks by eye)]
Windows 11 shows the Snap Layouts flyout when the pointer is over Maximize. Seraphim draws
its own title bar, so the flyout never appears. Answer `WM_NCHITTEST` with `HTMAXBUTTON`
over the Maximize button's rect, from `seraphim-win`, with the rect taken from
`chrome.rs`. The button's hover and press still look as they do now.
- Check on Windows: the flyout opens on hover, a click still maximizes and restores, and
  it works at 100 %, 150 % and 200 % scaling.

## Q43 Dialog buttons in Windows order  [DONE: `widgets::dialog_buttons`; Enter saves on the exit prompt and loads in Manage Profiles]
The main action comes first, then Close or Cancel: [Load Profile] [Close], not
[Close] [Load Profile] (09-profiles.png). Check every dialog (profiles, the
keep-or-revert dialog, the confirm-send and confirm-apply dialogs, Settings) and make the
order a shared helper in `widgets.rs`. Enter runs the main action and Esc closes.

## Q44 Apply stays Apply  [DONE]
While the Queue list is open, Apply's label changes to "Confirm"
(`views/bottom_bar.rs`), so one button has two names. Keep it "Apply". The
keep-or-revert dialog after it is already Windows' own pattern ("Keep these display
settings?", Keep Changes / Revert, with a countdown) and stays as it is.
- Remove the `confirm` string if nothing else uses it.

## Q45 Toggles show On / Off  [DONE]
Like Windows Settings, each toggle has its state as text beside it: "On" or "Off", to
the left of the switch. That covers Primary Display, Audience Screen, and the toggles in
Settings. Do it in the shared toggle in `widgets.rs`, with i18n strings.

## Q46 Contrast check  [DONE: TEXT3 0x7a → 0x8c; test in theme.rs]
Measure the theme's text colours against the backgrounds they're drawn on (BG, panel,
tile header) and raise any below WCAG 4.5:1 (3:1 for large text and icons). Suspects:
`TEXT3` (tile subtitles, table Model, hints) and disabled labels. Add a unit test in
`theme.rs` that computes the ratios, so a later colour change can't drop below them.

## Q47 Keyboard focus and Tab order  [PARTLY: accent focus ring after Tab, number keys idle while a control has focus; Tab follows drawing order (title bar, bottom bar, soundboard, Inspector, Show panel, canvas), which the panels' layout needs; the test script asks for the order on Windows]
Tab moves through the bottom bar, Inspector, Show panel and dialogs in reading order,
with a visible accent focus ring (2 px, outside the control). Space and Enter press the
focused button. Esc leaves a text field without losing what was typed. Check that the
canvas keys (Q8, the arrows) only act when no control has focus.

## Q48 Always a space before %  [DONE: `model::percent`]
A space before % everywhere, as the sound volumes already have ("65 %"): scale "150 %",
"Gray 50 %", the table and the tile specs. One formatter in core, used by app and CLI
text (the CLI's JSON stays numeric). Check i18n strings that write % themselves.

## Q49 Labels on the view buttons  [DONE]
The four buttons at the top left (Tabular, Preview, Interactive, Video) are icons only.
The active one shows its label (as in 06-tabular.png). With the window wide enough, all
of them show labels; when narrow, they're icon-only with tooltips. They drop their labels
before the bottom bar's (Q1, Q11).

## Q50 Floating Show panel: title with a squared number and the Live timer  [DONE in code: `1` + U+FE0E + U+20E3; how Windows draws it is a check by eye in the test script]
The title (`pattern-window-title`, now "[ 1 ] U27 4K") becomes the number in a square,
then the nickname: "1⃣ U27 4K". With the Timer section Live on that screen, the time comes
first: "12:34 · 1⃣ U27 4K". Overtime "+2:14 · …", paused "⏸ 12:34 · …". A timer only
in Preview isn't shown, and neither is the plain clock. The title updates once a second
(egui sets the viewport title only when it changes).
- Decided: the keycap form, in monochrome (as the rest of the title).
- Open, needs Windows: which sequence Windows' title bar (Segoe UI) draws as a
  monochrome keycap. Try in order: `1` + U+FE0E + U+20E3 (text presentation), then
  `1` + U+20E3 (no variation selector). Windows may still draw these in colour from
  Segoe UI Emoji. Fallback if both are coloured or broken: `1` + U+20DE (combining
  enclosing square), or ❶ (U+2776…). Make a small test build or a `seraphim-cli`
  debug command that opens a window with all four titles, and pick one by eye.
- 10 and above: two keycaps ("1⃣0⃣"), or 🔟 only if colour is accepted. Choose with the glyph.
- i18n: `pattern-window-title` takes `$n` already formatted, plus `$timer` (empty or
  "12:34 · "). The number glyph is built in code, not in the .ftl.
- Goes with Q40 (overtime in the main window's title): one shared formatter for "timer
  text in a title".
