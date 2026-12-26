//! A PDF font: which characters a string shows and how wide each is.

use std::collections::BTreeMap;

use lopdf::{Dictionary, Document, Object};

use super::cmap;
use super::matrix::{ONE, number, times};
use super::metrics::standard_width;

/// Stands for a character the font does not name. A value with one in it is never read.
pub(super) const UNKNOWN: char = '\u{FFFD}';

/// The most a font's character map may unpack to.
const MAX_CMAP: usize = 4 * 1024 * 1024;
/// The most width entries read for a font.
const MAX_WIDTHS: usize = 70_000;

/// One shown character: its text and its width in millionths of the letter height.
#[derive(Debug, Clone)]
pub(super) struct Glyph {
    pub text: String,
    pub width: i64,
    /// Whether word spacing applies to it: the one-byte code 32 (ISO 32000-1, 9.3.3).
    pub is_space_code: bool,
}

#[derive(Debug)]
pub(super) struct Font {
    /// The text of each code.
    texts: BTreeMap<u32, String>,
    widths: BTreeMap<u32, i64>,
    default_width: Option<i64>,
    name: String,
    /// Codes take two bytes.
    two_bytes: bool,
}

/// An object a dictionary names, following a reference.
pub(super) fn entry<'a>(doc: &'a Document, dict: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let object = dict.get(key).ok()?;
    doc.dereference(object).ok().map(|(_, o)| o)
}

/// Text as it is searched: joined letters taken apart, and control and private-use characters,
/// which say nothing about what is seen, made [`UNKNOWN`].
fn clean(text: &str) -> String {
    if text.is_empty() {
        return UNKNOWN.to_string();
    }
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\u{FB00}' => out.push_str("ff"),
            '\u{FB01}' => out.push_str("fi"),
            '\u{FB02}' => out.push_str("fl"),
            '\u{FB03}' => out.push_str("ffi"),
            '\u{FB04}' => out.push_str("ffl"),
            '\u{00A0}' | '\t' => out.push(' '),
            '\u{E000}'..='\u{F8FF}' => out.push(UNKNOWN),
            // Zero-width marks and direction signs could hide a difference from the eye.
            '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{FEFF}' => {
                out.push(UNKNOWN);
            }
            c if c.is_control() => out.push(UNKNOWN),
            c => out.push(c),
        }
    }
    out
}

impl Font {
    /// Reads a font dictionary. A font whose codes cannot be told gives [`UNKNOWN`] characters.
    pub(super) fn read(doc: &Document, dict: &Dictionary) -> Font {
        let composite = dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Type0");
        let name = entry(doc, dict, b"BaseFont")
            .and_then(|o| o.as_name().ok())
            .map_or(String::new(), |n| String::from_utf8_lossy(n).into_owned());
        let mut font = Font {
            texts: BTreeMap::new(),
            widths: BTreeMap::new(),
            default_width: None,
            name,
            two_bytes: composite,
        };
        if composite {
            font.read_composite(doc, dict);
        } else {
            font.read_simple(doc, dict);
        }
        font
    }

