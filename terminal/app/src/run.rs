//! Runs commands with what the loader offers apps. `Err` means the text explains a failure.
use core::fmt::{self, Write};

use cmf_terminal::command::{Accent as Choice, Command, MENU};
use cmf_terminal::page::{Mib, Page};
use cmf_wp2_app::{Api, Battery};
use cmf_wp2_app::accent::{self, Accent, Setting, Source};
use cmf_wp2_app::memory::Memory;
use cmf_wp2_app::storage::Storage;

pub const BUZZ_MS: u32 = 120;

pub enum Failure {
    Watch(&'static str, i32),
    Write,
}

impl From<fmt::Error> for Failure {
    fn from(_: fmt::Error) -> Self {
        Failure::Write
    }
}

fn code(what: &'static str) -> impl Fn(i32) -> Failure {
    move |code| Failure::Watch(what, code)
}

pub fn run(api: &Api, command: Command, out: &mut impl Write) -> Result<(), Failure> {
    match command {
        Command::Help => {
            for (name, help) in MENU {
                writeln!(out, "{name} {help}")?;
            }
            writeln!(out, "echo TEXT")?;
        }
        Command::Fetch => out.write_str(fetch(api).text())?,
        Command::Battery => {
            let b = api.battery().ok_or(Failure::Watch("battery", -5))?;
            writeln!(out, "{}%{}", b.percent, charge(&b))?;
        }
        Command::Time => {
            let t = api.time().ok_or(Failure::Watch("clock", -5))?;
            writeln!(out, "{}-{:02}-{:02} {:02}:{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)?;
            if t.utc_offset_min != i16::MIN {
                let (sign, zone) = (if t.utc_offset_min < 0 { '-' } else { '+' }, t.utc_offset_min.unsigned_abs());
                writeln!(out, "UTC{sign}{:02}:{:02}", zone / 60, zone % 60)?;
            }
        }
        Command::Uptime => {
            let s = api.now() / 1000;
            writeln!(out, "{}d {:02}:{:02}:{:02}", s / 86400, s / 3600 % 24, s / 60 % 60, s % 60)?;
        }
        Command::Memory => {
            let stats = Memory::open(api).and_then(|m| m.stats()).map_err(|_| Failure::Watch("memory", -95))?;
            writeln!(out, "free {} KiB", stats.free_bytes / 1024)?;
            writeln!(out, "largest {} KiB", stats.largest_free_block / 1024)?;
            writeln!(out, "for apps {} KiB", stats.grantable_bytes / 1024)?;
        }
        Command::Storage => {
            let fs = Storage::open(api).and_then(|s| s.filesystem()).map_err(code("storage"))?;
            writeln!(out, "free {} KiB", fs.free / 1024)?;
            writeln!(out, "of {} KiB", fs.total / 1024)?;
            writeln!(out, "apps {} KiB", fs.apps / 1024)?;
            writeln!(out, "app data {} KiB", fs.app_data / 1024)?;
        }
        Command::Apps => {
            let storage = Storage::open(api).map_err(code("storage"))?;
            for slot in 0..storage.capabilities().map_err(code("storage"))?.app_slots {
                if let Some(app) = storage.installed_app(slot).map_err(code("app list"))? {
                    writeln!(out, "{slot} {} v{}", app.name(), app.version)?;
                }
            }
        }
        Command::Face => {
            let face = Accent::open(api).and_then(|a| a.face()).map_err(code("face"))?;
            writeln!(out, "{} of {}, id {:#x}", u32::from(face.active) + 1, face.count, face.id)?;
            writeln!(out, "{}", face.kind_name())?;
        }
        Command::Accent => {
            let accent = Accent::open(api).map_err(code("accent"))?;
            show(accent.get().map_err(code("accent"))?, out)?;
            for index in 1.. {
                let Some((name, rgb)) = accent.color(index) else { break };
                writeln!(out, "{index} {} {:06x}", name.as_str(), accent::rgb888(rgb))?;
            }
        }
        Command::SetAccent(choice) => {
            let accent = Accent::open(api).map_err(code("accent"))?;
            let now = match choice {
                Choice::Face => accent.set(accent::FOLLOW_FACE),
                Choice::Palette(index) => accent.set(index),
                Choice::Rgb(rgb) => accent.set_rgb(accent::rgb565(rgb)),
            };
            show(now.map_err(code("accent"))?, out)?;
        }
        Command::Buzz => {
            // The caller stops it after BUZZ_MS.
            let rc = api.vibrate(500, 31);
            if rc != 0 {
                return Err(Failure::Watch("motor", rc));
            }
        }
        Command::Echo(text) => writeln!(out, "{text}")?,
        // The caller owns the screen.
        Command::Clear => {}
    }
    Ok(())
}

fn charge(b: &Battery) -> &'static str {
    match (b.full, b.charging, b.charger) {
        (true, ..) => ", full",
        (_, true, _) => ", charging",
        (.., true) => ", on charger",
        _ => "",
    }
}

/// The first four are fixed: this loader runs on no other watch or firmware.
pub fn fetch(api: &Api) -> Page {
    let mut page = Page::new();
    page.fact("os", Some(format_args!("CMF 1.0.1.77")));
    page.fact("host", Some(format_args!("Watch 3 Pro")));
    page.fact("kernel", Some(format_args!("Zephyr")));
    page.fact("cpu", Some(format_args!("ATS3089C M33")));
    let s = api.now() / 1000;
    page.fact("uptime", Some(format_args!("{}d {:02}:{:02}:{:02}", s / 86400, s / 3600 % 24, s / 60 % 60, s % 60)));
    let storage = Storage::open(api).ok();
    let disk = storage.as_ref().and_then(|s| s.filesystem().ok());
    match &disk {
        Some(fs) => {
            page.fact("apps", Some(format_args!("{}", fs.installed_apps)));
            page.fact("disk", Some(format_args!("{}/{} MiB", Mib(fs.total.saturating_sub(fs.free)), Mib(fs.total))));
        }
        None => {
            page.fact("apps", None);
            page.fact("disk", None);
        }
    }
    match Memory::open(api).and_then(|m| m.stats()) {
        Ok(stats) => page.fact("memory", Some(format_args!("{} MiB free", Mib(stats.free_bytes as u32)))),
        Err(_) => page.fact("memory", None),
    }
    match api.battery() {
        Some(b) => page.fact("battery", Some(format_args!("{}%{}", b.percent, charge(&b)))),
        None => page.fact("battery", None),
    }
    page
}

fn show(now: Setting, out: &mut impl Write) -> fmt::Result {
    let from = match (now.source, now.name()) {
        (Source::User, Some(name)) => name,
        (Source::User, None) => "own color",
        (Source::Face, _) => "from face",
        (Source::Stock, _) => "stock",
    };
    writeln!(out, "now {:06x}, {from}", accent::rgb888(now.rgb))
}
