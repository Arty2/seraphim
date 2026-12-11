# Plan: the Show panel reworked, and waiting music

Changes to the app's Show panel, the tile square and the Inspector toggle, and a new
soundboard button, 0, that plays music Seraphim makes as it goes. Some of the panel
changes come from
the remote-control design exercise ([proposals/remote-control.md](../proposals/remote-control.md), now kept for later),
where they read better than what the app has. Nothing here is built yet. The designs are
`design/mockups/show.html?s=app` and `?s=square`; render them with
`node design/mockups/show-render.js <folder>`. The current look is taken from the CI
screenshots of 881df4f.

## Changes

1. **Black moves to the title row.** Its order is number, ★, name, ▾ … Black (eye), Pin, Float / Dock.
   Right-click on Black still blacks out every other screen.
2. **No × while docked in the Graphical view.** There, a docked panel closes with the
   canvas's Show button (it's lit while the panel is open) or Esc. In the Tabular view,
   which has no Show button, the docked panel keeps its ×. Floating, the window's own ×
   closes it, as now.
3. **The pictures sit right under the title row**, as now, and the whole screen's
   Preview | Live sits under them on its own, full width (Black no longer beside it).
4. **Each section's Preview | Live moves into its heading row.** The name (TIMER, MEDIA,
   MASKS, PATTERNS) is on the left, then a narrower switch and Reset on the right. The
   section gains a row of height. With nothing set the switch is dimmed, as now.
5. **Reset uses Carbon `reset`** (a curved arrow), in place of `reset--alt`. Same
   tooltip and action.
6. **The tile square's blank state** is the square itself with two right-angle corners
   drawn inside it, top right and bottom left, sized to the square, as in the Show
   button's glyph, in thin (1 px) grey strokes. No icon sits inside, and no cross. This
   applies on canvas tiles and in the Inspector's header. A pattern or media still show
   as they do now. A timer, clock or stopwatch shows its icon larger, about four fifths
   of the square's side (now `ICON_SMALL`, 14 px), in white, so it reads at a glance.
   The Patterns section's **None** tile keeps its cross: there it means "no pattern".
7. **The soundboard stays at the window's right edge**, as today. Its buttons keep no
   labels.
8. **The Inspector's toggle moves to the top of the soundboard column**, centred in it,
   with a short line under it. It leaves the toolbar, so the window buttons stay in the
   top-right corner. In the Tabular view, where there is no Inspector, it's hidden, as now.

## Waiting music: button 0

Music for before a show, a break or the end: made by Seraphim as it plays, endless, never
quite the same twice. It is in the spirit of handheld and console game menu and title
music: upbeat, bright, bouncy, a little jazzy, and still well-sounding (soft, filtered
tones, nothing harsh).
Seraphim writes its own tunes; nothing is copied, and no recording ships with it.

### How it behaves

- **First on the soundboard**, above the ding, numbered **0**, with Carbon's
  `partition--auto` icon. It can't be replaced or removed: no Replace…, no file
  dropped on it. A file `00_…` in the sounds folder is ignored.
- **Ctrl+0, or a click: fades in over 2 s.** Again: fades out over 2 s and stops. While
  it plays, the button shows the equalizer, as a playing sound does.
- **Stop All moves to Ctrl+Shift+0** (from Ctrl+0), and stops the music too. That
  matches Ctrl+Shift+1 … 9, which stop sound 1 … 9. The Shortcuts table, tooltips, the
  manual and `seraphim-cli` follow.
- **It ducks under a cue.** It plays on its own stream, so a ding, the bells or a sound
  of your own doesn't stop it: the music drops to 30 % over 0.3 s while the cue plays,
  and comes back over 1 s after it ends.
- **The soundboard's volume** sets its level, as for the other sounds. It has no
  right-click menu (the soundboard's menus offer only Replace…, on the user's sounds).
- **One piece until it's shuffled**: the seed is kept in the settings, so the tune
  someone liked plays again next time; a long press or Shift+click on button 0 (or `sound 0
  shuffle`) fades across to a new one. The seed is in
  Settings → Debug and the button's tip (`--music-seed` plays a given one). The same
  long press or Shift+click on a user's sound button turns its Loop on or off.
- **Each piece picks its own band** (`composer::Ensemble`): the lead (flute, marimba or
  vibraphone), the chords (piano, organ, the piano with the organ held under it, or a voice
  organ: a saw through sliding vowel formants, each chord sung as a babbled syllable),
  with or without the glockenspiel, the whistle doubling and the kick, how often the
  bass walks, and how much it swings.
- **`seraphim-cli`**: `sound 0` toggles it, `sound 0 play` / `sound 0 stop`, `sound 0 shuffle`; `sound stop
  all` stops everything; `state` lists `music` (playing, seed). No old forms kept.

### The music

Generated a phrase at a time, from a seed, by rules (no samples):

- **Form:** 8-bar phrases at 112–124 BPM, straight (the music played as people walk
  into an event; a swing made it sound like a jingle). A short motif is stated, then
  repeated with small changes, then answered: hummable rather than random. The first
  phrase builds in (hats, then kick, bass and pluck halfway, the clap at the end).
  Every 4 to 8 phrases there's a bridge, a breakdown (building back in) or a lift up a
  fourth, then a return to the home key.
