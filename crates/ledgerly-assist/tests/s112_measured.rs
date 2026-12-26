//! Round s112: the measured set. Thirty-one invented bills in ten layouts (`support::bills`, the
//! expected values written by hand beside each) are drawn, then read two ways: as PDFs with a
//! text layer, and as lines such as an OCR engine might return for photos of them, tilted, cut
//! and misread.
//!
//! These are drawn bills, not scans of real ones, and `ocrs` was not run on them: the figures
//! measure the bill reader, not the OCR engine. Run with `-- --nocapture` for the table.
//!
//! What must hold: **no value that is wrong is unmarked.** A wrong value is one that differs from
//! what a person reads there, or one read where the bill prints none.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod support;

use std::collections::BTreeMap;

use ledgerly_assist::bill_file::read_bill_file;
use ledgerly_assist::ocr::{OcrOutput, OcrReading, read_bill, read_bill_for};
use ledgerly_assist::{DraftDiscount, DraftItem, Transcribed};
use ledgerly_core::{CancelToken, Gstin, Paise};
use ledgerly_model::Masters;
use support::bills::{Bill, Drawn, Layout, OWN, Row, Want, all};
use support::draw::{PHOTOS, as_ocr, as_pdf, texts};

/// The confidence that keeps a value with no confirmation (`AI_CONFIDENCE_THRESHOLD_PERMILLE` of
/// `ledgerly-api`); below it the value waits for the person.
const KEPT: u16 = 700;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Score {
    printed: usize,
    right: usize,
    /// Of those right, how many still wait for the person.
    right_marked: usize,
    left_out: usize,
    wrong_marked: usize,
    wrong_unmarked: usize,
}

impl Score {
    fn add(&mut self, other: Score) {
        self.printed += other.printed;
        self.right += other.right;
        self.right_marked += other.right_marked;
        self.left_out += other.left_out;
        self.wrong_marked += other.wrong_marked;
        self.wrong_unmarked += other.wrong_unmarked;
    }
}

/// A value as read: its text in the form of `Want`, and whether it waits for the person.
type Got = Option<(String, bool)>;

fn got<T>(t: Option<&Transcribed<T>>, show: impl Fn(&T) -> String) -> Got {
    t.map(|t| (show(&t.value), t.confidence_permille < KEPT))
}

/// Paise as rupees with two decimals.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "passed to `got`, which shows a value by reference"
)]
fn rupees(p: &Paise) -> String {
    let v = p.get();
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", v.abs() / 100, v.abs() % 100)
}

struct Tally<'a> {
    score: Score,
    bill: &'a str,
    how: &'a str,
    notes: Vec<String>,
    left: Vec<String>,
}

impl Tally<'_> {
    fn field(&mut self, name: &str, want: &str, got: &Got) {
        if !want.is_empty() {
            self.score.printed += 1;
        }
        match got {
            None if want.is_empty() => {}
            None => {
                self.score.left_out += 1;
                self.left.push(format!(
                    "{} ({}): {name}, printed '{want}'",
                    self.bill, self.how
                ));
            }
            Some((value, marked)) if value == want => {
                self.score.right += 1;
                self.score.right_marked += usize::from(*marked);
            }
            Some((value, marked)) => {
                let slot = if *marked {
                    &mut self.score.wrong_marked
                } else {
                    &mut self.score.wrong_unmarked
                };
                *slot += 1;
                self.notes.push(format!(
                    "{} ({}): {name} is '{want}', read '{value}'{}",
                    self.bill,
                    self.how,
                    if *marked { "" } else { " AND NOT MARKED" }
                ));
            }
        }
    }

    fn item(&mut self, n: usize, want: &Row, item: Option<&DraftItem>) {
        let text = |t: Option<&Transcribed<String>>| got(t, String::clone);
        let read: [Got; 8] = item.map_or_else(Default::default, |i| {
            [
                text(Some(&i.name)),
                text(i.hsn.as_ref()),
                got(i.qty.as_ref(), |q| q.0.normalize().to_string()),
                text(i.unit.as_ref()),
                got(i.rate.as_ref(), |r| r.0.normalize().to_string()),
                got(i.discount.as_ref(), |d| match d {
                    DraftDiscount::Percent(p) => format!("{}%", p.0.normalize()),
                    DraftDiscount::Amount(a) => format!("Rs {}", rupees(a)),
                }),
                got(i.gst_rate.as_ref(), |r| r.0.normalize().to_string()),
                got(i.amount.as_ref(), rupees),
            ]
        });
        let names = [
            "name", "HSN", "quantity", "unit", "rate", "discount", "GST rate", "amount",
        ];
        for ((name, want), read) in names.iter().zip(want).zip(&read) {
            self.field(&format!("row {n} {name}"), want, read);
        }
    }
}

