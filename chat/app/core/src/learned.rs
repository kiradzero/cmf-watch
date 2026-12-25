//! Words typed letter by letter because the dictionary lacked them. The oldest make room for new ones.
use crate::dictionary::{Guesses, LONGEST, Word};
use crate::keys::Language;

pub const SIZE: usize = 1024;

/// Entries of a byte, the language's bit over the length, and a byte per letter.
pub struct Learned {
    bytes: [u8; SIZE],
    length: usize,
}

impl Learned {
    pub const fn new() -> Self {
        Self { bytes: [0; SIZE], length: 0 }
    }

    /// Takes back [`Self::as_slice`]; what does not parse is dropped.
    pub fn restore(&mut self, bytes: &[u8]) {
        let mut at = 0;
        while let Some(head) = bytes.get(at) {
            let next = at + 1 + usize::from(head & 0x7F);
            if next > bytes.len().min(SIZE) || !(1..=LONGEST).contains(&usize::from(head & 0x7F)) {
                break;
            }
            at = next;
        }
        self.bytes[..at].copy_from_slice(&bytes[..at]);
        self.length = at;
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    fn words(&self) -> impl Iterator<Item = (Language, Word)> + '_ {
        let mut rest = self.as_slice();
        core::iter::from_fn(move || {
            let (head, tail) = rest.split_first()?;
            let (letters, tail) = tail.split_at(usize::from(head & 0x7F));
            rest = tail;
            let mut word = Word::EMPTY;
            letters.iter().for_each(|n| word.push(*n));
            Some((if head & 0x80 == 0 { Language::Russian } else { Language::English }, word))
        })
    }

    pub fn add(&mut self, language: Language, word: Word) {
        let letters = word.numbers();
        if letters.len() < 2 || self.words().any(|w| w == (language, word)) {
            return;
        }
        while self.length + 1 + letters.len() > SIZE {
            let first = 1 + usize::from(self.bytes[0] & 0x7F);
            self.bytes.copy_within(first..self.length, 0);
            self.length -= first;
        }
        let to = &mut self.bytes[self.length..];
        to[0] = letters.len() as u8 | (language.index() as u8) << 7;
        to[1..1 + letters.len()].copy_from_slice(letters);
        self.length += 1 + letters.len();
    }

    pub fn guess(&self, language: Language, buttons: &[u8], to: &mut Guesses) {
        self.words().filter(|(l, w)| *l == language && w.buttons(language).eq(buttons.iter().copied())).for_each(|(_, w)| to.add(w));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::tests::buttons;

    fn word(text: &str) -> Word {
        let mut out = Word::EMPTY;
        text.chars().for_each(|c| out.push(Language::Russian.number(c).unwrap()));
        out
    }

    #[test]
    fn remembers_forgets_the_oldest_and_survives_storage() {
        let mut l = Learned::new();
        l.add(Language::Russian, word("нири"));
        l.add(Language::Russian, word("нири"));
        assert_eq!(l.words().count(), 1);
        let mut again = Learned::new();
        again.restore(l.as_slice());
        let mut out = Guesses::NONE;
        again.guess(Language::Russian, &buttons("нири", Language::Russian), &mut out);
        assert_eq!(out.as_slice(), [word("нири")]);
        for i in 0..32u8 {
            for k in 0..32u8 {
                let mut w = Word::EMPTY;
                [i, k, 1, 1].iter().for_each(|n| w.push(*n));
                l.add(Language::Russian, w);
            }
        }
        assert!(l.length <= SIZE && !l.words().any(|w| w.1 == word("нири")));
        again.restore(&[5, 1, 2]);
        assert_eq!(again.as_slice(), []);
    }
}
