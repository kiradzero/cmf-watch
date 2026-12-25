#![cfg_attr(target_os = "none", no_std)]
#![no_main]

mod inter;
mod keyboard;
mod lettera;
mod ndot;
mod screen;
mod store;
mod text;

use core::fmt::Write;
use core::ptr::addr_of_mut;

use cmf_chat::page::Page;
use cmf_chat::scroll::Scroll;
use cmf_chat::wire::{self, Incoming, LONGEST, MESSAGE, Outgoing, State, Step};
use cmf_chat::keys::{self, Language, Press};
use cmf_chat::learned::{self, Learned};
use cmf_chat::line::Line;
use cmf_wp2_app::{Api, BUTTON, CROWN, MESSAGE as MAIL, PAUSE, RESUME, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use keyboard::{GREY, RED};
use screen::Status;
use store::{Other, Progress, Store};

cmf_wp2_app::entry!(main);
cmf_wp2_app::app_icon!();
cmf_wp2_app::app_features!(0, cmf_wp2_app::MODEL_WP3);

const LETTERS: usize = LONGEST / 2;
/// A key held this long means something else, see [`Line::press`].
const HOLD_MS: u32 = 450;
const TAP: i32 = 24;
const RETRY_MS: u32 = 30;
const FRAME_MS: u32 = 16;
/// More text is asked for when less than this is left to scroll.
const AHEAD: i32 = 3 * screen::VIEW;
const LOAD_MS: u32 = 6_000;
/// The phone gives a sign of life more often than this.
const SILENT_MS: u32 = 25_000;
const HELLO_MS: u32 = 2_000;
const BUZZ_MS: u32 = 120;
const MAGIC: &[u8; 4] = b"CHL1";

/// Ready answers; the last one stops the turn.
const READY: [[&str; 5]; 2] = [["да", "продолжай", "короче", "объясни", "стоп"], ["yes", "continue", "shorter", "explain", "stop"]];

// Too big for the app's stack.
static mut PAGE_SHOWN: Page = Page::new();
static mut LINE: Line<LETTERS> = Line::new(Language::Russian, true);
static mut LEARNED: Learned = Learned::new();
static mut OUTGOING: Outgoing = Outgoing::new();
static mut BLOB: [u8; 4 + learned::SIZE] = [0; 4 + learned::SIZE];

/// What the phone said last.
struct Phone {
    state: State,
    detail: Detail,
    /// When it was last heard.
    heard: Option<u32>,
    asked: Option<u32>,
}

struct Detail {
    bytes: [u8; 14],
    length: usize,
}

impl Write for Detail {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for b in text.bytes().filter(|b| b.is_ascii_alphanumeric() || *b == b' ') {
            if self.length < self.bytes.len() {
                self.bytes[self.length] = b;
                self.length += 1;
            }
        }
        Ok(())
    }
}

struct Chat {
    api: &'static Api,
    page: &'static mut Page,
    scroll: Scroll,
    /// Where the text was last moved: up, down or not at all.
    heading: i32,
    /// When more text was asked for that has not come yet.
    loading: Option<u32>,
    line: &'static mut Line<LETTERS>,
    learned: &'static mut Learned,
    outgoing: &'static mut Outgoing,
    phone: Phone,
    typing: bool,
    /// The ready answer in place of an empty line.
    ready: Option<usize>,
    buzz: Option<u32>,
}

impl Chat {
    fn linked(&self) -> bool {
        self.phone.heard.is_some_and(|at| self.api.now().wrapping_sub(at) < SILENT_MS)
    }

