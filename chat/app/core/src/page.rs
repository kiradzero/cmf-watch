//! What was asked and answered, broken into rows. Lines that begin with [`QUESTION`] are questions.
//!
//! The watch holds a part of the conversation, and only the phone knows which (WatchWindow.kt in custom-claude). It changes the
//! part by files: `C H T 2 kind:u8 more:u8 number:u16 drop:u32 text`. Kind `R` replaces everything, `A` adds the text at the end
//! and `P` in front, each after `drop` bytes went from the other side. `more` has bit 0 if the conversation goes on before
//! the part and bit 1 if after it. A number is one more than the last one, except with `R`.

const MAGIC: &[u8; 4] = b"CHT2";
const HEAD: usize = 12;
/// A little more than the phone ever puts here.
pub const LONGEST: usize = 17 * 1024;
/// The phone counts lines too, so that these are enough.
const ROWS: usize = 1200;
/// Has no width and no picture.
pub const QUESTION: char = '\u{1}';

pub struct Page {
    text: [u8; LONGEST],
    length: usize,
    /// Where the rows begin and end, and whether they are of a question.
    rows: [(u16, u16, bool); ROWS],
    count: usize,
    /// The row where the last question begins.
    last: usize,
    number: u16,
    pub before: bool,
    pub after: bool,
}

/// What a file did to the text.
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    /// There is something new to read, at the last question.
    New,
    /// What was there has moved by so many bytes.
    Moved(isize),
}

