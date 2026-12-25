//! The rules, in steps of 10 ms. Lengths are hundredths of a screen pixel, so a speed in pixels a second is also the
//! change per step.
use crate::scene::{ART, SIDE};
use crate::sprite::{self, Sprite};

pub const STEP_MS: u32 = 10;
pub const DINO_X: i32 = 66;

const SLOWEST: i32 = 260;
const FASTEST: i32 = 460;
const STEPS_PER_SPEED: u32 = 40;
const GRAVITY: i32 = 26;
/// One detent makes a hop; each of the next two, if quick enough, adds to it.
const HOP: i32 = 700;
const BOOST: i32 = 60;
const BOOSTS: u8 = 2;
const BOOST_STEPS: u32 = 15;
const DROP: i32 = -900;
const DUCK_STEPS: u32 = 50;
/// A jump asked for this long before landing still counts.
const EARLY_STEPS: u32 = 12;
const PIXELS_PER_POINT: u32 = 30;
const MILESTONE: u32 = 100;
const MILESTONE_STEPS: u32 = 100;
const BIRDS_FROM: u32 = 250;
const OBSTACLES: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Ready,
    Running,
    Paused,
    Over,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Cacti(i32),
    TallCacti(i32),
    /// With its lowest wing tip this many art pixels above the ground.
    Bird(i32),
}

#[derive(Clone, Copy)]
pub struct Obstacle {
    pub kind: Kind,
    /// Left edge.
    pub x: i32,
}

impl Obstacle {
    /// Sprite, how many side by side, and the height of its feet, in art pixels.
    pub fn picture(&self, step: u32) -> (&'static Sprite, i32, i32) {
        match self.kind {
            Kind::Cacti(n) => (&sprite::CACTUS, n, 0),
            Kind::TallCacti(n) => (&sprite::TALL_CACTUS, n, 0),
            // The raised wings leave the four rows below the body empty.
            Kind::Bird(up) if step / 16 % 2 == 0 => (&sprite::BIRD_UP, 1, up + 4),
            Kind::Bird(up) => (&sprite::BIRD_DOWN, 1, up),
        }
    }

    pub fn width(&self) -> i32 {
        let (sprite, n, _) = self.picture(0);
        sprite.width * n * ART
    }
}

pub struct World {
    pub phase: Phase,
    pub best: u32,
    pub obstacles: [Option<Obstacle>; OBSTACLES],
    pub step: u32,
    pub distance: u32,
    /// Feet above the ground.
    pub height: i32,
    rise: i32,
    speed: i32,
    airborne: bool,
    jumped: u32,
    boosts: u8,
    duck_until: u32,
    wanted: Option<u32>,
    /// Distance at which the next obstacle comes.
    next: u32,
    random: u32,
}

impl World {
    pub fn new(seed: u32, best: u32) -> Self {
        Self {
            phase: Phase::Ready,
            best,
            obstacles: [None; OBSTACLES],
            step: 0,
            distance: 0,
            height: 0,
            rise: 0,
            speed: SLOWEST,
            airborne: false,
            jumped: 0,
            boosts: 0,
            duck_until: 0,
            wanted: None,
            next: 300 * 100,
            random: seed | 1,
        }
    }

    /// Starts anew after a game over, or goes on after a pause.
    pub fn start(&mut self) {
        if self.phase == Phase::Over {
            *self = Self::new(self.random, self.best);
        }
        self.phase = Phase::Running;
    }

    pub fn pause(&mut self) {
        if self.phase == Phase::Running {
            self.phase = Phase::Paused;
        }
    }

    pub fn score(&self) -> u32 {
        self.distance / 100 / PIXELS_PER_POINT
    }

    pub fn ducking(&self) -> bool {
        !self.airborne && self.step < self.duck_until
    }

    /// The score blinks for a while after every hundred.
    pub fn milestone(&self) -> bool {
        self.score() >= MILESTONE && self.since_milestone() < MILESTONE_STEPS
    }

    fn since_milestone(&self) -> u32 {
        let past = self.distance % (MILESTONE * PIXELS_PER_POINT * 100);
        past / self.speed as u32
    }

