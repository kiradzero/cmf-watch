#![cfg_attr(target_os = "none", no_std)]
#![no_main]

mod run;
mod screen;

use core::fmt::{self, Write};
use core::ptr::addr_of_mut;

use cmf_terminal::command::{self, Command, Error, MENU};
use cmf_terminal::log::{Ink, Log};
use cmf_terminal::page::Page;
use cmf_terminal::wire::{self, Answer, MESSAGE, Status};
use cmf_wp2_app::{Api, BUTTON, CROWN, MESSAGE as MAIL, PAUSE, RESUME, TOUCH_DOWN, TOUCH_UP};
use run::{BUZZ_MS, Failure};

cmf_wp2_app::entry!(main);
cmf_wp2_app::app_features!(0, cmf_wp2_app::MODEL_WP3);

const RETRY_MS: u32 = 30;
const ASK_MS: u32 = 25_000;
// A tap meant for what was on the screen before the question is no answer to it.
const UNREAD_MS: u32 = 700;
const TAP: i32 = 24;
const OUTBOX_FULL: i32 = -11;

// Too big for the app's stack.
static mut LOG: Log = Log::new();
static mut ANSWER: Answer = Answer::new();

enum Mode {
    Fetch(Page),
    Log,
    Menu(usize),
    Ask { line: [u8; MESSAGE], length: usize, since: u32 },
}

struct Terminal {
    api: &'static Api,
    log: &'static mut Log,
    answer: &'static mut Answer,
    mode: Mode,
    buzz_since: Option<u32>,
}

/// The log, and the answer if a computer asked.
struct Out<'a> {
    log: &'a mut Log,
    answer: Option<&'a mut Answer>,
}

impl Write for Out<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.log.write_str(text)?;
        self.answer.as_mut().map_or(Ok(()), |a| a.write_str(text))
    }
}

impl Terminal {
    fn echo(&mut self, line: &str) {
        self.log.start(Ink::Command);
        let _ = writeln!(self.log, "> {line}");
    }

    fn execute(&mut self, parsed: Result<Command, Error>, remote: bool) {
        if parsed == Ok(Command::Clear) {
            self.log.clear();
        }
        self.log.start(if parsed.is_ok() { Ink::Text } else { Ink::Error });
        let mut out = Out { log: self.log, answer: remote.then_some(&mut *self.answer) };
        let status = match parsed {
            Err(Error::Unknown) => {
                let _ = writeln!(out, "unknown, try help");
                Status::Unknown
            }
            Err(Error::Usage(text)) => {
                let _ = writeln!(out, "{text}");
                Status::Usage
            }
            Ok(command) => match run::run(self.api, command, &mut out) {
                Ok(()) => Status::Done,
                Err(failure) => {
                    out.log.start(Ink::Error);
                    if let Failure::Watch(what, code) = failure {
                        let _ = writeln!(out, "{what}: error {code}");
                    }
                    Status::Failed
                }
            },
        };
        if parsed == Ok(Command::Buzz) && status == Status::Done {
            self.buzz_since = Some(self.api.now());
        }
        if parsed == Ok(Command::Fetch) {
            self.mode = Mode::Fetch(run::fetch(self.api));
        }
        if remote {
            self.answer.finish(status);
        }
    }

    fn mail(&mut self) {
        let mut raw = [0; MESSAGE];
        while let Some(message) = self.api.recv(&mut raw) {
            let Some((id, line)) = wire::parse(message) else { continue };
            if self.answer.repeat(id) {
                continue;
            }
            if matches!(self.mode, Mode::Ask { .. }) {
                let mut out = [0; MESSAGE];
                let n = wire::end(&mut out, id, 0, Status::Busy);
                self.api.send(&out[..n]); // lost if the outbox is full; the computer asks again
                continue;
            }
            self.answer.begin(id);
            self.echo(line);
            let parsed = command::parse(line);
            if parsed.is_ok_and(|c| c.changes()) {
                let mut kept = [0; MESSAGE];
                kept[..line.len()].copy_from_slice(line.as_bytes());
                self.mode = Mode::Ask { line: kept, length: line.len(), since: self.api.now() };
                self.answer.ask();
                self.api.keep_screen_on(true);
            } else {
                self.mode = Mode::Log;
                self.execute(parsed, true);
            }
        }
    }

    fn decide(&mut self, yes: bool) {
        let Mode::Ask { line, length, .. } = core::mem::replace(&mut self.mode, Mode::Log) else { return };
        self.api.keep_screen_on(false);
        if yes {
            self.execute(command::parse(core::str::from_utf8(&line[..length]).unwrap_or("")), true);
        } else {
            self.log.start(Ink::Error);
            let _ = writeln!(self.log, "refused");
            self.answer.finish(Status::Refused);
        }
    }

