//! Round s113: a tax head printed as 0.00 charges nothing. It is not `CGST is charged`, and it
//! gives no tax line and no ledger to create.
//!
//! provenance: derived. Every bill here is invented. 400.00 at IGST 18% is 72.00, or CGST 9% 36.00
//! and SGST 9% 36.00; either way the total is 472.00.

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill_on};
use ledgerly_core::{Gstin, Paise};
use ledgerly_model::Masters;
use time::macros::date;

/// The buyer's and the supplier's GSTINs, both invented, both of Karnataka (29).
const OWN: &str = "29ZZZZZ2222Z1ZA";
const SUPPLIER: &str = "GSTIN: 29ZZZZZ1111Z1ZG";
const ELSEWHERE: &str = "Place of Supply: Maharashtra (27)";
const HERE: &str = "Place of Supply: Karnataka (29)";

/// A bill with these totals: each label in one text, its figure apart from it.
fn read(place: &str, totals: &[(&str, &str)]) -> OcrReading {
    let mut lines = Vec::new();
    let mut put = |text: &str, x: u32, row: u32| {
        lines.push(OcrLine {
            page: 1,
            text: text.to_owned(),
            bbox: [
                x,
                60 + row * 26,
                7 * u32::try_from(text.chars().count()).unwrap(),
                12,
            ],
            confidence_permille: 900,
            tilt_permille: None,
        });
    };
    put("TAX INVOICE", 300, 0);
    put("Invoice No: KS/42", 60, 1);
    put("Date: 15/03/2026", 60, 2);
    put(SUPPLIER, 60, 3);
    put(place, 60, 4);
    for (row, (label, figure)) in (6_u32..).zip(totals) {
        put(label, 300, row);
        put(figure, 600, row);
    }
    let ocr = OcrOutput {
        doc_hash: "ab".repeat(32),
        lines,
    };
    let own = [Gstin::parse(OWN).unwrap()];
    read_bill_on(&ocr, &Masters::default(), &own, Some(date!(2026 - 12 - 26))).unwrap()
}

const INTER: [(&str, &str); 5] = [
    ("Taxable Value", "400.00"),
    ("CGST", "0.00"),
    ("SGST", "0.00"),
    ("IGST", "72.00"),
    ("Grand Total", "472.00"),
];

const WITHIN: [(&str, &str); 5] = [
    ("Taxable Value", "400.00"),
    ("CGST", "36.00"),
    ("SGST", "36.00"),
    ("IGST", "0.00"),
    ("Grand Total", "472.00"),
];

/// The draft's debit lines: name, paise and confidence.
fn lines(reading: &OcrReading) -> Vec<(&str, i64, u16)> {
    reading
        .draft
        .lines
        .iter()
        .map(|l| {
            (
                l.ledger_name.value.as_str(),
                l.amount.value.get(),
                l.amount.confidence_permille,
            )
        })
        .filter(|(name, ..)| ["Taxable Value", "CGST", "SGST", "IGST"].contains(name))
        .collect()
}

fn suggested_tax(reading: &OcrReading) -> Vec<&str> {
    reading
        .draft
        .create_ledgers
        .iter()
        .map(String::as_str)
        .filter(|name| name.contains("GST"))
        .collect()
}

fn refused<'a>(reading: &'a OcrReading, field: &str) -> Option<&'a str> {
    reading
        .rejected
        .iter()
        .find(|r| r.field == field)
        .map(|r| r.reason.as_str())
}

fn place(reading: &OcrReading) -> Option<(&str, u16)> {
    reading
        .draft
        .place_of_supply
        .as_ref()
        .map(|p| (p.value.as_str(), p.confidence_permille))
}

fn total(reading: &OcrReading) -> Option<(Paise, u16)> {
    reading
        .draft
        .document_total
        .as_ref()
        .map(|t| (t.value, t.confidence_permille))
}

#[test]
fn a_nil_central_tax_does_not_question_an_inter_state_place_of_supply() {
    let reading = read(ELSEWHERE, &INTER);
    assert_eq!(place(&reading), Some(("Maharashtra (27)", 900)));
    assert_eq!(refused(&reading, "place_of_supply"), None);
}

#[test]
fn an_inter_state_bill_suggests_a_ledger_for_the_integrated_tax_alone() {
    let reading = read(ELSEWHERE, &INTER);
    assert_eq!(
        lines(&reading),
        [
            ("Taxable Value", 40_000, 900),
            ("CGST", 0, 900),
            ("SGST", 0, 900),
            ("IGST", 7_200, 900)
        ]
    );
    assert_eq!(suggested_tax(&reading), ["IGST"]);
    // The sum of all that is printed still bears out the figures.
    assert_eq!(total(&reading), Some((Paise::new(47_200), 900)));
}

#[test]
fn a_bill_within_the_state_suggests_no_ledger_for_nil_integrated_tax() {
    let reading = read(HERE, &WITHIN);
    assert_eq!(place(&reading), Some(("Karnataka (29)", 900)));
    assert_eq!(refused(&reading, "place_of_supply"), None);
    assert_eq!(
        lines(&reading),
        [
            ("Taxable Value", 40_000, 900),
            ("CGST", 3_600, 900),
            ("SGST", 3_600, 900),
            ("IGST", 0, 900)
        ]
    );
    assert_eq!(suggested_tax(&reading), ["CGST", "SGST"]);
}

#[test]
fn a_bill_that_charges_nothing_keeps_its_nil_heads_and_suggests_no_ledger() {
    let reading = read(
        HERE,
        &[
            ("Taxable Value", "400.00"),
            ("CGST", "0.00"),
            ("SGST", "0.00"),
            ("IGST", "0.00"),
            ("Grand Total", "400.00"),
        ],
    );
    // The heads were printed and read: the screen must not say that they were not.
    assert_eq!(
        lines(&reading),
        [
            ("Taxable Value", 40_000, 900),
            ("CGST", 0, 900),
            ("SGST", 0, 900),
            ("IGST", 0, 900)
        ]
    );
    assert_eq!(suggested_tax(&reading), Vec::<&str>::new());
    assert_eq!(total(&reading), Some((Paise::new(40_000), 900)));
}

#[test]
fn central_tax_charged_to_another_state_is_still_questioned() {
    let reading = read(ELSEWHERE, &WITHIN);
    assert!(refused(&reading, "place_of_supply").is_some());
    assert_eq!(place(&reading), Some(("Maharashtra (27)", 0)));
}

#[test]
fn a_total_that_nil_heads_do_not_make_is_still_questioned() {
    let mut totals = INTER;
    totals[4] = ("Grand Total", "572.00");
    let reading = read(ELSEWHERE, &totals);
    assert!(refused(&reading, "document_total").is_some());
    assert_eq!(total(&reading), Some((Paise::new(57_200), 0)));
}

#[test]
fn a_head_that_was_not_read_is_not_nil() {
    let mut totals = INTER;
    totals[3] = ("IGST", "7Z.00");
    // Without the unread head the other figures make this total; nothing may be borne out by it.
    totals[4] = ("Grand Total", "400.00");
    let reading = read(ELSEWHERE, &totals);
    assert!(refused(&reading, "igst").is_some());
    assert_eq!(
        lines(&reading),
        [("Taxable Value", 40_000, 0), ("CGST", 0, 0), ("SGST", 0, 0)]
    );
    assert_eq!(total(&reading), Some((Paise::new(40_000), 0)));
}
