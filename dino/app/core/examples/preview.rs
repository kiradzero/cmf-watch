//! Writes a few frames as PPM: cargo run --example preview DIRECTORY
use cmf_dino::scene::{self, ART, ROWS, SIDE, TOP};
use cmf_dino::world::{Kind, Obstacle, World};

fn save(world: &World, path: String) {
    let mut out = format!("P6 {SIDE} {SIDE} 255\n").into_bytes();
    let mut row = [0; SIDE];
    for y in 0..SIDE as i32 {
        row.fill(0);
        let art = (y - TOP).div_euclid(ART);
        if (0..ROWS).contains(&art) {
            scene::draw(world, art, &mut row);
        }
        for (x, color) in row.iter().enumerate() {
            let inside = (x as i32 - 233).pow(2) + (y - 233).pow(2) <= 233 * 233;
            let c = u32::from(*color);
            let rgb = [(c >> 11) << 3, (c >> 5 & 63) << 2, (c & 31) << 3];
            out.extend(rgb.map(|v| if inside { v as u8 } else { 40 }));
        }
    }
    std::fs::write(path, out).unwrap();
}

fn main() {
    let to = std::env::args().nth(1).expect("a directory");
    let mut w = World::new(5, 1234);
    save(&w, format!("{to}/0-ready.ppm"));
    w.start();
    let scene = |w: &mut World, near, far| {
        w.obstacles = [Some(Obstacle { kind: near, x: 21000 }), Some(Obstacle { kind: far, x: 33000 }), None, None];
    };
    w.leap();
    (0..25).for_each(|_| w.advance());
    scene(&mut w, Kind::Cacti(3), Kind::TallCacti(2));
    save(&w, format!("{to}/1-jump.ppm"));
    w.down();
    (0..14).for_each(|_| w.advance());
    scene(&mut w, Kind::Bird(14), Kind::Bird(27));
    save(&w, format!("{to}/2-duck.ppm"));
    (0..400).for_each(|_| w.advance());
    save(&w, format!("{to}/3-over.ppm"));
}
