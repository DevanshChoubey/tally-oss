//! Drawing PDFs for the tests, without the reader's own code: a small writer of the file format.

#![allow(dead_code, reason = "each test file uses its own part")]
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Write as _;

pub(crate) mod bills;
pub(crate) mod draw;
pub(crate) mod measure;
pub(crate) mod unseen;

/// A PDF being written: numbered objects, then the index of where each begins.
#[derive(Default)]
pub(crate) struct Pdf {
    objects: Vec<Vec<u8>>,
}

impl Pdf {
    /// Adds an object and gives its number.
    pub(crate) fn add(&mut self, body: impl Into<Vec<u8>>) -> usize {
        self.objects.push(body.into());
        self.objects.len()
    }

    pub(crate) fn set(&mut self, number: usize, body: impl Into<Vec<u8>>) {
        *self.objects.get_mut(number - 1).unwrap() = body.into();
    }

    pub(crate) fn stream(&mut self, dict: &str, data: &[u8]) -> usize {
        let mut body = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.add(body)
    }

    pub(crate) fn finish(&self, root: usize) -> Vec<u8> {
        let mut out = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut places = Vec::new();
        for (n, body) in self.objects.iter().enumerate() {
            places.push(out.len());
            out.extend(format!("{} 0 obj\n", n + 1).bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let index = out.len();
        let count = places.len() + 1;
        let mut tail = format!("xref\n0 {count}\n0000000000 65535 f \n");
        for place in places {
            writeln!(tail, "{place:010} 00000 n ").unwrap();
        }
        write!(
            tail,
            "trailer\n<< /Size {count} /Root {root} 0 R >>\nstartxref\n{index}\n%%EOF\n"
        )
        .unwrap();
        out.extend(tail.bytes());
        out
    }
}

/// How wide the fonts below make every letter, in thousandths of the size.
pub(crate) const LETTER: u32 = 500;

/// A page: its instructions, an extra piece of its dictionary, and its named pictures and forms.
#[derive(Default, Clone)]
pub(crate) struct Page {
    pub(crate) content: Vec<u8>,
    pub(crate) extra: String,
    pub(crate) objects: Vec<(String, String, Vec<u8>)>,
}

impl Page {
    /// Text with its left edge at `x` and its line at `y`, in points from the top left of a page
    /// 595 by 842. Letters outside Latin go through the second font, code by code.
    pub(crate) fn text(&mut self, x: u32, y: u32, size: u32, text: &str) {
        let mut at = x * 1000;
        for (latin, part) in parts(text) {
            let count = u32::try_from(part.chars().count()).unwrap();
            let (font, shown) = if latin {
                let mut hex = String::new();
                for c in part.chars() {
                    // WinAnsi has no rupee sign; `mod.rs` maps the unused code 0x81 to it.
                    let code = if c == '\u{20b9}' { 0x81 } else { u32::from(c) };
                    write!(hex, "{code:02X}").unwrap();
                }
                ("F1", hex)
            } else {
                let hex = part.chars().fold(String::new(), |mut hex, c| {
                    write!(hex, "{:04X}", u32::from(c)).unwrap();
                    hex
                });
                ("F2", hex)
            };
            let left = format!("{}.{:03}", at / 1000, at % 1000);
            let down = 842 - y;
            let op = format!("BT /{font} {size} Tf 1 0 0 1 {left} {down} Tm <{shown}> Tj ET\n");
            self.content.extend(op.bytes());
            at += count * LETTER * size;
        }
    }

    pub(crate) fn raw(&mut self, instructions: &str) {
        self.content.extend(instructions.bytes());
        self.content.push(b'\n');
    }
}

/// Splits a text into stretches of Latin and other letters.
fn parts(text: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    for c in text.chars() {
        let latin = u32::from(c) < 256 || c == '\u{20b9}';
        match out.last_mut() {
            Some((kind, part)) if *kind == latin => part.push(c),
            _ => out.push((latin, c.to_string())),
        }
    }
    out
}

/// Writes the pages as a PDF with two fonts: `F1`, `WinAnsiEncoding` with a map for the rupee sign, and
/// `F2`, two-byte codes with a map to Devanagari.
pub(crate) fn pdf(pages: &[Page]) -> Vec<u8> {
    let mut file = Pdf::default();
    let root = file.add("");
    let tree = file.add("");
    let rupee = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
        1 begincodespacerange\n<00> <FF>\nendcodespacerange\n\
        1 beginbfchar\n<81> <20B9>\nendbfchar\nendcmap end end\n";
    let rupee = file.stream("", rupee.as_bytes());
    let widths = vec![LETTER.to_string(); 224].join(" ");
    let latin = file.add(format!(
        "<< /Type /Font /Subtype /TrueType /BaseFont /Drawn /Encoding /WinAnsiEncoding \
         /FirstChar 32 /LastChar 255 /Widths [{widths}] /ToUnicode {rupee} 0 R >>"
    ));
    let hindi = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
        1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n\
        1 beginbfrange\n<0900> <097F> <0900>\nendbfrange\nendcmap end end\n";
    let hindi = file.stream("", hindi.as_bytes());
    let under = file.add(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /DrawnHindi /DW {LETTER} \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> >>"
    ));
    let other = file.add(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /DrawnHindi /Encoding /Identity-H \
         /DescendantFonts [{under} 0 R] /ToUnicode {hindi} 0 R >>"
    ));
    let mut kids = String::new();
    for page in pages {
        let content = file.stream("", &page.content);
        let mut named = String::new();
        for (name, dict, data) in &page.objects {
            let n = file.stream(dict, data);
            write!(named, "/{name} {n} 0 R ").unwrap();
        }
        let n = file.add(format!(
            "<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 595 842] {} /Contents {content} 0 R \
             /Resources << /Font << /F1 {latin} 0 R /F2 {other} 0 R >> /XObject << {named} >> >> >>",
            page.extra
        ));
        write!(kids, "{n} 0 R ").unwrap();
    }
    file.set(root, format!("<< /Type /Catalog /Pages {tree} 0 R >>"));
    file.set(
        tree,
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()),
    );
    file.finish(root)
}
