use cmf_wp2_app::Api;

use crate::inter;

const SIDE: usize = 466;

// The loader copies pixels in one go only from the app's own image, not from its stack.
static mut LINE: [u16; SIDE] = [0; SIDE];

/// Code, advance, left, top, width, height, offset in the bits.
pub type Glyph = (u16, u8, i8, u8, u8, u8, u16);

pub struct Font {
    pub height: usize,
    /// By code.
    pub glyphs: &'static [Glyph],
    /// 4 bits of coverage per pixel, the high half first.
    pub bits: &'static [u8],
}

impl Font {
    fn glyph(&self, letter: char) -> Option<&'static Glyph> {
        self.glyphs.binary_search_by_key(&(letter as u32), |g| g.0.into()).ok().map(|i| &self.glyphs[i])
    }

    /// `gap`: more room after each letter.
    pub fn width(&self, text: impl Iterator<Item = char>, gap: usize) -> usize {
        text.filter_map(|c| self.glyph(c)).map(|g| usize::from(g.1) + gap).sum()
    }
}

pub fn width(text: impl Iterator<Item = char>) -> usize {
    inter::FONT.width(text, 0)
}

fn blend(from: u16, to: u16, part: u32) -> u16 {
    let channel = |shift: u32, mask: u32| {
        let (a, b) = (from as u32 >> shift & mask, to as u32 >> shift & mask);
        (a * (15 - part) + b * part + 7) / 15 << shift
    };
    (channel(11, 31) | channel(5, 63) | channel(0, 31)) as u16
}

fn line() -> &'static mut [u16; SIDE] {
    unsafe { &mut *core::ptr::addr_of_mut!(LINE) }
}

/// Puts row `row` of the letters into `line`.
fn compose(line: &mut [u16], font: &Font, gap: usize, row: usize, text: impl Iterator<Item = (char, u16)>) {
    let mut pen = 0;
    for (letter, colour) in text {
        let Some(&(_, advance, left, top, w, h, at)) = font.glyph(letter) else { continue };
        let (w, top) = (usize::from(w), usize::from(top));
        if (top..top + usize::from(h)).contains(&row) {
            for column in 0..w {
                let i = (row - top) * w + column;
                let pair = font.bits[usize::from(at) + i / 2];
                let part = if i % 2 == 0 { pair >> 4 } else { pair & 15 };
                if part != 0 && let Some(pixel) = usize::try_from((pen + column) as i32 + i32::from(left)).ok().and_then(|to| line.get_mut(to)) {
                    *pixel = if part == 15 { colour } else { blend(*pixel, colour, part.into()) };
                }
            }
        }
        pen += usize::from(advance) + gap;
    }
}

/// One line from `x` on with its middle at `y`, on a flat background; letters come with their colours.
pub fn draw(api: &Api, font: &Font, gap: usize, x: i32, y: i32, text: impl Iterator<Item = (char, u16)> + Clone, background: u16) {
    let width = font.width(text.clone().map(|t| t.0), gap).min(SIDE);
    if width == 0 {
        return;
    }
    let line = &mut line()[..width];
    for row in 0..font.height {
        line.fill(background);
        compose(line, font, gap, row, text.clone());
        api.pixels(line, x as i16, (y - font.height as i32 / 2) as i16 + row as i16, width as u16, 1);
    }
}

/// Row `row` of a line in Inter, `width` pixels from (x, y) on, on black.
pub fn slice(api: &Api, x: i32, y: i32, width: usize, row: usize, text: &str, colour: u16) {
    let line = &mut line()[..width];
    line.fill(0);
    compose(line, &inter::FONT, 0, row, text.chars().map(|c| (c, colour)));
    api.pixels(line, x as i16, y as i16, width as u16, 1);
}

/// The same around (x, y), in Inter.
pub fn centred(api: &Api, x: i32, y: i32, text: impl Iterator<Item = (char, u16)> + Clone, background: u16) {
    let left = x - width(text.clone().map(|t| t.0)).min(SIDE) as i32 / 2;
    draw(api, &inter::FONT, 0, left, y, text, background);
}

pub fn plain(api: &Api, x: i32, y: i32, text: &str, colour: u16, background: u16) {
    centred(api, x, y, text.chars().map(|c| (c, colour)), background);
}
