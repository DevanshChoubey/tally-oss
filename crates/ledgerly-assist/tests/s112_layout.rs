//! Round s112: reading a bill from where its text stands, not only from `Label value` lines.
//!
//! provenance: derived. `bill-right` is a drawn bill of an invented supplier (its PNG is beside
//! the recorded `ocrs` output); its figures were typed into the drawing and are labelled here by
//! reading the picture: 15,000.00 + 1,350.00 + 1,350.00 = 17,700.00. Every other bill below is
//! drawn in this file from the lines given, so the expected value is the text a line above it.
//! GSTINs are `ledgerly-core`'s test vectors (see `a3_ocr.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill, read_bill_for};
use ledgerly_core::{Gstin, Paise};
use ledgerly_model::Masters;
use time::macros::date;

const SUPPLIER: &str = "29ABCDE1234F1ZW";
const BUYER: &str = "07AAACL0000A1ZP";

/// Lines as `(text, x, y)`: letters 10 wide and 20 high.
fn at(lines: &[(&str, u32, u32)]) -> OcrOutput {
    OcrOutput {
        doc_hash: "ab".repeat(32),
        lines: lines
            .iter()
            .map(|(text, x, y)| OcrLine {
                page: 1,
                text: (*text).to_owned(),
                bbox: [
                    *x,
                    *y,
                    10 * u32::try_from(text.chars().count()).unwrap(),
                    20,
                ],
                confidence_permille: 900,
                tilt_permille: None,
            })
            .collect(),
    }
}

fn read(lines: &[(&str, u32, u32)]) -> OcrReading {
    read_bill(&at(lines), &Masters::default()).unwrap()
}

fn total(r: &OcrReading) -> Option<i64> {
    r.draft.document_total.as_ref().map(|t| t.value.get())
}

fn number(r: &OcrReading) -> Option<&str> {
    r.draft.invoice_number.as_ref().map(|t| t.value.as_str())
}

fn gstin(r: &OcrReading) -> Option<&str> {
    r.draft.supplier_gstin.as_ref().map(|t| t.value.as_str())
}

fn name(r: &OcrReading) -> Option<&str> {
    r.draft.party_name.as_ref().map(|t| t.value.as_str())
}

/// The draft line of a label: its amount in paise.
fn line_of(r: &OcrReading, label: &str) -> Option<i64> {
    r.draft
        .lines
        .iter()
        .find(|l| l.ledger_name.value == label)
        .map(|l| l.amount.value.get())
}

fn rejected(r: &OcrReading, field: &str) -> bool {
    r.rejected.iter().any(|x| x.field == field)
}

#[test]
fn the_recorded_bill_with_its_amounts_on_the_right_reads() {
    let ocr: OcrOutput =
        serde_json::from_str(include_str!("fixtures/ocrs/bill-right.ocrs.json")).unwrap();
    let r = read_bill(&ocr, &Masters::default()).unwrap();
    assert_eq!(number(&r), Some("KS/2026/0042"));
    assert_eq!(r.draft.date.as_ref().unwrap().value, date!(2026 - 03 - 15));
    assert_eq!(line_of(&r, "Taxable Value"), Some(1_500_000));
    assert_eq!(line_of(&r, "CGST"), Some(135_000));
    assert_eq!(line_of(&r, "SGST"), Some(135_000));
    assert_eq!(
        r.draft.document_tax.as_ref().unwrap().value,
        Paise::new(270_000)
    );
    assert_eq!(total(&r), Some(1_770_000));
    assert!(r.rejected.is_empty(), "{:?}", r.rejected);
}

#[test]
fn a_heading_over_its_value_reads() {
    let r = read(&[
        ("Invoice No.", 40, 100),
        ("Dated", 400, 100),
        ("KS/42", 40, 125),
        ("15-Mar-2026", 400, 125),
    ]);
    assert_eq!(number(&r), Some("KS/42"));
    assert_eq!(r.draft.date.as_ref().unwrap().value, date!(2026 - 03 - 15));
}

#[test]
fn two_values_beside_one_label_are_not_chosen_between() {
    let r = read(&[
        ("Grand Total", 40, 100),
        ("100", 300, 100),
        ("17,700.00", 600, 100),
    ]);
    assert_eq!(total(&r), None);
    assert!(rejected(&r, "document_total"));
}

