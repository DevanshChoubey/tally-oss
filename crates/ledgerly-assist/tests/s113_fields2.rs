//! Round s113, second pass: faults left on photos, redrawn with invented names and figures.
//!
//! provenance: derived. Every bill here is invented; what each line says is read by hand from the
//! line as it is written in the test.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap"
)]

use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill_on};
use ledgerly_core::Gstin;
use ledgerly_model::Masters;
use time::macros::date;

const OWN: &str = "29ZZZZZ2222Z1ZA";
const SUPPLIER: &str = "29ZZZZZ1111Z1ZG";

/// A piece by its box, leaning by `tilt` thousandths when the engine says.
fn piece(text: &str, bbox: [u32; 4], tilt: Option<i32>) -> OcrLine {
    OcrLine {
        page: 1,
        text: text.to_owned(),
        bbox,
        confidence_permille: 0,
        tilt_permille: tilt,
    }
}

/// A piece 12 high and 7 wide a letter.
fn at(text: &str, x: u32, y: u32) -> OcrLine {
    let width = 7 * u32::try_from(text.chars().count()).unwrap();
    piece(text, [x, y, width, 12], None)
}

fn read(lines: Vec<OcrLine>) -> OcrReading {
    let ocr = OcrOutput {
        doc_hash: "ab".repeat(32),
        lines,
    };
    let own = [Gstin::parse(OWN).unwrap()];
    read_bill_on(&ocr, &Masters::default(), &own, Some(date!(2026 - 12 - 26))).unwrap()
}

fn name(r: &OcrReading) -> Option<&str> {
    r.draft.party_name.as_ref().map(|n| n.value.as_str())
}

fn number(r: &OcrReading) -> Option<&str> {
    r.draft.invoice_number.as_ref().map(|n| n.value.as_str())
}

fn day(r: &OcrReading) -> Option<time::Date> {
    r.draft.date.as_ref().map(|d| d.value)
}

fn total(r: &OcrReading) -> Option<i64> {
    r.draft.document_total.as_ref().map(|t| t.value.get())
}

fn said(r: &OcrReading, field: &str) -> bool {
    r.rejected.iter().any(|x| x.field == field)
}

// --- 1. a colon far to the right makes no label ------------------------------------------------

#[test]
fn a_value_that_begins_with_a_colon_far_away_does_not_make_a_name_a_label() {
    let r = read(vec![
        piece("From", [340, 250, 90, 30], None),
        piece("To", [1300, 250, 50, 30], None),
        piece(
            "KAVERI LOGISTICS PRIVATE LIMITED",
            [350, 300, 530, 30],
            None,
        ),
        // Its label leans into another row.
        piece("Date", [2090, 260, 80, 30], None),
        piece(": 28/10/2025", [2380, 302, 200, 30], None),
    ]);
    assert_eq!(name(&r), Some("KAVERI LOGISTICS PRIVATE LIMITED"));
}

// --- 2. a date inside a longer label -----------------------------------------------------------

#[test]
fn a_licence_or_delivery_date_is_not_the_bills_date() {
    for other in [
        "FSSAI Exp Date: 24-Jun-2027",
        "Expiry Date : 24/06/2027",
        "FSSAI Date 24/06/2025",
        "Lic. Exp.Date: 24/06/2025",
        "Drug Licence Date: 24/06/2025",
        "Mfg Date: 24/06/2025",
        "Due Dt: 24/06/2025",
        "Delivery Date: 24/06/2025",
        "Order Date: 24/06/2025",
        "Ack Date: 24/06/2025",
        "Printed on Date: 24/06/2025",
    ] {
        let r = read(vec![
            at(other, 60, 60),
            at("Date", 60, 112),
            at("28/10/2025", 300, 112),
        ]);
        assert_eq!(day(&r), Some(date!(2025 - 10 - 28)), "{other}");
        let r = read(vec![at(other, 60, 60)]);
        assert_eq!(day(&r), None, "{other}");
    }
    // The label cut in two by the engine.
    let r = read(vec![
        at("FSSAI Exp", 60, 60),
        at("Date: 24/06/2027", 133, 60),
    ]);
    assert_eq!(day(&r), None);
}

// --- 3. a block that leans by itself -----------------------------------------------------------

