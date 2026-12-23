//! Waiting for a window to take the size it was asked to.
//!
//! Windows resizes a window a little after it's asked, so for a frame or two the window
//! still reports its old size. Anything worked out from the reported size has to wait.

/// Frames to wait for a size before taking the window as it is: Windows may refuse the
/// one asked for. A resize takes a frame or two, twice when leaving maximized first.
const PATIENCE: u32 = 30;
/// How near the width asked for counts as there, points: scaled displays round to pixels.
const NEAR: f32 = 1.0;

/// A window asked to become `width` points wide, until it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resizing {
    width: f32,
    frames: u32,
}

impl Resizing {
    /// The window was just asked to be `width` points wide.
    pub fn to(width: f32) -> Self {
        Self { width, frames: 0 }
    }

    /// Call once a frame with the width reported: whether to go by it from now on.
    pub fn done(&mut self, reported: f32) -> bool {
        self.frames += 1;
        (reported - self.width).abs() <= NEAR || self.frames > PATIENCE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_size_is_not_taken_for_the_new_one() {
        // The full window's width, then (leaving maximized) its restored one, then the
        // widget's.
        let mut r = Resizing::to(420.0);
        assert!(!r.done(1920.0));
        assert!(!r.done(1600.0));
        assert!(r.done(420.0));
    }

    #[test]
    fn a_width_rounded_to_pixels_is_there() {
        assert!(Resizing::to(420.0).done(419.43));
    }

    #[test]
    fn a_refused_size_is_not_waited_for_forever() {
        let mut r = Resizing::to(420.0);
        assert!((0..1000).any(|_| r.done(640.0)));
    }
}
