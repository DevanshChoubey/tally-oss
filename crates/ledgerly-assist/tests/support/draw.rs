//! Draws the bills of the measured set in their layouts: as PDF pages, and as the lines an OCR
//! engine might return for a photo of them.

#![allow(
    clippy::indexing_slicing,
    reason = "test code: the tables it indexes are its own"
)]

use std::fmt::Write as _;

use ledgerly_assist::ocr::{OcrLine, OcrOutput};

use super::bills::{Bill, Drawn, Layout, OWN};
use super::{Page, pdf};

/// A text on a page: its left edge and line in points, and its size. Letters are half the size
/// wide.
#[derive(Debug, Clone)]
pub(crate) struct Text {
    page: u32,
    x: u32,
    y: u32,
    size: u32,
    /// Set to end at `x + width`, where a font of other widths must still end.
    ends: bool,
    words: String,
}

#[derive(Default)]
struct Sheet {
    texts: Vec<Text>,
    page: u32,
}

fn width(text: &str, size: u32) -> u32 {
    u32::try_from(text.chars().count()).unwrap() * size / 2
}

const SIZE: u32 = 9;

impl Sheet {
    fn put(&mut self, x: u32, y: u32, text: &str) {
        self.sized(x, y, SIZE, text);
    }

    fn sized(&mut self, x: u32, y: u32, size: u32, text: &str) {
        self.add((x, y), size, text, false);
    }

    fn add(&mut self, (x, y): (u32, u32), size: u32, text: &str, ends: bool) {
        if !text.is_empty() {
            self.texts.push(Text {
                page: self.page,
                x,
                y,
                size,
                ends,
                words: text.to_owned(),
            });
        }
    }

    /// Text that ends at `right`.
    fn to(&mut self, right: u32, y: u32, text: &str) {
        self.add((right - width(text, SIZE), y), SIZE, text, true);
    }

    fn title(&mut self, text: &str) {
        self.sized(298 - width(text, 12) / 2, 36, 12, text);
    }
}

