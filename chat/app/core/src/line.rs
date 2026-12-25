//! The line being typed. Its end stays open until the next word: a letter to press or turn through, or a word that the
//! dictionary guesses from the buttons.
use crate::dictionary::{Dictionary, Guesses, LONGEST, Word};
use crate::keys::{Language, PUNCTUATION, Press};
use crate::learned::Learned;

/// The same button within this time changes the letter instead of adding one.
const AGAIN_MS: u32 = 900;

/// The dictionaries by [`Language::index`].
pub type Dictionaries<'a> = [Option<Dictionary<'a>>; 2];

enum Open {
    Nothing,
    /// The last letter, one of these.
    Letter { from: &'static str, pick: usize, at: u32 },
    Word { buttons: [u8; LONGEST], count: usize, guesses: Guesses, pick: usize },
}

pub struct Line<const N: usize> {
    text: [char; N],
    length: usize,
    /// Where the word being guessed or spelled begins.
    start: usize,
    open: Open,
    pub language: Language,
    /// Whether to guess whole words.
    predicts: bool,
    /// This word goes letter by letter, to be learned.
    spelling: bool,
    /// The keys have digits and symbols.
    digits: bool,
}

impl<const N: usize> Line<N> {
    pub const fn new(language: Language, predicts: bool) -> Self {
        Self { text: [' '; N], length: 0, start: 0, open: Open::Nothing, language, predicts, spelling: false, digits: false }
    }

    pub fn text(&self) -> &[char] {
        &self.text[..self.length]
    }

    /// Where the part begins that the crown still changes.
    pub fn open(&self) -> usize {
        match self.open {
            Open::Nothing => self.length,
            Open::Letter { .. } => self.length - 1,
            Open::Word { .. } => self.start,
        }
    }

    pub fn spelling(&self) -> bool {
        self.spelling
    }

    pub fn digits(&self) -> bool {
        self.digits
    }

    fn add(&mut self, letter: char) {
        if self.length < N {
            self.text[self.length] = letter;
            self.length += 1;
        }
    }

    /// Ends the word; one that was spelled is learned.
    fn finish(&mut self, learned: &mut Learned) {
        if self.spelling {
            let mut word = Word::EMPTY;
            let spelled = &self.text[self.start.min(self.length)..self.length];
            spelled.iter().filter_map(|c| self.language.number(*c)).for_each(|n| word.push(n));
            learned.add(self.language, word);
        }
        self.spelling = false;
        self.open = Open::Nothing;
        self.start = self.length;
    }

    /// `again`: whether the key pressed again soon goes on to its next letter.
    fn letter(&mut self, from: &'static str, again: bool, now: u32) {
        if again && let Open::Letter { from: last, at, .. } = &mut self.open && *last == from && now.wrapping_sub(*at) < AGAIN_MS {
            *at = now;
            self.turn(1);
        } else if self.length < N {
            self.add(from.chars().next().unwrap_or('?'));
            self.open = Open::Letter { from, pick: 0, at: now };
        }
    }

    fn show(&mut self) {
        let Open::Word { buttons, count, guesses, pick } = &self.open else { return };
        self.length = self.start;
        let mut put = |c| {
            if self.length < N {
                self.text[self.length] = c;
                self.length += 1;
            }
        };
        match guesses.as_slice().get(*pick) {
            Some(word) => word.text(self.language).for_each(&mut put),
            // No such word: the first letters of the buttons, for want of better ones.
            None => buttons[..*count].iter().filter_map(|b| self.language.buttons()[usize::from(*b)].chars().next()).for_each(&mut put),
        }
    }

    fn guess(&mut self, dictionaries: &Dictionaries, learned: &Learned) {
        let Open::Word { buttons, count, guesses, pick } = &mut self.open else { return };
        (*guesses, *pick) = (Guesses::NONE, 0);
        learned.guess(self.language, &buttons[..*count], guesses);
        if let Some(dictionary) = &dictionaries[self.language.index()] {
            dictionary.guess(&buttons[..*count], guesses);
        }
        self.show();
    }

