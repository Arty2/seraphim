//! A soundboard button's popup, in place of a tooltip: its tracks with their lengths
//! (about [`ROWS_SHOWN`], scrolling for more; a click plays one, or pauses the one it's
//! on); Back, Play/Pause, Stop and Next; Loop (off, one track, all) and the list's total
//! on your own sounds; Replace in its header.
//!
//! It opens on hover and stays while the pointer moves into it; a right-click opens it
//! to stay until a click elsewhere or Esc. A cue (the built-in sounds, and one of your
//! own under [`SHORT`]) is one row: its name, then Play and Stop. The waiting music's
//! shows its pieces in four words each (style, lead, chords, tempo), no lengths, always
//! loops its piece, and has the piece's seed to type in its header. Under the transport,
//! past a hairline, the keys that do the same.

use std::time::Duration;

use egui::{Align2, Area, Context, Id, Order, Rect, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::music::Piece;
use seraphim_core::settings::LoopMode;
use seraphim_core::sounds::{clock, middle_cut};

use crate::app::{Command, SeraphimApp, Transport};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::popup_frame;

/// A sound shorter than this is a cue: its popup has only its name and Replace.
pub const SHORT: Duration = seraphim_core::sounds::CUE_UNDER;

/// The popup's width, points (inside its frame).
const WIDTH: f32 = 288.0;
/// Space between the button and the popup, points.
const GAP: f32 = 6.0;
/// How long the pointer may be off both the button and a hover popup before it
/// closes, seconds: time to cross the gap between them.
const GRACE_S: f64 = 0.3;
/// A row of the list: its height, and the marker column at its left.
const ROW_H: f32 = 26.0;
const MARK_W: f32 = 16.0;
/// How many rows show before the list scrolls.
const ROWS_SHOWN: f32 = 6.0;
/// Room at each side of a row's text, points.
const ROW_PAD: f32 = 8.0;
/// The header's and the small buttons' side, and their icons'.
const SMALL: f32 = 28.0;
const SMALL_ICON: f32 = 16.0;
/// The transport's buttons, and their icons.
const TRANSPORT: egui::Vec2 = egui::Vec2::new(36.0, 32.0);
/// Every popup's header row is this tall (a cue's, a playlist's, the music's), so the
/// popups line up when one replaces another.
const HEADER_H: f32 = TRANSPORT.y;
const TRANSPORT_ICON: f32 = 18.0;
/// The progress bar under the track playing: its height, points.
const PROGRESS_H: f32 = 2.0;
/// The music's seed field, in its header: six digits' width, points.
const SEED_W: f32 = 64.0;

/// What a popup is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    /// Button 0, the waiting music.
    Music,
    /// A sound button, by slot.
    Sound(usize),
}

/// The popup open now, kept in egui's memory between frames.
#[derive(Debug, Clone, Copy)]
struct Open {
    subject: Subject,
    /// The button it's for, where it was last drawn.
    anchor: Rect,
    /// Opened by a right-click: stays until a click elsewhere or Esc.
    sticky: bool,
    /// When the pointer left both the button and the popup (a hover popup).
    left_at: Option<f64>,
}

fn key() -> Id {
    Id::unique("sound_popup")
}

fn open(ctx: &Context) -> Option<Open> {
    ctx.data(|d| d.get_temp(key()))
}

fn set(ctx: &Context, open: Option<Open>) {
    ctx.data_mut(|d| match open {
        Some(o) => {
            d.insert_temp(key(), o);
        }
        None => d.remove::<Open>(key()),
    });
}

/// Whether a popup opened by a right-click is open (Esc closes it first).
pub fn is_sticky_open(ctx: &Context) -> bool {
    open(ctx).is_some_and(|o| o.sticky)
}

