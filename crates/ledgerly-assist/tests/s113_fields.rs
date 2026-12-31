//! Round s113: faults seen on real bills, redrawn with invented names and figures.
//!
//! provenance: derived. Every bill here is invented; what each line says is read by hand from the
//! line as it is written in the test, and every sum is worked in the test's comment.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap"
)]

use ledgerly_assist::Transcribed;
use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill_on};
use ledgerly_core::{Gstin, Paise};
use ledgerly_model::Masters;
use time::macros::date;

const OWN: &str = "29ZZZZZ2222Z1ZA";
const SUPPLIER: &str = "29ZZZZZ1111Z1ZG";

/// One row: each text with the place its left edge stands at.
type Line<'a> = &'a [(&'a str, u32)];

fn line(text: &str, x: u32, y: u32) -> OcrLine {
    OcrLine {
        page: 1,
        text: text.to_owned(),
        bbox: [x, y, 7 * u32::try_from(text.chars().count()).unwrap(), 12],
        confidence_permille: 900,
        tilt_permille: None,
    }
}

fn read_lines(lines: Vec<OcrLine>) -> OcrReading {
    let ocr = OcrOutput {
        doc_hash: "ab".repeat(32),
        lines,
    };
    let own = [Gstin::parse(OWN).unwrap()];
    read_bill_on(&ocr, &Masters::default(), &own, Some(date!(2026 - 12 - 26))).unwrap()
}

fn read(rows: &[Line<'_>]) -> OcrReading {
    let mut lines = Vec::new();
    for (y, row) in (0_u32..).zip(rows) {
        lines.extend(row.iter().map(|(text, x)| line(text, *x, 60 + y * 26)));
    }
    read_lines(lines)
}

fn name(r: &OcrReading) -> Option<&str> {
    r.draft.party_name.as_ref().map(|n| n.value.as_str())
}

fn number(r: &OcrReading) -> Option<&str> {
    r.draft.invoice_number.as_ref().map(|n| n.value.as_str())
}

fn gstin(r: &OcrReading) -> Option<&str> {
    r.draft.supplier_gstin.as_ref().map(|n| n.value.as_str())
}

fn paise(t: Option<&Transcribed<Paise>>) -> Option<i64> {
    t.map(|t| t.value.get())
}

fn total(r: &OcrReading) -> Option<i64> {
    paise(r.draft.document_total.as_ref())
}

// --- 1. headings that name the name and the address ------------------------------------------

#[test]
fn the_name_is_read_under_a_heading_that_also_names_the_address() {
    for heading in [
        "Seller Name & Address",
        "Supplier Name & Address",
        "Registered Name & Address",
        "Seller Name and Address",
        "Name & Address of Supplier",
        "Seller's Name & Address :",
    ] {
        let r = read(&[&[(heading, 60)], &[("K T Enterprise", 60)]]);
        assert_eq!(name(&r), Some("K T Enterprise"), "{heading}");
        assert_eq!(r.draft.party_name.unwrap().confidence_permille, 0);
    }
}

#[test]
fn a_part_of_a_label_is_never_a_name() {
    for text in [
        "Seller Name & Address",
        "Supplier Name & Address :",
        "Supplier Details",
        "Seller Name / Address",
        "Supplier Name, Address & GSTIN",
        "Vendor Code",
        "Supplier Name with Address",
        "Supplier's Name & Full Address",
    ] {
        let r = read(&[&[(text, 60)]]);
        assert_eq!(name(&r), None, "{text}");
    }
}

#[test]
fn a_name_with_its_address_on_one_line_is_cut_only_where_it_is_safe() {
    let r = read(&[&[(
        "Registered Name & Address: ABC DISTRIBUTORS PVT. LTD., 11/1, Some Road",
        60,
    )]]);
    assert_eq!(name(&r), Some("ABC DISTRIBUTORS PVT. LTD."));
    assert_eq!(r.draft.party_name.unwrap().confidence_permille, 0);
    for text in [
        "Seller Name & Address: ABC Distributors, 11/1, Some Road",
        "Seller Name & Address: ABC Distributors Some Road",
        "Seller Name & Address: ABC Distributors Mysuru",
    ] {
        let r = read(&[&[(text, 60)]]);
        assert_eq!(name(&r), None, "{text}");
        assert!(r.rejected.iter().any(|x| x.field == "party_name"), "{text}");
    }
}

// --- 2. a colon left on the value -------------------------------------------------------------

#[test]
fn a_colon_left_on_a_value_is_dropped() {
    let r = read(&[
        &[("Bill NO", 60), (": GTX30574", 300)],
        &[("Date", 60), (": 28/10/2025", 300)],
        &[("GSTIN", 60), (": 29ZZZZZ1111Z1ZG", 300)],
        &[("Place of Supply", 60), (": Karnataka", 300)],
        &[("Supplier", 60), (": K T Enterprise", 300)],
    ]);
    assert_eq!(number(&r), Some("GTX30574"), "{:?}", r.rejected);
    assert_eq!(r.draft.date.as_ref().unwrap().value, date!(2025 - 10 - 28));
    assert_eq!(gstin(&r), Some(SUPPLIER));
    assert_eq!(r.draft.place_of_supply.as_ref().unwrap().value, "Karnataka");
    assert_eq!(name(&r), Some("K T Enterprise"));
}

#[test]
fn a_colon_as_a_piece_of_its_own_or_doubled_is_passed_over() {
    let r = read(&[&[("Bill NO", 60), (":", 200), ("GTX30574", 300)]]);
    assert_eq!(number(&r), Some("GTX30574"), "{:?}", r.rejected);
    let r = read(&[&[("Bill NO :- : GTX30574", 60)]]);
    assert_eq!(number(&r), Some("GTX30574"), "{:?}", r.rejected);
}

// --- 3. the bill's total ----------------------------------------------------------------------

/// 22,312.25 rounded down by 0.25 is 22,312.00.
#[test]
fn the_invoice_value_is_the_total_not_the_net_amount_above_it() {
    let r = read(&[
        &[("Net Amt", 60), ("22,312.25", 400)],
        &[("Invoice Value", 60), ("22,312.00", 400)],
    ]);
    assert_eq!(total(&r), Some(2_231_200), "{:?}", r.rejected);
    // The label above its figure.
    let r = read(&[
        &[("Net Amt", 60), ("22,312.25", 400)],
        &[("Invoice Value", 600)],
        &[("22,312.00", 610)],
    ]);
    assert_eq!(total(&r), Some(2_231_200), "{:?}", r.rejected);
    // A little apart: below, and beginning just right of where the label ends (600 + 91 = 691).
    let r = read(&[
        &[("Net Amt", 60), ("22,312.25", 400)],
        &[("Invoice Value", 600)],
        &[("22,312.00", 702)],
    ]);
    assert_eq!(total(&r), Some(2_231_200), "{:?}", r.rejected);
    assert_eq!(r.draft.document_total.unwrap().confidence_permille, 0);
}

#[test]
fn a_whole_number_off_to_one_side_of_the_label_is_no_total() {
    let r = read(&[&[("Invoice Value", 600)], &[("577001", 702)]]);
    assert_eq!(total(&r), None);
}

#[test]
fn a_total_named_but_not_read_is_not_replaced_by_the_net_amount() {
    let r = read(&[
        &[("Net Amt", 60), ("22,312.25", 400)],
        &[("Invoice Value", 600)],
        &[("Thank you", 60)],
    ]);
    assert_eq!(total(&r), None);
    assert!(r.rejected.iter().any(|x| x.field == "document_total"));
}

/// 2439.29 + 149.22 = 2588.51, rounded up by 0.49 to 2589.00.
#[test]
fn a_figure_before_tax_or_before_the_round_off_is_never_the_total() {
    let across: &[Line<'_>] = &[&[
        ("Net Amt. 2439.29", 40),
        ("Net GST 149.22", 200),
        ("Net Amount after GST 2588.51", 350),
        ("Round off", 600),
        ("2589.00", 700),
    ]];
    let down: &[Line<'_>] = &[
        &[("Net Amt.", 60), ("2439.29", 400)],
        &[("Net GST", 60), ("149.22", 400)],
        &[("Net Amount after GST", 60), ("2588.51", 400)],
        &[("Round off", 60)],
        &[("2589.00", 400)],
    ];
    let split: &[Line<'_>] = &[
        &[("Net Amt.", 40), ("Net GST", 200), ("Round off", 500)],
        &[("2439.29", 40), ("149.22", 200), ("2589.00", 500)],
    ];
    let unnamed: &[Line<'_>] = &[&[
        ("Net Amt. 2439.29", 40),
        ("Net GST 149.22", 200),
        ("2589.00", 400),
    ]];
    for rows in [across, down, split, unnamed] {
        let r = read(rows);
        let got = total(&r);
        assert!(got.is_none() || got == Some(258_900), "{got:?}");
    }
}

// --- 4. labels and values on a leaning row ----------------------------------------------------

/// Three columns, `From`, `To` and the bill's details, on a page that leans by `slope`
/// thousandths: each piece stands `x * slope / 1000` lower. The details stand `drop` pixels lower
/// than the other columns. 12 pixels high, rows 26 apart.
fn three_columns(slope: i64, drop: i64) -> Vec<OcrLine> {
    let at = |text: &str, x: u32, y: i64| {
        let y = 100 + y + i64::from(x) * slope / 1000;
        let mut piece = line(text, x, u32::try_from(y).unwrap());
        // An engine says how far each line leans.
        piece.tilt_permille = Some(i32::try_from(slope).unwrap());
        piece
    };
    let mut out = Vec::new();
    for (row, (from, to)) in (0_i64..).zip([
        ("From", "To"),
        ("K T Enterprise", "Meena Stores"),
        ("Market Road", "Lake View"),
        ("Mysuru", "Hassan"),
    ]) {
        out.push(at(from, 40, row * 26));
        out.push(at(to, 420, row * 26));
    }
    for (row, (label, value)) in (0_i64..).zip([
        ("Bill No", ": GTX30574"),
        ("Date", ": 28/10/2025"),
        ("Bill Type", ": Credit"),
        ("GSTIN", ": 29ZZZZZ1111Z1ZG"),
        ("Drug Lic No", ": KA-MY2-123456"),
    ]) {
        out.push(at(label, 800, row * 26 + drop));
        out.push(at(value, 920, row * 26 + drop));
    }
    out
}

#[test]
fn values_beside_their_labels_are_found_on_a_leaning_page() {
    for slope in [-16, -12, -8, -4, 0, 4, 8, 12, 16] {
        for drop in [0, 5, 9, 13] {
            let r = read_lines(three_columns(slope, drop));
            let what = format!("slope {slope}, drop {drop}: {:?}", r.rejected);
            assert_eq!(number(&r), Some("GTX30574"), "{what}");
            let day = r.draft.date.as_ref().map(|d| d.value);
            assert_eq!(day, Some(date!(2025 - 10 - 28)), "{what}");
            // With the details half a row lower than the `To` heading, the GSTIN cannot be told
            // from one in the buyer's block: it is left out, never another.
            if drop < 13 {
                assert_eq!(gstin(&r), Some(SUPPLIER), "{what}");
            } else {
                assert!(matches!(gstin(&r), None | Some(SUPPLIER)), "{what}");
            }
        }
    }
}

/// The pieces to the left draw the row's middle away: tops 100, 106 and 109 make a row whose
/// middle is 105, and the value at 112 stands 7 below it, more than half a letter. It stands only
/// 3 below its own label.
#[test]
fn a_value_level_with_its_label_is_found_though_it_fell_into_another_row() {
    let mut lines = vec![
        line("Meena Stores", 40, 100),
        line("Lake View Road", 420, 106),
        line("Date", 800, 109),
        line(": 28/10/2025", 920, 112),
        line("Bill Type", 800, 135),
    ];
    // Lines that show the page is level.
    for y in [300, 330, 360, 390, 420, 450] {
        lines.push(line("Cotton cloth", 40, y));
        lines.push(line("white, plain", 420, y));
        lines.push(line("as ordered", 800, y));
    }
    for l in &mut lines {
        l.tilt_permille = Some(0);
    }
    let r = read_lines(lines);
    let day = r.draft.date.as_ref().map(|d| d.value);
    assert_eq!(day, Some(date!(2025 - 10 - 28)), "{:?}", r.rejected);
}

#[test]
fn a_label_is_not_taken_for_a_value() {
    for below in [
        "Bill Type",
        "Drug Lic No",
        "Transport Mode :",
        "Broker Name",
    ] {
        let r = read(&[&[("Supplier", 60)], &[(below, 60), (": Road", 300)]]);
        assert_eq!(name(&r), None, "{below}");
    }
}

// --- 5. the name the bill is signed for -------------------------------------------------------

#[test]
fn the_signature_confirms_the_supplier_with_a_colon_or_spaces() {
    for (signed, printed) in [
        (
            "For :SUNRISE LOGISTICS PRIVATE LIMITED",
            "Sunrise Logistics Private Limited",
        ),
        ("For : K T Enterprise", "K T Enterprise"),
        ("For  K T Enterprise", "K T Enterprise"),
        ("FOR:K T  Enterprise.", "K T Enterprise"),
    ] {
        let r = read(&[
            &[("Sri Lakshmi", 300)],
            &[(printed, 300)],
            &[("Grand Total", 60), ("500.00", 400)],
            &[(signed, 400)],
        ]);
        assert_eq!(name(&r), Some(printed), "{signed}: {:?}", r.rejected);
    }
}
