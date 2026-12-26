//! Scoring a reading against what a person reads on the bill, the same way for every table.

#![allow(
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "test code: the tables it indexes are its own, and it prints them"
)]

use ledgerly_assist::ocr::{OcrOutput, OcrReading, read_bill_on};
use ledgerly_assist::{DraftDiscount, DraftItem, Transcribed};
use ledgerly_core::{Gstin, Paise};
use ledgerly_model::Masters;

use super::bills::{Bill, OWN, Row};

/// The confidence that keeps a value with no confirmation (`AI_CONFIDENCE_THRESHOLD_PERMILLE` of
/// `ledgerly-api`); below it the value waits for the person.
pub(crate) const KEPT: u16 = 700;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Score {
    pub(crate) printed: usize,
    pub(crate) right: usize,
    /// Of those right, how many still wait for the person.
    pub(crate) right_marked: usize,
    pub(crate) left_out: usize,
    pub(crate) wrong_marked: usize,
    pub(crate) wrong_unmarked: usize,
}

impl Score {
    pub(crate) fn add(&mut self, other: Score) {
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

pub(crate) fn measure(bill: &Bill, how: &str, r: &OcrReading) -> (Score, Vec<String>, Vec<String>) {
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
    t.field("cess", w.cess, &head(&["cess"]));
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

pub(crate) fn read(ocr: &OcrOutput) -> OcrReading {
    read_bill_on(
        ocr,
        &Masters::default(),
        &[Gstin::parse(OWN).unwrap()],
        Some(time::macros::date!(2027 - 03 - 31)),
    )
    .unwrap()
}

pub(crate) fn show(title: &str, rows: &[(String, Score)]) {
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
