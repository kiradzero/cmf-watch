//! What `fetch` shows: a line per fact, the name in the first KEY columns.
use core::fmt::{self, Write};

pub const KEY: usize = 8;
const SIZE: usize = 320;

#[derive(Clone, Copy)]
pub struct Page {
    text: [u8; SIZE],
    length: usize,
}

impl Page {
    pub const fn new() -> Self {
        Self { text: [0; SIZE], length: 0 }
    }

    /// A line; a fact the watch does not tell is a `?`.
    pub fn fact(&mut self, name: &str, value: Option<fmt::Arguments>) {
        let _ = match value {
            Some(value) => writeln!(self, "{name:KEY$}{value}"),
            None => writeln!(self, "{name:KEY$}?"),
        };
    }

    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.text[..self.length]).unwrap_or("")
    }

    pub fn facts(&self) -> impl Iterator<Item = (&str, &str)> {
        self.text().lines().filter_map(|line| line.split_at_checked(KEY))
    }
}

impl Default for Page {
    fn default() -> Self {
        Self::new()
    }
}

impl Write for Page {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.length + text.len();
        self.text.get_mut(self.length..end).ok_or(fmt::Error)?.copy_from_slice(text.as_bytes());
        self.length = end;
        Ok(())
    }
}

/// Bytes as MiB with one decimal.
pub struct Mib(pub u32);

impl fmt::Display for Mib {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let tenths = (u64::from(self.0) * 10 + (1 << 19)) >> 20;
        write!(f, "{}.{}", tenths / 10, tenths % 10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_into_names_and_values() {
        let mut page = Page::new();
        page.fact("os", Some(format_args!("CMF {}", 1)));
        page.fact("battery", None);
        assert_eq!(page.text(), "os      CMF 1\nbattery ?\n");
        assert_eq!(page.facts().collect::<Vec<_>>(), [("os      ", "CMF 1"), ("battery ", "?")]);
    }

    #[test]
    fn rounds_to_a_tenth() {
        for (bytes, want) in [(0, "0.0"), (1 << 20, "1.0"), ((1 << 20) - 1, "1.0"), (32_243_712, "30.8"), (u32::MAX, "4096.0")] {
            assert_eq!(Mib(bytes).to_string(), want);
        }
    }
}