/// A button that has a popup, this frame: hovered, it opens one (unless one opened by a
/// right-click shows for another); right-clicked, one that stays.
pub fn track(ui: &Ui, resp: &egui::Response, subject: Subject) {
    let ctx = ui.ctx();
    let now = open(ctx);
    if resp.secondary_clicked() {
        set(
            ctx,
            Some(Open {
                subject,
                anchor: resp.rect,
                sticky: true,
                left_at: None,
            }),
        );
    } else if resp.hovered() && !now.is_some_and(|o| o.sticky && o.subject != subject) {
        // After a tooltip's delay, so sweeping down the bar opens none; at once while
        // another button's popup shows.
        let time = ui.input(|i| i.time);
        let since =
            ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(hover_key(), || (subject, time)));
        let start = if since.0 == subject { since.1 } else { time };
        ctx.data_mut(|d| d.insert_temp(hover_key(), (subject, start)));
        let delay = f64::from(ui.style().interaction.tooltip_delay);
        if now.is_some() || time - start >= delay {
            set(
                ctx,
                Some(Open {
                    subject,
                    anchor: resp.rect,
                    sticky: now.is_some_and(|o| o.sticky && o.subject == subject),
                    left_at: None,
                }),
            );
        } else {
            ctx.request_repaint_after(Duration::from_secs_f64(delay - (time - start)));
        }
    } else {
        if ctx
            .data(|d| d.get_temp::<(Subject, f64)>(hover_key()))
            .is_some_and(|(s, _)| s == subject)
        {
            ctx.data_mut(|d| d.remove::<(Subject, f64)>(hover_key()));
        }
        if let Some(mut o) = now.filter(|o| o.subject == subject) {
            // Kept where the button is now (the bar scrolls).
            o.anchor = resp.rect;
            set(ctx, Some(o));
        }
    }
}

/// Where the button being hovered, and since when, is kept until its popup opens.
fn hover_key() -> Id {
    Id::unique("sound_popup_hover")
}

/// Closes a popup for `subject`: its button has none now (a file taken away).
pub fn forget(ctx: &Context, subject: Subject) {
    if open(ctx).is_some_and(|o| o.subject == subject) {
        set(ctx, None);
    }
}

/// The popup open now, if one is, by the button it's for; and whether it closes.
pub fn show(ctx: &Context, app: &SeraphimApp, out: &mut Vec<Command>) {
    let Some(mut o) = open(ctx) else {
        return;
    };
    let area = Area::new(key().with("area"))
        .order(Order::Foreground)
        .pivot(Align2::LEFT_TOP)
        .fixed_pos(pos2(o.anchor.right() + GAP, o.anchor.top()))
        .constrain(true)
        .show(ctx, |ui| {
            popup_frame().show(ui, |ui| {
                ui.set_width(WIDTH);
                match o.subject {
                    Subject::Music => music(ui, app, out),
                    Subject::Sound(slot) => sound(ui, app, slot, out),
                }
            });
        });
    let popup = area.response.rect;
    let (pointer, pressed, escape, time) = ctx.input(|i| {
        (
            i.pointer.interact_pos(),
            i.pointer.any_pressed(),
            i.key_pressed(egui::Key::Escape),
            i.time,
        )
    });
    // The button, the popup and the gap between them: crossed on the way in.
    let bridge = Rect::from_min_max(
        pos2(o.anchor.right(), o.anchor.top().max(popup.top())),
        pos2(popup.left(), o.anchor.bottom().min(popup.bottom())),
    );
    // Typing the music's seed keeps it open too, wherever the pointer drifts.
    let typing = ctx.memory(|m| m.has_focus(seed_field_id()));
    let over = typing
        || pointer.is_some_and(|p| {
            popup.contains(p)
                || o.anchor.contains(p)
                || (bridge.is_positive() && bridge.contains(p))
        });
    let close = if escape {
        true
    } else if o.sticky {
        pressed && !pointer.is_some_and(|p| popup.contains(p) || o.anchor.contains(p))
    } else if over {
        o.left_at = None;
        false
    } else {
        let left = *o.left_at.get_or_insert(time);
        ctx.request_repaint_after(Duration::from_secs_f64(GRACE_S));
        time - left > GRACE_S
    };
    set(ctx, (!close).then_some(o));
}