    fn tap(&mut self, x: i32, y: i32) {
        match self.mode {
            Mode::Fetch(_) | Mode::Log => self.mode = Mode::Menu(0),
            Mode::Menu(selected) => {
                let Some((name, _)) = screen::menu_row(selected, y).and_then(|i| MENU.get(i)) else { return };
                self.mode = Mode::Log;
                self.echo(name);
                self.execute(command::parse(name), false);
            }
            Mode::Ask { since, .. } if self.api.now().wrapping_sub(since) < UNREAD_MS => {}
            Mode::Ask { .. } => {
                if let Some(yes) = screen::ask_button(x, y) {
                    self.decide(yes);
                }
            }
        }
    }

    fn turn(&mut self, delta: i32) -> bool {
        match &mut self.mode {
            Mode::Fetch(_) => {
                self.mode = Mode::Log;
                true
            }
            Mode::Log => self.log.scroll(2 * delta),
            Mode::Menu(selected) => {
                let to = (*selected as i32 + delta).clamp(0, MENU.len() as i32 - 1) as usize;
                core::mem::replace(selected, to) != to
            }
            Mode::Ask { .. } => false,
        }
    }

    /// Whether a message still waits for room.
    fn post(&mut self) -> bool {
        let mut out = [0; MESSAGE];
        while let Some(n) = self.answer.next(&mut out) {
            match self.api.send(&out[..n]) {
                0 => self.answer.sent(),
                OUTBOX_FULL => return true,
                _ => self.answer.give_up(),
            }
        }
        false
    }

    fn stop_buzz(&mut self) {
        if self.buzz_since.take().is_some() {
            self.api.vibrate(0, 0);
        }
    }

    fn draw(&self) {
        match &self.mode {
            Mode::Fetch(page) => screen::fetch(self.api, page),
            Mode::Log => screen::log(self.api, self.log),
            Mode::Menu(selected) => screen::menu(self.api, *selected),
            Mode::Ask { line, length, .. } => {
                screen::ask(self.api, core::str::from_utf8(&line[..*length]).unwrap_or(""));
            }
        }
        self.api.show();
    }
}

fn main(api: &'static Api) -> i32 {
    api.own_back(true);
    // Without this TOUCH_UP does not say where the finger lifted.
    api.touch_moves(true);
    let (log, answer) = unsafe { (&mut *addr_of_mut!(LOG), &mut *addr_of_mut!(ANSWER)) };
    let mut t = Terminal { api, log, answer, mode: Mode::Fetch(run::fetch(api)), buzz_since: None };
    let mut finger = None;
    let mut paused = false;
    let mut dirty = true;
    loop {
        if dirty && !paused {
            t.draw();
            dirty = false;
        }
        let left = |since: u32, span: u32| span.saturating_sub(api.now().wrapping_sub(since));
        let mut wait = if t.post() { RETRY_MS } else { u32::MAX };
        if let Some(since) = t.buzz_since {
            wait = wait.min(left(since, BUZZ_MS));
        }
        if let Mode::Ask { since, .. } = t.mode {
            wait = wait.min(left(since, ASK_MS));
        }
        let event = api.event(wait);
        if t.buzz_since.is_some_and(|since| left(since, BUZZ_MS) == 0) {
            t.stop_buzz();
        }
        if matches!(t.mode, Mode::Ask { since, .. } if left(since, ASK_MS) == 0) {
            t.decide(false);
            dirty = true;
        }
        let Some(e) = event else { continue };
        match e.kind {
            BUTTON => match t.mode {
                Mode::Fetch(_) | Mode::Log => {
                    t.stop_buzz();
                    return 0;
                }
                Mode::Menu(_) => (t.mode, dirty) = (Mode::Log, true),
                Mode::Ask { .. } => {
                    t.decide(false);
                    dirty = true;
                }
            },
            PAUSE => {
                t.stop_buzz();
                (paused, finger) = (true, None);
            }
            RESUME => (paused, dirty) = (false, true),
            MAIL => {
                t.mail();
                dirty = true;
            }
            CROWN => dirty |= t.turn(e.delta.into()),
            TOUCH_DOWN => finger = Some((i32::from(e.x), i32::from(e.y))),
            TOUCH_UP => {
                let (x, y) = (i32::from(e.x), i32::from(e.y));
                if finger.take().is_some_and(|(fx, fy)| (x - fx).abs() < TAP && (y - fy).abs() < TAP) {
                    t.tap(x, y);
                    dirty = true;
                }
            }
            _ => {}
        }
    }
}
