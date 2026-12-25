//! A frame, one row of art pixels at a time. Things move sideways by screen pixels and up and down by art pixels.
use crate::glyph;
use crate::sprite::{self, Sprite};
use crate::world::{DINO_X, Phase, World};

pub const SIDE: usize = 466;
/// Screen pixels per art pixel.
pub const ART: i32 = 3;
/// Art rows of the picture; the rest of the screen stays black.
pub const ROWS: i32 = 84;
/// Screen row where the picture begins.
pub const TOP: i32 = 99;

/// The row under everyone's feet.
const GROUND: i32 = 67;
const SCORE: i32 = 75;
const TITLE: i32 = 6;
const HINT: i32 = 18;
const CLOUDS: [(i32, i32); 3] = [(120, 8), (390, 22), (610, 14)];
const CLOUD_ROUND: i32 = 760;
const PEBBLE_PITCH: i32 = 24;

const WHITE: u16 = 0xFFFF;
const LIGHT: u16 = 0xCE79;
const GREY: u16 = 0x8C71;
const DIM: u16 = 0x4A69;

pub type Row = [u16; SIDE];

fn span(row: &mut Row, x: i32, width: i32, color: u16) {
    let edge = |x: i32| x.clamp(0, SIDE as i32) as usize;
    row[edge(x)..edge(x + width)].fill(color);
}

/// The part of a sprite in art row `y`, with its feet on art row `floor`.
fn sprite(row: &mut Row, y: i32, picture: &Sprite, x: i32, floor: i32, color: u16) {
    let line = y - (floor - picture.height());
    if !(0..picture.height()).contains(&line) || x >= SIDE as i32 {
        return;
    }
    let mut bits = picture.rows[line as usize];
    while bits != 0 {
        let column = bits.trailing_zeros() as i32;
        span(row, x + column * ART, ART, color);
        bits &= bits - 1;
    }
}

fn text(row: &mut Row, y: i32, top: i32, text: &[u8], color: u16) {
    let line = y - top;
    if !(0..glyph::HEIGHT).contains(&line) {
        return;
    }
    let width = (text.len() as i32 * glyph::ADVANCE - 1) * ART;
    let left = (SIDE as i32 - width) / 2;
    for (i, letter) in text.iter().enumerate() {
        let bits = glyph::rows(*letter)[line as usize];
        for column in 0..glyph::WIDTH {
            if bits >> (glyph::WIDTH - 1 - column) & 1 != 0 {
                span(row, left + (i as i32 * glyph::ADVANCE + column) * ART, ART, color);
            }
        }
    }
}

fn digits(to: &mut [u8], mut number: u32) {
    for digit in to.iter_mut().rev() {
        *digit = b'0' + (number % 10) as u8;
        number /= 10;
    }
}

fn ground(row: &mut Row, y: i32, moved: i32) {
    if y == GROUND {
        row.fill(GREY);
        return;
    }
    let first = moved / PEBBLE_PITCH;
    for tile in first..=first + SIDE as i32 / PEBBLE_PITCH + 1 {
        let noise = (tile as u32).wrapping_mul(0x9E37_79B9) >> 16;
        if GROUND + 2 + (noise % 5) as i32 == y {
            let x = tile * PEBBLE_PITCH - moved + (noise >> 4 & 15) as i32;
            span(row, x, ART * (1 + (noise >> 8) as i32 % 3), DIM);
        }
    }
}

pub fn draw(world: &World, y: i32, row: &mut Row) {
    row.fill(0);
    let moved = (world.distance / 100) as i32;
    if (GROUND..GROUND + 7).contains(&y) {
        ground(row, y, moved);
    }
    // They would run through the words that the other phases show.
    for (x, top) in CLOUDS.into_iter().filter(|_| world.phase == Phase::Running) {
        let x = (x - moved / 6).rem_euclid(CLOUD_ROUND) - sprite::CLOUD.width * ART;
        sprite(row, y, &sprite::CLOUD, x, top + sprite::CLOUD.height(), DIM);
    }
    for obstacle in world.obstacles.iter().flatten() {
        let (picture, n, up) = obstacle.picture(world.step);
        for i in 0..n {
            sprite(row, y, picture, obstacle.x.div_euclid(100) + i * picture.width * ART, GROUND - up, LIGHT);
        }
    }
    sprite(row, y, world.dino(), DINO_X, GROUND - world.height / 100 / ART, WHITE);

    let (title, hint): (&[u8], &[u8]) = match world.phase {
        Phase::Ready => (b"SCROLL UP  JUMP", b"DOWN  DUCK"),
        Phase::Running => (b"", b""),
        Phase::Paused => (b"PAUSED", b"SCROLL"),
        Phase::Over => (b"GAME OVER", b""),
    };
    text(row, y, TITLE, title, WHITE);
    text(row, y, HINT, hint, GREY);

    let mut line = *b"HI 00000  00000";
    digits(&mut line[3..8], world.best);
    digits(&mut line[10..], world.score());
    let blink = world.phase == Phase::Running && world.milestone() && world.step / 12 % 2 == 0;
    if blink {
        line[10..].fill(b' ');
    }
    text(row, y, SCORE, &line, GREY);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_matters_is_inside_the_round_screen() {
        let mut w = World::new(1, 12345);
        let mut row = [0; SIDE];
        for phase in [Phase::Ready, Phase::Paused, Phase::Over] {
            w.phase = phase;
            for y in 0..ROWS {
                draw(&w, y, &mut row);
                let edge = |y: i32| 233 * 233 - (y - 233) * (y - 233);
                let room = edge(TOP + y * ART).min(edge(TOP + y * ART + ART - 1));
                for (x, color) in row.iter().enumerate() {
                    let far = (x as i32 - 233) * (x as i32 - 233);
                    assert!(![WHITE].contains(color) || far < room, "{phase:?}: row {y}, column {x}");
                    assert!(*color != GREY || y == GROUND || far < room, "{phase:?}: row {y}, column {x}");
                }
            }
        }
    }

    #[test]
    fn the_highest_jump_stays_in_the_picture() {
        let mut w = World::new(1, 0);
        w.start();
        w.leap();
        let mut top = 0;
        for _ in 0..60 {
            w.advance();
            top = top.max(w.height / 100 / ART);
        }
        assert!(GROUND - top - sprite::STAND.height() >= 0);
    }
}