/// The waiting music's popup: its pieces, four words each; Back, Play/Pause, Stop,
/// Next; Loop always on its one piece.
fn music(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let row = title_row(ui, &app.i18n.t("music-name"), HEADER_H, SEED_W + 4.0);
    seed_field(
        ui,
        Rect::from_center_size(
            pos2(row.right() - SEED_W / 2.0, row.center().y),
            vec2(SEED_W, SMALL),
        ),
        app,
        out,
    );
    if let Some(note) = &app.music_note {
        problem(ui, note);
    }
    let playing = app.music_playing();
    let (pieces, at) = app.music_pieces.all();
    let rows: Vec<Row> = pieces
        .iter()
        .enumerate()
        .map(|(k, &seed)| {
            let mut row = Row::other(piece_words(app, seed));
            row.tip = Some(
                app.i18n
                    .t_args("music-seed", &[("seed", seed.to_string().into())]),
            );
            if k == at {
                row.current = Some(if playing { Mark::Playing } else { Mark::Ready });
            }
            row
        })
        .collect();
    if let Some(k) = list(ui, &rows, Subject::Music) {
        out.push(Command::MusicPick(k));
    }
    footer(
        ui,
        app,
        out,
        &Footer {
            loop_mode: None,
            playing,
            paused: false,
            can_back: app.music_pieces.can_back(),
            can_next: true,
            total: None,
            on: Subject::Music,
        },
    );
    keys(ui, app, Subject::Music, false);
}

/// A sound button's popup: its tracks and transport, or (a short sound) its name and
/// Replace only.
fn sound(ui: &mut Ui, app: &SeraphimApp, slot: usize, out: &mut Vec<Command>) {
    let file = seraphim_core::sounds::slots(&app.folders.sound_files)
        .into_iter()
        .nth(slot)
        .flatten()
        .unwrap_or_default();
    let name = seraphim_core::sounds::display_name(&file).to_owned();
    let own = slot >= seraphim_core::sounds::BUILT_IN;
    let notes = |ui: &mut Ui| {
        if app.sounds_copying.contains(&slot) {
            note(ui, &app.i18n.t("sound-copying"));
        }
        if let Some(n) = app.sound_notes.get(&slot) {
            problem(ui, n);
        }
    };
    let tracks = app.slot_list(slot).filter(|t| !t.entries.is_empty());
    let length = |k: usize| {
        let tracks = tracks.as_ref()?;
        let live = (k == tracks.at).then_some(tracks.length).flatten();
        live.or_else(|| app.sound_length(&tracks.entries[k]))
    };
    // A cue (a built-in sound, or a short one of yours, or one not read yet): one row.
    let Some(tracks) = tracks
        .as_ref()
        .filter(|t| t.playlist || (own && !length(0).is_some_and(|l| l < SHORT)))
    else {
        let sounding = tracks.as_ref().is_some_and(|t| t.playing || t.paused);
        cue(ui, app, slot, &name, own, sounding, out);
        notes(ui);
        keys(ui, app, Subject::Sound(slot), false);
        return;
    };
    header(ui, &name, own, app, out);
    notes(ui);
    let mode = app.settings.sounds.loop_mode(slot);
    let wrap = mode == LoopMode::All && tracks.playlist;
    let (_, after) = seraphim_core::playlist::neighbours(tracks.entries.len(), tracks.at, wrap);
    let mut rows: Vec<Row> = tracks
        .entries
        .iter()
        .enumerate()
        .map(|(k, e)| Row::other(e.label().to_owned()).length(length(k)))
        .collect();
    let mut now = Row::other(tracks.entries[tracks.at].label().to_owned());
    now.current = Some(match (tracks.playing, tracks.paused) {
        (_, true) => Mark::Paused,
        (true, false) => Mark::Playing,
        (false, false) => Mark::Ready,
    });
    let full = length(tracks.at);
    now.time = match (tracks.position.filter(|_| tracks.playing), full) {
        (Some(at), Some(of)) => Some(format!("{} / {}", clock(at), clock(of))),
        (Some(at), None) => Some(clock(at)),
        (None, of) => of.map(clock),
    };
    now.progress = tracks
        .position
        .filter(|_| tracks.playing)
        .zip(full)
        .map(|(at, of)| (at.as_secs_f32() / of.as_secs_f32().max(f32::EPSILON)).clamp(0.0, 1.0));
    rows[tracks.at] = now;
    if let Some(k) = list(ui, &rows, Subject::Sound(slot)) {
        out.push(Command::SoundTransport(slot, Transport::Pick(k)));
    }
    // The whole list's length, where every track's is known (a playlist only).
    let total = tracks
        .playlist
        .then(|| {
            (0..tracks.entries.len())
                .map(length)
                .sum::<Option<Duration>>()
        })
        .flatten();
    footer(
        ui,
        app,
        out,
        &Footer {
            loop_mode: Some((mode, tracks.playlist)),
            playing: tracks.playing && !tracks.paused,
            paused: tracks.paused,
            can_back: true,
            can_next: after.is_some(),
            total,
            on: Subject::Sound(slot),
        },
    );
    keys(ui, app, Subject::Sound(slot), tracks.playlist);
    if tracks.playing {
        ui.ctx()
            .request_repaint_after(crate::views::audio::EQUALIZER_FRAME);
    }
}

