//! Keeping the sound output awake, so a sound is heard from its first moment.
//!
//! An output that has been quiet for a while (a monitor's speakers over HDMI or
//! DisplayPort, many USB and Bluetooth ones) turns its sound on only once audio reaches
//! it, and the first part of what it's sent is lost: the start of a cue. The soundboard
//! keeps a silent stream open on the output while a sound is likely
//! ([`OutputWake::wanted`]), and a sound that comes while it wasn't waits until it has
//! been open [`WAKE_LEAD`] ([`OutputWake::lead`]). Pure: the soundboard's thread
//! (`seraphim_win::sound`) opens and closes the stream as it says.

use std::time::{Duration, Instant};

/// How long the silent stream runs before a sound starts on an output that was quiet.
///
/// About what a monitor's HDMI or DisplayPort speakers take to turn on. Longer delays the
/// first sound after a quiet spell more; shorter loses more of its start on such outputs.
pub const WAKE_LEAD: Duration = Duration::from_millis(400);

/// How long the stream stays open after the last sound: a second cue soon after the
/// first is heard whole, and on time.
pub const LINGER: Duration = Duration::from_secs(30);

/// When the silent stream is wanted, and how long a sound waits for it.
#[derive(Debug, Clone, Default)]
pub struct OutputWake {
    /// When the stream opened; `None` while it's closed.
    open_since: Option<Instant>,
    /// Wanted until then, after the last sound.
    until: Option<Instant>,
    /// A sound is likely (a countdown with bells runs, the waiting music plays).
    expecting: bool,
}

impl OutputWake {
    /// Whether the stream should be open now.
    pub fn wanted(&self, now: Instant) -> bool {
        self.expecting || self.until.is_some_and(|u| now < u)
    }

    /// A sound starts (or is still playing): the stream is wanted until [`LINGER`] after.
    pub fn sounding(&mut self, now: Instant) {
        self.until = Some(now + LINGER);
    }

    /// Whether a sound is likely soon, so the stream stays open meanwhile.
    pub fn set_expecting(&mut self, on: bool) {
        self.expecting = on;
    }

    /// The stream opened (or closed: `false`).
    pub fn set_open(&mut self, open: bool, now: Instant) {
        self.open_since = match (open, self.open_since) {
            (true, Some(since)) => Some(since),
            (true, None) => Some(now),
            (false, _) => None,
        };
    }

    /// How long a sound asked for now waits before it starts: what's left of
    /// [`WAKE_LEAD`] since the stream opened; none when there's no stream (it couldn't
    /// open, so waiting would help nothing).
    pub fn lead(&self, now: Instant) -> Duration {
        self.open_since.map_or(Duration::ZERO, |since| {
            WAKE_LEAD.saturating_sub(now.saturating_duration_since(since))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_after_a_quiet_spell_waits_for_the_output() {
        let t0 = Instant::now();
        let mut w = OutputWake::default();
        assert!(!w.wanted(t0), "nothing likely: closed");
        w.sounding(t0);
        assert!(w.wanted(t0));
        w.set_open(true, t0);
        assert_eq!(w.lead(t0), WAKE_LEAD, "just opened: the whole lead");
        let half = WAKE_LEAD / 2;
        assert_eq!(w.lead(t0 + half), WAKE_LEAD - half);
        assert_eq!(w.lead(t0 + WAKE_LEAD * 3), Duration::ZERO, "awake: at once");
        // Opening again keeps when it first opened.
        w.set_open(true, t0 + WAKE_LEAD);
        assert_eq!(w.lead(t0 + WAKE_LEAD), Duration::ZERO);
    }

    #[test]
    fn no_stream_no_wait() {
        let t0 = Instant::now();
        let mut w = OutputWake::default();
        w.sounding(t0);
        assert_eq!(w.lead(t0), Duration::ZERO, "it couldn't open");
        w.set_open(true, t0);
        w.set_open(false, t0);
        assert_eq!(w.lead(t0), Duration::ZERO);
    }

    #[test]
    fn it_lingers_after_the_last_sound_and_while_a_sound_is_likely() {
        let t0 = Instant::now();
        let mut w = OutputWake::default();
        w.sounding(t0);
        let later = t0 + LINGER / 2;
        w.sounding(later);
        assert!(w.wanted(t0 + LINGER), "counted from the last sound");
        assert!(!w.wanted(later + LINGER), "then closed");
        w.set_expecting(true);
        assert!(w.wanted(later + LINGER * 10), "a countdown with bells runs");
        w.set_expecting(false);
        assert!(!w.wanted(later + LINGER * 10));
    }
}
