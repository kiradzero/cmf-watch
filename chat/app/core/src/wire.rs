//! Messages of at most 128 bytes next to the files of upload.rs in cmf-gallery. Numbers are little endian.
//!
//! phone: `C S state:u8 detail` how the session is, also as a sign of life, `C A id:u32` a message has arrived whole.
//! The conversation comes as files, see page.rs.
//! watch: `C H` tell me everything, `C O` more of what is before the text, `C N` more of what is after it, `C K` heard `C S`, `C Q` closing, `C M id:u32 offset:u16 size:u16 text` a piece of a
//! message, `C X id:u32` stop the turn. Pieces go again until `C A`; the phone takes an id once.

pub const MESSAGE: usize = 128;
pub const PIECE: usize = MESSAGE - 10;
/// The longest message in bytes: 200 Russian letters.
pub const LONGEST: usize = 400;
/// Pieces without an answer go again after this time, and the message is given up after the other.
pub const AGAIN_MS: u32 = 3_000;
pub const GIVE_UP_MS: u32 = 45_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No bridge or no session on the phone.
    Nothing,
    Ready,
    Working,
    /// A permission waits for an answer on the phone.
    Asking,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Incoming<'a> {
    State(State, &'a str),
    Arrived(u32),
}

pub fn parse(raw: &[u8]) -> Option<Incoming<'_>> {
    match raw {
        [b'C', b'S', state, detail @ ..] => {
            let state = [State::Nothing, State::Ready, State::Working, State::Asking].get(usize::from(*state))?;
            Some(Incoming::State(*state, core::str::from_utf8(detail).ok()?))
        }
        [b'C', b'A', a, b, c, d] => Some(Incoming::Arrived(u32::from_le_bytes([*a, *b, *c, *d]))),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Idle,
    Sending,
    /// Nobody confirmed it.
    Failed,
}

/// The message on its way to the phone.
pub struct Outgoing {
    id: u32,
    text: [u8; LONGEST],
    /// Zero for a stop.
    length: usize,
    at: usize,
    begun: u32,
    /// When the last piece went out.
    told: Option<u32>,
    pub step: Step,
}

impl Outgoing {
    pub const fn new() -> Self {
        Self { id: 0, text: [0; LONGEST], length: 0, at: 0, begun: 0, told: None, step: Step::Idle }
    }

    fn begin(&mut self, now: u32) {
        // Time since the watch started, but never the same twice.
        self.id = if now == self.id { now.wrapping_add(1) } else { now };
        (self.at, self.begun, self.told, self.step) = (0, now, None, Step::Sending);
    }

    /// Text past LONGEST is cut.
    pub fn say(&mut self, text: impl Iterator<Item = char>, now: u32) {
        self.length = 0;
        for c in text {
            let end = self.length + c.len_utf8();
            if end > LONGEST {
                break;
            }
            c.encode_utf8(&mut self.text[self.length..end]);
            self.length = end;
        }
        if self.length > 0 {
            self.begin(now);
        }
    }

    pub fn stop(&mut self, now: u32) {
        self.length = 0;
        self.begin(now);
    }

    /// Whether `id` is this message's.
    pub fn arrived(&mut self, id: u32) -> bool {
        let ours = self.step == Step::Sending && self.id == id;
        if ours {
            self.step = Step::Idle;
        }
        ours
    }

    /// How long until [`Self::next`] has something.
    pub fn wait(&self, now: u32) -> u32 {
        match (self.step, self.told) {
            (Step::Sending, Some(told)) => AGAIN_MS.saturating_sub(now.wrapping_sub(told)),
            (Step::Sending, None) => 0,
            _ => u32::MAX,
        }
    }

    /// The next piece, if one is due; [`Self::sent`] moves on from it.
    pub fn next(&mut self, now: u32, out: &mut [u8; MESSAGE]) -> Option<usize> {
        if self.wait(now) > 0 {
            return None;
        }
        if now.wrapping_sub(self.begun) >= GIVE_UP_MS {
            self.step = Step::Failed;
            return None;
        }
        self.told = None;
        out[..2].copy_from_slice(if self.length == 0 { b"CX" } else { b"CM" });
        out[2..6].copy_from_slice(&self.id.to_le_bytes());
        if self.length == 0 {
            return Some(6);
        }
        let piece = &self.text[self.at..self.length.min(self.at + PIECE)];
        out[6..8].copy_from_slice(&(self.at as u16).to_le_bytes());
        out[8..10].copy_from_slice(&(self.length as u16).to_le_bytes());
        out[10..10 + piece.len()].copy_from_slice(piece);
        Some(10 + piece.len())
    }

    pub fn sent(&mut self, now: u32) {
        self.at += PIECE;
        if self.at >= self.length {
            (self.at, self.told) = (0, Some(now));
        }
    }
}

impl Default for Outgoing {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(message: &mut Outgoing, now: u32) -> Vec<Vec<u8>> {
        let mut all = vec![];
        let mut out = [0; MESSAGE];
        while let Some(n) = message.next(now, &mut out) {
            all.push(out[..n].to_vec());
            message.sent(now);
        }
        all
    }

    fn joined(pieces: &[Vec<u8>]) -> String {
        String::from_utf8(pieces.iter().flat_map(|p| p[10..].to_vec()).collect()).unwrap()
    }

    #[test]
    fn reads_the_phone() {
        assert_eq!(parse(b"CS\x02Bash"), Some(Incoming::State(State::Working, "Bash")));
        assert_eq!(parse(b"CS\x01"), Some(Incoming::State(State::Ready, "")));
        assert_eq!(parse(b"CA\x01\x02\0\0"), Some(Incoming::Arrived(0x201)));
        for bad in [&b"CS"[..], b"CS\x04", b"CS\x01\xFF", b"CA\x01", b"TC\x01\0\0\0x", b""] {
            assert_eq!(parse(bad), None);
        }
    }

    #[test]
    fn a_message_goes_again_until_it_arrived() {
        let mut m = Outgoing::new();
        assert!(drain(&mut m, 5).is_empty());
        m.say("я".repeat(100).chars(), 5);
        let first = drain(&mut m, 5);
        assert_eq!(first.iter().map(Vec::len).collect::<Vec<_>>(), [MESSAGE, 10 + 200 - PIECE]);
        assert_eq!(first[1][..10], *b"CM\x05\0\0\0\x76\0\xC8\0");
        assert_eq!(joined(&first), "я".repeat(100));
        assert!(drain(&mut m, 5 + AGAIN_MS - 1).is_empty());
        assert_eq!(drain(&mut m, 5 + AGAIN_MS), first);
        assert!(!m.arrived(6) && m.arrived(5) && !m.arrived(5));
        assert!(drain(&mut m, 90_000).is_empty());
        assert_eq!(m.step, Step::Idle);
    }

    #[test]
    fn gives_up_and_takes_the_next() {
        let mut m = Outgoing::new();
        m.stop(7);
        assert_eq!(drain(&mut m, 7), [b"CX\x07\0\0\0"]);
        assert!(drain(&mut m, 7 + GIVE_UP_MS).is_empty());
        assert_eq!(m.step, Step::Failed);
        m.say("да".chars(), 7);
        assert_eq!(drain(&mut m, 7)[0][..6], *b"CM\x08\0\0\0");
    }

    #[test]
    fn cuts_between_letters() {
        let mut m = Outgoing::new();
        m.say("a".chars().chain("я".repeat(300).chars()), 1);
        assert_eq!(joined(&drain(&mut m, 1)).chars().count(), 200);
        m.say("".chars(), 2);
        assert_eq!(m.id, 1);
    }
}