/// A cue's one row: its name at the left (cut in the middle when long); Replace (your
/// own sounds), Play (from its start) and Stop at the right.
fn cue(
    ui: &mut Ui,
    app: &SeraphimApp,
    slot: usize,
    name: &str,
    own: bool,
    sounding: bool,
    out: &mut Vec<Command>,
) {
    let gap = 4.0;
    let right = 2.0 * TRANSPORT.x + gap + if own { SMALL + gap } else { 0.0 };
    let r = title_row(ui, name, HEADER_H, right);
    let stop = Rect::from_min_size(pos2(r.right() - TRANSPORT.x, r.top()), TRANSPORT);
    let play = stop.translate(vec2(-(TRANSPORT.x + gap), 0.0));
    let t = |k: &str| app.i18n.t(k);
    if transport_button(ui, play, Icon::Play, true, true, &t("popup-play")).clicked() {
        out.push(Command::PlaySound(slot));
    }
    if transport_button(ui, stop, Icon::Stop, false, sounding, &t("popup-stop")).clicked() {
        out.push(Command::StopSound(slot));
    }
    if own {
        let at = Rect::from_min_size(
            pos2(play.left() - gap - SMALL, r.center().y - SMALL / 2.0),
            vec2(SMALL, SMALL),
        );
        replace_button(ui, at, app, out);
    }
}

fn seed_field_id() -> Id {
    Id::unique("music seed field")
}

/// The music's seed, at the right of its header: digits only; Enter plays that piece.
/// Shows the piece playing (or next) while it isn't being typed in.
fn seed_field(ui: &mut Ui, at: Rect, app: &SeraphimApp, out: &mut Vec<Command>) {
    let id = seed_field_id();
    let now = app.music_pieces.now().to_string();
    // Read before the field draws: it gives the focus up on Enter.
    let focused = ui.memory(|m| m.has_focus(id));
    let enter = focused && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let mut text = if focused {
        ui.data(|d| d.get_temp::<String>(id)).unwrap_or(now)
    } else {
        now
    };
    let digits = seraphim_core::settings::MUSIC_SEED_MAX.to_string().len();
    // The header row's height (a field keeps a button's, which put it below the
    // title's line), its middle on the title's; the digits in its middle.
    ui.put(
        at,
        crate::widgets::field(&mut text)
            .id(id)
            .min_size(vec2(0.0, at.height()))
            .char_limit(digits)
            .align(egui::Align2::CENTER_CENTER)
            .desired_width(at.width()),
    )
    .on_hover_text(app.i18n.t("music-seed-field-tip"));
    text.retain(|c| c.is_ascii_digit());
    if enter
        && let Ok(seed) = text.parse::<u64>()
        && (1..=u64::from(seraphim_core::settings::MUSIC_SEED_MAX)).contains(&seed)
    {
        out.push(Command::MusicSeed(seed));
    }
    ui.data_mut(|d| d.insert_temp(id, text));
}