/// A column of an item table: heading, edge, whether the edge is the right one, and which part
/// of the row it prints.
type Column = (&'static str, u32, bool, usize);

const GOODS: &[Column] = &[
    ("Sl", 30, false, 8),
    ("Description of Goods", 52, false, 0),
    ("HSN/SAC", 218, false, 1),
    ("Qty", 310, true, 2),
    ("Unit", 322, false, 3),
    ("Rate", 400, true, 4),
    ("Disc. %", 446, true, 5),
    ("GST %", 488, true, 6),
    ("Taxable Value", 566, true, 7),
];
const PLAIN_DISCOUNT: &[Column] = &[
    ("Sl", 30, false, 8),
    ("Description of Goods", 52, false, 0),
    ("HSN/SAC", 218, false, 1),
    ("Qty", 310, true, 2),
    ("Unit", 322, false, 3),
    ("Rate", 400, true, 4),
    ("Disc.", 446, true, 5),
    ("GST %", 488, true, 6),
    ("Taxable Value", 566, true, 7),
];
const RATES: &[Column] = &[
    ("S.No.", 30, false, 8),
    ("Description", 62, false, 0),
    ("HSN", 230, false, 1),
    ("Quantity", 340, true, 2),
    ("Per", 352, false, 3),
    ("Rate (Rs.)", 440, true, 4),
    ("GST Rate", 494, true, 6),
    ("Amount (Rs.)", 566, true, 7),
];
const INTER: &[Column] = &[
    ("Sl", 30, false, 8),
    ("Item", 52, false, 0),
    ("HSN", 180, false, 1),
    ("Qty", 240, true, 2),
    ("Unit", 252, false, 3),
    ("Rate", 320, true, 4),
    ("Taxable Value", 400, true, 7),
    ("GST %", 440, true, 6),
    ("IGST", 500, true, 9),
    ("Total", 566, true, 10),
];
const SUPPLY: &[Column] = &[
    ("No.", 30, false, 8),
    ("Particulars", 60, false, 0),
    ("HSN", 260, false, 1),
    ("Qty", 340, true, 2),
    ("Unit", 356, false, 3),
    ("Rate", 460, true, 4),
    ("Amount", 566, true, 7),
];
const SERVICE: &[Column] = &[
    ("Sl", 30, false, 8),
    ("Description of Services", 60, false, 0),
    ("SAC", 330, false, 1),
    ("GST %", 440, true, 6),
    ("Amount", 566, true, 7),
];
const HINDI: &[Column] = &[
    ("क्र. / Sl", 24, false, 8),
    ("विवरण / Particulars", 76, false, 0),
    ("एचएसएन / HSN", 220, false, 1),
    ("मात्रा / Qty", 348, true, 2),
    ("Unit", 360, false, 3),
    ("दर / Rate", 440, true, 4),
    ("GST %", 488, true, 6),
    ("राशि / Amount", 566, true, 7),
];

/// Draws the headings; gives the line under them.
fn headings(sheet: &mut Sheet, columns: &[Column], y: u32) -> u32 {
    for (heading, edge, right, _) in columns {
        if *right {
            sheet.to(*edge, y, heading);
        } else {
            sheet.put(*edge, y, heading);
        }
    }
    y + 16
}

/// Draws item rows from the `from`th; gives the line under them.
fn rows(
    sheet: &mut Sheet,
    drawn: &Drawn,
    columns: &[Column],
    from: usize,
    to: usize,
    y: u32,
) -> u32 {
    let mut y = y;
    for (n, row) in drawn.items.iter().enumerate().take(to).skip(from) {
        let number = (n + 1).to_string();
        let own_totals = drawn.totals.get(n).copied().unwrap_or(("", ""));
        let mut wrapped = 0;
        for (_, edge, right, part) in columns {
            let text = match part {
                8 => number.as_str(),
                9 => own_totals.0,
                10 => own_totals.1,
                part => row[*part],
            };
            for (line, words) in text.split('|').enumerate() {
                let line = u32::try_from(line).unwrap();
                wrapped = wrapped.max(line);
                if *right {
                    sheet.to(*edge, y + 11 * line, words);
                } else {
                    sheet.put(*edge, y + 11 * line, words);
                }
            }
        }
        y += 15 + 11 * wrapped;
    }
    y
}

/// The letterhead at the left, number and date at the right, the buyer under them.
fn head(sheet: &mut Sheet, d: &Drawn, number: &str, date: &str) {
    sheet.title(d.title);
    sheet.sized(30, 62, 12, d.name);
    sheet.put(30, 76, d.address);
    if !d.gstin.is_empty() {
        sheet.put(30, 88, &format!("GSTIN: {}", d.gstin));
    }
    sheet.put(380, 76, &format!("{number}: {}", d.number));
    sheet.put(380, 88, &format!("{date}: {}", d.date));
}

fn buyer(sheet: &mut Sheet, d: &Drawn, heading: &str, y: u32) -> u32 {
    sheet.put(30, y, heading);
    sheet.put(30, y + 12, "Meena Stores");
    sheet.put(30, y + 24, "4, Hill Street, Dharwad 580001");
    sheet.put(30, y + 36, &format!("GSTIN: {OWN}"));
    if !d.place.is_empty() {
        sheet.put(30, y + 48, &format!("Place of Supply: {}", d.place));
    }
    y + 66
}

/// The totals under each other at the right: labels to the left of the figures.
fn totals(sheet: &mut Sheet, d: &Drawn, y: u32) -> u32 {
    let mut y = y + 8;
    for (label, figure) in d.totals {
        sheet.put(340, y, label);
        sheet.to(566, y, figure);
        y += 14;
    }
    sheet.put(30, y + 10, "Amount in words: as above");
    sheet.put(400, y + 30, &format!("For {}", d.name));
    sheet.put(400, y + 60, "Authorised Signatory");
    y
}

fn labels_left(sheet: &mut Sheet, d: &Drawn) {
    sheet.title(d.title);
    let mut lines = vec![
        format!("Supplier: {}", d.name),
        format!("GSTIN: {}", d.gstin),
        format!("Invoice No: {}", d.number),
        format!("Date: {}", d.date),
    ];
    if !d.place.is_empty() {
        lines.push(format!("Place of Supply: {}", d.place));
    }
    lines.push(format!("Buyer GSTIN: {OWN}"));
    lines.extend(d.totals.iter().map(|(l, f)| format!("{l}: {f}")));
    for (n, line) in lines.iter().enumerate() {
        sheet.put(40, 70 + 18 * u32::try_from(n).unwrap(), line);
    }
}

fn amounts_right(sheet: &mut Sheet, d: &Drawn) {
    head(sheet, d, "Invoice No.", "Date");
    let mut y = buyer(sheet, d, "Billed To:", 116) + 20;
    for (label, figure) in d.totals {
        sheet.put(40, y, label);
        sheet.to(560, y, figure);
        y += 18;
    }
}

/// A grid of headings with their values under them, and an order's number and date beside.
fn two_column_head(sheet: &mut Sheet, d: &Drawn) {
    sheet.title(d.title);
    sheet.sized(30, 62, 11, d.name);
    sheet.put(30, 76, d.address);
    sheet.put(30, 88, &format!("GSTIN/UIN: {}", d.gstin));
    for (x, y, label, value) in [
        (310, 62, "Invoice No.", d.number),
        (450, 62, "Dated", d.date),
        (310, 92, "Delivery Note", ""),
        (450, 92, "Mode/Terms of Payment", "30 Days"),
        (310, 122, "Buyer's Order No.", "PO-77"),
        (450, 122, "Dated", "1-Jan-2026"),
    ] {
        sheet.put(x, y, label);
        sheet.put(x, y + 12, value);
    }
    sheet.put(30, 112, "Buyer (Bill to)");
    sheet.put(30, 124, "Meena Stores");
    sheet.put(30, 136, "4, Hill Street, Dharwad 580001");
    sheet.put(30, 148, &format!("GSTIN/UIN: {OWN}"));
    sheet.put(30, 160, &format!("Place of Supply : {}", d.place));
    let y = headings(sheet, GOODS, 190);
    let y = rows(sheet, d, GOODS, 0, d.items.len(), y);
    totals(sheet, d, y);
}

fn several_rates(sheet: &mut Sheet, d: &Drawn) {
    head(sheet, d, "Bill No.", "Bill Date");
    let y = buyer(sheet, d, "Details of Receiver (Billed to)", 116);
    let y = headings(sheet, RATES, y + 10);
    let y = rows(sheet, d, RATES, 0, d.items.len(), y);
    let y = totals(sheet, d, y) + 90;
    // The heading of the summary in two rows: a head over its rate and amount.
    for (right, upper, lower) in [
        (90, "HSN/SAC", ""),
        (180, "Taxable Value", ""),
        (285, "CGST", ""),
        (255, "", "Rate"),
        (320, "", "Amount"),
        (415, "SGST", ""),
        (385, "", "Rate"),
        (450, "", "Amount"),
        (566, "Total Tax Amount", ""),
    ] {
        sheet.to(right, y, upper);
        sheet.to(right, y + 12, lower);
    }
    for (n, row) in d.summary.iter().enumerate() {
        let y = y + 28 + 14 * u32::try_from(n).unwrap();
        for (right, text) in [90, 180, 255, 320, 385, 450, 566].into_iter().zip(row) {
            sheet.to(right, y, text);
        }
    }
}

fn inter_state(sheet: &mut Sheet, d: &Drawn) {
    head(sheet, d, "Tax Invoice No", "Invoice Date");
    let y = buyer(sheet, d, "Consignee (Ship to)", 116);
    let y = headings(sheet, INTER, y + 10);
    let y = rows(sheet, d, INTER, 0, d.items.len(), y) + 4;
    let (tax, total) = d.totals.last().copied().unwrap();
    sheet.put(52, y, "Total");
    sheet.to(400, y, d.summary[0][0]);
    sheet.to(500, y, tax);
    sheet.to(566, y, total);
    sheet.put(400, y + 40, &format!("For {}", d.name));
}

fn bill_of_supply(sheet: &mut Sheet, d: &Drawn) {
    head(sheet, d, "Bill No", "Date");
    sheet.sized(
        130,
        48,
        7,
        "Composition taxable person, not eligible to collect tax on supplies",
    );
    // A supplier with no GSTIN writes to the buyer in words the reader does not know.
    let heading = if d.gstin.is_empty() {
        "M/s."
    } else {
        "Customer"
    };
    let y = buyer(sheet, d, heading, 116);
    let y = headings(sheet, SUPPLY, y + 10);
    let y = rows(sheet, d, SUPPLY, 0, d.items.len(), y) + 4;
    let (label, figure) = d.totals[0];
    sheet.put(60, y, label);
    sheet.to(566, y, figure);
}

fn service(sheet: &mut Sheet, d: &Drawn) {
    head(sheet, d, "Invoice Number", "Invoice Date");
    let y = buyer(sheet, d, "Invoice To", 116);
    let y = headings(sheet, SERVICE, y + 10);
    let y = rows(sheet, d, SERVICE, 0, d.items.len(), y);
    totals(sheet, d, y);
}

fn discount(sheet: &mut Sheet, d: &Drawn) {
    head(sheet, d, "Inv. No.", "Inv. Date");
    let y = buyer(sheet, d, "Ship To", 116);
    let percent = d.items.iter().any(|r| r[5].ends_with('%'));
    let columns = if percent { GOODS } else { PLAIN_DISCOUNT };
    let y = headings(sheet, columns, y + 10);
    let y = rows(sheet, d, columns, 0, d.items.len(), y);
    totals(sheet, d, y);
}

fn hindi(sheet: &mut Sheet, d: &Drawn) {
    // One of the three prints its labels in Hindi alone.
    let (number, date) = if d.totals.iter().any(|(l, _)| *l == "कुल योग") {
        ("चालान संख्या", "दिनांक")
    } else {
        ("चालान संख्या / Invoice No", "दिनांक / Date")
    };
    head(sheet, d, number, date);
    let y = buyer(sheet, d, "ग्राहक / Customer", 116);
    let y = headings(sheet, HINDI, y + 10);
    let y = rows(sheet, d, HINDI, 0, d.items.len(), y);
    totals(sheet, d, y);
}

fn multi_page(sheet: &mut Sheet, d: &Drawn) {
    let repeats = d.summary.first().map_or("", |r| r[0]);
    let cut = match repeats {
        "heading" => 3,
        "totals" => d.items.len(),
        _ => 2,
    };
    head(sheet, d, "Invoice No", "Invoice Date");
    let y = buyer(sheet, d, "Bill To", 116);
    let y = headings(sheet, GOODS, y + 10);
    let y = rows(sheet, d, GOODS, 0, cut, y);
    if repeats == "heading" {
        sheet.put(52, y + 4, "Carried forward");
        sheet.to(566, y + 4, d.summary[0][1]);
    }
    sheet.put(270, 820, "Page 1 of 2");
    sheet.page = 2;
    let mut y = 60;
    if repeats == "heading" {
        head(sheet, d, "Invoice No", "Invoice Date");
        y = headings(sheet, GOODS, 120);
    }
    let y = rows(sheet, d, GOODS, cut, d.items.len(), y);
    totals(sheet, d, y);
    sheet.put(270, 820, "Page 2 of 2");
}

/// The texts of a bill, where its layout puts them.
pub(crate) fn texts(bill: &Bill) -> Vec<Text> {
    let mut sheet = Sheet {
        page: 1,
        ..Sheet::default()
    };
    let d = &bill.drawn;
    match bill.layout {
        Layout::LabelsLeft => labels_left(&mut sheet, d),
        Layout::AmountsRight => amounts_right(&mut sheet, d),
        Layout::TwoColumnHead => two_column_head(&mut sheet, d),
        Layout::SeveralRates => several_rates(&mut sheet, d),
        Layout::InterState => inter_state(&mut sheet, d),
        Layout::BillOfSupply => bill_of_supply(&mut sheet, d),
        Layout::Service => service(&mut sheet, d),
        Layout::DiscountRoundOff => discount(&mut sheet, d),
        Layout::HindiEnglish => hindi(&mut sheet, d),
        Layout::MultiPage => multi_page(&mut sheet, d),
    }
    sheet.texts
}

/// The bill as a PDF with a text layer.
pub(crate) fn as_pdf(texts: &[Text]) -> Vec<u8> {
    let last = texts.iter().map(|t| t.page).max().unwrap();
    let pages: Vec<Page> = (1..=last)
        .map(|n| {
            let mut page = Page::default();
            for t in texts.iter().filter(|t| t.page == n) {
                page.text(t.x, t.y, t.size, &t.words);
            }
            page
        })
        .collect();
    pdf(&pages)
}

/// Each page of the bill as an SVG in points, for a browser to draw in an ordinary font.
pub(crate) fn as_svg(texts: &[Text]) -> Vec<String> {
    let last = texts.iter().map(|t| t.page).max().unwrap();
    (1..=last)
        .map(|n| {
            let mut out = "<svg xmlns='http://www.w3.org/2000/svg' width='595' height='842' \
                 viewBox='0 0 595 842'><rect width='595' height='842' fill='white'/>\n"
                .to_owned();
            for t in texts.iter().filter(|t| t.page == n) {
                let (x, anchor) = if t.ends {
                    (t.x + width(&t.words, t.size), "end")
                } else {
                    (t.x, "start")
                };
                let words = t.words.replace('&', "&amp;").replace('<', "&lt;");
                writeln!(
                    out,
                    "<text x='{x}' y='{}' font-size='{}' text-anchor='{anchor}' \
                     font-family='Liberation Sans, sans-serif'>{words}</text>",
                    t.y, t.size
                )
                .unwrap();
            }
            out.push_str("</svg>\n");
            out
        })
        .collect()
}

/// What a photo and an OCR engine do to a page.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Photo {
    pub(crate) name: &'static str,
    /// Thousandths of tilt.
    pub(crate) tilt: i64,
    /// Of 1,000 word spaces, how many cut the line in two.
    pub(crate) cuts: u64,
    /// Of 1,000 characters, how many are misread.
    pub(crate) misreads: u64,
}

