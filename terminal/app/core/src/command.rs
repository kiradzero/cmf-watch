//! The commands. Those that change a setting wait for a yes on the watch (`Command::changes`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    Face,
    Palette(u8),
    Rgb(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command<'a> {
    Fetch,
    Help,
    Battery,
    Time,
    Uptime,
    Memory,
    Storage,
    Apps,
    Face,
    Accent,
    SetAccent(Accent),
    Buzz,
    Echo(&'a str),
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unknown,
    Usage(&'static str),
}

/// Name and help. The watch's menu offers them all, so each must work without arguments.
pub const MENU: [(&str, &str); 12] = [
    ("fetch", "about the watch"),
    ("battery", "charge"),
    ("time", "clock"),
    ("uptime", "since boot"),
    ("mem", "free memory"),
    ("storage", "free flash"),
    ("apps", "installed"),
    ("face", "watch face"),
    ("accent", "[N|RRGGBB|face]"),
    ("buzz", "vibrate"),
    ("clear", "screen"),
    ("help", "this list"),
];

impl Command<'_> {
    pub fn changes(&self) -> bool {
        matches!(self, Command::SetAccent(_))
    }
}

pub fn parse(line: &str) -> Result<Command<'_>, Error> {
    let line = line.trim();
    let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    match name {
        "echo" => return Ok(Command::Echo(rest)),
        "accent" if !rest.is_empty() => {
            return accent(rest).map(Command::SetAccent).ok_or(Error::Usage("accent [N|RRGGBB|face]"));
        }
        _ => {}
    }
    let command = match name {
        "fetch" => Command::Fetch,
        "help" => Command::Help,
        "battery" => Command::Battery,
        "time" => Command::Time,
        "uptime" => Command::Uptime,
        "mem" => Command::Memory,
        "storage" => Command::Storage,
        "apps" => Command::Apps,
        "face" => Command::Face,
        "accent" => Command::Accent,
        "buzz" => Command::Buzz,
        "clear" => Command::Clear,
        _ => return Err(Error::Unknown),
    };
    if rest.is_empty() { Ok(command) } else { Err(Error::Usage("no arguments expected")) }
}

fn accent(text: &str) -> Option<Accent> {
    if text == "face" {
        return Some(Accent::Face);
    }
    let digits = text.strip_prefix('#').unwrap_or(text);
    // from_str_radix takes a leading sign
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if digits.len() == 6 {
        return u32::from_str_radix(digits, 16).ok().map(Accent::Rgb);
    }
    text.parse().ok().filter(|n| (1..=99).contains(n)).map(Accent::Palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_in_the_menu_runs_as_it_is_and_changes_nothing() {
        for (name, _) in MENU {
            assert!(parse(name).is_ok_and(|c| !c.changes()), "{name}");
        }
    }

    #[test]
    fn accent_reads_without_an_argument_and_changes_with_one() {
        assert_eq!(parse("accent"), Ok(Command::Accent));
        for (line, want) in [
            ("accent 3", Accent::Palette(3)),
            ("accent face", Accent::Face),
            ("  accent   #ff2040 ", Accent::Rgb(0xFF2040)),
            ("accent 123456", Accent::Rgb(0x123456)),
        ] {
            assert_eq!(parse(line), Ok(Command::SetAccent(want)));
            assert!(parse(line).unwrap().changes());
        }
        for line in ["accent 0", "accent 100", "accent red", "accent +12345", "accent #3", "accent 3 4"] {
            assert!(matches!(parse(line), Err(Error::Usage(_))), "{line}");
        }
    }

    #[test]
    fn refuses_the_rest() {
        assert_eq!(parse(""), Err(Error::Unknown));
        assert_eq!(parse("reboot"), Err(Error::Unknown));
        assert!(matches!(parse("battery now"), Err(Error::Usage(_))));
        assert_eq!(parse("echo  a  b "), Ok(Command::Echo("a  b")));
    }
}