/// The keys for what the popup does, in small type under its transport: button 0's,
/// or a sound's (the first nine have keys; a playlist's go to the next and back).
fn keys(ui: &mut Ui, app: &SeraphimApp, subject: Subject, playlist: bool) {
    let text = match subject {
        Subject::Music => app.i18n.t("popup-keys-music"),
        Subject::Sound(slot) if slot < seraphim_core::sounds::KEYED_SLOTS => app.i18n.t_args(
            if playlist {
                "popup-keys-playlist"
            } else {
                "popup-keys-sound"
            },
            &[("n", (slot + 1).into())],
        ),
        Subject::Sound(_) => return,
    };
    ui.add_space(6.0);
    rule(ui);
    ui.add_space(4.0);
    let g = ui
        .painter()
        .layout(text, theme::small(), theme::TEXT3, WIDTH - 2.0 * ROW_PAD);
    let (r, _) = ui.allocate_exact_size(vec2(WIDTH, g.size().y), Sense::hover());
    ui.painter().galley(
        pos2(r.center().x - g.size().x / 2.0, r.top()),
        g,
        theme::TEXT3,
    );
}

/// A piece of waiting music in four words: style, lead, chords, tempo.
fn piece_words(app: &SeraphimApp, seed: u64) -> String {
    use seraphim_core::music::composer::{Comp, Style};
    use seraphim_core::music::voices::Bell;
    let p = Piece::of(seed);
    let style = match p.style {
        Style::Pop => "music-style-pop",
        Style::Lounge => "music-style-lounge",
        Style::Swing => "music-style-swing",
        Style::Noir => "music-style-noir",
    };
    let lead = match p.lead {
        Bell::Marimba => "music-lead-marimba",
        Bell::Vibes => "music-lead-vibes",
        Bell::Flute => "music-lead-flute",
        Bell::Trumpet => "music-lead-trumpet",
    };
    let chords = match p.comp {
        Comp::Piano => "music-comp-piano",
        Comp::Organ => "music-comp-organ",
        Comp::Both => "music-comp-both",
        Comp::Voice => "music-comp-voice",
        Comp::Rhodes => "music-comp-rhodes",
        Comp::Horns => "music-comp-horns",
    };
    app.i18n.t_args(
        "music-words",
        &[
            ("style", app.i18n.t(style).into()),
            ("lead", app.i18n.t(lead).into()),
            ("chords", app.i18n.t(chords).into()),
            ("bpm", format!("{:.0}", p.bpm).into()),
        ],
    )
}

/// The header: the name, cut in the middle so its end shows; Replace (your own sounds).
fn header(ui: &mut Ui, name: &str, replace: bool, app: &SeraphimApp, out: &mut Vec<Command>) {
    let row = title_row(ui, name, HEADER_H, if replace { SMALL * 2.0 } else { 0.0 });
    if replace {
        let at = Rect::from_center_size(
            pos2(row.right() - SMALL / 2.0, row.center().y),
            vec2(SMALL, SMALL),
        );
        replace_button(ui, at, app, out);
    }
}

/// Replace: picks another file for the open popup's button, and closes the popup.
fn replace_button(ui: &mut Ui, at: Rect, app: &SeraphimApp, out: &mut Vec<Command>) {
    let tip = app.i18n.t("sound-menu-replace");
    if small_button(ui, at, Icon::AddAlt, theme::TEXT, true, &tip).clicked() {
        if let Some(Subject::Sound(slot)) = open(ui.ctx()).map(|o| o.subject) {
            out.push(Command::ChooseSound(slot));
        }
        set(ui.ctx(), None);
    }
}