    /// `held`: the finger stayed. On a letter that switches between guessing and spelling the word, on punctuation
    /// between letters and digits, on back it takes the whole word.
    pub fn press(&mut self, press: Press, held: bool, now: u32, dictionaries: &Dictionaries, learned: &mut Learned) {
        let guessing = self.predicts && !self.spelling;
        if self.digits && !(held && press == Press::Punctuation) && let Some(digit) = press.digit() {
            self.letter(digit, false, now);
            return;
        }
        match press {
            Press::Punctuation if held => {
                self.finish(learned);
                self.digits = !self.digits;
            }
            Press::Button(_) if held && self.predicts => {
                if self.spelling {
                    self.finish(learned);
                } else {
                    if let Open::Word { .. } = self.open {
                        self.length = self.start;
                    }
                    (self.open, self.start, self.spelling) = (Open::Nothing, self.length, true);
                }
            }
            Press::Button(button) if guessing => {
                if !matches!(self.open, Open::Word { .. }) {
                    if self.length == N {
                        return;
                    }
                    self.start = self.length;
                    self.open = Open::Word { buttons: [0; LONGEST], count: 0, guesses: Guesses::NONE, pick: 0 };
                }
                if let Open::Word { buttons, count, .. } = &mut self.open && *count < LONGEST {
                    buttons[*count] = button;
                    *count += 1;
                }
                self.guess(dictionaries, learned);
            }
            Press::Button(button) => self.letter(self.language.buttons()[usize::from(button)], true, now),
            Press::Punctuation => {
                if self.spelling || matches!(self.open, Open::Word { .. }) {
                    self.finish(learned);
                }
                self.letter(PUNCTUATION, true, now);
            }
            Press::Space => {
                self.finish(learned);
                self.add(' ');
                self.start = self.length;
            }
            Press::Back if held => {
                self.open = Open::Nothing;
                while self.length > 0 && self.text[self.length - 1] == ' ' {
                    self.length -= 1;
                }
                while self.length > 0 && self.text[self.length - 1] != ' ' {
                    self.length -= 1;
                }
                (self.start, self.spelling) = (self.length, false);
            }
            Press::Back => {
                if let Open::Word { count, .. } = &mut self.open {
                    *count -= 1;
                    if *count > 0 {
                        self.guess(dictionaries, learned);
                        return;
                    }
                    self.length = self.start;
                } else {
                    self.length = self.length.saturating_sub(1);
                }
                self.open = Open::Nothing;
                self.start = self.start.min(self.length);
            }
            Press::Language => {
                self.finish(learned);
                self.language = self.language.other();
            }
            Press::Done => self.finish(learned),
            Press::Hide => {
                if self.digits {
                    self.finish(learned);
                }
                self.digits = false;
            }
        }
    }