    fn status(&self) -> Status<'_> {
        if self.outgoing.step == Step::Failed {
            return Status::bad("Not sent");
        }
        if !self.linked() {
            return Status::bad("No phone");
        }
        if self.outgoing.step == Step::Sending {
            return Status::quiet("Sending");
        }
        let detail = &self.phone.detail;
        match self.phone.state {
            State::Nothing => Status::bad("No session"),
            State::Ready => Status::quiet("Ready"),
            State::Working if detail.length > 0 => Status::good(core::str::from_utf8(&detail.bytes[..detail.length]).unwrap_or("Working")),
            State::Working => Status::good("Working"),
            State::Asking => Status::bad("See the phone"),
        }
    }

    fn typed(&self) {
        match self.ready {
            Some(i) => keyboard::offer(self.api, READY[self.line.language.index()][i], RED),
            None if self.line.text().is_empty() && !self.line.spelling() => keyboard::offer(self.api, "turn: ready answers", GREY),
            None => keyboard::typed(self.api, self.line),
        }
    }

    fn draw(&self) {
        // Only where a right swipe cannot be a sliding finger.
        self.api.swipe_back(!self.typing);
        self.api.keep_screen_on(self.typing);
        if self.typing {
            keyboard::keyboard(self.api, self.line);
            self.typed();
        } else if self.page.is_empty() {
            let hint = if self.linked() { "Tap to write" } else { "Watch chat is off" };
            screen::home(self.api, &self.status(), hint);
        } else {
            screen::chat(self.api, self.page, &self.scroll, &self.status());
        }
    }

    fn save(&self) {
        let blob = unsafe { &mut *addr_of_mut!(BLOB) };
        let words = self.learned.as_slice();
        blob[..4].copy_from_slice(MAGIC);
        blob[4..4 + words.len()].copy_from_slice(words);
        self.api.save(&blob[..4 + words.len()]);
    }

    fn take(&mut self, other: Other) -> bool {
        let now = self.api.now();
        match other {
            Other::File(file) => {
                self.phone.heard = Some(now);
                self.loading = None;
                screen::take(self.page, &mut self.scroll, file)
            }
            Other::Message(raw) => {
                match wire::parse(raw) {
                    Some(Incoming::State(state, detail)) => {
                        let was = core::mem::replace(&mut self.phone.state, state);
                        if was == State::Working && state != State::Working && self.api.vibrate(500, 31) == 0 {
                            self.buzz = Some(now);
                        }
                        self.phone.detail.length = 0;
                        let _ = self.phone.detail.write_str(detail);
                        self.api.send(b"CK");
                    }
                    Some(Incoming::Arrived(id)) => {
                        if self.outgoing.arrived(id) {
                            *self.line = Line::new(self.line.language, true);
                        }
                    }
                    None => return false,
                }
                self.phone.heard = Some(now);
                true
            }
        }
    }

    /// Sends what is due and says when to look again.
    fn post(&mut self) -> u32 {
        let now = self.api.now();
        let mut raw = [0; MESSAGE];
        while let Some(n) = self.outgoing.next(now, &mut raw) {
            match self.api.send(&raw[..n]) {
                0 => self.outgoing.sent(now),
                // The outbox is full, or there is no phone yet; the latter counts as sent, to be tried again later.
                -11 => return RETRY_MS,
                _ => self.outgoing.sent(now),
            }
        }
        if self.linked() {
            if self.loading.is_none_or(|at| now.wrapping_sub(at) >= LOAD_MS) {
                let ask: Option<&[u8]> = if self.heading < 0 && self.page.before && self.scroll.at() < AHEAD {
                    Some(b"CO")
                } else if self.heading > 0 && self.page.after && self.scroll.most() - self.scroll.at() < AHEAD {
                    Some(b"CN")
                } else {
                    None
                };
                if let Some(ask) = ask && self.api.send(ask) == 0 {
                    self.loading = Some(now);
                }
            }
            let heard = self.phone.heard.unwrap_or(now);
            return self.outgoing.wait(now).min(SILENT_MS - now.wrapping_sub(heard));
        }
        if self.phone.asked.is_none_or(|at| now.wrapping_sub(at) >= HELLO_MS) {
            self.api.send(b"CH");
            self.phone.asked = Some(now);
        }
        self.outgoing.wait(now).min(HELLO_MS)
    }

    /// OK: the ready answer or the line goes to the phone.
    fn send(&mut self) {
        if self.outgoing.step == Step::Sending {
            return;
        }
        let now = self.api.now();
        match self.ready.take() {
            Some(i) if i == READY[0].len() - 1 => self.outgoing.stop(now),
            Some(i) => self.outgoing.say(READY[self.line.language.index()][i].chars(), now),
            None => {
                self.outgoing.say(self.line.text().iter().copied(), now);
                self.save();
            }
        }
        self.typing = false;
    }

    /// Whether the whole screen changed.
    fn key(&mut self, press: Press, held: bool, store: &Store) -> bool {
        let digits = self.line.digits();
        match press {
            Press::Done => {
                if self.ready.is_none() {
                    self.line.press(press, false, self.api.now(), &store.dictionaries(), self.learned);
                    if self.line.text().iter().all(|c| *c == ' ') {
                        return false;
                    }
                }
                self.send();
                return true;
            }
            Press::Hide if !digits => {
                (self.typing, self.ready) = (false, None);
                return true;
            }
            Press::Back if self.ready.take().is_some() => return false,
            _ => self.ready = None,
        }
        let language = self.line.language;
        self.line.press(press, held, self.api.now(), &store.dictionaries(), self.learned);
        self.line.language != language || self.line.digits() != digits
    }

    fn turn(&mut self, by: i32) {
        if !self.typing {
            self.heading = by.signum();
            self.scroll.glide(by * screen::DETENT);
            return;
        }
        if self.line.text().is_empty() {
            let count = READY[0].len() as i32;
            self.ready = Some(self.ready.map_or(if by > 0 { 0 } else { count - 1 }, |i| (i as i32 + by).rem_euclid(count)) as usize);
        } else {
            self.line.turn(by);
        }
        self.typed();
    }

    fn calm(&mut self) {
        if self.buzz.take().is_some() {
            self.api.vibrate(0, 0);
        }
    }
}