- **Harmony:** pop's four-chord loops (I–V–vi–IV, vi–IV–I–V, IV–V–iii–vi and kin), a
  loop played twice or two loops a phrase, with add9 and seventh colours; now and then a
  borrowed iv, or ♭VI–♭VII rising into I. Chords voiced close: piano stabs pushed (1,
  the "and" of 2, 4), or the voice organ singing them, or an organ pad pumping with the
  kick; a soft synth pluck runs through the chord in eighths (sixteenths in a lift).
- **Melody:** chord tones on strong beats, passing and neighbour notes between, mostly
  steps with leaps that resolve, kept within an octave and a half, phrases ending on
  the tonic or the third. Played on a flute, a marimba or a vibraphone, one per piece,
  sometimes doubled an octave up on a soft whistle-like sine.
- **Bass:** pulsing eighths on the root, or root and octave bouncing, now and then a
  step into the next chord.
- **Drums:** the kick on every beat or a pop beat (1, the "and" of 2, 3), a clap on 2
  and 4 with a roll into the next phrase, closed hats on the off-beats.
- **Sound:** simple synthesized voices (FM marimba or vibraphone or a breathy flute,
  FM electric piano, drawbar organ, voice organ, filtered-saw pluck and bass, sine
  whistle, a sine-sweep kick, noise clap and hats), band-limited, the pad, voice and
  pluck ducking under each kick, a little stereo spread, and a small room reverb.
  Peaks stay under −6 dBFS, so it never clips under the soundboard's volume.

### Code: one module, edited on its own

- **`seraphim-core::music`** (pure, no FFI; tests on Linux):
  - `music/mod.rs`: `WaitingMusic::new(seed)` and `fill(&mut [f32])`, which writes the
    next block of 48 kHz stereo samples. Nothing else of Seraphim's is involved.
  - `composer.rs`: form, chords, motif and variation, melody, bass, drums, as events.
  - `voices.rs`: the instruments and the reverb.
  - The rules and the numbers (tempo range, chord tables, the voices' settings) are
    named constants at the top of each file, commented, so the music can be changed in
    one place without touching the rest.
- **`seraphim-win::music_stream`**: a WASAPI shared-mode stream, as the Sync click's
  (`sync_audio.rs`), on its own thread, pulling blocks from `WaitingMusic`. Also the
  fades and the ducking gain.
- **`seraphim-app`**: button 0 in `views/soundboard.rs`, Ctrl+0 / Ctrl+Shift+0 in
  `app/mod.rs`, the duck when a cue starts and ends (the sound player already reports
  both).
- **Tests (core):** the same seed gives the same samples; different seeds differ; no
  sample over the peak limit, and no NaN, over an hour of output; every melody note
  belongs to its chord or resolves to one on the next beat; phrases are 8 bars long; a
  block takes well under its own length to make (time-checked).
- **A way to listen without Windows:** `cargo run -p seraphim-core --example
  waiting-music -- <seed> <minutes> out.wav` writes a WAV, so the tunes can be judged
  and tuned on any machine.

## Where in the code

| Change | Files |
|---|---|
| 1–3 | `views/pattern_window/header.rs` (`title_bar`, `top_row`) |
| 4–5 | `header.rs` (`stage_switch`, `preview_live` takes a width), each section's caller (`timer.rs`, `media.rs`, `masks.rs`, `patterns.rs`); `icons.rs` gains `Reset` (`assets/icons/carbon/reset.svg` is there) |
| 6 | `views/patterns.rs` (the square: two 1 px corner strokes, inset by a fifth of its side, when nothing shows; the timer's icon at four fifths of the side), `views/inspector.rs` (its header uses the same square) |
| 7–8 | `chrome.rs` (the toggle leaves the toolbar), `views/soundboard.rs` (the toggle at the top; the scroll area starts under it) |
| Text | `assets/i18n/en/seraphim.ftl`: the docked ×'s tooltip stays (Tabular only); button 0's name and tooltip, and the Stop All key, change |

For the panel changes, check in `--demo` and in the CI screenshot walk (scenes 14–22 show the panel). Add the
change to `CHANGELOG.md`. Run fmt, the core and CLI tests, and clippy for Windows both
ways. The panel changes touch nothing in core.

## Decided along the way

- **The Inspector's toggle** sits at the top of the soundboard column, not in the
  toolbar; the window buttons keep the top-right corner.
- **No settings button** on the desktop panel (the phone design's gear is the remote's).
- **The docked × stays in the Tabular view** only.

## Order of work

1. **Panel** (changes 1–8): one pull request, checked in `--demo` and by the CI
   screenshot walk; CHANGELOG entry.
2. **Waiting music**: `core::music` and its WAV example first (judged by ear on any
   machine, tests on Linux), then `seraphim-win::music_stream`, then button 0, the keys
   and ducking in the app. A second pull request, with its CHANGELOG entry.