#[test]
fn a_figure_split_by_the_reader_is_not_half_read() {
    // 17,700.00 cut into "17," and "700.00" with a wide space between them.
    let r = read(&[
        ("Grand Total", 40, 100),
        ("17,", 600, 100),
        ("700.00", 650, 100),
    ]);
    assert_eq!(total(&r), None);
    assert!(rejected(&r, "document_total"));
}

#[test]
fn two_different_values_for_one_field_are_ambiguous_and_the_same_twice_is_one() {
    let differ = read(&[
        ("Grand Total 17,700.00", 40, 100),
        ("Grand Total 17,699.60", 40, 140),
    ]);
    assert_eq!(total(&differ), None);
    assert!(rejected(&differ, "document_total"));
    // The letterhead of a second page prints the number again: there is nothing to choose.
    let same = read(&[
        ("Invoice No: KS/42", 40, 100),
        ("Invoice No: KS/42", 40, 900),
    ]);
    assert_eq!(number(&same), Some("KS/42"));
}

#[test]
fn a_total_above_the_tax_is_not_the_bills_total() {
    let r = read(&[
        ("Total", 40, 100),
        ("15,000.00", 600, 100),
        ("IGST @ 18%", 40, 140),
        ("2,700.00", 600, 140),
    ]);
    assert_eq!(total(&r), None);
    let r = read(&[
        ("Total", 40, 100),
        ("15,000.00", 600, 100),
        ("IGST @ 18%", 40, 140),
        ("2,700.00", 600, 140),
        ("Grand Total", 40, 180),
        ("17,700.00", 600, 180),
    ]);
    assert_eq!(total(&r), Some(1_770_000));
}

#[test]
fn the_number_must_be_one_rule_46_allows() {
    // Rule 46(b): at most sixteen characters; letters, numerals, hyphen, slash.
    let bad = ["KS/2026-27/000042", "KS 42", "KS_42", "ORIGINAL"];
    for text in bad {
        let r = read(&[(&format!("Invoice No: {text}"), 40, 100)]);
        assert_eq!(number(&r), None, "{text}");
        assert!(rejected(&r, "invoice_number"), "{text}");
    }
    // Sixteen characters exactly.
    let r = read(&[("Invoice No: KS/2026-27/00042", 40, 100)]);
    assert_eq!(number(&r), Some("KS/2026-27/00042"));
}

#[test]
fn two_labels_in_one_text_keep_their_own_values() {
    let r = read(&[("Invoice No: KS/42 Date: 15/03/2026", 40, 100)]);
    assert_eq!(number(&r), Some("KS/42"));
    assert_eq!(r.draft.date.as_ref().unwrap().value, date!(2026 - 03 - 15));
}

#[test]
fn a_date_beside_an_order_number_is_not_the_bills() {
    let r = read(&[
        ("Invoice No: KS/42", 40, 100),
        ("Order No: 9", 40, 140),
        ("Date: 01/03/2026", 400, 140),
        ("Due Date: 14/04/2026", 40, 180),
    ]);
    assert_eq!(r.draft.date, None);
    assert!(rejected(&r, "date"));
}

#[test]
fn the_buyers_block_is_never_the_supplier() {
    for anchor in [
        "Bill to",
        "Billed To:",
        "Buyer (Bill to)",
        "Consignee (Ship to)",
        "Ship To",
    ] {
        let r = read(&[
            ("TAX INVOICE", 300, 20),
            (anchor, 40, 100),
            ("Meena Stores", 40, 125),
            (&format!("GSTIN: {BUYER}"), 40, 150),
            ("Grand Total 17,700.00", 40, 300),
        ]);
        assert_eq!(gstin(&r), None, "{anchor}");
        assert_eq!(name(&r), None, "{anchor}");
        assert_eq!(r.draft.create_ledgers, Vec::<String>::new(), "{anchor}");
    }
}