fn main(api: &'static Api) -> i32 {
    api.own_back(true);
    // The letter is the one under the finger when it lifts, so it can slide to the right key.
    api.touch_moves(true);
    let (page, line, learned, outgoing, blob) = unsafe {
        (&mut *addr_of_mut!(PAGE_SHOWN), &mut *addr_of_mut!(LINE), &mut *addr_of_mut!(LEARNED), &mut *addr_of_mut!(OUTGOING), &mut *addr_of_mut!(BLOB))
    };
    let length = usize::try_from(api.load(blob)).unwrap_or(0);
    if let Some(words) = blob[..length].strip_prefix(MAGIC) {
        learned.restore(words);
    }
    screen::home(api, &Status::quiet("Loading"), "");
    let mut store = Store::open(api);
    let phone = Phone { state: State::Nothing, detail: Detail { bytes: [0; 14], length: 0 }, heard: None, asked: None };
    let mut chat = Chat { api, page, scroll: Scroll::default(), heading: 0, loading: None, line, learned, outgoing, phone, typing: false, ready: None, buzz: None };
    // Where the finger is, where it came down and when.
    let mut finger: Option<((i32, i32), (i32, i32), u32)> = None;
    // The finger moves the text, so it is no tap.
    let mut dragging = false;
    let mut frame = api.now();
    let mut dirty = true;
    let mut paused = false;
    let mut shown = (Step::Idle, false);
    loop {
        let mut wait = chat.post();
        let now = (chat.outgoing.step, chat.linked());
        dirty |= core::mem::replace(&mut shown, now) != now && !chat.typing;
        if dirty && !paused {
            chat.draw();
            dirty = false;
        }
        if let Some(since) = chat.buzz {
            wait = wait.min(BUZZ_MS.saturating_sub(api.now().wrapping_sub(since)));
        }
        let reading = !chat.typing && !paused;
        if reading && chat.scroll.moving() {
            wait = wait.min(FRAME_MS.saturating_sub(api.now().wrapping_sub(frame)));
        }
        let event = api.event(wait);
        let since = api.now().wrapping_sub(frame);
        if !reading || !chat.scroll.moving() {
            // The first step of a glide is an ordinary one.
            frame = api.now().wrapping_sub(FRAME_MS);
        } else if since >= FRAME_MS {
            frame = api.now();
            chat.scroll.step(since);
            screen::rows(api, chat.page, &chat.scroll);
        }
        if chat.buzz.is_some_and(|since| api.now().wrapping_sub(since) >= BUZZ_MS) {
            chat.calm();
        }
        let Some(e) = event else { continue };
        let at = (i32::from(e.x), i32::from(e.y));
        match e.kind {
            BUTTON => {
                finger = None;
                if !chat.typing {
                    chat.calm();
                    api.send(b"CQ");
                    return 0;
                }
                (chat.typing, chat.ready, dirty) = (false, None, true);
            }
            PAUSE => {
                chat.calm();
                (paused, finger) = (true, None);
            }
            RESUME => (paused, dirty) = (false, true),
            MAIL => {
                let progress = store.receive(api, |other| chat.take(other));
                if let Progress::Percent(percent) = progress && !chat.typing {
                    let mut digits = *b"Words 000";
                    for (i, d) in [percent / 100, percent / 10 % 10, percent % 10].into_iter().enumerate() {
                        digits[6 + i] = b'0' + d as u8;
                    }
                    screen::home(api, &Status::good(core::str::from_utf8(&digits).unwrap_or("Words")), "");
                } else {
                    dirty |= !chat.typing;
                }
            }
            CROWN => chat.turn(e.delta.into()),
            TOUCH_DOWN => {
                finger = Some((at, at, api.now()));
                // A touch that stops the text is no tap either.
                dragging = !chat.typing && chat.scroll.moving();
                chat.scroll.touch(api.now());
            }
            TOUCH_MOVE => {
                if let Some((last, first, _)) = &mut finger {
                    if !chat.typing && (dragging || (at.1 - first.1).abs() >= TAP) {
                        // From here on, without the jump over what it took to tell a drag from a tap.
                        if core::mem::replace(&mut dragging, true) {
                            if last.1 != at.1 {
                                chat.heading = (last.1 - at.1).signum();
                            }
                            chat.scroll.drag(last.1 - at.1, api.now());
                            screen::rows(api, chat.page, &chat.scroll);
                        } else {
                            chat.scroll.touch(api.now());
                        }
                    }
                    *last = at;
                }
            }
            TOUCH_UP => {
                let Some((last, first, down)) = finger.take() else { continue };
                if core::mem::take(&mut dragging) {
                    chat.scroll.release(api.now());
                } else if !chat.typing {
                    if (last.0 - first.0).abs() < TAP && (last.1 - first.1).abs() < TAP {
                        (chat.typing, dirty) = (true, true);
                    }
                } else if let Some(press) = keys::press(last.0, last.1) {
                    if chat.key(press, api.now().wrapping_sub(down) >= HOLD_MS, &store) {
                        dirty = true;
                    } else {
                        chat.typed();
                    }
                }
            }
            _ => {}
        }
    }
}