    /// One detent up.
    pub fn up(&mut self) {
        if !self.airborne {
            self.jump(HOP);
        } else if self.step - self.jumped <= BOOST_STEPS && self.boosts < BOOSTS && self.rise > 0 {
            self.rise += BOOST;
            self.boosts += 1;
        } else {
            self.wanted = Some(self.step);
        }
    }

    /// The highest jump at once, for a tap.
    pub fn leap(&mut self) {
        if self.airborne {
            self.wanted = Some(self.step);
        } else {
            self.jump(HOP + BOOST * i32::from(BOOSTS));
            self.boosts = BOOSTS;
        }
    }

    /// One detent down: a duck, or a quick landing into one.
    pub fn down(&mut self) {
        self.wanted = None;
        if self.airborne {
            self.rise = self.rise.min(DROP);
        }
        self.duck_until = self.step + DUCK_STEPS;
    }

    fn jump(&mut self, rise: i32) {
        self.rise = rise;
        self.airborne = true;
        self.jumped = self.step;
        self.boosts = 0;
        self.duck_until = 0;
        self.wanted = None;
    }

    pub fn dino(&self) -> &'static Sprite {
        let stride = self.step / 8 % 2 == 0;
        match self.phase {
            Phase::Over => &sprite::DEAD,
            Phase::Ready => &sprite::STAND,
            _ if self.airborne => &sprite::STAND,
            _ if self.ducking() => if stride { &sprite::DUCK_A } else { &sprite::DUCK_B },
            _ => if stride { &sprite::RUN_A } else { &sprite::RUN_B },
        }
    }

    /// 10 ms of a running game.
    pub fn advance(&mut self) {
        if self.phase != Phase::Running {
            return;
        }
        self.step += 1;
        self.distance += self.speed as u32;
        if self.step % STEPS_PER_SPEED == 0 {
            self.speed = (self.speed + 1).min(FASTEST);
        }
        if self.airborne {
            self.height += self.rise;
            self.rise -= GRAVITY;
            if self.height <= 0 {
                (self.height, self.rise, self.airborne) = (0, 0, false);
                if self.wanted.take().is_some_and(|at| self.step - at <= EARLY_STEPS) {
                    self.jump(HOP);
                }
            }
        }
        for slot in &mut self.obstacles {
            if let Some(o) = slot {
                o.x -= self.speed;
                if o.x + o.width() * 100 < 0 {
                    *slot = None;
                }
            }
        }
        if self.distance >= self.next {
            self.spawn();
        }
        if self.hit() {
            self.phase = Phase::Over;
            self.best = self.best.max(self.score());
        }
    }

    fn roll(&mut self, below: u32) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        self.random % below
    }

    fn spawn(&mut self) {
        let kind = match self.roll(if self.score() >= BIRDS_FROM { 5 } else { 4 }) {
            0 | 1 => Kind::Cacti(1 + self.roll(if self.speed >= 300 { 3 } else { 2 }) as i32),
            2 | 3 => Kind::TallCacti(1 + self.roll(if self.speed >= 330 { 2 } else { 1 }) as i32),
            _ => Kind::Bird([1, 14, 27][self.roll(3) as usize]),
        };
        let obstacle = Obstacle { kind, x: SIDE as i32 * 100 };
        if let Some(slot) = self.obstacles.iter_mut().find(|o| o.is_none()) {
            *slot = Some(obstacle);
        }
        // A whole jump and time to see the next one coming.
        let least = self.speed as u32 * 105;
        self.next = self.distance + obstacle.width() as u32 * 100 + least + self.roll(least);
    }

    fn hit(&self) -> bool {
        let dino = self.dino();
        // Art pixels between the tops, from both feet.
        let feet = self.height / 100 / ART;
        self.obstacles.iter().flatten().any(|o| {
            let (sprite, n, up) = o.picture(self.step);
            let dy = dino.height() + feet - sprite.height() - up;
            (0..n).any(|i| dino.touches(sprite, (o.x / 100 - DINO_X).div_euclid(ART) + i * sprite.width, dy))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn against(kind: Kind, speed: i32) -> World {
        let mut w = World::new(1, 0);
        w.start();
        w.speed = speed;
        w.next = u32::MAX;
        w.obstacles[0] = Some(Obstacle { kind, x: SIDE as i32 * 100 });
        w
    }

    /// How many steps to act on are right, one after another at best.
    fn window(kind: Kind, speed: i32, act: fn(&mut World, u32)) -> u32 {
        let (mut run, mut best) = (0, 0);
        for at in 0..250 {
            let mut w = against(kind, speed);
            while w.phase == Phase::Running && w.obstacles[0].is_some() {
                if w.step >= at {
                    act(&mut w, at);
                }
                w.advance();
            }
            run = if w.phase == Phase::Running { run + 1 } else { 0 };
            best = best.max(run);
        }
        best
    }

    fn flick(w: &mut World, at: u32) {
        if [0, 4, 8].contains(&(w.step - at)) {
            w.up();
        }
    }

    fn detent(w: &mut World, at: u32) {
        if w.step == at {
            w.up();
        }
    }

    fn duck(w: &mut World, at: u32) {
        if w.step == at {
            w.down();
        }
    }

    #[test]
    fn everything_can_be_passed_with_time_to_spare() {
        for (kind, slowest) in [(Kind::Cacti(1), 260), (Kind::Cacti(2), 260), (Kind::Cacti(3), 300),
            (Kind::TallCacti(1), 260), (Kind::TallCacti(2), 330), (Kind::Bird(1), 300)] {
            for speed in [slowest, FASTEST] {
                let w = window(kind, speed, flick);
                assert!(w >= 12, "{kind:?} at {speed}: {w}");
            }
        }
        for speed in [300, FASTEST] {
            assert!(window(Kind::Bird(14), speed, duck) >= 12);
        }
        assert!(window(Kind::Cacti(1), SLOWEST, detent) >= 12);
    }

    #[test]
    fn standing_still_loses_except_under_a_high_bird() {
        let idle = |kind| window(kind, 300, |_, _| {}) > 0;
        assert!(!idle(Kind::Cacti(1)) && !idle(Kind::TallCacti(1)) && !idle(Kind::Bird(1)) && !idle(Kind::Bird(14)));
        assert!(idle(Kind::Bird(27)));
    }

    fn apex(detents: u32) -> i32 {
        let mut w = against(Kind::Cacti(1), 0);
        let mut top = 0;
        for i in 0..100 {
            if i % 4 == 0 && i / 4 < detents {
                w.up();
            }
            w.advance();
            top = top.max(w.height);
        }
        top
    }

    #[test]
    fn a_harder_flick_jumps_higher_up_to_a_limit() {
        assert!(apex(1) < apex(2) && apex(2) < apex(3));
        assert_eq!(apex(3), apex(4));
    }

    #[test]
    fn down_in_the_air_lands_into_a_duck() {
        let mut w = against(Kind::Cacti(1), 0);
        w.leap();
        (0..20).for_each(|_| w.advance());
        w.down();
        (0..20).for_each(|_| w.advance());
        assert!(w.height == 0 && w.ducking());
    }

    #[test]
    fn the_best_score_survives_a_new_game() {
        let mut w = World::new(7, 0);
        w.start();
        (0..5000).for_each(|_| w.advance());
        assert_eq!(w.phase, Phase::Over);
        let best = w.best;
        assert!(best > 0 && best == w.score());
        w.start();
        assert_eq!((w.phase, w.best, w.score()), (Phase::Running, best, 0));
    }

    #[test]
    fn obstacles_keep_coming_and_never_run_out_of_room() {
        let mut w = World::new(3, 0);
        w.start();
        w.speed = FASTEST;
        let mut seen = 0;
        for _ in 0..100_000 {
            let before = w.next;
            // Beyond the reach of anything on the ground.
            w.height = 100_000;
            let full = w.obstacles.iter().all(|o| o.is_some());
            w.advance();
            if w.next != before {
                assert!(!full);
                seen += 1;
            }
        }
        assert!(seen > 500);
    }
}