    fn read_simple(&mut self, doc: &Document, dict: &Dictionary) {
        self.read_encoding(doc, dict);
        // The font's own map to characters comes first (9.10.2).
        for (code, text) in own_map(doc, dict) {
            self.texts.insert(code, clean(&text));
        }
        // A type 3 font gives its widths in its own units.
        let unit = entry(doc, dict, b"FontMatrix")
            .and_then(|o| o.as_array().ok())
            .and_then(|a| a.first())
            .and_then(number)
            .unwrap_or(ONE / 1000);
        let first = entry(doc, dict, b"FirstChar")
            .and_then(|o| o.as_i64().ok())
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0);
        let widths = entry(doc, dict, b"Widths").and_then(|o| o.as_array().ok());
        for (code, width) in (first..).zip(widths.into_iter().flatten()).take(256) {
            if let Some(w) = deref_number(doc, width) {
                self.widths.insert(code, times(w, unit));
            }
        }
        self.default_width = entry(doc, dict, b"FontDescriptor")
            .and_then(|o| o.as_dict().ok())
            .and_then(|d| entry(doc, d, b"MissingWidth"))
            .and_then(number)
            .filter(|w| *w > 0 && !self.widths.is_empty())
            .map(|w| times(w, unit));
    }

    /// The characters a one-byte font's `Encoding` names. A font that has none, and is not one of
    /// the standard fonts, has codes of its own: what they show is not said.
    fn read_encoding(&mut self, doc: &Document, dict: &Dictionary) {
        const STANDARD: [&str; 6] = [
            "helvetica",
            "arial",
            "times",
            "courier",
            "calibri",
            "verdana",
        ];
        let name = self.name.to_ascii_lowercase();
        let subset = name.as_bytes().get(6) == Some(&b'+');
        let standard = !subset && STANDARD.iter().any(|s| name.starts_with(s));
        if !dict.has(b"Encoding") && !standard {
            return;
        }
        // Without the map to characters, which is read here and not by the crate: the crate
        // turns to another encoding, unsaid, when it does not follow one.
        let mut plain = dict.clone();
        plain.remove(b"ToUnicode");
        if let Ok(encoding) = plain.get_font_encoding_with_limit(doc, MAX_CMAP) {
            for code in 0..=255_u8 {
                if let Ok(text) = encoding.bytes_to_string(&[code]) {
                    self.texts.insert(u32::from(code), clean(&text));
                }
            }
        }
    }

    fn read_composite(&mut self, doc: &Document, dict: &Dictionary) {
        let encoding = entry(doc, dict, b"Encoding").and_then(|o| o.as_name().ok());
        // Only codes of two bytes written left to right, with the font's own map to characters.
        // Without the map, what a code shows is not said anywhere in the file.
        if encoding == Some(b"Identity-H") {
            for (code, text) in own_map(doc, dict) {
                self.texts.insert(code, clean(&text));
            }
        }
        let Some(under) = entry(doc, dict, b"DescendantFonts")
            .and_then(|o| o.as_array().ok())
            .and_then(|a| a.first())
            .and_then(|o| doc.dereference(o).ok())
            .and_then(|(_, o)| o.as_dict().ok())
        else {
            return;
        };
        let unit = ONE / 1000;
        self.default_width = Some(
            entry(doc, under, b"DW")
                .and_then(number)
                .map_or(ONE, |w| times(w, unit)),
        );
        if let Some(list) = entry(doc, under, b"W").and_then(|o| o.as_array().ok()) {
            self.read_widths(doc, list, unit);
        }
    }

    /// The `W` array: `c [w1 w2 ...]` or `first last w` (ISO 32000-1, 9.7.4.3).
    fn read_widths(&mut self, doc: &Document, list: &[Object], unit: i64) {
        let mut items = list.iter();
        // Counted by entries read, not kept: a hostile array can give one code many times.
        let mut left = MAX_WIDTHS;
        while let (Some(first), Some(second)) = (items.next(), items.next()) {
            let Some(from) = code_of(doc, first) else {
                return;
            };
            let second = doc.dereference(second).map_or(second, |(_, o)| o);
            if let Ok(widths) = second.as_array() {
                for (code, one) in (from..).zip(widths) {
                    let Some(rest) = left.checked_sub(1) else {
                        return;
                    };
                    left = rest;
                    if let Some(w) = deref_number(doc, one) {
                        self.widths.insert(code, times(w, unit));
                    }
                }
            } else {
                let (Some(until), Some(one)) = (
                    code_of(doc, second),
                    items.next().and_then(|w| deref_number(doc, w)),
                ) else {
                    return;
                };
                for code in from..=until.min(0xFFFF) {
                    let Some(rest) = left.checked_sub(1) else {
                        return;
                    };
                    left = rest;
                    self.widths.insert(code, times(one, unit));
                }
            }
        }
    }

    /// The characters a string shows, in order.
    pub(super) fn glyphs(&self, bytes: &[u8]) -> Vec<Glyph> {
        let size = if self.two_bytes { 2 } else { 1 };
        bytes
            .chunks(size)
            .map(|chunk| {
                let code = chunk.iter().fold(0, |c, b| c * 256 + u32::from(*b));
                let text = self.texts.get(&code).cloned();
                let text = text.unwrap_or_else(|| UNKNOWN.to_string());
                Glyph {
                    text,
                    width: self.width(code),
                    is_space_code: !self.two_bytes && code == 32,
                }
            })
            .collect()
    }

    fn width(&self, code: u32) -> i64 {
        if let Some(width) = self.widths.get(&code) {
            return *width;
        }
        self.default_width
            .unwrap_or_else(|| standard_width(&self.name, code) * (ONE / 1000))
    }
}

/// The font's own map from codes to characters, when it has one that unpacks.
fn own_map(doc: &Document, dict: &Dictionary) -> BTreeMap<u32, String> {
    let Some(Object::Stream(stream)) = entry(doc, dict, b"ToUnicode") else {
        return BTreeMap::new();
    };
    if !stream.dict.has(b"Filter") {
        return cmap::read(&stream.content);
    }
    stream
        .decompressed_content_with_limit(MAX_CMAP)
        .map_or_else(|_| BTreeMap::new(), |program| cmap::read(&program))
}

fn deref_number(doc: &Document, object: &Object) -> Option<i64> {
    doc.dereference(object).ok().and_then(|(_, o)| number(o))
}

fn code_of(doc: &Document, object: &Object) -> Option<u32> {
    let (_, object) = doc.dereference(object).ok()?;
    u32::try_from(object.as_i64().ok()?).ok()
}