/// Labels at x 2084 and their values at x 2383, which stand higher: each leans by 42 thousandths.
/// Between their middles, 300 to the right is about 13 up.
fn leaning_block(values: &[(&str, u32)]) -> Vec<OcrLine> {
    let mut lines = vec![
        piece("Received with thanks", [200, 331, 300, 29], Some(0)),
        piece("as agreed with you", [200, 384, 300, 29], Some(0)),
        piece("goods once sold", [200, 428, 300, 29], Some(0)),
        piece("are not taken back", [200, 472, 300, 29], Some(0)),
        piece("thank you", [900, 331, 150, 29], Some(0)),
        piece("visit again", [900, 384, 150, 29], Some(0)),
    ];
    for (label, y) in [
        ("Bill No", 331),
        ("Date", 384),
        ("Bill Type", 428),
        ("GSTIN", 472),
    ] {
        let width = 16 * u32::try_from(label.len()).unwrap();
        lines.push(piece(label, [2084, y, width, 29], Some(-42)));
    }
    for (value, y) in values {
        let width = 16 * u32::try_from(value.len()).unwrap();
        lines.push(piece(value, [2383, *y, width, 29], Some(-42)));
    }
    lines
}

#[test]
fn a_block_that_leans_by_itself_pairs_by_its_own_lean() {
    let r = read(leaning_block(&[
        (":PH2507674", 312),
        (": 28/10/2025", 360),
        (":Credit", 416),
        (": 29ZZZZZ1111Z1ZG", 459),
    ]));
    assert_eq!(number(&r), Some("PH2507674"), "{:?}", r.rejected);
    assert_eq!(day(&r), Some(date!(2025 - 10 - 28)), "{:?}", r.rejected);
    let gstin = r.draft.supplier_gstin.as_ref().map(|g| g.value.as_str());
    assert_eq!(gstin, Some(SUPPLIER), "{:?}", r.rejected);
}

/// Two values stand about as level with the label as each other: neither is taken. The label's
/// middle is at 345; with the lean taken out the two middles are 7 above and 7 below it.
#[test]
fn two_values_about_equally_level_are_left_out() {
    let r = read(leaning_block(&[(":PH2507674", 310), (":PH2500001", 324)]));
    assert_eq!(number(&r), None, "{:?}", r.rejected);
    assert!(said(&r, "invoice_number"));
}

// --- 4. a label at the end of a long text -------------------------------------------------------

#[test]
fn a_number_is_read_beside_a_label_that_ends_a_long_text() {
    let merged = "SHREE OILS PVT. LTD. BUYER'S NAME: KAVERI STORES INVOICE NO.";
    let r = read(vec![at(merged, 60, 60), at("SO-48885", 500, 60)]);
    assert_eq!(number(&r), Some("SO-48885"), "{:?}", r.rejected);
    assert_eq!(name(&r), None);
    // Nothing beside it: what stands below the long text is not the label's.
    let r = read(vec![at(merged, 60, 60), at("SO-48885", 60, 86)]);
    assert_eq!(number(&r), None);
}

// --- 5. labels run together ---------------------------------------------------------------------

#[test]
fn a_label_below_is_not_the_value_though_its_words_run_together() {
    for below in ["Drug Lic No", "Druglicno", "Food Licno", "FoodLicNo"] {
        let r = read(vec![
            at("GSTIN No", 60, 100),
            at(below, 60, 126),
            // Half a row off, so not beside by rows.
            at(SUPPLIER, 300, 92),
            at("KA-12345", 300, 118),
        ]);
        assert!(
            !r.rejected.iter().any(|x| x.text.contains(below)),
            "{below}: {:?}",
            r.rejected
        );
    }
    let r = read(vec![at("BIlINo", 60, 100), at("KS/42", 300, 100)]);
    assert_eq!(number(&r), Some("KS/42"), "{:?}", r.rejected);
}

// --- 6. a label short of its first letter -------------------------------------------------------

#[test]
fn a_label_short_of_its_first_letter_is_read_when_the_rest_is_exact() {
    let r = read(vec![
        at("nvoice No", 60, 60),
        at("KS/42", 300, 60),
        at("nvoice Value", 60, 112),
        at("500.00", 300, 112),
    ]);
    assert_eq!(number(&r), Some("KS/42"), "{:?}", r.rejected);
    assert_eq!(total(&r), Some(50_000), "{:?}", r.rejected);
    for text in ["nvoce No", "voice No", "nvoice Nr"] {
        let r = read(vec![at(text, 60, 60), at("KS/42", 300, 60)]);
        assert_eq!(number(&r), None, "{text}");
    }
}