    /// Goes through the letters or the guesses by detents of the crown.
    pub fn turn(&mut self, by: i32) {
        let step = |pick: usize, count: usize| (pick as i32 + by).rem_euclid(count.max(1) as i32) as usize;
        match &mut self.open {
            Open::Nothing => {}
            Open::Letter { from, pick, .. } => {
                *pick = step(*pick, from.chars().count());
                self.text[self.length - 1] = from.chars().nth(*pick).unwrap_or('?');
            }
            Open::Word { guesses, pick, .. } => {
                *pick = step(*pick, guesses.as_slice().len());
                self.show();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::tests::{buttons, made};
    use crate::keys::Language::*;

    struct Typist {
        line: Line<48>,
        learned: Learned,
        now: u32,
    }

    impl Typist {
        fn new(predicts: bool) -> Self {
            Self { line: Line::new(Russian, predicts), learned: Learned::new(), now: 0 }
        }

        fn press(&mut self, press: Press) -> &mut Self {
            self.after(press, false, 1000)
        }

        fn after(&mut self, press: Press, held: bool, ms: u32) -> &mut Self {
            self.now += ms;
            let words = made().each_ref().map(|f| Dictionary::parse(f));
            self.line.press(press, held, self.now, &words, &mut self.learned);
            self
        }

        fn word(&mut self, text: &str) -> &mut Self {
            for button in buttons(text, self.line.language) {
                self.press(Press::Button(button));
            }
            self
        }

        fn text(&self) -> String {
            self.line.text().iter().collect()
        }
    }

    #[test]
    fn letter_by_letter_a_button_pressed_again_goes_on() {
        let mut t = Typist::new(false);
        t.press(Press::Button(0)).after(Press::Button(0), false, 500);
        assert_eq!(t.text(), "б");
        t.press(Press::Button(0));
        assert_eq!(t.text(), "ба");
        t.line.turn(-1);
        assert_eq!(t.text(), "бб");
        t.press(Press::Space).line.turn(1);
        assert_eq!(t.text(), "бб ");
    }

    #[test]
    fn whole_words_take_a_press_per_letter() {
        let mut t = Typist::new(true);
        t.word("объясни").press(Press::Space).word("это").press(Press::Space).word("короче").press(Press::Punctuation);
        assert_eq!(t.text(), "объясни это короче.");
    }

    #[test]
    fn the_crown_picks_another_word_and_space_keeps_it() {
        let mut t = Typist::new(true);
        t.press(Press::Language).word("good");
        t.line.turn(1);
        assert_eq!((t.text().as_str(), t.line.open()), ("home", 0));
        t.press(Press::Space).word("it");
        assert_eq!((t.text().as_str(), t.line.open()), ("home it", 5));
        t.line.turn(-1);
        assert_eq!(t.text(), "home it's");
    }

    #[test]
    fn back_takes_buttons_then_letters_and_held_the_word() {
        let mut t = Typist::new(true);
        t.word("как").press(Press::Space).word("это").press(Press::Back).press(Press::Back).press(Press::Back);
        assert_eq!(t.text(), "как ");
        t.press(Press::Back).press(Press::Back);
        assert_eq!(t.text(), "ка");
        t.press(Press::Space).word("это").after(Press::Back, true, 0);
        assert_eq!(t.text(), "ка ");
        t.after(Press::Back, true, 0).press(Press::Back).after(Press::Back, true, 0);
        assert_eq!(t.text(), "");
    }

    #[test]
    fn a_spelled_word_is_learned() {
        let mut t = Typist::new(true);
        t.word("ям").after(Press::Button(3), true, 0);
        assert_eq!((t.text().as_str(), t.line.spelling()), ("", true));
        t.press(Press::Button(7)).press(Press::Button(3)).line.turn(1);
        t.press(Press::Space);
        assert_eq!((t.text().as_str(), t.line.spelling()), ("ям ", false));
        t.word("ям");
        assert_eq!(t.text(), "ям ям");
    }

    #[test]
    fn digits_repeat_and_the_crown_makes_symbols_of_them() {
        let mut t = Typist::new(true);
        t.word("как").after(Press::Punctuation, true, 0);
        assert!(t.line.digits());
        t.press(Press::Space).press(Press::Punctuation).after(Press::Language, false, 10).after(Press::Language, false, 10);
        assert_eq!(t.text(), "как 100");
        t.press(Press::Button(0)).line.turn(-1);
        t.press(Press::Button(7)).press(Press::Punctuation).line.turn(1);
        assert_eq!(t.text(), "как 100%9-");
        t.press(Press::Back).press(Press::Hide).press(Press::Space).word("это");
        assert_eq!((t.text().as_str(), t.line.digits()), ("как 100%9 это", false));
    }

    #[test]
    fn nothing_overflows() {
        for predicts in [false, true] {
            let mut t = Typist::new(predicts);
            for i in 0..400u32 {
                let press = [Press::Button((i * 7 % 8) as u8), Press::Punctuation, Press::Space, Press::Language][(i % 41 / 38) as usize];
                t.after(press, i % 29 == 0, i % 1500);
                t.line.turn(i as i32 % 5 - 2);
                assert!(t.line.open() <= t.line.text().len());
            }
            for i in 0..100 {
                t.after(Press::Back, i % 9 == 0, 10);
            }
            assert_eq!(t.text(), "");
        }
    }
}
