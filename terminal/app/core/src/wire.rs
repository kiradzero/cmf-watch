//! Commands from a computer, as app messages of at most 128 bytes. Numbers are little endian.
//!
//! computer: `T C id:u32 line` runs a line. The same id again does not run it twice, it gets the answer again.
//! watch: `T O id:u32 offset:u16 text` a piece of the answer, `T W id:u32` waiting for a yes on the watch,
//! `T E id:u32 length:u16 status:u8` the end.

pub const MESSAGE: usize = 128;
pub const PIECE: usize = MESSAGE - 8;
pub const ANSWER: usize = 1536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    Done = 0,
    Unknown = 1,
    Usage = 2,
    Failed = 3,
    Refused = 4,
    Busy = 5,
}

pub fn parse(raw: &[u8]) -> Option<(u32, &str)> {
    let rest = raw.strip_prefix(b"TC")?;
    let (id, line) = rest.split_first_chunk::<4>()?;
    let line = core::str::from_utf8(line).ok()?;
    (!line.chars().any(char::is_control)).then_some((u32::from_le_bytes(*id), line))
}

fn head(out: &mut [u8; MESSAGE], kind: u8, id: u32) {
    out[..2].copy_from_slice(&[b'T', kind]);
    out[2..6].copy_from_slice(&id.to_le_bytes());
}

pub fn end(out: &mut [u8; MESSAGE], id: u32, length: usize, status: Status) -> usize {
    head(out, b'E', id);
    out[6..8].copy_from_slice(&(length as u16).to_le_bytes());
    out[8] = status as u8;
    9
}

enum Stage {
    Idle,
    Waiting { told: bool },
    Sending { at: usize },
    Sent,
}

/// The answer to the last command from the computer. It goes out piece by piece, as the outbox takes only a few.
pub struct Answer {
    id: u32,
    text: [u8; ANSWER],
    length: usize,
    status: Status,
    stage: Stage,
}

impl Answer {
    pub const fn new() -> Self {
        Self { id: 0, text: [0; ANSWER], length: 0, status: Status::Done, stage: Stage::Idle }
    }

    /// Whether `id` is this answer's; it is then told again.
    pub fn repeat(&mut self, id: u32) -> bool {
        if matches!(self.stage, Stage::Idle) || self.id != id {
            return false;
        }
        self.stage = match self.stage {
            Stage::Waiting { .. } => Stage::Waiting { told: false },
            _ => Stage::Sending { at: 0 },
        };
        true
    }

    pub fn begin(&mut self, id: u32) {
        (self.id, self.length, self.stage) = (id, 0, Stage::Waiting { told: true });
    }

    /// The command waits for a yes; the computer is told.
    pub fn ask(&mut self) {
        self.stage = Stage::Waiting { told: false };
    }

    pub fn finish(&mut self, status: Status) {
        (self.status, self.stage) = (status, Stage::Sending { at: 0 });
    }

    /// The next message, if one is due; `sent` moves on from it.
    pub fn next(&self, out: &mut [u8; MESSAGE]) -> Option<usize> {
        match self.stage {
            Stage::Waiting { told: false } => {
                head(out, b'W', self.id);
                Some(6)
            }
            Stage::Sending { at } if at < self.length => {
                let piece = &self.text[at..self.length.min(at + PIECE)];
                head(out, b'O', self.id);
                out[6..8].copy_from_slice(&(at as u16).to_le_bytes());
                out[8..8 + piece.len()].copy_from_slice(piece);
                Some(8 + piece.len())
            }
            Stage::Sending { .. } => Some(end(out, self.id, self.length, self.status)),
            _ => None,
        }
    }

    pub fn sent(&mut self) {
        self.stage = match self.stage {
            Stage::Waiting { .. } => Stage::Waiting { told: true },
            Stage::Sending { at } if at < self.length => Stage::Sending { at: at + PIECE },
            _ => Stage::Sent,
        };
    }

    /// Nobody listens: stop until the computer asks again.
    pub fn give_up(&mut self) {
        self.stage = match self.stage {
            Stage::Waiting { .. } => Stage::Waiting { told: true },
            _ => Stage::Sent,
        };
    }
}

impl Default for Answer {
    fn default() -> Self {
        Self::new()
    }
}

/// Text past ANSWER is cut.
impl core::fmt::Write for Answer {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let bytes = text.as_bytes();
        let n = bytes.len().min(ANSWER - self.length);
        self.text[self.length..self.length + n].copy_from_slice(&bytes[..n]);
        self.length += n;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::fmt::Write;

    fn drain(answer: &mut Answer) -> Vec<Vec<u8>> {
        let mut all = vec![];
        let mut out = [0; MESSAGE];
        while let Some(n) = answer.next(&mut out) {
            all.push(out[..n].to_vec());
            answer.sent();
        }
        all
    }

    #[test]
    fn reads_only_whole_commands() {
        assert_eq!(parse(b"TC\x01\0\0\x80help"), Some((0x8000_0001, "help")));
        assert_eq!(parse(b"TC\x01\0\0\0"), Some((1, "")));
        for bad in [&b"TC\x01\0\0"[..], b"PB\x01\0\0\0x", b"TC\x01\0\0\0\xFF", b"TC\x01\0\0\0a\nb", b""] {
            assert_eq!(parse(bad), None);
        }
    }

    #[test]
    fn a_long_answer_goes_in_pieces_and_again_on_a_repeat() {
        let mut answer = Answer::new();
        assert!(!answer.repeat(0));
        answer.begin(7);
        assert!(drain(&mut answer).is_empty());
        answer.write_str(&"x".repeat(PIECE + 1)).unwrap();
        answer.finish(Status::Done);
        let first = drain(&mut answer);
        assert_eq!(first.iter().map(Vec::len).collect::<Vec<_>>(), [MESSAGE, 9, 9]);
        assert_eq!(first[1], b"TO\x07\0\0\0\x78\0x");
        assert_eq!(first[2], b"TE\x07\0\0\0\x79\0\0");
        assert!(!answer.repeat(8) && answer.repeat(7));
        assert_eq!(drain(&mut answer), first);
    }

    #[test]
    fn a_question_is_told_once_per_ask() {
        let mut answer = Answer::new();
        answer.begin(1);
        answer.ask();
        assert_eq!(drain(&mut answer), [b"TW\x01\0\0\0"]);
        assert!(answer.repeat(1));
        assert_eq!(drain(&mut answer).len(), 1);
        answer.finish(Status::Refused);
        assert_eq!(drain(&mut answer), [b"TE\x01\0\0\0\0\0\x04"]);
    }

    #[test]
    fn cuts_what_does_not_fit() {
        let mut answer = Answer::new();
        answer.begin(1);
        answer.write_str(&"y".repeat(ANSWER + 5)).unwrap();
        answer.finish(Status::Done);
        assert_eq!(drain(&mut answer).len(), ANSWER.div_ceil(PIECE) + 1);
    }
}