/// A row with a name at its left, cut in the middle to leave `right` points free at
/// its right (the whole name on hover when cut). Returns the row.
fn title_row(ui: &mut Ui, name: &str, height: f32, right: f32) -> Rect {
    let (row, _) = ui.allocate_exact_size(vec2(WIDTH, height), Sense::hover());
    let font = theme::button_strong();
    let room = WIDTH - ROW_PAD - right;
    let shown = middle_cut(name, |s| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font.clone(), theme::TEXT)
            .size()
            .x
            <= room
    });
    let text = ui.painter().text(
        pos2(row.left() + ROW_PAD, row.center().y),
        Align2::LEFT_CENTER,
        &shown,
        font,
        theme::TEXT,
    );
    if shown != name {
        ui.interact(text, ui.scope_id().with("popup-name"), Sense::hover())
            .on_hover_text(name);
    }
    row
}

/// A problem the button had, under its header: in orange, wrapped.
fn problem(ui: &mut Ui, text: &str) {
    line(ui, text, theme::WARNING_ORANGE);
}

/// A passing note under the header (copying in).
fn note(ui: &mut Ui, text: &str) {
    line(ui, text, theme::TEXT2);
}

fn line(ui: &mut Ui, text: &str, color: egui::Color32) {
    ui.add_space(2.0);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(ROW_PAD as i8, 2))
        .show(ui, |ui| {
            ui.set_width(WIDTH - ROW_PAD * 2.0);
            ui.label(egui::RichText::new(text).font(theme::small()).color(color));
        });
}

/// How a row's marker shows the track it's on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    /// Playing: the small moving bars.
    Playing,
    /// Paused: the pause sign.
    Paused,
    /// Where it starts when played: the play sign.
    Ready,
}

/// One row of the list.
#[derive(Debug, Clone)]
struct Row {
    label: String,
    /// Its length, or the track playing's elapsed / length.
    time: Option<String>,
    /// The track it's on, and how it shows.
    current: Option<Mark>,
    /// How far the track playing is, 0–1.
    progress: Option<f32>,
    /// More on hover (the music's seed).
    tip: Option<String>,
}

impl Row {
    fn other(label: String) -> Self {
        Self {
            label,
            time: None,
            current: None,
            progress: None,
            tip: None,
        }
    }

    fn length(mut self, length: Option<Duration>) -> Self {
        self.time = length.map(clock);
        self
    }
}

/// The tracks, between two lines: the current one on a fill, the others dimmer; about
/// [`ROWS_SHOWN`] of them, scrolling for more, brought round to the current one when it
/// changes. The row clicked, if one was.
fn list(ui: &mut Ui, rows: &[Row], subject: Subject) -> Option<usize> {
    ui.add_space(4.0);
    rule(ui);
    ui.add_space(4.0);
    let current_at = rows.iter().position(|r| r.current.is_some());
    // Where the list was last brought to: again only when the current track changes.
    let seen_id = key().with("seen");
    let seen: Option<(Subject, Option<usize>)> = ui.ctx().data(|d| d.get_temp(seen_id));
    let bring = seen != Some((subject, current_at));
    if bring {
        ui.ctx()
            .data_mut(|d| d.insert_temp(seen_id, (subject, current_at)));
    }
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt(("sound_popup_list", subject_salt(subject)))
        .max_height(ROW_H * ROWS_SHOWN)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (k, row) in rows.iter().enumerate() {
                if row_ui(ui, row, bring).clicked() {
                    clicked = Some(k);
                }
            }
        });
    ui.add_space(4.0);
    rule(ui);
    ui.add_space(6.0);
    clicked
}

/// A number for a subject, to tell the lists' scroll positions apart.
fn subject_salt(subject: Subject) -> usize {
    match subject {
        Subject::Music => usize::MAX,
        Subject::Sound(slot) => slot,
    }
}