#[test]
fn the_supplier_beside_the_buyers_block_reads() {
    let r = read(&[
        ("Sold By", 40, 100),
        ("Bill To", 500, 100),
        ("Kaveri Stationers", 40, 125),
        ("Meena Stores", 500, 125),
        (&format!("GSTIN: {SUPPLIER}"), 40, 150),
        (&format!("GSTIN: {BUYER}"), 500, 150),
    ]);
    assert_eq!(name(&r), Some("Kaveri Stationers"));
    assert_eq!(gstin(&r), Some(SUPPLIER));
}

#[test]
fn the_companys_own_gstin_is_never_the_suppliers() {
    let own = [Gstin::parse(BUYER).unwrap()];
    let only = at(&[(&format!("GSTIN: {BUYER}"), 40, 100)]);
    let r = read_bill_for(&only, &Masters::default(), &own).unwrap();
    assert_eq!(gstin(&r), None);
    assert!(rejected(&r, "supplier_gstin"));
    // With both on the page under the same label, the one that is not ours is the supplier's.
    let both = at(&[
        (&format!("GSTIN: {SUPPLIER}"), 40, 100),
        (&format!("GSTIN: {BUYER}"), 40, 300),
    ]);
    let r = read_bill_for(&both, &Masters::default(), &own).unwrap();
    assert_eq!(gstin(&r), Some(SUPPLIER));
    // Not told which GSTIN is ours, a lone one with no word on whose it is waits for the person.
    let r = read_bill(&only, &Masters::default()).unwrap();
    assert_eq!(gstin(&r), Some(BUYER));
    assert_eq!(
        r.draft.supplier_gstin.as_ref().unwrap().confidence_permille,
        0
    );
    // Without knowing which is ours, neither is chosen.
    let r = read_bill(&both, &Masters::default()).unwrap();
    assert_eq!(gstin(&r), None);
}

#[test]
fn the_heading_names_the_supplier_only_when_one_line_can() {
    let one = read(&[
        ("TAX INVOICE", 300, 20),
        ("Kaveri Stationers", 40, 50),
        ("12, Lake Road, Mysuru 570001", 40, 75),
        ("Invoice No: KS/42", 40, 130),
        ("Bill to", 40, 160),
        ("Meena Stores", 40, 185),
    ]);
    assert_eq!(name(&one), Some("Kaveri Stationers"));
    // Nothing on the page says this line is the name, so a person confirms it.
    assert_eq!(
        one.draft.party_name.as_ref().unwrap().confidence_permille,
        0
    );
    let two = read(&[
        ("Kaveri Stationers", 40, 50),
        ("Office Paper House", 40, 75),
        ("Invoice No: KS/42", 40, 130),
    ]);
    assert_eq!(name(&two), None);
    assert!(rejected(&two, "party_name"));
}

#[test]
fn round_off_and_place_of_supply_are_read_as_printed() {
    let r = read(&[
        ("Place of Supply: Karnataka (29)", 40, 100),
        ("Round Off (-)0.40", 40, 140),
        ("Grand Total 17,700.00", 40, 180),
    ]);
    assert_eq!(
        r.draft.place_of_supply.as_ref().unwrap().value,
        "Karnataka (29)"
    );
    assert_eq!(r.draft.round_off.as_ref().unwrap().value, Paise::new(-40));
    // No sign printed: which way it goes is not known. 29 is Karnataka, not Kerala.
    let r = read(&[
        ("Place of Supply: Kerala (29)", 40, 100),
        ("Round Off 0.40", 40, 140),
    ]);
    assert_eq!(r.draft.place_of_supply, None);
    assert_eq!(r.draft.round_off, None);
    assert!(rejected(&r, "place_of_supply") && rejected(&r, "round_off"));
}

/// A page made to be slow to read: every piece is a label, or stands on one row, or is a cell.
#[test]
fn a_page_with_too_much_on_it_gets_an_answer() {
    let begun = std::time::Instant::now();
    for text in ["Total 5.00", "CGST", "Qty", "GSTIN:", "5"] {
        for across in [1_u32, 60] {
            let mut ocr = at(&[]);
            ocr.lines = (0..5_000_u32)
                .map(|n| OcrLine {
                    page: 1,
                    text: text.to_owned(),
                    bbox: [120 * (n % across), 25 * (n / across), 90, 18],
                    confidence_permille: 0,
                    tilt_permille: None,
                })
                .collect();
            let _read = read_bill(&ocr, &Masters::default());
            ocr.lines.push(ocr.lines[0].clone());
            assert!(
                read_bill(&ocr, &Masters::default()).is_err(),
                "over the limit"
            );
        }
    }
    assert!(begun.elapsed().as_secs() < 30, "{:?}", begun.elapsed());
}

