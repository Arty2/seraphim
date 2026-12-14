//! The music's level as it plays: its fade in and out, its duck under a cue, and the
//! soundboard's volume, applied to each block before it goes to the sound device.
//!
//! Each moves in a straight line, a little each sample, so nothing clicks; the fade is
//! squared on the way to the gain, so it sounds even rather than arriving all at once.

use super::{CHANNELS, SAMPLE_RATE};

/// Seconds to fade in from silence, and out to it.
pub const FADE_S: f32 = 2.0;
/// The level under a cue (a ding, the bells, a sound of your own): 30 %.
pub const DUCK_TO: f32 = 0.3;
/// Seconds to go down to it when a cue starts, and back up after it ends.
pub const DUCK_DOWN_S: f32 = 0.3;
pub const DUCK_UP_S: f32 = 1.0;
/// Seconds a change of the soundboard's volume takes, for the music and sounds alike.
///
/// Heard as a glide from one level to the next, not a jump (nor zipper noise). The
/// sounds take this long for any change ([`glide`]); the music moves at this rate, the
/// whole range in this long.
pub const VOLUME_GLIDE_S: f32 = 0.3;

/// The volume `secs` into a glide from `from` to `to` ([`VOLUME_GLIDE_S`] long), in a
/// straight line; `to` once it's over.
pub fn glide(from: f32, to: f32, secs: f32) -> f32 {
    let t = secs / VOLUME_GLIDE_S;
    if t >= 1.0 {
        to
    } else {
        from + (to - from) * t.max(0.0)
    }
}

/// The music's level, sample by sample.
#[derive(Debug, Clone)]
pub struct Level {
    /// The fade, 0–1, and which way it goes.
    fade: f32,
    fading_out: bool,
    /// The duck, [`DUCK_TO`]–1, and whether a cue plays.
    duck: f32,
    ducked: bool,
    volume: f32,
    volume_to: f32,
}

impl Level {
    /// Silent, fading in to `volume` (0–1).
    pub fn new(volume: f32) -> Self {
        let v = volume.clamp(0.0, 1.0);
        Self {
            fade: 0.0,
            fading_out: false,
            duck: 1.0,
            ducked: false,
            volume: v,
            volume_to: v,
        }
    }

    /// Fades out from where it is; [`Self::is_done`] once silent.
    pub fn fade_out(&mut self) {
        self.fading_out = true;
    }

    /// Whether it's fading out.
    pub fn fading_out(&self) -> bool {
        self.fading_out
    }

    /// Down under a cue (`true`), or back up.
    pub fn set_ducked(&mut self, ducked: bool) {
        self.ducked = ducked;
    }

    /// The soundboard's volume (0–1).
    pub fn set_volume(&mut self, volume: f32) {
        self.volume_to = volume.clamp(0.0, 1.0);
    }

    /// Faded out to silence: nothing more to play.
    pub fn is_done(&self) -> bool {
        self.fading_out && self.fade <= 0.0
    }

    /// The gain now (what the next sample is multiplied by).
    pub fn gain(&self) -> f32 {
        self.fade * self.fade * self.duck * self.volume
    }

    /// Multiplies interleaved stereo samples by the level, moving it on a sample each
    /// frame.
    pub fn apply(&mut self, samples: &mut [f32]) {
        let per = 1.0 / SAMPLE_RATE as f32;
        let fade_step = per / FADE_S;
        let (down, up) = (
            (1.0 - DUCK_TO) * per / DUCK_DOWN_S,
            (1.0 - DUCK_TO) * per / DUCK_UP_S,
        );
        let volume_step = per / VOLUME_GLIDE_S;
        for frame in samples.chunks_mut(CHANNELS) {
            self.fade = if self.fading_out {
                (self.fade - fade_step).max(0.0)
            } else {
                (self.fade + fade_step).min(1.0)
            };
            self.duck = if self.ducked {
                (self.duck - down).max(DUCK_TO)
            } else {
                (self.duck + up).min(1.0)
            };
            self.volume += (self.volume_to - self.volume).clamp(-volume_step, volume_step);
            let g = self.gain();
            for s in frame {
                *s *= g;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_change_glides() {
        assert_eq!(glide(0.2, 0.8, 0.0), 0.2, "starts where it was");
        let mid = glide(0.2, 0.8, VOLUME_GLIDE_S / 2.0);
        assert!((mid - 0.5).abs() < 1e-6, "{mid}");
        assert_eq!(glide(0.2, 0.8, VOLUME_GLIDE_S * 3.0), 0.8, "then stays");
        assert_eq!(glide(0.8, 0.2, VOLUME_GLIDE_S), 0.2, "down as up");
    }

    /// Runs `secs` of ones through `level`; the last gain.
    fn run(level: &mut Level, secs: f32) -> f32 {
        let mut block = vec![1.0; (secs * SAMPLE_RATE as f32) as usize * CHANNELS];
        level.apply(&mut block);
        block.last().copied().unwrap_or(0.0)
    }

    #[test]
    fn fades_in_over_two_seconds_and_out_over_two() {
        let mut l = Level::new(1.0);
        assert!(run(&mut l, 1.0) < 0.5, "halfway in");
        assert!((run(&mut l, 1.0) - 1.0).abs() < 1e-3, "all the way in");
        l.fade_out();
        assert!(!l.is_done());
        assert!(run(&mut l, 1.0) > 0.0);
        assert!(
            run(&mut l, 1.01) == 0.0 && l.is_done(),
            "silent after two seconds"
        );
    }

    #[test]
    fn ducks_to_thirty_percent_quickly_and_comes_back_over_a_second() {
        let mut l = Level::new(1.0);
        run(&mut l, FADE_S);
        l.set_ducked(true);
        assert!((run(&mut l, DUCK_DOWN_S + 0.01) - DUCK_TO).abs() < 1e-3);
        l.set_ducked(false);
        assert!(run(&mut l, DUCK_UP_S / 2.0) < 0.9, "on its way up");
        assert!((run(&mut l, DUCK_UP_S / 2.0 + 0.01) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn the_volume_scales_it_and_moves_without_a_jump() {
        let mut l = Level::new(0.5);
        assert!((run(&mut l, FADE_S) - 0.5).abs() < 1e-3);
        l.set_volume(1.0);
        let mut block = vec![1.0; 2 * CHANNELS];
        l.apply(&mut block);
        assert!(block[CHANNELS] - block[0] < 0.01, "no jump");
        // At the glide's rate (the whole range in VOLUME_GLIDE_S), half the range takes
        // half of it.
        assert!(
            run(&mut l, VOLUME_GLIDE_S / 4.0) < 0.9,
            "on its way: a glide"
        );
        assert!((run(&mut l, VOLUME_GLIDE_S / 4.0 + 0.01) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn a_fade_out_while_fading_in_starts_from_where_it_is() {
        let mut l = Level::new(1.0);
        let mid = run(&mut l, 0.5);
        l.fade_out();
        let next = run(&mut l, 0.01);
        assert!(next < mid && next > 0.0);
    }
}