/// One track's row: a click plays it. `bring`: the current one is scrolled to.
fn row_ui(ui: &mut Ui, row: &Row, bring: bool) -> egui::Response {
    let time = ui.input(|i| i.time);
    {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        let p = ui.painter();
        let current = row.current.is_some();
        if current && bring {
            resp.scroll_to_me(Some(egui::Align::Center));
        }
        if current || resp.hovered() {
            p.rect_filled(
                r,
                egui::CornerRadius::same(theme::BUTTON_RADIUS),
                if current { theme::BG3 } else { theme::HOVER },
            );
        }
        let mark = Rect::from_center_size(
            pos2(r.left() + ROW_PAD + MARK_W / 2.0, r.center().y),
            vec2(11.0, 11.0),
        );
        match row.current {
            Some(Mark::Playing) => {
                super::audio::equalizer_small(p, mark.center(), theme::accent(), time);
            }
            Some(Mark::Paused) => Icon::Pause.paint(ui, mark, theme::TEXT3),
            Some(Mark::Ready) => Icon::Play.paint(ui, mark, theme::TEXT3),
            None => {}
        }
        let small = theme::small();
        let time_w = row.time.as_ref().map_or(0.0, |t| {
            let g = p.layout_no_wrap(t.clone(), small.clone(), theme::TEXT3);
            let w = g.size().x;
            let color = if current { theme::TEXT2 } else { theme::TEXT3 };
            p.galley(
                pos2(r.right() - ROW_PAD - w, r.center().y - g.size().y / 2.0),
                g,
                color,
            );
            w + ROW_PAD
        });
        let left = r.left() + ROW_PAD + MARK_W + ROW_PAD;
        let room = r.right() - ROW_PAD - time_w - left;
        let (font, color) = if current {
            (theme::button_strong(), theme::TEXT)
        } else {
            (theme::body(), theme::TEXT2)
        };
        let label = crate::widgets::truncated(ui, &row.label, font, color, room);
        p.galley(
            pos2(left, r.center().y - label.size().y / 2.0),
            label,
            color,
        );
        if let Some(f) = row.progress {
            let bar = Rect::from_min_max(
                pos2(left, r.bottom() - 4.0),
                pos2(r.right() - ROW_PAD, r.bottom() - 4.0 + PROGRESS_H),
            );
            p.rect_filled(bar, 1.0, theme::LINE2);
            let done =
                Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * f, bar.bottom()));
            p.rect_filled(done, 1.0, theme::accent());
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        match &row.tip {
            Some(tip) => resp.on_hover_text(tip),
            None => resp,
        }
    }
}

/// A hairline across the popup.
fn rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(WIDTH, 1.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::LINE));
}

/// What the footer shows.
struct Footer {
    /// Loop's mode, and whether it's a playlist (its three states); none for the
    /// music, whose Loop stays on its one piece.
    loop_mode: Option<(LoopMode, bool)>,
    playing: bool,
    paused: bool,
    can_back: bool,
    can_next: bool,
    total: Option<Duration>,
    on: Subject,
}

