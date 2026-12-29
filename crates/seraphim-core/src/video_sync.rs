//! Videos played in sync on several displays: which belong together, where each should be
//! by the PC's clock, and what brings one that isn't there back. Pure: tested here.
//!
//! Every player is steered by itself against one [`Clock`], not against another player:
//! a display that stops doesn't hold the others back.

use std::time::{Duration, Instant};

/// Players are asked where they are for this long at a time, at most: long enough for a
/// picture to change, which is when the answer is exact.
const WINDOW_MOST: Duration = Duration::from_millis(100);
/// Between two such rounds.
const REST: Duration = Duration::from_millis(200);
/// Between two questions of a round.
const ASK_EVERY: Duration = Duration::from_millis(4);
/// Further off than this, a player jumps to its place instead of catching up, seconds.
const MEET_ABOVE: f64 = 0.15;
/// Further off than this, it plays a little faster or slower, seconds…
const NUDGE_ABOVE: f64 = 0.008;
/// … until it's this near.
const NUDGE_UNTIL: f64 = 0.003;
/// An error is played away over about this long, seconds.
const NUDGE_OVER: f64 = 1.0;
/// The most a player's speed is changed while nobody hears it (5 %)…
const NUDGE_SILENT: f64 = 0.05;
/// … and while its group has sound (1 %, a sixth of a semitone).
const NUDGE_HEARD: f64 = 0.01;
/// How long a jump is given at first, seconds, and at least and at most later.
const LEAD: f64 = 0.4;
const LEAD_RANGE: (f64, f64) = (0.15, 3.0);
/// After a jump (or Play at the end) the clock waits this long, seconds, so the players
/// can be at the place and start on its first picture together.
const HOLD: f64 = 0.5;
/// Paused this near its end, seconds, a video that doesn't loop got there by itself: a
/// group's don't get there at the very same moment.
const END_NEAR: f64 = 0.25;
/// A video whose frame rate isn't known: a frame of a 25 fps one, seconds.
const FRAME: f64 = 0.04;
/// Lengths are rounded in files (to the millisecond, usually), seconds.
const ROUNDING: f64 = 0.002;

/// What a video's file says of its picture track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Track {
    /// How long it is, seconds.
    pub secs: f64,
    /// Frames per second, if known.
    pub fps: Option<f64>,
}

impl Track {
    /// How long one picture stays, seconds.
    pub fn frame(&self) -> f64 {
        /// Slower or faster isn't a video's rate but a wrong answer.
        const RATES: std::ops::RangeInclusive<f64> = 5.0..=480.0;
        self.fps
            .filter(|f| RATES.contains(f))
            .map_or(FRAME, |f| 1.0 / f)
    }

    /// Whether `other` is as long, to within one picture.
    pub fn as_long_as(&self, other: &Self) -> bool {
        (self.secs - other.secs).abs() <= self.frame().max(other.frame()) + ROUNDING
    }
}

/// The videos that play together, as places in `tracks`: each group's are as long as its
/// first, and a video as long as no other is in none. The first in `tracks` choose first.
pub fn groups(tracks: &[Track]) -> Vec<Vec<usize>> {
    let mut free: Vec<usize> = (0..tracks.len()).collect();
    let mut found = Vec::new();
    while let Some(first) = free.first().copied() {
        let (group, rest): (Vec<_>, Vec<_>) = free
            .iter()
            .partition(|&&i| i == first || tracks[first].as_long_as(&tracks[i]));
        if group.len() > 1 {
            found.push(group);
        }
        free = rest;
    }
    found
}

/// Where a group's videos are, by the PC's clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    /// Where it was, seconds, …
    at: f64,
    /// … and when; none while it's paused.
    since: Option<Instant>,
    length: f64,
    looping: bool,
    heard: bool,
}

impl Clock {
    /// A clock at `at` seconds now, for videos `length` seconds long.
    pub fn new(at: f64, length: f64, looping: bool, paused: bool, now: Instant) -> Self {
        Self {
            at: at.clamp(0.0, length.max(0.0)),
            since: (!paused).then_some(now),
            length: length.max(0.0),
            looping,
            heard: true,
        }
    }

