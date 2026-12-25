//! Sends the watch only the rows that changed: the cost of a frame grows with the rows it touches.
use core::ptr::addr_of_mut;

use cmf_dino::scene::{self, ART, ROWS, Row, SIDE, TOP};
use cmf_dino::world::World;
use cmf_wp2_app::Api;

// The loader copies pixels in one go only from the app's own image, not from its stack.
static mut LINE: Row = [0; SIDE];

pub struct Screen {
    api: &'static Api,
    /// A hash of what each row shows.
    shown: [u32; ROWS as usize],
}

fn hash(row: &Row) -> u32 {
    row.iter().fold(0x811C_9DC5, |h, &color| (h ^ u32::from(color)).wrapping_mul(0x0100_0193))
}

impl Screen {
    pub fn new(api: &'static Api) -> Self {
        Self { api, shown: [hash(&[0; SIDE]); ROWS as usize] }
    }

    pub fn draw(&mut self, world: &World) {
        let line = unsafe { &mut *addr_of_mut!(LINE) };
        for (y, shown) in (0..ROWS).zip(&mut self.shown) {
            scene::draw(world, y, line);
            let now = hash(line);
            if core::mem::replace(shown, now) != now {
                for i in 0..ART {
                    self.api.pixels(line, 0, (TOP + y * ART + i) as i16, SIDE as u16, 1);
                }
            }
        }
        self.api.show();
    }
}