/// Loop at the left, the transport in the middle, the list's total at the right.
fn footer(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>, f: &Footer) {
    let (r, _) = ui.allocate_exact_size(vec2(WIDTH, TRANSPORT.y), Sense::hover());
    // Loop.
    let at = Rect::from_min_size(
        pos2(r.left(), r.center().y - SMALL / 2.0),
        vec2(SMALL, SMALL),
    );
    match f.loop_mode {
        Some((mode, playlist)) => {
            let (icon, color, tip) = match mode {
                LoopMode::Off => (Icon::Repeat, theme::TEXT3, "popup-loop-off"),
                LoopMode::One => (Icon::RepeatDot, theme::accent(), "popup-loop-one"),
                LoopMode::All => (Icon::Repeat, theme::accent(), "popup-loop-all"),
            };
            if small_button(ui, at, icon, color, true, &app.i18n.t(tip)).clicked()
                && let Subject::Sound(slot) = f.on
            {
                out.push(Command::SetLoopMode(slot, mode.next(playlist)));
            }
        }
        None => {
            // The music: on its one piece, always; shown on, and not a button.
            Icon::RepeatDot.paint(
                ui,
                Rect::from_center_size(at.center(), vec2(SMALL_ICON, SMALL_ICON)),
                theme::faded(theme::accent(), 0.6),
            );
            ui.interact(at, ui.scope_id().with("popup-loop-music"), Sense::hover())
                .on_hover_text(app.i18n.t("popup-loop-music"));
        }
    }
    // The transport, centred.
    let gap = 6.0;
    let width = TRANSPORT.x * 4.0 + gap * 3.0;
    let mut x = r.center().x - width / 2.0;
    let mut next_rect = || {
        let b = Rect::from_min_size(pos2(x, r.top()), TRANSPORT);
        x += TRANSPORT.x + gap;
        b
    };
    let (back, play, stop, next) = (next_rect(), next_rect(), next_rect(), next_rect());
    let t = |k: &str| app.i18n.t(k);
    if transport_button(
        ui,
        back,
        Icon::SkipBack,
        false,
        f.can_back,
        &t("popup-back"),
    )
    .clicked()
    {
        out.push(match f.on {
            Subject::Music => Command::MusicBack,
            Subject::Sound(i) => Command::SoundTransport(i, Transport::Back),
        });
    }
    let (icon, tip) = if f.playing {
        (Icon::Pause, t("popup-pause"))
    } else {
        (Icon::Play, t("popup-play"))
    };
    if transport_button(ui, play, icon, true, true, &tip).clicked() {
        out.push(match f.on {
            Subject::Music => Command::ToggleMusic,
            Subject::Sound(i) => Command::SoundTransport(i, Transport::PlayPause),
        });
    }
    let can_stop = f.playing || f.paused;
    if transport_button(ui, stop, Icon::Stop, false, can_stop, &t("popup-stop")).clicked() {
        out.push(match f.on {
            Subject::Music => Command::StopMusic,
            Subject::Sound(i) => Command::StopSound(i),
        });
    }
    if transport_button(
        ui,
        next,
        Icon::SkipForward,
        false,
        f.can_next,
        &t("popup-next"),
    )
    .clicked()
    {
        out.push(match f.on {
            Subject::Music => Command::ShuffleMusic,
            Subject::Sound(i) => Command::SoundTransport(i, Transport::Next),
        });
    }
    // The total, under the lengths.
    if let Some(total) = f.total {
        ui.painter().text(
            pos2(r.right() - ROW_PAD, r.center().y),
            Align2::RIGHT_CENTER,
            clock(total),
            theme::small(),
            theme::TEXT3,
        );
    }
}

/// A small square button with an icon: a fill only while hovered.
fn small_button(
    ui: &mut Ui,
    at: Rect,
    icon: Icon,
    color: egui::Color32,
    enabled: bool,
    tip: &str,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(
        at,
        ui.scope_id().with((at.min.x as i32, at.min.y as i32)),
        sense,
    );
    if enabled && resp.hovered() {
        ui.painter().rect_filled(
            at,
            egui::CornerRadius::same(theme::BUTTON_RADIUS),
            theme::HOVER,
        );
    }
    let color = if enabled {
        color
    } else {
        theme::faded(theme::TEXT3, theme::DISABLED_ALPHA + 0.1)
    };
    icon.paint(
        ui,
        Rect::from_center_size(at.center(), vec2(SMALL_ICON, SMALL_ICON)),
        color,
    );
    resp.on_hover_text(tip)
}

/// One of the transport's buttons: Play/Pause (`main`) on a fill with an outline.
fn transport_button(
    ui: &mut Ui,
    at: Rect,
    icon: Icon,
    main: bool,
    enabled: bool,
    tip: &str,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(
        at,
        ui.scope_id().with((at.min.x as i32, "transport")),
        sense,
    );
    let radius = egui::CornerRadius::same(theme::BUTTON_RADIUS);
    let fill = match (main, enabled && resp.hovered()) {
        (_, true) => Some(theme::HOVER),
        (true, false) => Some(theme::BG3),
        (false, false) => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(at, radius, fill);
    }
    if main {
        ui.painter().rect_stroke(
            at,
            radius,
            Stroke::new(1.0, theme::LINE),
            egui::StrokeKind::Inside,
        );
    }
    let color = if enabled {
        theme::TEXT
    } else {
        theme::faded(theme::TEXT3, theme::DISABLED_ALPHA + 0.1)
    };
    icon.paint(
        ui,
        Rect::from_center_size(at.center(), vec2(TRANSPORT_ICON, TRANSPORT_ICON)),
        color,
    );
    resp.on_hover_text(tip)
}