impl Page {
    pub const fn new() -> Self {
        Self { text: [0; LONGEST], length: 0, rows: [(0, 0, false); ROWS], count: 0, last: 0, number: 0, before: false, after: false }
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// None if the file is no change to this text.
    pub fn take(&mut self, file: &[u8], wide: usize, width: impl Fn(char) -> usize) -> Option<Change> {
        let (head, text) = file.strip_prefix(MAGIC)?.split_at_checked(HEAD - MAGIC.len())?;
        core::str::from_utf8(text).ok()?;
        let (kind, more, number) = (head[0], head[1], u16::from_le_bytes([head[2], head[3]]));
        let drop = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let kept = if kind == b'R' { 0 } else { self.length.checked_sub(drop)? };
        if kept + text.len() > LONGEST || (kind != b'R' && number != self.number.wrapping_add(1)) {
            return None;
        }
        let change = match kind {
            b'R' => {
                self.text[..text.len()].copy_from_slice(text);
                Change::New
            }
            b'A' => {
                self.text.copy_within(drop..self.length, 0);
                self.text[kept..kept + text.len()].copy_from_slice(text);
                if text.contains(&(QUESTION as u8)) { Change::New } else { Change::Moved(-(drop as isize)) }
            }
            b'P' => {
                self.text.copy_within(..kept, text.len());
                self.text[..text.len()].copy_from_slice(text);
                Change::Moved(text.len() as isize)
            }
            _ => return None,
        };
        self.length = kept + text.len();
        (self.number, self.before, self.after) = (number, more & 1 != 0, more & 2 != 0);
        self.lay(wide, width);
        Some(change)
    }

    /// Where a row begins in the text.
    pub fn offset(&self, row: usize) -> usize {
        self.rows[..self.count].get(row).map_or(self.length, |r| r.0.into())
    }

    /// The row that has this part of the text.
    pub fn row_at(&self, offset: usize) -> usize {
        self.rows[..self.count].partition_point(|r| usize::from(r.0) <= offset).saturating_sub(1)
    }

    fn lay(&mut self, wide: usize, width: impl Fn(char) -> usize) {
        let text = core::str::from_utf8(&self.text[..self.length]).unwrap_or("");
        (self.count, self.last) = (0, 0);
        let mut row = |from: usize, to: usize, question: bool, begins: bool| {
            if self.count < ROWS {
                if begins {
                    self.last = self.count;
                }
                self.rows[self.count] = (from as u16, to as u16, question);
                self.count += 1;
            }
        };
        let mut base = 0;
        for line in text.split('\n') {
            let (mut from, mut used) = (0, 0);
            // Where the row can end, and where the next one begins then.
            let mut space: Option<(usize, usize)> = None;
            let question = line.starts_with(QUESTION);
            let mut begins = question;
            for (at, c) in line.char_indices() {
                used += width(c);
                if used > wide && c != ' ' && at > from {
                    let (end, next) = space.take().unwrap_or((at, at));
                    row(base + from, base + end, question, core::mem::take(&mut begins));
                    from = next;
                    used = line[from..at + c.len_utf8()].chars().map(&width).sum();
                }
                if c == ' ' {
                    space = Some((at, at + 1));
                }
            }
            row(base + from, base + line.len(), question, begins);
            base += line.len() + 1;
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn last_question(&self) -> usize {
        self.last
    }

    /// A row and whether it is of a question.
    pub fn row(&self, index: usize) -> Option<(&str, bool)> {
        let (from, to, question) = *self.rows[..self.count].get(index)?;
        Some((core::str::from_utf8(&self.text[usize::from(from)..usize::from(to)]).ok()?, question))
    }
}

impl Default for Page {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(c: char) -> usize {
        usize::from(c != QUESTION)
    }

    fn rows(page: &Page) -> Vec<&str> {
        (0..page.count()).map(|i| page.row(i).unwrap().0).collect()
    }

    fn page(text: &str) -> Page {
        let mut page = Page::new();
        assert_eq!(page.take(&file(b'R', 0, 7, 0, text), 10, wide), Some(Change::New));
        page
    }

    fn file(kind: u8, more: u8, number: u16, drop: u32, text: &str) -> Vec<u8> {
        [MAGIC, &[kind, more][..], &number.to_le_bytes(), &drop.to_le_bytes(), text.as_bytes()].concat()
    }

    #[test]
    fn breaks_at_spaces_and_inside_long_words() {
        assert_eq!(rows(&page("объясни это короче")), ["объясни", "это короче"]);
        assert_eq!(rows(&page("десять бук a")), ["десять бук", "a"]);
        assert_eq!(rows(&page("a электрификация b")), ["a", "электрифик", "ация b"]);
        assert_eq!(rows(&page("one\n\ntwo")), ["one", "", "two"]);
    }

    #[test]
    fn no_row_is_wider_than_the_screen_and_no_letter_is_lost() {
        let text = "Собери проект и запусти tests/walk.py, а потом https://example.com/very/long/path ещё раз   да";
        let page = page(text);
        assert!(rows(&page).iter().all(|r| r.trim_end().chars().count() <= 10));
        let letters = |s: &str| s.chars().filter(|c| *c != ' ').collect::<String>();
        assert_eq!(letters(&rows(&page).concat()), letters(text));
    }

    #[test]
    fn knows_the_questions_and_where_the_last_begins() {
        let page = page("\u{1}> да\nответ\n\n\u{1}> объясни это\nдругой");
        assert_eq!(rows(&page), ["\u{1}> да", "ответ", "", "\u{1}> объясни", "это", "другой"]);
        let questions: Vec<_> = (0..6).map(|i| page.row(i).unwrap().1).collect();
        assert_eq!(questions, [true, false, false, true, true, false]);
        assert_eq!((page.last_question(), page.row(6)), (3, None));
    }

    #[test]
    fn grows_at_both_ends_and_lets_go_of_the_other() {
        let mut p = page("c\nd");
        assert_eq!(p.take(&file(b'A', 1, 8, 0, "\ne"), 10, wide), Some(Change::Moved(0)));
        assert_eq!((rows(&p), p.before, p.after), (vec!["c", "d", "e"], true, false));
        assert_eq!(p.take(&file(b'P', 2, 9, 2, "a\nb\n"), 10, wide), Some(Change::Moved(4)));
        assert_eq!((rows(&p), p.before, p.after), (vec!["a", "b", "c", "d"], false, true));
        assert_eq!(p.take(&file(b'A', 1, 10, 4, "\ne"), 10, wide), Some(Change::Moved(-4)));
        assert_eq!(rows(&p), ["c", "d", "e"]);
        assert_eq!(p.take(&file(b'A', 1, 11, 0, "\n\n\u{1}> f"), 10, wide), Some(Change::New));
        assert_eq!(p.last_question(), 4);
    }

    #[test]
    fn finds_its_place_again() {
        let mut p = page("этот ряд уже второй");
        assert_eq!((rows(&p), p.offset(1)), (vec!["этот ряд", "уже второй"], 16));
        let at = p.offset(1);
        let Some(Change::Moved(by)) = p.take(&file(b'P', 0, 8, 0, "раз\nдва\n"), 10, wide) else { panic!() };
        assert_eq!(p.row(p.row_at(at.strict_add_signed(by))).unwrap().0, "уже второй");
        assert_eq!((p.row_at(0), p.row_at(9999)), (0, 3));
    }

    #[test]
    fn refuses_what_does_not_fit() {
        let mut p = page("ab");
        let long = "x".repeat(LONGEST);
        for bad in [
            file(b'A', 0, 9, 0, "c"), file(b'A', 0, 7, 0, "c"), file(b'A', 0, 8, 3, "c"), file(b'A', 0, 8, 1, &long),
            file(b'X', 0, 8, 0, "c"), file(b'R', 0, 0, 0, &(long + "x")), b"CHT2A".to_vec(), b"CHT1abc".to_vec(),
            [file(b'A', 0, 8, 0, ""), vec![0xFF]].concat(),
        ] {
            assert_eq!(p.take(&bad, 10, wide), None);
        }
        assert_eq!(rows(&p), ["ab"]);
        assert!(p.take(&file(b'R', 0, 0, 0, &"\n".repeat(LONGEST)), 10, wide).is_some());
        assert_eq!(p.count(), ROWS);
    }
}