    /// Where the videos should be, seconds.
    pub fn position(&self, now: Instant) -> f64 {
        let on = self
            .since
            .map_or(0.0, |s| now.saturating_duration_since(s).as_secs_f64());
        let at = self.at + on;
        if self.looping && self.length > 0.0 {
            at % self.length
        } else {
            at.min(self.length)
        }
    }

    pub const fn paused(&self) -> bool {
        self.since.is_none()
    }

    pub const fn looping(&self) -> bool {
        self.looping
    }

    /// Pauses or plays; Play at the end starts over, as a single video's does.
    pub fn set_paused(&mut self, paused: bool, now: Instant) {
        if paused == self.paused() {
            return;
        }
        self.at = self.position(now);
        self.since = (!paused).then_some(now);
        if !paused && self.at >= self.length {
            self.seek(0.0, now);
        }
    }

    /// Paused at the end: a video that doesn't loop got there.
    fn end(&mut self) {
        self.at = self.length;
        self.since = None;
    }

    /// To `to` seconds; while it plays, on from there in a moment ([`HOLD`]).
    pub fn seek(&mut self, to: f64, now: Instant) {
        self.at = to.clamp(0.0, self.length);
        self.since = self.since.map(|_| now + Duration::from_secs_f64(HOLD));
    }

    /// Its videos are `length` seconds long from now on: a shorter one joined, or left.
    pub fn set_length(&mut self, length: f64, now: Instant) {
        if length != self.length {
            self.at = self.position(now).min(length);
            self.since = self.since.map(|s| s.max(now));
            self.length = length;
        }
    }

    pub fn set_looping(&mut self, on: bool, now: Instant) {
        if on != self.looping {
            self.at = self.position(now);
            self.since = self.since.map(|s| s.max(now));
            self.looping = on;
        }
    }

    /// Takes what someone changed on one of its videos, which is `paused` and `looping`
    /// now, since they were all told `told`. The other videos still are as told: that's
    /// no change.
    pub fn take_change(&mut self, told: &Self, paused: bool, looping: bool, now: Instant) {
        if looping != told.looping {
            self.set_looping(looping, now);
        }
        if paused == told.paused() {
            return;
        }
        if paused && !self.looping && self.length - self.position(now) < END_NEAR {
            self.end();
        } else {
            self.set_paused(paused, now);
        }
    }

    /// Whether any of its videos has sound: then none changes speed enough to hear.
    pub const fn set_heard(&mut self, heard: bool) {
        self.heard = heard;
    }

    /// How far a player answering `place` is ahead (behind: negative), seconds. In a loop
    /// the end and the start are the same place.
    fn ahead(&self, place: f64, now: Instant) -> f64 {
        // Past the picture's end only a longer sound track is left.
        let off = place.min(self.length) - self.position(now);
        if !self.looping {
            off
        } else if off > self.length / 2.0 {
            off - self.length
        } else if off < -self.length / 2.0 {
            off + self.length
        } else {
            off
        }
    }

    /// Where the videos will be `lead` seconds from now, and when that is.
    fn meet(&self, lead: f64, now: Instant) -> (f64, Instant) {
        let when = now + Duration::from_secs_f64(lead);
        // Not before the clock itself goes on.
        let when = self.since.map_or(when, |s| s.max(when));
        (self.position(when), when)
    }
}

/// What a player does next to be where it should.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Nothing,
    /// Plays at this speed (1.0: as made).
    Speed(f64),
    /// Goes to the place `at` (seconds), waits there, and plays on at `when`: exact,
    /// however long finding the place takes. Then [`Steer::met`].
    Meet {
        at: f64,
        when: Instant,
    },
    /// Shows the place `0` (seconds), paused.
    Show(f64),
}

