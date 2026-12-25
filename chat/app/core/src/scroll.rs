//! Where a long text stands, in pixels: it glides after the crown, sticks to the finger and rolls on when let go.

/// How fast it glides: after this time half of the way is left.
const HALF_MS: i32 = 55;
/// A finger that rested this long before it lifted throws nothing.
const REST_MS: u32 = 80;
/// How far a throw goes, in milliseconds of the finger's speed.
const THROW_MS: i32 = 260;

#[derive(Default)]
pub struct Scroll {
    at: i32,
    to: i32,
    most: i32,
    /// Of the last move of the finger, in pixels a second.
    speed: i32,
    moved: u32,
}

impl Scroll {
    pub fn at(&self) -> i32 {
        self.at
    }

    pub fn most(&self) -> i32 {
        self.most
    }

    pub fn moving(&self) -> bool {
        self.at != self.to
    }

    /// The text has another length; what is shown stays unless it is gone.
    pub fn resize(&mut self, most: i32) {
        self.most = most.max(0);
        (self.at, self.to) = (self.at.min(self.most), self.to.min(self.most));
    }

    /// The text grew or shrank above, so what is shown is now `by` further down. A glide goes on.
    pub fn shift(&mut self, by: i32, most: i32) {
        (self.at, self.to) = ((self.at + by).max(0), (self.to + by).max(0));
        self.resize(most);
    }

    pub fn jump(&mut self, to: i32) {
        self.at = to.clamp(0, self.most);
        self.to = self.at;
    }

    pub fn glide(&mut self, by: i32) {
        self.to = (self.to + by).clamp(0, self.most);
    }

    /// The finger went `by` pixels since the last call or [`Self::touch`].
    pub fn drag(&mut self, by: i32, now: u32) {
        let ms = now.wrapping_sub(self.moved).clamp(1, 1000) as i32;
        // Single moves are uneven.
        self.speed = (self.speed + by * 1000 / ms) / 2;
        self.moved = now;
        self.jump(self.at + by);
    }

    /// The finger is down, which stops everything.
    pub fn touch(&mut self, now: u32) {
        (self.to, self.speed, self.moved) = (self.at, 0, now);
    }

    pub fn release(&mut self, now: u32) {
        if now.wrapping_sub(self.moved) < REST_MS {
            self.glide(self.speed * THROW_MS / 1000);
        }
    }

    pub fn step(&mut self, ms: u32) {
        let (left, ms) = (self.to - self.at, ms.min(200) as i32);
        let by = left * ms / (ms + HALF_MS);
        self.at += if by == 0 { left.signum() } else { by };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long() -> Scroll {
        let mut s = Scroll::default();
        s.resize(1000);
        s
    }

    fn settle(s: &mut Scroll) -> usize {
        (0..1000).take_while(|_| { let moving = s.moving(); s.step(16); moving }).count()
    }

    #[test]
    fn glides_all_the_way_and_never_past() {
        let mut s = long();
        s.glide(72);
        let mut last = 0;
        while s.moving() {
            s.step(16);
            assert!(s.at() > last && s.at() <= 72);
            last = s.at();
        }
        assert_eq!(last, 72);
        s.glide(-500);
        assert!(settle(&mut s) < 40);
        assert_eq!(s.at(), 0);
        s.glide(5000);
        settle(&mut s);
        assert_eq!(s.at(), 1000);
    }

    #[test]
    fn sticks_to_the_finger_and_rolls_on() {
        let mut s = long();
        s.touch(100);
        for i in 1..=5 {
            s.drag(10, 100 + 16 * i);
        }
        assert_eq!((s.at(), s.moving()), (50, false));
        s.release(185);
        settle(&mut s);
        assert!((100..400).contains(&s.at()), "{}", s.at());
        let at = s.at();
        s.touch(1000);
        s.drag(-10, 1016);
        s.release(1016 + REST_MS);
        assert_eq!((s.at(), s.moving()), (at - 10, false));
    }

    #[test]
    fn a_touch_stops_it() {
        let mut s = long();
        s.glide(500);
        s.step(16);
        s.touch(16);
        assert!(!s.moving() && s.at() > 0);
    }

    #[test]
    fn a_glide_goes_on_when_the_text_grows_above() {
        let mut s = long();
        s.jump(50);
        s.glide(-40);
        s.shift(500, 1500);
        assert_eq!(s.at(), 550);
        settle(&mut s);
        assert_eq!(s.at(), 510);
        s.shift(-600, 900);
        assert_eq!((s.at(), s.moving()), (0, false));
    }

    #[test]
    fn a_shorter_text_pulls_it_back() {
        let mut s = long();
        s.jump(900);
        s.resize(300);
        assert_eq!((s.at(), s.moving()), (300, false));
        s.resize(-50);
        assert_eq!((s.at(), s.most()), (0, 0));
    }
}
