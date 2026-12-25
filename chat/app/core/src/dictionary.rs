//! Words by the buttons that type them. dictionary/build.py writes the file and describes it.
use crate::keys::Language;

pub const LONGEST: usize = 30;
const HEAD: usize = 20;
const BLOCK: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Word {
    letters: [u8; LONGEST],
    length: u8,
}

impl Word {
    pub const EMPTY: Self = Self { letters: [0; LONGEST], length: 0 };

    pub fn push(&mut self, number: u8) {
        if let Some(to) = self.letters.get_mut(usize::from(self.length)) {
            *to = number;
            self.length += 1;
        }
    }

    pub fn numbers(&self) -> &[u8] {
        &self.letters[..usize::from(self.length)]
    }

    pub fn text(&self, language: Language) -> impl Iterator<Item = char> + '_ {
        self.numbers().iter().map(move |n| language.letter(*n))
    }

    pub fn buttons(&self, language: Language) -> impl Iterator<Item = u8> + '_ {
        self.numbers().iter().filter_map(move |n| language.button(*n))
    }

    /// Its beginning that `count` buttons type.
    fn beginning(&self, language: Language, count: usize) -> Self {
        let mut out = Self::EMPTY;
        let mut typed = 0;
        for number in self.numbers() {
            typed += usize::from(language.button(*number).is_some());
            if typed > count {
                break;
            }
            out.push(*number);
        }
        out
    }
}

pub const GUESSES: usize = 12;
const LONGER: usize = 3;

/// What the pressed buttons may mean, the likeliest first.
#[derive(Clone, Copy)]
pub struct Guesses {
    words: [Word; GUESSES],
    count: usize,
}

impl Guesses {
    pub const NONE: Self = Self { words: [Word::EMPTY; GUESSES], count: 0 };

    pub fn add(&mut self, word: Word) {
        if self.count < GUESSES && !self.as_slice().contains(&word) {
            self.words[self.count] = word;
            self.count += 1;
        }
    }

    pub fn as_slice(&self) -> &[Word] {
        &self.words[..self.count]
    }
}

#[derive(Clone, Copy)]
pub struct Dictionary<'a> {
    file: &'a [u8],
    language: Language,
    words: usize,
    blocks: usize,
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    /// Up to 8 bits; zeros past the end.
    fn take(&mut self, count: u32) -> u8 {
        let byte = |i: usize| u16::from(self.data.get(i).copied().unwrap_or(0));
        let pair = byte(self.at / 8) | byte(self.at / 8 + 1) << 8;
        let value = pair >> (self.at % 8) & ((1 << count) - 1);
        self.at += count as usize;
        value as u8
    }
}

impl<'a> Dictionary<'a> {
    /// `file` may go on after the dictionary's end.
    pub fn parse(file: &'a [u8]) -> Option<Self> {
        let word = |at: usize| file.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let (length, words, blocks) = (word(8)?, word(12)?, word(16)?);
        let language = match file.get(4)? {
            0 => Language::Russian,
            1 => Language::English,
            _ => return None,
        };
        let table = blocks.checked_mul(4)?.checked_add(HEAD)?;
        let whole = file.starts_with(b"T9D1") && words > 0 && blocks == words.div_ceil(BLOCK) && table <= length;
        Some(Self { file: file.get(..length).filter(|_| whole)?, language, words, blocks })
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.file
    }