pub(crate) const PHOTOS: [Photo; 6] = [
    Photo {
        name: "clean",
        tilt: 0,
        cuts: 0,
        misreads: 0,
    },
    Photo {
        name: "tilted 1.1 degrees",
        tilt: 20,
        cuts: 0,
        misreads: 0,
    },
    Photo {
        name: "tilted 2 degrees back",
        tilt: -35,
        cuts: 0,
        misreads: 0,
    },
    Photo {
        name: "lines cut",
        tilt: 0,
        cuts: 400,
        misreads: 0,
    },
    Photo {
        name: "1% misread",
        tilt: 0,
        cuts: 0,
        misreads: 10,
    },
    Photo {
        name: "all of it, 3% misread",
        tilt: 12,
        cuts: 300,
        misreads: 30,
    },
];

/// A fixed sequence of numbers (a linear congruential generator, Knuth's MMIX constants).
struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }
}

/// What a character is typically misread as: a look-alike letter, another digit, or nothing.
fn misread(c: char, dice: &mut Dice) -> Option<char> {
    let like = match c {
        '0' => ['O', '8', '6'],
        '1' => ['l', '7', 'I'],
        '3' => ['8', '5', 'B'],
        '5' => ['S', '6', '3'],
        '6' => ['8', '5', 'G'],
        '8' => ['B', '3', '6'],
        '9' => ['4', '7', 'g'],
        '.' => [',', ' ', '.'],
        ',' => ['.', ' ', '.'],
        'O' => ['0', 'Q', 'D'],
        'I' => ['1', 'l', 'T'],
        'l' => ['1', 'I', 'i'],
        'S' => ['5', '8', 's'],
        'G' => ['C', '6', 'O'],
        'e' => ['c', 'o', 'e'],
        ':' => ['.', ';', 'i'],
        other => [other, other, 'x'],
    };
    match dice.roll(4) {
        3 => None,
        n => like.get(usize::try_from(n).unwrap()).copied(),
    }
}

