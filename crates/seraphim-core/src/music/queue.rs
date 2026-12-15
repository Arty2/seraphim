//! The waiting music's pieces in the order they play: the ones played, the one playing,
//! and the ones to come, so Back walks back through them and stops at the first.
//!
//! Pure: the app picks new seeds ([`Pieces::new`]'s and [`Pieces::forward`]'s `fresh`),
//! this keeps the order.

/// How many pieces are kept ready after the one playing, so the popup shows what's next.
pub const AHEAD: usize = 3;
/// The most pieces kept in all: the oldest played go first past this.
pub const KEPT: usize = 100;
/// The fewest a limit can keep: the one playing and those ready after it.
pub const KEPT_LEAST: usize = AHEAD + 1;

/// The pieces, by seed, and which one plays (or would).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pieces {
    list: Vec<u64>,
    at: usize,
    /// How many are kept at most ([`Self::set_limit`]).
    limit: usize,
}

impl Pieces {
    /// Starting on `first` (or a fresh piece), with [`AHEAD`] fresh ones after it.
    /// `fresh(not)` gives a new seed other than `not`.
    pub fn new(first: Option<u64>, mut fresh: impl FnMut(u64) -> u64) -> Self {
        let first = first.unwrap_or_else(|| fresh(0));
        let mut p = Self {
            list: vec![first],
            at: 0,
            limit: KEPT,
        };
        p.fill(&mut fresh);
        p
    }

    /// The piece playing (or that plays when started).
    pub fn now(&self) -> u64 {
        self.list[self.at]
    }

    /// The piece after it.
    pub fn next(&self) -> u64 {
        self.list[self.at + 1]
    }

    /// Every piece, oldest first, and where the one playing is among them.
    pub fn all(&self) -> (&[u64], usize) {
        (&self.list, self.at)
    }

    /// Whether there's a piece before the one playing to go back to.
    pub fn can_back(&self) -> bool {
        self.at > 0
    }

    /// Goes back one piece; false at the first, where it stays.
    pub fn back(&mut self) -> bool {
        if self.at == 0 {
            return false;
        }
        self.at -= 1;
        true
    }

    /// Goes on one piece, with a fresh one added to keep [`AHEAD`] ready.
    pub fn forward(&mut self, mut fresh: impl FnMut(u64) -> u64) {
        self.at += 1;
        self.fill(&mut fresh);
    }

    /// Goes to piece `k` of [`Self::all`]; false (and stays) when there's none.
    pub fn pick(&mut self, k: usize, mut fresh: impl FnMut(u64) -> u64) -> bool {
        if k >= self.list.len() {
            return false;
        }
        self.at = k;
        self.fill(&mut fresh);
        true
    }

    /// Keeps at most `n` pieces, between [`KEPT_LEAST`] and [`KEPT`].
    ///
    /// The oldest played go first.
    pub fn set_limit(&mut self, n: usize) {
        self.limit = n.clamp(KEPT_LEAST, KEPT);
        let over = self.list.len().saturating_sub(self.limit).min(self.at);
        self.list.drain(..over);
        self.at -= over;
    }

    /// Plays piece `seed` next, the ones ready after it kept.
    ///
    /// A new seed goes in after the one playing; one already in the list is gone to
    /// where it is.
    pub fn play_seed(&mut self, seed: u64, mut fresh: impl FnMut(u64) -> u64) {
        if let Some(k) = self.list.iter().position(|s| *s == seed) {
            self.at = k;
        } else {
            self.list.insert(self.at + 1, seed);
            self.at += 1;
        }
        self.fill(&mut fresh);
    }

    /// [`AHEAD`] pieces after the one playing; the oldest dropped past the limit.
    fn fill(&mut self, fresh: &mut impl FnMut(u64) -> u64) {
        while self.list.len() < self.at + 1 + AHEAD {
            let last = *self.list.last().unwrap_or(&0);
            self.list.push(fresh(last));
        }
        let over = self.list.len().saturating_sub(self.limit).min(self.at);
        self.list.drain(..over);
        self.at -= over;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seeds counting up from 100: a new one each call.
    fn counter() -> impl FnMut(u64) -> u64 {
        let mut n = 100;
        move |_| {
            n += 1;
            n
        }
    }

    #[test]
    fn back_walks_back_and_stops_at_the_first() {
        let mut fresh = counter();
        let mut p = Pieces::new(Some(7), &mut fresh);
        assert_eq!((p.now(), p.next()), (7, 101));
        assert!(!p.can_back(), "nothing before the first");
        p.forward(&mut fresh);
        p.forward(&mut fresh);
        assert_eq!(p.now(), 102);
        assert!(p.back());
        assert_eq!(p.now(), 101);
        assert!(p.back());
        assert_eq!(p.now(), 7, "not back and forth between the last two");
        assert!(!p.back() && !p.can_back());
        assert_eq!(p.now(), 7);
        // Forward again goes through the same pieces.
        p.forward(&mut fresh);
        assert_eq!(p.now(), 101);
    }

    #[test]
    fn pieces_are_kept_ready_ahead() {
        let mut fresh = counter();
        let mut p = Pieces::new(None, &mut fresh);
        let (all, at) = p.all();
        assert_eq!(all.len(), at + 1 + AHEAD);
        p.forward(&mut fresh);
        let (all, at) = p.all();
        assert_eq!(all.len(), at + 1 + AHEAD);
    }

    #[test]
    fn a_picked_piece_plays_and_the_rest_stay() {
        let mut fresh = counter();
        let mut p = Pieces::new(Some(7), &mut fresh);
        p.forward(&mut fresh);
        assert!(p.pick(0, &mut fresh));
        assert_eq!(p.now(), 7);
        assert!(p.pick(3, &mut fresh));
        assert_eq!(p.now(), 103);
        assert!(!p.pick(99, &mut fresh), "no such piece");
        assert_eq!(p.now(), 103);
        assert_eq!(p.all().0[0], 7, "the pieces before are kept");
    }

    #[test]
    fn a_seed_typed_plays_next_and_a_limit_keeps_the_newest() {
        let mut fresh = counter();
        let mut p = Pieces::new(Some(7), &mut fresh);
        p.play_seed(42, &mut fresh);
        assert_eq!(p.now(), 42);
        assert!(p.back());
        assert_eq!(p.now(), 7);
        // One in the list already: gone to where it is.
        p.play_seed(42, &mut fresh);
        assert_eq!(p.now(), 42);
        assert_eq!(p.all().0.iter().filter(|s| **s == 42).count(), 1);
        p.set_limit(6);
        for _ in 0..20 {
            p.forward(&mut fresh);
        }
        let (all, at) = p.all();
        assert_eq!(all.len(), 6);
        assert_eq!(all.len(), at + 1 + AHEAD);
        p.set_limit(1);
        assert_eq!(
            p.all().0.len(),
            KEPT_LEAST,
            "never fewer than the ones ready"
        );
    }

    #[test]
    fn the_oldest_go_past_the_limit() {
        let mut fresh = counter();
        let mut p = Pieces::new(Some(1), &mut fresh);
        for _ in 0..KEPT * 2 {
            p.forward(&mut fresh);
        }
        let (all, at) = p.all();
        assert!(all.len() <= KEPT);
        assert_eq!(all[at], p.now());
        assert_eq!(all.len(), at + 1 + AHEAD);
    }
}
