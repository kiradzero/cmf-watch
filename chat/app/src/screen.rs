//! In the style of the phone app: black, cream, dotted CLAUDE, and spaced capitals for what the app itself says.
use cmf_chat::page::{Change, Page};
use cmf_chat::scroll::Scroll;
use cmf_wp2_app::Api;

use crate::keyboard::{DARK, GREY, RED, WHITE};
use crate::{lettera, ndot, text};

const MIDDLE: i32 = 233;
const GAP: usize = 3;
/// The widest column of rows that the round screen holds from TOP on.
const COLUMN: usize = 320;
const LEFT: i32 = MIDDLE - COLUMN as i32 / 2;
const PITCH: i32 = 36;
const TOP: i32 = 71;
/// How much of the text is seen at once.
pub const VIEW: i32 = 9 * PITCH;
/// How far one detent of the crown goes.
pub const DETENT: i32 = 2 * PITCH;
const STATUS_Y: i32 = 44;
const HINT_Y: i32 = 424;
const BAR: (i32, i32, i32) = (446, 163, 140);
const DOT: i32 = 10;

/// What the app says about itself. `on` is the colour of the dot.
pub struct Status<'a> {
    pub label: &'a str,
    pub on: u16,
    pub colour: u16,
}

impl<'a> Status<'a> {
    pub fn good(label: &'a str) -> Self {
        Self { label, on: WHITE, colour: WHITE }
    }

    pub fn quiet(label: &'a str) -> Self {
        Self { label, on: GREY, colour: GREY }
    }

    pub fn bad(label: &'a str) -> Self {
        Self { label, on: RED, colour: RED }
    }
}

fn clear(api: &Api) {
    api.rect(0, 0, api.width, api.height, 0);
}

fn capitals(label: &str, colour: u16) -> impl Iterator<Item = (char, u16)> + Clone {
    label.chars().map(move |c| (c.to_ascii_uppercase(), colour))
}

fn width(label: &str) -> i32 {
    lettera::FONT.width(capitals(label, 0).map(|c| c.0), GAP) as i32
}

fn label(api: &Api, y: i32, what: &str, colour: u16) {
    text::draw(api, &lettera::FONT, GAP, MIDDLE - width(what) / 2, y, capitals(what, colour), 0);
}

fn status(api: &Api, y: i32, status: &Status) {
    let left = MIDDLE - (width(status.label) + DOT + 10) / 2;
    // A disc of ten rows.
    for (row, inset) in [3, 2, 1, 0, 0, 0, 0, 1, 2, 3].into_iter().enumerate() {
        api.rect((left + inset) as i16, (y - DOT / 2) as i16 + row as i16, (DOT - 2 * inset) as u16, 1, status.on);
    }
    text::draw(api, &lettera::FONT, GAP, left + DOT + 10, y, capitals(status.label, status.colour), 0);
}

/// Before there is anything to read.
pub fn home(api: &Api, what: &Status, hint: &str) {
    clear(api);
    let name = "CLAUDE".chars().map(|c| (c, WHITE));
    let wide = ndot::FONT.width("CLAUDE".chars(), 0) as i32;
    text::draw(api, &ndot::FONT, 0, MIDDLE - wide / 2, 200, name, 0);
    status(api, 268, what);
    label(api, 330, hint, GREY);
    api.show();
}

/// Takes a file with a change of the text, see page.rs. New text is read from the last question on, other changes leave
/// on the screen what is there.
pub fn take(page: &mut Page, scroll: &mut Scroll, file: &[u8]) -> bool {
    let row = scroll.at() / PITCH;
    let offset = page.offset(row as usize);
    let Some(change) = page.take(file, COLUMN, |c| text::width([c].into_iter())) else { return false };
    let most = page.count() as i32 * PITCH - VIEW;
    match change {
        Change::New => {
            scroll.resize(most);
            scroll.jump(page.last_question() as i32 * PITCH);
        }
        Change::Moved(by) => scroll.shift((page.row_at(offset.saturating_add_signed(by)) as i32 - row) * PITCH, most),
    }
    true
}

pub fn chat(api: &Api, page: &Page, scroll: &Scroll, what: &Status) {
    clear(api);
    status(api, STATUS_Y, what);
    label(api, HINT_Y, "Tap to reply", GREY);
    rows(api, page, scroll);
}

/// Only what moves.
pub fn rows(api: &Api, page: &Page, scroll: &Scroll) {
    let mut y = 0;
    while y < VIEW {
        let (index, from) = ((scroll.at() + y) / PITCH, (scroll.at() + y) % PITCH);
        let count = (PITCH - from).min(VIEW - y);
        match page.row(index as usize) {
            Some((text, question)) if !text.is_empty() => {
                for i in 0..count {
                    text::slice(api, LEFT, TOP + y + i, COLUMN, (from + i) as usize, text, if question { GREY } else { WHITE });
                }
            }
            _ => api.rect(LEFT as i16, (TOP + y) as i16, COLUMN as u16, count as u16, 0),
        }
        y += count;
    }
    if scroll.most() > 0 {
        let (x, y, height) = BAR;
        let thumb = (height * VIEW / (scroll.most() + VIEW)).max(12);
        let at = (height - thumb) * scroll.at() / scroll.most();
        api.rect(x as i16, y as i16, 4, height as u16, DARK);
        api.rect(x as i16, (y + at) as i16, 4, thumb as u16, WHITE);
    }
    api.show();
}
