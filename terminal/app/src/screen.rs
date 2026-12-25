//! Drawn on the canvas, not with the stock's components: their fonts are not monospaced.
use cmf_terminal::command::MENU;
use cmf_terminal::log::{COLUMNS, Ink, Log, ROWS};
use cmf_terminal::page::Page;
use cmf_wp2_app::Api;
use cmf_wp2_app::accent::COLORS;

const WHITE: u16 = 0xFFFF;
const GREY: u16 = 0x8C71;
const DARK: u16 = 0x2124;
const RED: u16 = 0xD8E4;

const MIDDLE: i32 = 233;
const CELL: i32 = 16;
const PITCH: i32 = 20;
const LEFT: i32 = MIDDLE - COLUMNS as i32 * CELL / 2;
const TOP: i32 = MIDDLE - ROWS as i32 * PITCH / 2;
const MENU_PITCH: i32 = 52;
const MENU_REACH: i32 = 3;
const BUTTONS_Y: i32 = 280;
const BUTTON: (i32, i32) = (150, 80);
const NO_X: i32 = MIDDLE - 10 - BUTTON.0;
const YES_X: i32 = MIDDLE + 10;

// CMF, a row per number, five dots per letter and one between.
const LOGO: [u32; 7] = [
    0b01110_0_10001_0_11111,
    0b10001_0_11011_0_10000,
    0b10000_0_10101_0_10000,
    0b10000_0_10101_0_11110,
    0b10000_0_10001_0_10000,
    0b10001_0_10001_0_10000,
    0b01110_0_10001_0_10000,
];
const LOGO_COLUMNS: i32 = 17;
const LOGO_TOP: i32 = 50;
const DOT: (i32, i32) = (7, 10); // size and pitch
const FACTS_TOP: i32 = 140;
const FACTS_PITCH: i32 = 23;
const SWATCH: (i32, i32) = (18, 24);
const SWATCHES_TOP: i32 = 364;

fn clear(api: &Api) {
    api.rect(0, 0, api.width, api.height, 0);
}

fn centred(api: &Api, middle: i32, y: i32, text: &str, color: u16) {
    api.text((middle - text.len() as i32 * CELL / 2) as i16, y as i16, text, color);
}

/// A dot rounded by leaving out its corners.
fn dot(api: &Api, x: i32, y: i32, size: i32, color: u16) {
    api.rect((x + 1) as i16, y as i16, (size - 2) as u16, size as u16, color);
    api.rect(x as i16, (y + 1) as i16, size as u16, (size - 2) as u16, color);
}

pub fn fetch(api: &Api, page: &Page) {
    clear(api);
    let left = MIDDLE - LOGO_COLUMNS * DOT.1 / 2;
    for (y, row) in LOGO.iter().enumerate() {
        for x in 0..LOGO_COLUMNS {
            let on = row >> (LOGO_COLUMNS - 1 - x) & 1 != 0;
            dot(api, left + x * DOT.1, LOGO_TOP + y as i32 * DOT.1, DOT.0, if on { WHITE } else { DARK });
        }
    }
    for (i, (name, value)) in page.facts().enumerate() {
        let y = (FACTS_TOP + i as i32 * FACTS_PITCH) as i16;
        api.text(LEFT as i16, y, name, RED);
        api.text((LEFT + name.len() as i32 * CELL) as i16, y, value, WHITE);
    }
    let left = MIDDLE - COLORS.len() as i32 * SWATCH.1 / 2;
    for (i, (_, color)) in COLORS.iter().enumerate() {
        dot(api, left + i as i32 * SWATCH.1, SWATCHES_TOP, SWATCH.0, *color);
    }
}

pub fn log(api: &Api, log: &Log) {
    clear(api);
    centred(api, MIDDLE, 72, "terminal", RED);
    for (i, (text, ink)) in log.rows().enumerate() {
        let color = match ink {
            Ink::Command => GREY,
            Ink::Text => WHITE,
            Ink::Error => RED,
        };
        api.text(LEFT as i16, (TOP + i as i32 * PITCH) as i16, text, color);
    }
    centred(api, MIDDLE, 380, "tap: commands", GREY);
}

pub fn menu(api: &Api, selected: usize) {
    clear(api);
    api.rect(28, (MIDDLE - MENU_PITCH / 2) as i16, 410, MENU_PITCH as u16, DARK);
    for step in -MENU_REACH..=MENU_REACH {
        let Some((name, help)) = usize::try_from(selected as i32 + step).ok().and_then(|i| MENU.get(i)) else {
            continue;
        };
        let y = MIDDLE + step * MENU_PITCH - CELL / 2;
        if step == 0 {
            centred(api, MIDDLE, y - 11, name, WHITE);
            centred(api, MIDDLE, y + 11, help, GREY);
        } else {
            centred(api, MIDDLE, y, name, GREY);
        }
    }
}

/// Which command a tap at `y` picks.
pub fn menu_row(selected: usize, y: i32) -> Option<usize> {
    let step = (y - MIDDLE + MENU_PITCH / 2).div_euclid(MENU_PITCH);
    if step.abs() > MENU_REACH {
        return None;
    }
    usize::try_from(selected as i32 + step).ok()
}

pub fn ask(api: &Api, line: &str) {
    clear(api);
    centred(api, MIDDLE, 100, "Allow this?", RED);
    // wire::parse lets only printable text through, but it may be wider than a character per byte
    for (i, row) in line.as_bytes().chunks(COLUMNS).enumerate() {
        centred(api, MIDDLE, 150 + i as i32 * PITCH, core::str::from_utf8(row).unwrap_or("?"), WHITE);
    }
    for (x, text, color) in [(NO_X, "No", DARK), (YES_X, "Yes", RED)] {
        api.rect(x as i16, BUTTONS_Y as i16, BUTTON.0 as u16, BUTTON.1 as u16, color);
        centred(api, x + BUTTON.0 / 2, BUTTONS_Y + BUTTON.1 / 2 - CELL / 2, text, WHITE);
    }
}

pub fn ask_button(x: i32, y: i32) -> Option<bool> {
    if !(BUTTONS_Y..BUTTONS_Y + BUTTON.1).contains(&y) {
        return None;
    }
    [(NO_X, false), (YES_X, true)].into_iter().find(|(at, _)| (*at..at + BUTTON.0).contains(&x)).map(|(_, yes)| yes)
}
