//! The dictionaries: files of the app, sent by the phone as the gallery's photos are, and kept in memory while it runs.
use cmf_gallery::upload::{self, MAX, Message, Upload};
use cmf_chat::dictionary::Dictionary;
use cmf_chat::keys::Language;
use cmf_chat::line::Dictionaries;
use cmf_wp2_app::memory::Memory;
use cmf_wp2_app::{Api, FILE_CHUNK};

// Reasons for `P F`, as the gallery has them.
const DAMAGED: u8 = 1;
const NOT_A_DICTIONARY: u8 = 2;
const NO_ROOM: u8 = 3;
const TOO_BIG: u8 = 4;
const NOTHING_BEGUN: u8 = 5;
/// The id of a file that the app itself took.
const TAKEN: u8 = 255;
/// Smaller files arrive before a percentage could be read.
const SMALL: usize = 16 * 1024;

/// What is not a dictionary.
pub enum Other<'a> {
    Message(&'a [u8]),
    File(&'a [u8]),
}

pub struct Store {
    /// Both dictionaries and the one on its way, MAX bytes each; empty without memory for them.
    bytes: &'static mut [u8],
    upload: Option<(Upload, usize)>,
    /// Size, checksum and id of the last one, in case the answer got lost.
    saved: Option<(usize, u32, u8)>,
}

pub enum Progress {
    Nothing,
    Percent(usize),
    Over,
}

fn name(index: usize) -> &'static str {
    ["ru.t9", "en.t9"][index]
}

fn percent(upload: &Upload, size: usize) -> Progress {
    if size > SMALL { Progress::Percent(upload.percent()) } else { Progress::Nothing }
}

impl Store {
    pub fn open(api: &'static Api) -> Self {
        let arena = Memory::open(api).and_then(|memory| memory.take(3 * MAX..=3 * MAX));
        let bytes: &'static mut [u8] = match arena.map(|a| a.into_raw_parts()) {
            // The loader keeps the memory until the app ends.
            Ok((start, length)) if length >= 3 * MAX => unsafe { core::slice::from_raw_parts_mut(start, 3 * MAX) },
            _ => &mut [],
        };
        for (index, part) in bytes.chunks_exact_mut(MAX).take(2).enumerate() {
            api.file_read(name(index), 0, part);
        }
        Self { bytes, upload: None, saved: None }
    }

    pub fn dictionaries(&self) -> Dictionaries<'_> {
        let mut parts = self.bytes.chunks_exact(MAX);
        [Language::Russian, Language::English].map(|l| Dictionary::parse(parts.next()?).filter(|d| d.language() == l))
    }

    fn keep(&mut self, api: &Api, other: &mut impl FnMut(Other) -> bool) -> Result<u8, u8> {
        let (kept, new) = self.bytes.split_at_mut(2 * MAX);
        let whole = self.upload.as_ref().and_then(|(u, _)| u.finish(new)).ok_or(DAMAGED)?;
        let Some(dictionary) = Dictionary::parse(whole) else {
            return other(Other::File(whole)).then_some(TAKEN).ok_or(NOT_A_DICTIONARY);
        };
        let index = dictionary.language().index();
        for (i, part) in dictionary.bytes().chunks(FILE_CHUNK).enumerate() {
            if api.file_write(name(index), part, i > 0) != part.len() as i32 {
                api.file_delete(name(index));
                return Err(NO_ROOM);
            }
        }
        kept[index * MAX..][..whole.len()].copy_from_slice(whole);
        Ok(index as u8)
    }

    /// Reads the waiting messages. `other` says whether it took what it got.
    pub fn receive(&mut self, api: &Api, mut other: impl FnMut(Other) -> bool) -> Progress {
        let mut progress = Progress::Nothing;
        let mut message = [0; 128];
        while let Some(raw) = api.recv(&mut message) {
            let fail = |reason| api.send(&[b'P', b'F', reason]);
            let missing = |offset: usize| {
                let mut reply = *b"PN\0\0\0\0";
                reply[2..].copy_from_slice(&(offset as u32).to_le_bytes());
                api.send(&reply);
            };
            match upload::parse(raw) {
                Some(Message::Begin { size, crc }) => {
                    if let Some((.., id)) = self.saved.filter(|s| (s.0, s.1) == (size, crc)) {
                        api.send(&[b'P', b'S', id]);
                        continue;
                    }
                    if self.bytes.is_empty() {
                        fail(NO_ROOM);
                        continue;
                    }
                    if !self.upload.as_ref().is_some_and(|(u, _)| u.is(size, crc)) {
                        self.upload = Upload::begin(size, crc).map(|u| (u, size));
                    }
                    let Some((u, _)) = &self.upload else {
                        fail(TOO_BIG);
                        continue;
                    };
                    progress = percent(u, size);
                    missing(u.missing().unwrap_or(size));
                }
                Some(Message::Data { offset, bytes }) => {
                    let Some((u, size)) = &mut self.upload else { continue };
                    u.store(&mut self.bytes[2 * MAX..], offset, bytes);
                    progress = percent(u, *size);
                }
                Some(Message::End) => {
                    let Some((u, size)) = &self.upload else {
                        fail(NOTHING_BEGUN);
                        continue;
                    };
                    if let Some(offset) = u.missing() {
                        missing(offset);
                        continue;
                    }
                    let (size, crc) = (*size, u.crc());
                    match self.keep(api, &mut other) {
                        Ok(id) => {
                            self.saved = Some((size, crc, id));
                            api.send(&[b'P', b'S', id]);
                        }
                        Err(reason) => {
                            fail(reason);
                        }
                    }
                    self.upload = None;
                    progress = Progress::Over;
                }
                _ => {
                    other(Other::Message(raw));
                }
            }
        }
        progress
    }
}
