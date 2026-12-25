#![cfg_attr(target_os = "none", no_std)]
#![no_main]

mod screen;

use cmf_dino::world::{Phase, STEP_MS, World};
use cmf_wp2_app::{Api, BUTTON, CROWN, PAUSE, RESUME, TOUCH_DOWN};
use screen::Screen;

cmf_wp2_app::entry!(main);
cmf_wp2_app::app_icon!();
cmf_wp2_app::app_features!(0, cmf_wp2_app::MODEL_WP3);

const FRAME_MS: u32 = 30;
/// Longer gaps slow the game down instead of making it jump ahead.
const MOST_STEPS: u32 = 10;
/// After a crash the crown is often still turning: a new game needs this much time, and a crown at rest for QUIET_MS.
const LOCK_MS: u32 = 600;
const QUIET_MS: u32 = 250;
const CRASH_BUZZ_MS: u32 = 120;
const HZ: u16 = 31;
const MAGIC: [u8; 2] = *b"D1";

fn load_best(api: &Api) -> u32 {
    let mut blob = [0; 6];
    if api.load(&mut blob) != 6 || blob[..2] != MAGIC {
        return 0;
    }
    u32::from_le_bytes([blob[2], blob[3], blob[4], blob[5]])
}

fn save_best(api: &Api, best: u32) {
    let mut blob = [0; 6];
    blob[..2].copy_from_slice(&MAGIC);
    blob[2..].copy_from_slice(&best.to_le_bytes());
    // A failed write only costs the record.
    api.save(&blob);
}

fn main(api: &'static Api) -> i32 {
    let mut world = World::new(api.now(), load_best(api));
    let mut screen = Screen::new(api);
    let mut saved = world.best;
    // Of the last step, frame, crash and detent.
    let (mut stepped, mut drawn, mut crashed, mut turned) = (0, 0, 0, 0);
    let mut buzzing = false;
    let mut covered = false;
    screen.draw(&world);
    loop {
        let left = |since: u32, span: u32| span.saturating_sub(api.now().wrapping_sub(since));
        let wait = match world.phase {
            Phase::Running => left(drawn, FRAME_MS),
            _ if buzzing => left(crashed, CRASH_BUZZ_MS),
            _ => u32::MAX,
        };
        let Some(e) = api.event(wait) else {
            if world.phase != Phase::Running {
                api.vibrate(0, HZ);
                buzzing = false;
                continue;
            }
            drawn = api.now();
            let due = drawn.wrapping_sub(stepped) / STEP_MS;
            stepped = if due > MOST_STEPS { drawn } else { stepped.wrapping_add(due * STEP_MS) };
            (0..due.min(MOST_STEPS)).for_each(|_| world.advance());
            screen.draw(&world);
            if world.phase == Phase::Over {
                crashed = api.now();
                turned = crashed;
                buzzing = api.vibrate(600, HZ) == 0;
                api.keep_screen_on(false);
                api.swipe_back(true);
                if world.best > saved {
                    saved = world.best;
                    save_best(api, saved);
                }
            }
            continue;
        };
        match e.kind {
            BUTTON => {
                api.vibrate(0, HZ);
                return 0;
            }
            PAUSE => {
                api.vibrate(0, HZ);
                (buzzing, covered) = (false, true);
                world.pause();
                api.swipe_back(true);
            }
            RESUME => {
                covered = false;
                screen.draw(&world);
            }
            CROWN | TOUCH_DOWN if covered => {}
            CROWN | TOUCH_DOWN if world.phase != Phase::Running => {
                let resting = left(turned, QUIET_MS) == 0;
                turned = api.now();
                if world.phase == Phase::Over && !(resting && left(crashed, LOCK_MS) == 0) {
                    continue;
                }
                if buzzing {
                    api.vibrate(0, HZ);
                    buzzing = false;
                }
                world.start();
                (stepped, drawn) = (turned, turned);
                api.keep_screen_on(true);
                // A finger that taps in a hurry must not leave the game.
                api.swipe_back(false);
            }
            // Clockwise: the finger on the crown moves up.
            CROWN if e.delta > 0 => world.up(),
            CROWN => world.down(),
            TOUCH_DOWN => world.leap(),
            _ => {}
        }
    }
}
