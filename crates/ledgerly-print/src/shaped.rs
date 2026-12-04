//! Text the built-in PDF fonts cannot draw: names in Indian languages, accented letters, the rupee
//! sign.
//!
//! Such a line is shaped with the Noto fonts the app draws with, so letters join as they are
//! written (half letters, vowel signs before their consonant). The glyphs are placed by the shaper
//! and the font is embedded in the PDF, with the line's text kept for search and copying. A
//! character no font here has is refused, never replaced (rule A1).
//!
//! Every value is in font units (whole numbers); floats appear only where the PDF is written
//! (rule A3).

use std::collections::BTreeSet;
use std::sync::OnceLock;

use harfrust::{FontRef, ShapeOptions, ShaperData, UnicodeBuffer};
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use skrifa::raw::TableProvider;
use skrifa::{GlyphId, MetadataProvider};

use crate::template::PrintError;

/// The embedded fonts: a regular and a bold face of each family, in the order they are tried.
const FILES: [(&str, &[u8]); 6] = [
    (
        "NotoSans-Regular",
        include_bytes!("../../ledgerly-app/assets/fonts/NotoSans-Regular.ttf"),
    ),
    (
        "NotoSans-Bold",
        include_bytes!("../../ledgerly-app/assets/fonts/NotoSans-Bold.ttf"),
    ),
    (
        "NotoSansDevanagari-Regular",
        include_bytes!("../../ledgerly-app/assets/fonts/NotoSansDevanagari-Regular.ttf"),
    ),
    (
        "NotoSansDevanagari-Bold",
        include_bytes!("../../ledgerly-app/assets/fonts/NotoSansDevanagari-Bold.ttf"),
    ),
    (
        "NotoSansTelugu-Regular",
        include_bytes!("../../ledgerly-app/assets/fonts/NotoSansTelugu-Regular.ttf"),
    ),
    (
        "NotoSansTelugu-Bold",
        include_bytes!("../../ledgerly-app/assets/fonts/NotoSansTelugu-Bold.ttf"),
    ),
];

/// One embedded font, read once.
struct Face {
    name: &'static str,
    data: &'static [u8],
    font: FontRef<'static>,
    shaper: ShaperData,
    units_per_em: i32,
}

fn faces() -> &'static [Option<Face>; 6] {
    static FACES: OnceLock<[Option<Face>; 6]> = OnceLock::new();
    FACES.get_or_init(|| {
        FILES.map(|(name, data)| {
            let font = FontRef::new(data).ok()?;
            Some(Face {
                name,
                data,
                shaper: ShaperData::new(&font),
                units_per_em: i32::from(font.head().ok()?.units_per_em()),
                font,
            })
        })
    })
}

fn face(index: usize) -> Result<&'static Face, PrintError> {
    faces()
        .get(index)
        .and_then(Option::as_ref)
        .ok_or_else(|| PrintError::Render {
            reason: "a built-in font cannot be read".to_owned(),
        })
}

impl Face {
    fn has(&self, ch: char) -> bool {
        self.font.charmap().map(ch).is_some()
    }

    /// The advance width of a glyph, in thousandths of the font size.
    fn advance(&self, glyph: u16) -> i32 {
        let width = self
            .font
            .hmtx()
            .ok()
            .and_then(|table| table.advance(GlyphId::new(u32::from(glyph))));
        self.thousandths(i32::from(width.unwrap_or(0)))
    }

    fn thousandths(&self, units: i32) -> i32 {
        units
            .saturating_mul(1000)
            .checked_div(self.units_per_em)
            .unwrap_or(0)
    }
}

/// A placed glyph. Distances are in thousandths of the font size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Glyph {
    id: u16,
    advance: i32,
    right: i32,
    up: i32,
}

/// A run of text in one font.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Run {
    face: usize,
    glyphs: Vec<Glyph>,
}

/// Whether the built-in fonts cannot draw `text`.
pub(crate) fn needed(text: &str) -> bool {
    text.chars().any(|c| !matches!(c, ' '..='~'))
}

/// The width of `text` in thousandths of the font size, or `None` when no font has it all.
pub(crate) fn width(text: &str, bold: bool) -> Option<i32> {
    let runs = shape(text, bold).ok()?;
    let glyphs = runs.iter().flat_map(|run| &run.glyphs);
    Some(glyphs.fold(0, |sum: i32, g| sum.saturating_add(g.advance)))
}

/// Checks that `text` can be drawn.
///
/// # Errors
/// [`PrintError::Unsupported`] naming the first character no font here has.
pub(crate) fn check(text: &str, bold: bool) -> Result<(), PrintError> {
    shape(text, bold).map(|_| ())
}