    fn block(&self, index: usize) -> Bits<'a> {
        let at = HEAD + 4 * index;
        let first = u32::from_le_bytes([self.file[at], self.file[at + 1], self.file[at + 2], self.file[at + 3]]);
        Bits { data: &self.file[HEAD + 4 * self.blocks..], at: first as usize }
    }

    /// The next word over the one before, and how common it is.
    fn read(bits: &mut Bits, word: &mut Word) -> u8 {
        let (shared, rest, common) = (bits.take(4), bits.take(4), bits.take(4));
        word.length = shared.min(word.length);
        (0..rest).for_each(|_| word.push(bits.take(5)));
        common
    }

    /// Adds the words of exactly these buttons, then a few longer ones. When there are none of exactly these, the
    /// beginning of the likeliest longer one stands in for them.
    pub fn guess(&self, buttons: &[u8], to: &mut Guesses) {
        if buttons.is_empty() {
            return;
        }
        // The first block that starts at or after the buttons; the words may begin in the one before.
        let (mut low, mut high) = (0, self.blocks);
        while low < high {
            let middle = (low + high) / 2;
            let mut word = Word::EMPTY;
            Self::read(&mut self.block(middle), &mut word);
            if word.buttons(self.language).lt(buttons.iter().copied()) { low = middle + 1 } else { high = middle }
        }
        let start = low.saturating_sub(1);
        let mut bits = self.block(start);
        let mut word = Word::EMPTY;
        let mut longer = [(0, Word::EMPTY); LONGER];
        let before = to.count;
        for index in start * BLOCK..self.words {
            if index % BLOCK == 0 {
                bits = self.block(index / BLOCK);
                word = Word::EMPTY;
            }
            let common = Self::read(&mut bits, &mut word);
            let mut typed = word.buttons(self.language);
            let begins = buttons.iter().all(|b| typed.next() == Some(*b));
            if !begins {
                if word.buttons(self.language).gt(buttons.iter().copied()) { break }
                continue;
            }
            if typed.next().is_none() {
                to.add(word);
            } else if let Some(place) = longer.iter().position(|(c, _)| common + 1 > *c) {
                longer[place..].rotate_right(1);
                longer[place] = (common + 1, word);
            }
        }
        let longer = longer.iter().filter(|(c, _)| *c > 0).map(|(_, w)| *w);
        if to.count == before && let Some(first) = longer.clone().next() {
            to.add(first.beginning(self.language, buttons.len()));
        }
        longer.for_each(|w| to.add(w));
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::process::Command;
    use std::sync::OnceLock;

    /// Small dictionaries made by the real builder.
    pub fn made() -> &'static [Vec<u8>; 2] {
        static MADE: OnceLock<[Vec<u8>; 2]> = OnceLock::new();
        MADE.get_or_init(|| {
            let dir = std::env::temp_dir().join(format!("cmf-chat-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let mut ru = String::from("не 900\nна 800\nэто 700\nкак 600\nобъясни 50\nобъяснить 850\nкороче 40\nеще 30\nёлка 5\n");
            // Enough for several blocks.
            for a in "бвгдк".chars() {
                for b in "аоеиу".chars() {
                    for c in "лмнрст".chars() {
                        ru += &format!("{a}{b}{c}а 2\n");
                    }
                }
            }
            std::fs::write(dir.join("ru_full.txt"), ru).unwrap();
            std::fs::write(dir.join("en_full.txt"), "the 900\ngood 500\nhome 400\ngone 300\nit 200\nfix 90\n").unwrap();
            let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../dictionary/build.py");
            assert!(Command::new("python3").arg(script).arg(&dir).arg(&dir).output().unwrap().status.success());
            let files = ["ru.t9", "en.t9"].map(|f| std::fs::read(dir.join(f)).unwrap());
            std::fs::remove_dir_all(dir).unwrap();
            files
        })
    }

    pub fn buttons(text: &str, language: Language) -> Vec<u8> {
        text.chars().filter_map(|c| language.button(language.number(c).unwrap())).collect()
    }

    fn guesses(file: &[u8], text: &str) -> Vec<String> {
        let d = Dictionary::parse(file).unwrap();
        let mut out = Guesses::NONE;
        d.guess(&buttons(text, d.language), &mut out);
        out.as_slice().iter().map(|w| w.text(d.language).collect()).collect()
    }

    #[test]
    fn exact_words_come_first_by_how_common_they_are() {
        let [ru, en] = made();
        assert_eq!(guesses(ru, "на")[..1], ["на"]);
        assert_eq!(guesses(ru, "не")[..1], ["не"]);
        assert_eq!(guesses(en, "good")[..3], ["good", "home", "gone"]);
        assert_eq!(guesses(en, "its")[..1], ["it's"]);
    }

    #[test]
    fn a_beginning_shows_the_likeliest_longer_word() {
        assert_eq!(guesses(&made()[0], "объяс")[..3], ["объяс", "объяснить", "объясни"]);
        assert_eq!(guesses(&made()[0], "елка")[..1], ["елка"]);
        assert!(guesses(&made()[0], "яяяя").is_empty());
    }

    #[test]
    fn every_word_is_found_by_its_buttons() {
        let real = |name| std::fs::read(format!("{}/../../../local/words/{name}", env!("CARGO_MANIFEST_DIR"))).ok();
        for file in made().iter().cloned().chain(real("ru.t9")).chain(real("en.t9")) {
            let d = Dictionary::parse(&file).unwrap();
            let mut missed = 0;
            let mut word = Word::EMPTY;
            let mut bits = d.block(0);
            for index in 0..d.words {
                if index % BLOCK == 0 {
                    bits = d.block(index / BLOCK);
                    word = Word::EMPTY;
                }
                Dictionary::read(&mut bits, &mut word);
                if index % 97 == 0 || d.words < 1000 {
                    let mut out = Guesses::NONE;
                    d.guess(&word.buttons(d.language).collect::<Vec<_>>(), &mut out);
                    // Only a button sequence with more words than there is room for may lose one.
                    missed += usize::from(!out.as_slice().contains(&word) && out.count < GUESSES);
                }
            }
            assert_eq!(missed, 0);
        }
    }

    #[test]
    fn damaged_files_are_refused_or_harmless() {
        let good = &made()[0];
        assert!(Dictionary::parse(&good[..good.len() - 1]).is_none() && Dictionary::parse(&good[..10]).is_none());
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] ^= 0xFF;
            if let Some(d) = Dictionary::parse(&bad) {
                d.guess(&[3, 1], &mut { Guesses::NONE });
            }
        }
    }
}