/// Keeps one player at a [`Clock`]: it's told each answer to "where are you?" and says
/// what to do.
#[derive(Debug, Clone)]
pub struct Steer {
    /// The clock it was last steered by.
    clock: Option<Clock>,
    /// The round under way: since when, and the furthest ahead an answer was. A player
    /// tells the time of the picture it shows, up to a picture behind where it is, and
    /// answers late: the furthest ahead is the nearest to the truth.
    round: Option<(Instant, f64)>,
    rest_until: Option<Instant>,
    speed: f64,
    /// How long a jump takes this player, seconds, with some to spare.
    lead: f64,
}

impl Default for Steer {
    fn default() -> Self {
        Self {
            clock: None,
            round: None,
            rest_until: None,
            speed: 1.0,
            lead: LEAD,
        }
    }
}

impl Steer {
    /// How long until it wants the next answer.
    pub fn ask_in(&self, now: Instant) -> Duration {
        match (self.round, self.rest_until) {
            (Some(_), _) => ASK_EVERY,
            (None, Some(t)) => t.saturating_duration_since(now),
            (None, None) => Duration::ZERO,
        }
    }

    /// Takes the answer `place` (seconds), read at `now`; `frame` is how long one picture
    /// stays, seconds.
    pub fn answer(&mut self, clock: &Clock, place: f64, frame: f64, now: Instant) -> Step {
        if self.clock.as_ref() != Some(clock) {
            let jumped = self
                .clock
                .is_none_or(|was| (was.position(now) - clock.position(now)).abs() > NUDGE_ABOVE);
            self.clock = Some(*clock);
            self.round = None;
            self.rest_until = None;
            if clock.paused() {
                let off = (place - clock.position(now)).abs() > frame / 2.0;
                return if jumped || off {
                    self.speed = 1.0;
                    Step::Show(clock.position(now))
                } else {
                    // Its speed stays as it was told, for the next nudge to go by.
                    Step::Nothing
                };
            }
        }
        if clock.paused() {
            self.rest(now);
            return Step::Nothing;
        }
        let ahead = clock.ahead(place, now);
        let (since, most) = match self.round {
            Some((since, most)) => (since, most.max(ahead)),
            None => (now, ahead),
        };
        self.round = Some((since, most));
        // Long enough for one picture to change.
        let window = Duration::from_secs_f64((frame * 1.25).clamp(0.0, 1.0)).min(WINDOW_MOST);
        if now.saturating_duration_since(since) < window {
            return Step::Nothing;
        }
        self.round = None;
        self.rest(now);
        // Near the end of one that stops there, a jump would only show.
        let near_end = !clock.looping && clock.length - clock.position(now) < self.lead;
        if most.abs() > MEET_ABOVE && !near_end {
            let (at, when) = clock.meet(self.lead, now);
            self.speed = 1.0;
            return Step::Meet { at, when };
        }
        self.nudge(most, clock.heard)
    }

    fn rest(&mut self, now: Instant) {
        self.rest_until = Some(now + REST);
    }

    fn nudge(&mut self, ahead: f64, heard: bool) -> Step {
        let far = if self.speed == 1.0 {
            NUDGE_ABOVE
        } else {
            NUDGE_UNTIL
        };
        let most = if heard { NUDGE_HEARD } else { NUDGE_SILENT };
        let speed = if ahead.abs() > far {
            1.0 - (ahead / NUDGE_OVER).clamp(-most, most)
        } else {
            1.0
        };
        if speed == self.speed {
            return Step::Nothing;
        }
        self.speed = speed;
        Step::Speed(speed)
    }

    /// A [`Step::Meet`] is done: finding the place took `took`.
    pub fn met(&mut self, took: Duration, now: Instant) {
        // Half as long again to spare: the next jump may be to a harder place.
        self.lead = (took.as_secs_f64() * 1.5 + 0.05).clamp(LEAD_RANGE.0, LEAD_RANGE.1);
        self.rest(now);
    }
}