/// The face that draws each part of `text`: the one before it while that has the character (so a
/// space or a joiner stays with its word), otherwise the first that has it.
fn parts(text: &str, bold: bool) -> Result<Vec<(usize, String)>, PrintError> {
    let offset = usize::from(bold);
    let mut out: Vec<(usize, String)> = Vec::new();
    for ch in text.chars() {
        let last = out.last().map(|(index, _)| *index);
        // Latin text goes back to the Latin font: the Indic fonts hold a few Latin letters.
        let latin = ch.is_ascii_alphanumeric().then_some(offset);
        let mut found = None;
        for index in latin
            .into_iter()
            .chain(last)
            .chain([offset, offset + 2, offset + 4])
        {
            if face(index)?.has(ch) {
                found = Some(index);
                break;
            }
        }
        let Some(index) = found else {
            return Err(PrintError::Unsupported {
                reason: format!("the character {ch:?} cannot be printed: no built-in font has it"),
            });
        };
        match out.last_mut() {
            Some((same, run)) if *same == index => run.push(ch),
            Some(_) | None => out.push((index, ch.to_string())),
        }
    }
    Ok(out)
}

fn shape(text: &str, bold: bool) -> Result<Vec<Run>, PrintError> {
    let mut runs = Vec::new();
    for (index, part) in parts(text, bold)? {
        let face = face(index)?;
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(&part);
        buffer.guess_segment_properties();
        let shaper = face.shaper.shaper(&face.font).build();
        let line = shaper.shape(buffer, ShapeOptions::new());
        let glyphs = line
            .glyph_infos()
            .iter()
            .zip(line.glyph_positions())
            .map(|(info, place)| {
                Ok(Glyph {
                    id: u16::try_from(info.glyph_id).map_err(|_| PrintError::Render {
                        reason: "a glyph number is out of range".to_owned(),
                    })?,
                    advance: face.thousandths(place.x_advance),
                    right: face.thousandths(place.x_offset),
                    up: face.thousandths(place.y_offset),
                })
            })
            .collect::<Result<Vec<_>, PrintError>>()?;
        runs.push(Run {
            face: index,
            glyphs,
        });
    }
    Ok(runs)
}

fn number(v: i32) -> f32 {
    f32::from(i16::try_from(v.clamp(i32::from(i16::MIN), i32::from(i16::MAX))).unwrap_or(0))
}

/// A distance in thousandths of a point, as the PDF writes it: read as a decimal, not divided.
fn points(thousandths: i32) -> Result<f32, PrintError> {
    let sign = if thousandths < 0 { "-" } else { "" };
    let size = thousandths.unsigned_abs();
    format!("{sign}{}.{:03}", size / 1000, size % 1000)
        .parse()
        .map_err(|_| PrintError::Render {
            reason: "a letter's height is out of range".to_owned(),
        })
}

/// The resource name of an embedded font.
fn resource(index: usize) -> String {
    format!("E{index}")
}

/// Writes `text` at the text position already set, `size` points high. The font numbers used are
/// added to `used`.
pub(crate) fn draw(
    content: &mut Content,
    size: i32,
    bold: bool,
    text: &str,
    used: &mut BTreeSet<usize>,
) -> Result<(), PrintError> {
    // The line's own text, so it can be found and copied: the glyphs are not its letters one by one.
    content
        .begin_marked_content_with_properties(Name(b"Span"))
        .properties()
        .actual_text(TextStr(text));
    for run in shape(text, bold)? {
        let face = face(run.face)?;
        used.insert(run.face);
        content.set_font(Name(resource(run.face).as_bytes()), number(size));
        let mut rise = 0;
        for glyph in &run.glyphs {
            if glyph.up != rise {
                rise = glyph.up;
                content.set_rise(points(rise.saturating_mul(size))?);
            }
            let mut show = content.show_positioned();
            let mut items = show.items();
            if glyph.right != 0 {
                items.adjust(number(glyph.right.saturating_neg()));
            }
            items.show(Str(&glyph.id.to_be_bytes()));
            // The PDF moves on by the glyph's own width; the shaper may want another.
            let on = glyph
                .advance
                .saturating_sub(glyph.right)
                .saturating_sub(face.advance(glyph.id));
            if on != 0 {
                items.adjust(number(on.saturating_neg()));
            }
        }
        if rise != 0 {
            content.set_rise(0.0);
        }
    }
    content.end_marked_content();
    Ok(())
}