/// The lines an OCR engine might return for a photo of the bill at three pixels to the point.
/// The engine reads Latin letters only: a Hindi word comes back as Latin letters that mean
/// nothing.
pub(crate) fn as_ocr(texts: &[Text], photo: Photo, seed: u64) -> OcrOutput {
    let mut dice = Dice(seed.wrapping_mul(7919).wrapping_add(17));
    let mut lines = Vec::new();
    for t in texts {
        let letter = i64::from(t.size) * 3 / 2;
        let mut left = i64::from(t.x) * 3;
        let mut part = String::new();
        let mut at = left;
        let mut parts: Vec<(i64, String)> = Vec::new();
        for c in t.words.chars() {
            if c == ' ' && !part.is_empty() && dice.roll(1000) < photo.cuts {
                parts.push((left, std::mem::take(&mut part)));
                left = at + letter;
            } else if dice.roll(1000) < photo.misreads {
                part.extend(misread(c, &mut dice));
            } else if u32::from(c) >= 0x900 {
                let junk = ['u', 'T', 'q', 'R'];
                part.push(junk[usize::try_from(dice.roll(4)).unwrap()]);
            } else {
                part.push(c);
            }
            at += letter;
        }
        parts.push((left, part));
        for (x, text) in parts {
            if text.trim().is_empty() {
                continue;
            }
            let wide = letter * i64::try_from(text.chars().count()).unwrap();
            // `ocrs` boxes the letters themselves: lower without a tail (19 pixels against 24 on
            // the bills drawn at 200 dots to the inch).
            let tails = |c: char| "gjpqy(),@/".contains(c);
            let tall = i64::from(t.size) * 3;
            let high = if text.contains(tails) {
                tall
            } else {
                tall * 4 / 5
            };
            // A box is the upright one around text that leans.
            let lean = |x: i64| x * photo.tilt / 1000;
            let base = i64::from(t.y) * 3 - tall * 4 / 5 + 120;
            let shake = i64::try_from(dice.roll(3)).unwrap() - 1;
            let top = base + lean(x).min(lean(x + wide)) + shake;
            let bottom = base + high + lean(x).max(lean(x + wide)) + shake;
            lines.push(OcrLine {
                page: t.page,
                text,
                bbox: [x, top, wide, bottom - top].map(|v| u32::try_from(v).unwrap()),
                confidence_permille: 0,
                tilt_permille: None,
            });
        }
    }
    OcrOutput {
        doc_hash: "ab".repeat(32),
        lines,
    }
}
