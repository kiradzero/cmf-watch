//! The keys and the typed line above them, in the colours of the phone app (Theme.kt in custom-claude).
use cmf_chat::keys::{KEYS, Press, TOP};
use cmf_chat::line::Line;
use cmf_wp2_app::Api;

use crate::text;

pub const WHITE: u16 = 0xF77C;
pub const GREY: u16 = 0x8C30;
pub const DARK: u16 = 0x18C3;
pub const RED: u16 = 0xD8C4;
const BLACK: u16 = 0;
const MIDDLE: i32 = 233;
const TYPED_Y: i32 = 78;
/// What fits on the round screen at TYPED_Y.
const TYPED_WIDTH: usize = 280;

pub fn keyboard<const N: usize>(api: &Api, line: &Line<N>) {
    api.rect(0, 0, api.width, api.height, BLACK);
    for key in &KEYS {
        let (colour, background) = match key.press {
            Press::Done => (BLACK, WHITE),
            Press::Button(_) | Press::Punctuation => (WHITE, DARK),
            _ => (GREY, DARK),
        };
        api.rect((key.x + 1) as i16, (key.y + 2) as i16, (key.width - 2) as u16, (key.height - 4) as u16, background);
        let (x, y) = key.middle();
        text::plain(api, x, y, key.label(line.language, line.digits()), colour, background);
    }
    typed(api, line);
}

fn clear(api: &Api) {
    api.rect(0, (TYPED_Y - 18) as i16, api.width, (TOP - TYPED_Y + 18) as u16, BLACK);
}

/// Only the typed line; what the crown changes is red. The cursor is a `*` while a word is spelled.
pub fn typed<const N: usize>(api: &Api, line: &Line<N>) {
    // From the end, as a long line has many letters to measure.
    let (mut from, mut width) = (line.text().len(), 0);
    while from > 0 {
        width += text::width([line.text()[from - 1]].into_iter());
        if width > TYPED_WIDTH {
            break;
        }
        from -= 1;
    }
    clear(api);
    let letters = line.text().iter().enumerate().skip(from).map(|(i, c)| (*c, if i >= line.open() { RED } else { WHITE }));
    text::centred(api, MIDDLE, TYPED_Y, letters.chain([(if line.spelling() { '*' } else { '|' }, GREY)]), BLACK);
    api.show();
}

/// Something else in place of the typed line.
pub fn offer(api: &Api, what: &str, colour: u16) {
    clear(api);
    text::plain(api, MIDDLE, TYPED_Y, what, colour, BLACK);
    api.show();
}