/// The objects of one embedded font, numbered from `first`.
struct Refs {
    font: Ref,
    cid: Ref,
    descriptor: Ref,
    file: Ref,
}

/// How many objects an embedded font takes.
pub(crate) const OBJECTS: i32 = 4;

/// The fonts of a document that are embedded, with the number each one's objects start at.
pub(crate) fn resources(used: &BTreeSet<usize>, first: i32) -> Vec<(String, Ref)> {
    used.iter()
        .zip(0_i32..)
        .map(|(index, nth)| (resource(*index), refs(first, nth).font))
        .collect()
}

fn refs(first: i32, nth: i32) -> Refs {
    let at = first.saturating_add(nth.saturating_mul(OBJECTS));
    Refs {
        font: Ref::new(at),
        cid: Ref::new(at.saturating_add(1)),
        descriptor: Ref::new(at.saturating_add(2)),
        file: Ref::new(at.saturating_add(3)),
    }
}

/// Embeds the fonts `used`, their objects numbered from `first`.
pub(crate) fn embed(pdf: &mut Pdf, used: &BTreeSet<usize>, first: i32) -> Result<(), PrintError> {
    for (index, nth) in used.iter().zip(0_i32..) {
        let face = face(*index)?;
        let unreadable = |_| PrintError::Render {
            reason: format!("the built-in font {} cannot be read", face.name),
        };
        let refs = refs(first, nth);
        let name = Name(face.name.as_bytes());
        pdf.type0_font(refs.font)
            .base_font(name)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(refs.cid);
        let glyphs = face.font.maxp().map_err(unreadable)?.num_glyphs();
        let mut cid = pdf.cid_font(refs.cid);
        cid.subtype(CidFontType::Type2)
            .base_font(name)
            .system_info(SystemInfo {
                registry: Str(b"Adobe"),
                ordering: Str(b"Identity"),
                supplement: 0,
            })
            .font_descriptor(refs.descriptor)
            .default_width(0.0)
            .cid_to_gid_map_predefined(Name(b"Identity"));
        cid.widths()
            .consecutive(0, (0..glyphs).map(|id| number(face.advance(id))));
        cid.finish();
        let head = face.font.head().map_err(unreadable)?;
        let hhea = face.font.hhea().map_err(unreadable)?;
        let unit = |v: i16| number(face.thousandths(i32::from(v)));
        pdf.font_descriptor(refs.descriptor)
            .name(name)
            .flags(FontFlags::SYMBOLIC)
            .bbox(Rect::new(
                unit(head.x_min()),
                unit(head.y_min()),
                unit(head.x_max()),
                unit(head.y_max()),
            ))
            .italic_angle(0.0)
            .ascent(unit(hhea.ascender().to_i16()))
            .descent(unit(hhea.descender().to_i16()))
            .cap_height(unit(hhea.ascender().to_i16()))
            .stem_v(80.0)
            .font_file2(refs.file);
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(face.data, 6);
        let length = i32::try_from(face.data.len()).unwrap_or(i32::MAX);
        pdf.stream(refs.file, &packed)
            .filter(Filter::FlateDecode)
            .pair(Name(b"Length1"), length);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

    use super::*;

    fn glyphs(text: &str) -> Vec<u16> {
        let runs = shape(text, false).unwrap();
        runs.iter()
            .flat_map(|run| run.glyphs.iter().map(|g| g.id))
            .collect()
    }

    // provenance: derived: in Devanagari, ka, virama and ssa join into the one letter ksha, which
    // has its own glyph in the font. Unshaped text draws three.
    #[test]
    fn joined_letters_are_one_glyph() {
        assert_eq!(glyphs("\u{0915}\u{094D}\u{0937}").len(), 1);
    }

    // provenance: derived: the short i is written before its consonant and stored after it, so the
    // consonant's glyph comes second.
    #[test]
    fn the_short_i_stands_before_its_consonant() {
        let ka = glyphs("\u{0915}");
        assert_eq!(glyphs("\u{0915}\u{093F}").last(), ka.last());
    }

    // provenance: derived: a Telugu name and the rupee sign each have a font; a Chinese letter has
    // none here, and is refused by name.
    #[test]
    fn a_letter_without_a_font_is_refused() {
        assert_eq!(
            check(
                "\u{0C24}\u{0C46}\u{0C32}\u{0C41}\u{0C17}\u{0C41} \u{20B9}",
                true
            ),
            Ok(())
        );
        let refused = check("Li \u{674E}", false).unwrap_err();
        let reason = refused.to_string();
        assert!(reason.contains('\u{674E}'), "{reason}");
    }
}