/// A jump given up on after this long: the place isn't found.
const FIND_MOST: Duration = Duration::from_secs(5);
/// With no clock to follow, there's nothing to do for this long.
const IDLE: Duration = Duration::from_secs(3600);

/// A jump under way ([`Step::Meet`]): the player is paused at its place until it's time.
#[derive(Debug, Clone, Copy)]
struct Meeting {
    clock: Clock,
    when: Instant,
    since: Instant,
    found: Option<Duration>,
}

/// Keeps one mpv with a [`Clock`] over its control pipe.
#[derive(Debug, Clone, Default)]
pub struct Follower {
    steer: Steer,
    meeting: Option<Meeting>,
    /// The length it was told to end at, seconds; none while it follows nothing.
    ends: Option<f64>,
}

impl Follower {
    /// Does what's next to follow `clock` (`None`: plays on by itself, as made) and says
    /// how soon to call again; `None` once mpv is gone. Never waits itself.
    ///
    /// `ask` sends mpv a line and returns its answer. `paused` is what the player was last
    /// told: a pause may arrive here before its clock does, and nothing plays then.
    pub fn turn(
        &mut self,
        clock: Option<&Clock>,
        paused: bool,
        frame: f64,
        mut ask: impl FnMut(&str) -> Option<String>,
    ) -> Option<Duration> {
        use crate::video::{mpv_answer_number, mpv_get, mpv_seek_to, mpv_set};
        let now = Instant::now();
        let Some(clock) = clock else {
            if self.ends.take().is_some() {
                ask(&mpv_set("end", "none".into()))?;
                ask(&mpv_set("speed", 1.0.into()))?;
                ask(&mpv_set("audio-pitch-correction", true.into()))?;
                self.let_go(paused, &mut ask)?;
                self.steer = Steer::default();
            }
            return Some(IDLE);
        };
        let ends = self.ends.replace(clock.length);
        if ends != Some(clock.length) {
            // With its picture, not with a longer sound track: a loop starts over then.
            ask(&mpv_set("end", format!("{:.3}", clock.length).into()))?;
        }
        if ends.is_none() {
            // Small changes of speed move the pitch too little to hear; correcting it
            // could be heard as it starts and stops.
            ask(&mpv_set("audio-pitch-correction", false.into()))?;
        }
        if let Some(m) = self.meeting {
            if m.clock == *clock && !paused {
                return self.meet(m, now, &mut ask);
            }
            self.let_go(paused || clock.paused(), &mut ask)?;
        }
        if paused != clock.paused() {
            // The other half of a pause or a play is on its way.
            return Some(ASK_EVERY);
        }
        let wait = self.steer.ask_in(now);
        if !wait.is_zero() && self.steer.clock.as_ref() == Some(clock) && wait > ASK_EVERY {
            return Some(wait);
        }
        let place = mpv_answer_number(&ask(&mpv_get("time-pos"))?);
        let now = Instant::now();
        // Still opening.
        let Some(place) = place else {
            return Some(REST);
        };
        match self.steer.answer(clock, place, frame, now) {
            Step::Nothing => {}
            Step::Speed(v) => {
                ask(&mpv_set("speed", v.into()))?;
            }
            Step::Show(at) => {
                ask(&mpv_set("speed", 1.0.into()))?;
                ask(&mpv_seek_to(at))?;
            }
            Step::Meet { at, when } => {
                ask(&mpv_set("pause", true.into()))?;
                ask(&mpv_set("speed", 1.0.into()))?;
                ask(&mpv_seek_to(at))?;
                self.meeting = Some(Meeting {
                    clock: *clock,
                    when,
                    since: now,
                    found: None,
                });
                return Some(ASK_EVERY);
            }
        }
        Some(self.steer.ask_in(now).max(ASK_EVERY))
    }