/// Lines read by OCR: at the needs-review confidence.
fn photo(lines: &[(&str, u32, u32)]) -> OcrReading {
    let mut ocr = at(lines);
    for line in &mut ocr.lines {
        line.confidence_permille = 0;
    }
    read_bill(&ocr, &Masters::default()).unwrap()
}

/// 12,000.00 + 10.00 + 10.00 = 12,020.00; the engine lost the first digit of the total.
#[test]
fn a_total_its_parts_do_not_make_is_said_and_never_corrected() {
    let bill = |total: &'static str| {
        vec![
            ("Taxable Value 12,000.00", 40, 100),
            ("CGST 10.00", 40, 140),
            ("SGST 10.00", 40, 180),
            (total, 40, 220),
        ]
    };
    let right = photo(&bill("Grand Total 12,020.00"));
    assert_eq!(total(&right), Some(1_202_000));
    assert!(right.rejected.is_empty(), "{:?}", right.rejected);
    let wrong = photo(&bill("Grand Total 2,020.00"));
    assert_eq!(total(&wrong), None);
    assert_eq!(
        line_of(&wrong, "Taxable Value"),
        None,
        "it may be the wrong one"
    );
    assert!(rejected(&wrong, "document_total"));
    // From a text layer the characters are certain: the figures stay, and wait for the person.
    let printed = read(&bill("Grand Total 2,020.00"));
    assert_eq!(total(&printed), Some(202_000));
    assert_eq!(
        printed
            .draft
            .document_total
            .as_ref()
            .unwrap()
            .confidence_permille,
        0
    );
}

/// The total is not judged when a part of it is known to be missing.
#[test]
fn a_total_with_a_part_unread_is_left_alone() {
    let r = photo(&[
        ("Taxable Value 1,000.00", 40, 100),
        ("CGST 9O.00", 40, 140),
        ("SGST 90.00", 40, 180),
        ("Grand Total 1,180.00", 40, 220),
    ]);
    assert_eq!(total(&r), Some(118_000));
}

/// CGST Act s.9 and IGST Act s.8: the two halves are charged at one rate on one value, in the
/// supplier's own State.
#[test]
fn halves_that_differ_and_a_place_in_another_state_are_said() {
    let r = photo(&[("CGST 405.00", 40, 100), ("SGST 105.00", 40, 140)]);
    assert_eq!(line_of(&r, "CGST"), None);
    assert!(rejected(&r, "cgst"));
    let r = photo(&[
        (&format!("Supplier GSTIN: {SUPPLIER}"), 40, 60),
        ("Place of Supply: 24", 40, 80),
        ("CGST 405.00", 40, 100),
        ("SGST 405.00", 40, 140),
    ]);
    // 24 is Gujarat; the supplier's GSTIN begins 29, Karnataka.
    assert_eq!(r.draft.place_of_supply, None);
    assert!(rejected(&r, "place_of_supply"));
}

/// GST began on 1 July 2017 (Notification 9/2017-Central Tax).
#[test]
fn a_date_before_gst_on_a_bill_with_a_gstin_is_misread() {
    let on = |day: &str| {
        photo(&[
            (&format!("Supplier GSTIN: {SUPPLIER}"), 40, 60),
            (&format!("Invoice Date: {day}"), 40, 100),
        ])
    };
    assert_eq!(on("15/03/2006").draft.date, None);
    assert_eq!(on("30/06/2017").draft.date, None);
    assert_eq!(
        on("01/07/2017").draft.date.unwrap().value,
        date!(2017 - 07 - 01)
    );
    // The month in letters says which number is the day.
    assert_eq!(
        on("Jul 01, 2026").draft.date.unwrap().value,
        date!(2026 - 07 - 01)
    );
}