// --- 7. page and copy marks above the name ------------------------------------------------------

#[test]
fn a_page_mark_or_a_copy_mark_is_never_the_name() {
    for marks in [
        &["Page 1 of 2"][..],
        &["(Duplicate Seller's Copy)"],
        &["Original for Recipient", "1"],
        &["ab", "Page 1 of 2", "(Triplicate Copy)"],
    ] {
        let mut lines: Vec<OcrLine> = (0_u32..)
            .zip(marks)
            .map(|(n, mark)| at(mark, 300, 60 + 26 * n))
            .collect();
        lines.push(at("K T Enterprise", 300, 160));
        lines.push(at("Grand Total", 60, 212));
        lines.push(at("500.00", 400, 212));
        let r = read(lines);
        assert_eq!(name(&r), Some("K T Enterprise"), "{marks:?}");
        assert_eq!(r.draft.party_name.unwrap().confidence_permille, 0);
    }
}

// --- 8. a total left out says so ----------------------------------------------------------------

#[test]
fn a_total_left_out_is_always_said() {
    for lines in [
        // A net amount under a table's column headings.
        vec![
            at("Item", 60, 60),
            at("Qty", 250, 60),
            at("Rate", 350, 60),
            at("Amount", 500, 60),
            at("Soap", 60, 86),
            at("2", 250, 86),
            at("10.00", 350, 86),
            at("20.00", 500, 86),
            at("Net Amount", 350, 112),
        ],
        vec![at("Net Amount", 60, 60)],
        vec![at("Net Amt : see below", 60, 60)],
        vec![at("Your net amount is shown overleaf", 60, 60)],
    ] {
        let r = read(lines);
        assert_eq!(total(&r), None);
        assert!(said(&r, "document_total"), "{:?}", r.rejected);
    }
}

// --- an adjustment of nothing -------------------------------------------------------------------

/// 900.00 + 81.00 + 81.00 = 1,062.00, and a discount of 0.00 changes none of it.
fn with_discount(discount: &[&str]) -> OcrReading {
    let mut lines = vec![at("Subtotal", 60, 60), at("900.00", 400, 60)];
    lines.push(at("Discount", 60, 86));
    for (x, figure) in (0_u32..).zip(discount) {
        lines.push(at(figure, 400 + 90 * x, 86));
    }
    for (y, label, figure) in [
        (112, "CGST", "81.00"),
        (138, "SGST", "81.00"),
        (164, "Total", "1,062.00"),
    ] {
        lines.push(at(label, 60, y));
        lines.push(at(figure, 400, y));
    }
    read(lines)
}

fn taxable(r: &OcrReading) -> bool {
    r.draft.lines.iter().any(|l| l.amount.value.get() == 90_000)
}

#[test]
fn a_discount_of_nothing_is_passed_over() {
    let r = with_discount(&["0.00"]);
    assert!(!said(&r, "other_charges"), "{:?}", r.rejected);
    assert!(!said(&r, "taxable_value"), "{:?}", r.rejected);
    assert!(taxable(&r), "{:?}", r.draft.lines);
    assert_eq!(total(&r), Some(106_200));
}

#[test]
fn a_discount_missing_unreadable_or_not_nothing_stays_as_it_was() {
    for figure in [&[][..], &["O.OO"], &["0"], &["10.00"], &["0.00", "10.00"]] {
        let r = with_discount(figure);
        assert!(!taxable(&r), "{figure:?}");
    }
    for figure in [&["10.00"][..], &["0.00", "10.00"], &["0"]] {
        assert!(said(&with_discount(figure), "other_charges"), "{figure:?}");
    }
}

#[test]
fn a_charge_of_nothing_after_the_total_leaves_it_the_total() {
    let r = read(vec![
        at("Total", 60, 60),
        at("500.00", 400, 60),
        at("Freight", 60, 86),
        at("0.00", 400, 86),
    ]);
    assert_eq!(total(&r), Some(50_000), "{:?}", r.rejected);
}