    /// A jump goes on: the place found, then let go in time.
    fn meet(
        &mut self,
        mut m: Meeting,
        now: Instant,
        ask: &mut impl FnMut(&str) -> Option<String>,
    ) -> Option<Duration> {
        use crate::video::{mpv_answer_is_false, mpv_get, mpv_set};
        if m.found.is_none() {
            let took = now.saturating_duration_since(m.since);
            if mpv_answer_is_false(&ask(&mpv_get("seeking"))?) || took > FIND_MOST {
                m.found = Some(took);
            }
            self.meeting = Some(m);
        }
        let left = m.when.saturating_duration_since(Instant::now());
        match m.found {
            Some(took) if left.is_zero() => {
                ask(&mpv_set("pause", false.into()))?;
                self.meeting = None;
                self.steer.met(took, Instant::now());
                Some(REST)
            }
            Some(_) => Some(left),
            None => Some(ASK_EVERY),
        }
    }

    /// A jump given up: the player plays again, unless it's `paused`.
    fn let_go(&mut self, paused: bool, ask: &mut impl FnMut(&str) -> Option<String>) -> Option<()> {
        if self.meeting.take().is_some() && !paused {
            ask(&crate::video::mpv_set("pause", false.into()))?;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn what_one_changed_isnt_undone_by_those_not_told_yet() {
        let start = Instant::now();
        let told = Clock::new(0.0, 60.0, true, false, start);
        let now = start + ms(2000);
        // The first of three is paused, the second stops looping, the third is as told.
        let mut c = told;
        c.take_change(&told, true, true, now);
        c.take_change(&told, false, false, now);
        c.take_change(&told, false, true, now);
        assert!(c.paused() && !c.looping());
        assert!((c.position(now + ms(500)) - 2.0).abs() < 1e-6);
        // At the end by itself, a picture before the others.
        let told = Clock::new(0.0, 60.0, false, false, start);
        let mut c = told;
        c.take_change(&told, true, false, start + ms(59_950));
        assert_eq!(c.position(start), 60.0);
        assert!(c.paused());
    }

    fn track(secs: f64, fps: f64) -> Track {
        Track {
            secs,
            fps: Some(fps),
        }
    }

    #[test]
    fn videos_as_long_to_one_picture_play_together() {
        let t = [
            track(96.0, 25.0),
            track(50.0, 25.0),
            track(96.04, 25.0),
            track(96.09, 25.0),
            track(50.0, 60.0),
            track(10.0, 25.0),
        ];
        assert_eq!(groups(&t), [vec![0, 2], vec![1, 4]]);
        assert!(groups(&t[5..]).is_empty(), "one alone is no group");
        assert!(groups(&[]).is_empty());
        let unknown = Track {
            secs: 96.03,
            fps: None,
        };
        assert!(unknown.as_long_as(&t[0]));
        assert_eq!(track(1.0, 0.0).frame(), FRAME, "a wrong rate");
    }

    #[test]
    fn the_clock_plays_pauses_jumps_loops_and_ends() {
        let t = Instant::now();
        let mut c = Clock::new(8.0, 10.0, true, false, t);
        assert_eq!(c.position(t + ms(3000)), 1.0, "round again");
        c.set_looping(false, t + ms(1000));
        assert_eq!(c.position(t + ms(9000)), 10.0, "stops at the end");
        c.set_paused(true, t + ms(9000));
        assert!(c.paused());
        c.set_paused(false, t + ms(9500));
        assert_eq!(c.position(t + ms(9900)), 0.0, "it waits for the players");
        assert_eq!(
            c.position(t + ms(10_500)),
            0.5,
            "Play at the end: from the start"
        );
        c.seek(4.0, t + ms(10_000));
        assert_eq!(c.meet(0.2, t + ms(10_000)), (4.0, t + ms(10_500)));
        c.set_paused(true, t + ms(11_500));
        assert_eq!(c.position(t + ms(60_000)), 5.0);
        c.seek(99.0, t);
        assert_eq!(c.position(t), 10.0);
        c.end();
        assert!(c.paused() && c.position(t) == 10.0);
    }

    #[test]
    fn the_end_and_the_start_of_a_loop_are_next_to_each_other() {
        let t = Instant::now();
        let c = Clock::new(9.95, 10.0, true, false, t);
        assert!((c.ahead(0.01, t) - 0.06).abs() < 1e-9);
        let c = Clock::new(0.05, 10.0, true, false, t);
        assert!((c.ahead(9.95, t) + 0.10).abs() < 1e-9);
        // Its sound goes on after its picture: it stands at the end.
        assert!((c.ahead(10.4, t) + 0.05).abs() < 1e-9);
    }

    /// A player as mpv is: it tells the last picture's time, runs a little off, and takes
    /// a while to jump.
    struct Player {
        at: f64,
        speed: f64,
        drift: f64,
        looping: Option<f64>,
    }

    /// Steers `p` for `secs`, returning how far off it was at worst in the last second.
    fn run(p: &mut Player, c: &Clock, t: Instant, secs: u64) -> (f64, u32) {
        let mut s = Steer::default();
        let (mut worst, mut jumps) = (0.0f64, 0);
        let (mut now, end) = (t, t + Duration::from_secs(secs));
        while now < end {
            let wait = s.ask_in(now).max(ms(1));
            now += wait;
            p.at += wait.as_secs_f64() * (p.speed + p.drift);
            if let Some(l) = p.looping {
                p.at %= l;
            }
            let told = (p.at * 25.0).floor() / 25.0;
            match s.answer(c, told, 0.04, now) {
                Step::Nothing | Step::Show(_) => {}
                Step::Speed(v) => p.speed = v,
                Step::Meet { at, when } => {
                    jumps += 1;
                    now = when;
                    // Let go a little late.
                    p.at = at - 0.03;
                    p.speed = 1.0;
                    s.met(ms(120), now);
                }
            }
            if end.saturating_duration_since(now) < Duration::from_secs(1) {
                worst = worst.max(c.ahead(p.at, now).abs());
            }
        }
        (worst, jumps)
    }

    #[test]
    fn a_player_far_off_jumps_once_and_one_near_only_changes_speed() {
        let t = Instant::now();
        let mut c = Clock::new(20.0, 600.0, true, false, t);
        c.set_heard(false);
        for (at, jumps) in [(0.0, 1), (45.0, 1), (19.9, 0), (20.1, 0)] {
            let mut p = Player {
                at,
                speed: 1.0,
                drift: 0.000_2,
                looping: None,
            };
            let (worst, jumped) = run(&mut p, &c, t, 12);
            assert!(worst < 0.012, "{at}: {worst}");
            assert_eq!(jumped, jumps, "{at}");
        }
    }

    #[test]
    fn it_stays_with_the_clock_over_a_loop() {
        let t = Instant::now();
        let c = Clock::new(0.0, 5.0, true, false, t);
        let mut p = Player {
            at: 0.0,
            speed: 1.0,
            drift: 0.0,
            looping: Some(5.0),
        };
        let (worst, jumps) = run(&mut p, &c, t, 21);
        assert!(worst < 0.012, "{worst}");
        assert_eq!(jumps, 0);
    }

    #[test]
    fn with_sound_the_speed_hardly_changes() {
        let t = Instant::now();
        let mut c = Clock::new(1.0, 60.0, true, false, t);
        let mut s = Steer::default();
        s.answer(&c, 0.95, 0.04, t);
        assert_eq!(
            s.answer(&c, 0.95, 0.04, t + ms(50)),
            Step::Speed(1.0 + NUDGE_HEARD),
            "50 ms behind at the round's best"
        );
        c.set_heard(false);
        let mut s = Steer::default();
        s.answer(&c, 0.9, 0.04, t);
        assert_eq!(
            s.answer(&c, 0.9, 0.04, t + ms(50)),
            Step::Speed(1.0 + NUDGE_SILENT)
        );
    }

    #[test]
    fn paused_it_shows_the_clocks_picture_once() {
        let t = Instant::now();
        let c = Clock::new(3.0, 60.0, true, true, t);
        let mut s = Steer::default();
        assert_eq!(s.answer(&c, 2.0, 0.04, t), Step::Show(3.0));
        // The nearest picture is all there is: not asked for again.
        assert_eq!(s.answer(&c, 2.96, 0.04, t + ms(300)), Step::Nothing);
        assert!(s.ask_in(t + ms(300)) > Duration::ZERO);
    }

    #[test]
    fn a_nudge_that_was_paused_ends_after_play() {
        let t = Instant::now();
        let mut playing = Clock::new(1.0, 60.0, true, false, t);
        playing.set_heard(false);
        let mut s = Steer::default();
        s.answer(&playing, 0.95, 0.04, t);
        let now = t + ms(50);
        assert!(matches!(s.answer(&playing, 1.0, 0.04, now), Step::Speed(_)));
        // Paused on the clock's own picture: nothing to show, so no speed is told.
        let at = playing.position(now);
        let paused = Clock::new(at, 60.0, true, true, now);
        assert_eq!(s.answer(&paused, at, 0.04, now), Step::Nothing);
        let mut again = Clock::new(at, 60.0, true, false, now);
        again.set_heard(false);
        s.answer(&again, at, 0.04, now);
        assert_eq!(
            s.answer(&again, at + 0.05, 0.04, now + ms(50)),
            Step::Speed(1.0)
        );
    }

    #[test]
    fn near_the_end_of_one_that_stops_there_nothing_jumps() {
        let t = Instant::now();
        let c = Clock::new(9.9, 10.0, false, false, t);
        let mut s = Steer::default();
        s.answer(&c, 9.5, 0.04, t);
        assert!(!matches!(
            s.answer(&c, 9.5, 0.04, t + ms(60)),
            Step::Meet { .. }
        ));
    }

    /// Runs a [`Follower`] for one turn against an mpv that says `place`; the lines it got.
    fn turn(f: &mut Follower, clock: Option<&Clock>, paused: bool, place: f64) -> Vec<String> {
        let mut lines = Vec::new();
        f.turn(clock, paused, 0.04, |l| {
            lines.push(l.trim().to_owned());
            Some(if l.contains("seeking") {
                r#"{"data":false,"error":"success"}"#.to_owned()
            } else {
                format!(r#"{{"data":{place},"error":"success"}}"#)
            })
        })
        .unwrap();
        lines
    }

    #[test]
    fn a_pause_that_comes_before_its_clock_holds() {
        let playing = Clock::new(30.0, 60.0, true, false, Instant::now());
        let mut f = Follower::default();
        let sent = turn(&mut f, Some(&playing), true, 3.0);
        assert!(
            sent.iter()
                .all(|l| l.contains("pitch") || l.contains("end")),
            "{sent:?}"
        );
        // Paused in the middle of a jump: it isn't let go.
        turn(&mut f, Some(&playing), false, 3.0);
        std::thread::sleep(ms(60));
        let sent = turn(&mut f, Some(&playing), false, 3.0);
        assert!(sent[1].contains(r#""pause",true"#), "{sent:?}");
        let sent = turn(&mut f, Some(&playing), true, 3.0);
        assert!(!sent.iter().any(|l| l.contains(r#""pause",false"#)));
        assert!(f.meeting.is_none());
    }

    #[test]
    fn without_a_clock_it_plays_on_as_made() {
        let clock = Clock::new(30.0, 60.0, true, false, Instant::now());
        let mut f = Follower::default();
        assert!(turn(&mut f, None, false, 3.0).is_empty(), "nothing to undo");
        turn(&mut f, Some(&clock), false, 3.0);
        std::thread::sleep(ms(60));
        turn(&mut f, Some(&clock), false, 3.0);
        let sent = turn(&mut f, None, false, 3.0).join("\n");
        for back in [
            r#""speed",1.0"#,
            r#""audio-pitch-correction",true"#,
            r#""pause",false"#,
        ] {
            assert!(sent.contains(back), "{back}: {sent}");
        }
        assert!(turn(&mut f, None, false, 3.0).is_empty());
    }
}
