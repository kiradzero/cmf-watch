//! Where the keys are, what is on them, and what a finger at a point means.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    Russian,
    English,
}

use Language::*;

pub const PUNCTUATION: &str = ".,?!-";
/// What the crown makes of each digit. Zero has the place of the language key, the others are in reading order.
const DIGITS: [&str; 10] = ["0^\\", "1-+=", "2/*%", "3()", "4[]{}", "5<>|", "6:;", "7\"'`", "8@#$", "9_~&"];
// Neighbours in the alphabet, with borders that keep likely words apart (dictionary/groups.py): the first guess is wrong half
// as often as with four letters on each. Within a button the common letters come first. build.py has the same groups.
const RUSSIAN: [&str; 8] = ["аб", "евдг", "илкзйж", "нм", "осрп", "ту", "чшхцщф", "яьыэюъ"];
const ENGLISH: [&str; 8] = ["abc", "def", "ghi", "jkl", "mno", "pqrs", "tuv", "wxyz"];

impl Language {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn other(self) -> Self {
        if self == Russian { English } else { Russian }
    }

    /// The letters of buttons 0 to 7.
    pub fn buttons(self) -> &'static [&'static str; 8] {
        if self == Russian { &RUSSIAN } else { &ENGLISH }
    }

    /// By its number in the dictionary; `?` for a number that has none.
    pub fn letter(self, number: u8) -> char {
        match (self, number) {
            (Russian, 0..32) => char::from_u32('а' as u32 + u32::from(number)).unwrap_or('?'),
            (English, 0..26) => char::from(b'a' + number),
            (English, 26) => '\'',
            _ => '?',
        }
    }

    pub fn number(self, letter: char) -> Option<u8> {
        (0..32).find(|n| self.letter(*n) == letter)
    }

    /// The button of a letter; the apostrophe has none and is skipped in typing.
    pub fn button(self, number: u8) -> Option<u8> {
        const EN: [u8; 26] = [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 7, 7];
        const RU: [u8; 32] = [0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 4, 4, 4, 4, 5, 5, 6, 6, 6, 6, 6, 6, 7, 7, 7, 7, 7, 7];
        match self {
            Russian => RU.get(usize::from(number)).copied(),
            English => EN.get(usize::from(number)).copied(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Button(u8),
    Punctuation,
    Space,
    Back,
    Done,
    Language,
    Hide,
}

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub press: Press,
}

const MIDDLE: i32 = 233;
/// The keyboard covers the screen below the typed line.
pub const TOP: i32 = 108;
const ROW: i32 = 74;
const COMMAND_TOP: i32 = TOP + 3 * ROW;
const LAST_TOP: i32 = COMMAND_TOP + 72;
const LAST_HEIGHT: i32 = 466 - LAST_TOP;

const fn key(x: i32, y: i32, width: i32, height: i32, press: Press) -> Key {
    Key { x, y, width, height, press }
}

// The keys of a row share the width of the round screen at its middle. The outer ones go on under the rim.
pub static KEYS: [Key; 14] = [
    key(0, TOP, 161, ROW, Press::Punctuation),
    key(161, TOP, 144, ROW, Press::Button(0)),
    key(305, TOP, 161, ROW, Press::Button(1)),
    key(0, TOP + ROW, 156, ROW, Press::Button(2)),
    key(156, TOP + ROW, 154, ROW, Press::Button(3)),
    key(310, TOP + ROW, 156, ROW, Press::Button(4)),
    key(0, TOP + 2 * ROW, 158, ROW, Press::Button(5)),
    key(158, TOP + 2 * ROW, 150, ROW, Press::Button(6)),
    key(308, TOP + 2 * ROW, 158, ROW, Press::Button(7)),
    key(0, COMMAND_TOP, 163, 72, Press::Back),
    key(163, COMMAND_TOP, 140, 72, Press::Space),
    key(303, COMMAND_TOP, 163, 72, Press::Done),
    key(0, LAST_TOP, 233, LAST_HEIGHT, Press::Language),
    key(233, LAST_TOP, 233, LAST_HEIGHT, Press::Hide),
];

impl Press {
    /// The digit of a key, and its symbols, while the keyboard has digits.
    pub fn digit(self) -> Option<&'static str> {
        match self {
            Press::Language => Some(DIGITS[0]),
            Press::Punctuation => Some(DIGITS[1]),
            Press::Button(i) => DIGITS.get(usize::from(i) + 2).copied(),
            _ => None,
        }
    }
}

impl Key {
    /// The middle of the part inside the round screen, for the label.
    pub fn middle(&self) -> (i32, i32) {
        // The rim leaves no room for letters in the lowest rows.
        let y = (self.y + (self.y + self.height).min(458)) / 2;
        let half = (MIDDLE * MIDDLE - (y - MIDDLE) * (y - MIDDLE)).isqrt();
        let (left, right) = (self.x.max(MIDDLE - half), (self.x + self.width).min(MIDDLE + half));
        ((left + right) / 2, y)
    }

    pub fn label(&self, language: Language, digits: bool) -> &'static str {
        if digits && let Some(label) = self.press.digit() {
            return label;
        }
        match self.press {
            Press::Hide if digits => if language == Russian { "абв" } else { "abc" },
            Press::Button(i) => language.buttons()[usize::from(i)],
            Press::Punctuation => ".,?!",
            Press::Space => "_",
            Press::Back => "<",
            Press::Done => "OK",
            Press::Language => if language == Russian { "en" } else { "ру" },
            Press::Hide => "hide",
        }
    }
}

/// None above the keyboard.
pub fn press(x: i32, y: i32) -> Option<Press> {
    let row = KEYS.iter().filter(|k| y >= k.y).map(|k| k.y).max()?;
    KEYS.iter().filter(|k| k.y == row && k.x <= x.max(0)).last().map(|k| k.press)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_label_is_inside_the_round_screen_and_its_key_answers_there() {
        for (language, digits) in [(Russian, false), (English, false), (Russian, true), (English, true)] {
            for key in &KEYS {
                let (x, y) = key.middle();
                let half = key.label(language, digits).chars().count() as i32 * 8;
                for (x, y) in [(x - half, y - 14), (x + half, y - 14), (x - half, y + 14), (x + half, y + 14)] {
                    assert!((x - 233).pow(2) + (y - 233).pow(2) < 232 * 232, "{key:?}");
                    assert_eq!(press(x, y), Some(key.press));
                }
            }
        }
        assert_eq!(press(233, 90), None);
        assert_eq!(press(0, 220), Some(Press::Button(2)));
    }

    #[test]
    fn every_symbol_of_ascii_is_on_some_key() {
        let all: String = DIGITS.concat() + PUNCTUATION;
        assert!((' '..='~').filter(|c| !c.is_ascii_alphabetic() && *c != ' ').all(|c| all.contains(c)));
    }

    #[test]
    fn letters_numbers_and_buttons_agree() {
        for language in [Russian, English] {
            for (button, letters) in language.buttons().iter().enumerate() {
                for letter in letters.chars() {
                    let number = language.number(letter).unwrap();
                    assert_eq!(language.letter(number), letter);
                    assert_eq!(language.button(number), Some(button as u8));
                }
            }
        }
        assert_eq!(English.button(English.number('\'').unwrap()), None);
    }
}
