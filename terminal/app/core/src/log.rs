//! The text on the screen: the last LINES lines, wrapped to COLUMNS, scrolled with the crown.

pub const COLUMNS: usize = 24;
pub const ROWS: usize = 12;
pub const LINES: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Command,
    Text,
    Error,
}

#[derive(Clone, Copy)]
struct Line {
    text: [u8; COLUMNS],
    length: u8,
    ink: Ink,
}

pub struct Log {
    lines: [Line; LINES],
    /// Where the next line goes, and how many are kept.
    next: usize,
    count: usize,
    /// Lines between the bottom of the screen and the newest one.
    back: usize,
    ink: Ink,
    open: bool,
}

impl Log {
    pub const fn new() -> Self {
        let line = Line { text: [0; COLUMNS], length: 0, ink: Ink::Text };
        Self { lines: [line; LINES], next: 0, count: 0, back: 0, ink: Ink::Text, open: false }
    }

    pub fn clear(&mut self) {
        (self.next, self.count, self.back, self.open) = (0, 0, 0, false);
    }

    /// Text from here on starts a new line in this ink, and the screen returns to the newest line.
    pub fn start(&mut self, ink: Ink) {
        (self.ink, self.open, self.back) = (ink, false, 0);
    }

    fn line(&mut self) -> &mut Line {
        if !self.open {
            self.lines[self.next] = Line { text: [0; COLUMNS], length: 0, ink: self.ink };
            self.next = (self.next + 1) % LINES;
            self.count = (self.count + 1).min(LINES);
            self.open = true;
        }
        &mut self.lines[(self.next + LINES - 1) % LINES]
    }

    fn put(&mut self, byte: u8) {
        if usize::from(self.line().length) == COLUMNS {
            self.open = false;
        }
        let line = self.line();
        line.text[usize::from(line.length)] = byte;
        line.length += 1;
    }

    /// Positive is towards newer lines, as the crown turns forward.
    pub fn scroll(&mut self, lines: i32) -> bool {
        let most = self.count.saturating_sub(ROWS) as i32;
        let back = (self.back as i32 - lines).clamp(0, most) as usize;
        core::mem::replace(&mut self.back, back) != back
    }

    /// What the screen shows, top to bottom.
    pub fn rows(&self) -> impl Iterator<Item = (&str, Ink)> {
        let shown = self.count.min(ROWS);
        let first = self.next + 2 * LINES - self.back - shown;
        (0..shown).map(move |i| {
            let line = &self.lines[(first + i) % LINES];
            (core::str::from_utf8(&line.text[..usize::from(line.length)]).unwrap_or(""), line.ink)
        })
    }
}

impl Default for Log {
    fn default() -> Self {
        Self::new()
    }
}

/// One cell per character; the ones beyond ASCII become `?`.
impl core::fmt::Write for Log {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for c in text.chars() {
            match c {
                '\n' => {
                    self.line();
                    self.open = false;
                }
                ' '..='~' => self.put(c as u8),
                _ => self.put(b'?'),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::fmt::Write;

    fn shown(log: &Log) -> Vec<&str> {
        log.rows().map(|(text, _)| text).collect()
    }

    #[test]
    fn wraps_and_keeps_empty_lines() {
        let mut log = Log::new();
        assert!(shown(&log).is_empty());
        log.write_str(&"a".repeat(COLUMNS)).unwrap();
        log.write_str("\n\nb\u{e9}\n").unwrap();
        assert_eq!(shown(&log), [&"a".repeat(COLUMNS)[..], "", "b?"]);
        log.write_str(&"c".repeat(COLUMNS + 1)).unwrap();
        assert_eq!(shown(&log)[4], "c");
    }

    #[test]
    fn keeps_the_newest_lines_and_scrolls_within_them() {
        let mut log = Log::new();
        for i in 0..LINES + 10 {
            writeln!(log, "{i}").unwrap();
        }
        assert_eq!(shown(&log).last(), Some(&"105"));
        assert!(!log.scroll(1));
        assert!(log.scroll(-1000));
        assert_eq!(shown(&log)[0], "10");
        assert!(!log.scroll(-1));
        log.start(Ink::Error);
        log.write_str("new").unwrap();
        assert_eq!(log.rows().last(), Some(("new", Ink::Error)));
    }

    #[test]
    fn a_short_log_does_not_scroll() {
        let mut log = Log::new();
        log.write_str("x\n").unwrap();
        assert!(!log.scroll(-1) && !log.scroll(1));
        log.clear();
        assert!(shown(&log).is_empty());
    }
}