fn measure(bill: &Bill, how: &str, r: &OcrReading) -> (Score, Vec<String>, Vec<String>) {
    let (w, d) = (&bill.want, &r.draft);
    let mut t = Tally {
        score: Score::default(),
        bill: bill.drawn.number,
        how,
        notes: Vec::new(),
        left: Vec::new(),
    };
    let text = |t: Option<&Transcribed<String>>| got(t, String::clone);
    // A head's line carries its label as printed.
    let head = |names: &[&str]| -> Got {
        d.lines
            .iter()
            .find(|l| {
                let label = l.ledger_name.value.to_lowercase();
                names.iter().any(|n| label.contains(n))
            })
            .and_then(|l| got(Some(&l.amount), rupees))
    };
    t.field("number", w.number, &text(d.invoice_number.as_ref()));
    t.field("date", w.date, &got(d.date.as_ref(), ToString::to_string));
    t.field("GSTIN", w.gstin, &text(d.supplier_gstin.as_ref()));
    t.field("name", w.name, &text(d.party_name.as_ref()));
    t.field(
        "place of supply",
        w.place,
        &text(d.place_of_supply.as_ref()),
    );
    t.field("taxable value", w.taxable, &head(&["taxable"]));
    t.field("CGST", w.cgst, &head(&["cgst", "central"]));
    t.field("SGST", w.sgst, &head(&["sgst", "state tax"]));
    t.field("IGST", w.igst, &head(&["igst", "integrated"]));
    t.field("total tax", w.tax, &got(d.document_tax.as_ref(), rupees));
    t.field("round-off", w.round_off, &got(d.round_off.as_ref(), rupees));
    t.field("total", w.total, &got(d.document_total.as_ref(), rupees));

    // Each row wanted goes with the row read that shares its name or amount, in order; a row
    // left over was read where the bill has none.
    let mut left: Vec<&DraftItem> = d.items.iter().collect();
    for (n, want) in w.items.iter().enumerate() {
        let same = |i: &&DraftItem| {
            i.name.value == want[0]
                || i.amount
                    .as_ref()
                    .is_some_and(|a| rupees(&a.value) == want[7])
        };
        // Else the next one, when every row was read.
        let at = left
            .iter()
            .position(same)
            .or_else(|| (left.len() == w.items.len() - n).then_some(0));
        let item = at.map(|at| left.remove(at));
        t.item(n + 1, want, item);
    }
    for extra in left {
        t.item(99, &[""; 8], Some(extra));
    }
    (t.score, t.notes, t.left)
}

fn read(ocr: &OcrOutput) -> OcrReading {
    read_bill_for(ocr, &Masters::default(), &[Gstin::parse(OWN).unwrap()]).unwrap()
}

fn show(title: &str, rows: &[(String, Score)]) {
    println!("\n{title}\n");
    println!(
        "| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|");
    let mut all = Score::default();
    for (name, s) in rows {
        all.add(*s);
        line(name, *s);
    }
    line("**all**", all);
}

fn line(name: &str, s: Score) {
    println!(
        "| {name} | {} | {} ({}%) | {} | {} | {} | {} |",
        s.printed,
        s.right,
        s.right * 100 / s.printed.max(1),
        s.right_marked,
        s.left_out,
        s.wrong_marked,
        s.wrong_unmarked
    );
}

fn by_layout(scores: &BTreeMap<Layout, Score>) -> Vec<(String, Score)> {
    Layout::ALL
        .iter()
        .map(|(layout, name)| ((*name).to_owned(), scores[layout]))
        .collect()
}

#[test]
fn the_set_has_thirty_bills_and_three_of_each_layout() {
    let bills = all();
    assert!(bills.len() >= 30, "{}", bills.len());
    for (layout, name) in Layout::ALL {
        let count = bills.iter().filter(|b| b.layout == layout).count();
        assert!(count >= 3, "{name}: {count}");
    }
}

#[test]
fn pdfs_with_a_text_layer_give_nothing_wrong() {
    let mut scores: BTreeMap<Layout, Score> = BTreeMap::new();
    let mut notes = Vec::new();
    for bill in all() {
        let file = as_pdf(&texts(&bill));
        let ocr = read_bill_file(&file, &"ab".repeat(32), None, &CancelToken::new()).unwrap();
        let (score, wrong, left) = measure(&bill, "PDF", &read(&ocr));
        for l in left {
            println!("left out: {l}");
        }
        scores.entry(bill.layout).or_default().add(score);
        notes.extend(wrong);
        // The same without telling the reader which GSTIN is the company's own.
        let untold = read_bill(&ocr, &Masters::default()).unwrap();
        let (score, wrong, _) = measure(&bill, "PDF, own GSTIN not told", &untold);
        assert_eq!(score.wrong_unmarked, 0, "{wrong:#?}");
    }
    show("PDF with a text layer", &by_layout(&scores));
    for note in &notes {
        println!("{note}");
    }
    let mut total = Score::default();
    for s in scores.values() {
        total.add(*s);
    }
    assert_eq!(total.wrong_unmarked, 0, "{notes:#?}");
    // A floor under what was read when the set was made (570 of 576), so that a change that
    // reads less is seen.
    assert!(total.right >= 570, "{total:?}");
}

/// The three designs, with what a person reads on each.
#[allow(clippy::too_many_lines, reason = "one table of cases")]
fn designs() -> [(&'static [u8], Want); 3] {
    [
        (
            include_bytes!("fixtures/pdf/design-modern.pdf"),
            Want {
                number: "INV-000123",
                date: "2026-06-04",
                gstin: "32ZZZZZ1111Z1ZT",
                name: "Malabar Coir Works Pvt. Ltd.",
                place: "Karnataka (29)",
                taxable: "5580.00",
                round_off: "0.40",
                total: "5935.00",
                items: &[
                    ["Coir mat", "5702", "30", "pcs", "150", "", "5", "4500.00"],
                    ["Rope bundle", "5607", "12", "kg", "90", "", "12", "1080.00"],
                ],
                ..Want::default()
            },
        ),
        (
            include_bytes!("fixtures/pdf/design-trader.pdf"),
            Want {
                number: "A-1187",
                date: "2026-02-14",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "SHARAVATHI AGRO TRADERS",
                taxable: "15676.00",
                cgst: "240.00",
                sgst: "240.00",
                total: "16156.00",
                items: &[
                    [
                        "Urea 45 kg",
                        "3102",
                        "40",
                        "",
                        "240",
                        "Rs 0.00",
                        "",
                        "9600.00",
                    ],
                    ["Paddy seed", "1006", "100", "", "62", "2%", "", "6076.00"],
                ],
                ..Want::default()
            },
        ),
        (
            include_bytes!("fixtures/pdf/design-software.pdf"),
            Want {
                number: "PS/26-27/09",
                date: "2026-07-01",
                gstin: "37ZZZZZ1111Z1ZJ",
                name: "Pennar Software LLP",
                taxable: "12000.00",
                igst: "2160.00",
                total: "14160.00",
                // The number and the SAC are printed inside the description.
                items: &[[
                    "1. Billing software, yearly (HSN/SAC: 997331)",
                    "997331",
                    "1",
                    "",
                    "12000",
                    "",
                    "18",
                    "12000.00",
                ]],
                ..Want::default()
            },
        ),
    ]
}

/// Three bills in designs the reader was not written for: laid out in HTML after the reader and the
/// set above were finished, and printed by a browser (Chromium, 2026-12-26). One thing was changed
/// after seeing them read: `Rounding` became a label. The labels and tables above were chosen by whoever wrote the reader, so this row says more about a
/// bill it has not met. provenance: derived, copied by hand from the HTML beside each PDF.
#[test]
fn designs_the_reader_was_not_written_for_give_nothing_wrong() {
    let mut rows = Vec::new();
    for (file, want) in designs() {
        let ocr = read_bill_file(file, &"ab".repeat(32), None, &CancelToken::new()).unwrap();
        let bill = Bill {
            layout: Layout::TwoColumnHead,
            drawn: Drawn {
                number: want.number,
                ..Drawn::default()
            },
            want,
        };
        let (score, wrong, left) = measure(&bill, "PDF", &read(&ocr));
        for l in left {
            println!("left out: {l}");
        }
        assert_eq!(score.wrong_unmarked, 0, "{wrong:#?}");
        rows.push((bill.drawn.number.to_owned(), score));
    }
    show("PDFs in designs the reader was not written for", &rows);
}

#[test]
fn simulated_photos_give_nothing_wrong_that_is_not_marked() {
    let mut scores: BTreeMap<Layout, Score> = BTreeMap::new();
    let mut photos: Vec<(String, Score)> = Vec::new();
    let mut notes = Vec::new();
    for photo in PHOTOS {
        let mut of_photo = Score::default();
        for (n, bill) in all().iter().enumerate() {
            let ocr = as_ocr(&texts(bill), photo, u64::try_from(n).unwrap());
            let (score, wrong, left) = measure(bill, photo.name, &read(&ocr));
            if photo.name == "clean" {
                for l in left {
                    println!("left out: {l}");
                }
            }
            scores.entry(bill.layout).or_default().add(score);
            of_photo.add(score);
            notes.extend(wrong);
        }
        photos.push((photo.name.to_owned(), of_photo));
    }
    show("Simulated OCR lines, by layout", &by_layout(&scores));
    show("Simulated OCR lines, by photo", &photos);
    for note in &notes {
        println!("{note}");
    }
    let unmarked: usize = scores.values().map(|s| s.wrong_unmarked).sum();
    assert_eq!(unmarked, 0, "{notes:#?}");
}
