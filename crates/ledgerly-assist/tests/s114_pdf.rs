//! Round s114: digital PDFs laid out as real published bills are, which the reader misread.
//!
//! provenance: derived. Every bill is drawn in this file and every name, number and figure is
//! invented. The layouts are those of common billing programs: tax lines under the goods with `%`
//! in the column headed `per`, a rupee sign whose font names no character, `CGST - 0%`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap"
)]

use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill};
use ledgerly_model::Masters;

/// `(text, x, y, width)`, as a PDF's text layer gives them: a text with a character its font does
/// not name is certain of nothing.
type Text<'a> = (&'a str, u32, u32, u32);

fn read(texts: &[Text<'_>]) -> OcrReading {
    let lines = texts
        .iter()
        .map(|(text, x, y, width)| OcrLine {
            page: 1,
            text: (*text).to_owned(),
            bbox: [*x, *y, *width, 18],
            confidence_permille: if text.contains('\u{fffd}') { 0 } else { 900 },
            tilt_permille: None,
        })
        .collect();
    let ocr = OcrOutput {
        doc_hash: "5c".repeat(32),
        lines,
    };
    read_bill(&ocr, &Masters::default()).unwrap()
}

fn items(r: &OcrReading) -> Vec<(&str, Option<i64>)> {
    r.draft
        .items
        .iter()
        .map(|i| {
            let amount = i.amount.as_ref().map(|a| a.value.get());
            (i.name.value.as_str(), amount)
        })
        .collect()
}

fn tax(r: &OcrReading, ledger: &str) -> Option<i64> {
    let mut lines = r.draft.lines.iter();
    lines
        .find(|l| l.ledger_name.value.contains(ledger))
        .map(|l| l.amount.value.get())
}

fn total(r: &OcrReading) -> Option<i64> {
    r.draft.document_total.as_ref().map(|t| t.value.get())
}

fn supplier(r: &OcrReading) -> Option<&str> {
    r.draft.party_name.as_ref().map(|n| n.value.as_str())
}

const HEAD: [Text<'_>; 15] = [
    ("Tax Invoice", 526, 34, 111),
    ("KAVERI SOLAR WORKS", 70, 69, 213),
    ("12, Temple Road, Mysuru", 70, 91, 254),
    ("Invoice No.", 644, 67, 83),
    ("KS/2026/118", 644, 87, 120),
    ("Dated", 878, 67, 44),
    ("4-Sep-26", 878, 87, 77),
    ("Buyer (Bill to)", 70, 259, 100),
    ("Pamba Stores", 70, 285, 120),
    ("Description of Goods", 240, 491, 142),
    ("HSN/SAC", 584, 491, 74),
    ("Quantity", 702, 491, 62),
    ("Rate", 830, 491, 35),
    ("per", 916, 491, 24),
    ("Amount", 1004, 491, 57),
];

/// 2 pumps at 1,000.00 and a panel at 500.00: 2,500.00, with 6% and 6% of it: 2,800.00.
fn tally_bill<'a>(central: &'a str, state: &'a str, total: &'a str) -> Vec<Text<'a>> {
    let mut texts = HEAD.to_vec();
    texts.extend([
        ("Hand pump", 98, 540, 120),
        ("8413", 584, 540, 40),
        ("2 Nos", 710, 540, 50),
        ("1,000.00", 820, 540, 70),
        ("Nos", 912, 540, 30),
        ("2,000.00", 1020, 540, 82),
        ("Solar panel", 98, 565, 120),
        ("8541", 584, 565, 40),
        ("1 Nos", 710, 565, 50),
        ("500.00", 830, 565, 60),
        ("Nos", 912, 565, 30),
        ("500.00", 1036, 565, 66),
        ("2,500.00", 1020, 590, 82),
        (central, 306, 640, 231),
        ("6", 892, 640, 10),
        ("%", 912, 640, 16),
        ("150.00", 1036, 640, 66),
        (state, 326, 662, 211),
        ("6", 892, 662, 10),
        ("%", 912, 662, 16),
        ("150.00", 1036, 662, 66),
        ("Total", 518, 785, 37),
        ("3 Nos", 710, 785, 50),
        (total, 966, 785, 136),
        ("for KAVERI SOLAR WORKS", 894, 950, 195),
    ]);
    texts
}

const GOODS: [(&str, Option<i64>); 2] =
    [("Hand pump", Some(200_000)), ("Solar panel", Some(50_000))];

#[test]
fn tax_lines_under_the_goods_are_no_goods() {
    for (central, state) in [
        ("Central Tax (CGST) @ 6%", "State Tax (SGST) @ 6%"),
        ("CGST @ 6%", "SGST @ 6%"),
        ("Out Put CGST @ 6%", "OUT PUT SGST @ 6%"),
        ("CGST PAYABLE", "SGST PAYABLE"),
    ] {
        let r = read(&tally_bill(central, state, "2,800.00"));
        assert_eq!(items(&r), GOODS, "{central}: {:?}", r.rejected);
        assert_eq!(tax(&r, "CGST"), Some(15_000), "{central}: {:?}", r.rejected);
        assert_eq!(tax(&r, "SGST"), Some(15_000), "{central}: {:?}", r.rejected);
        assert_eq!(total(&r), Some(280_000), "{central}: {:?}", r.rejected);
    }
}

#[test]
fn two_rates_that_differ_leave_the_tax_out() {
    let r = read(&tally_bill("CGST @ 9%", "SGST @ 6%", "2,800.00"));
    assert_eq!(tax(&r, "CGST"), None, "{:?}", r.rejected);
    assert_eq!(items(&r), GOODS);
}

#[test]
fn a_line_with_a_rate_under_per_is_no_goods_whatever_its_ledger_is_called() {
    // The names of a company's tax ledgers are its own: only the `%` under `per` says what it is.
    let r = read(&tally_bill("Duty Ledger A", "Duty Ledger B", "2,800.00"));
    assert_eq!(items(&r), GOODS, "{:?}", r.rejected);
    // What the two lines are is not known, so no tax is made of them, and they are reported.
    assert_eq!((tax(&r, "CGST"), tax(&r, "SGST")), (None, None));
    let said = |name: &str| r.rejected.iter().any(|x| x.text.contains(name));
    assert!(
        said("Duty Ledger A") && said("Duty Ledger B"),
        "{:?}",
        r.rejected
    );
}

#[test]
fn goods_sold_by_the_percent_sign_are_not_dropped_when_they_have_a_quantity() {
    let mut texts = tally_bill("CGST @ 6%", "SGST @ 6%", "2,800.00");
    // The second row's unit misread as `%`: it has its quantity and its code, so it is goods.
    texts[25].0 = "%";
    let r = read(&texts);
    assert_eq!(items(&r).len(), 2, "{:?}", r.rejected);
}

#[test]
fn a_figure_alone_that_is_no_sum_of_the_rows_is_still_an_item_row() {
    let mut texts = tally_bill("CGST @ 6%", "SGST @ 6%", "2,800.00");
    texts[27].0 = "2,400.00";
    let r = read(&texts);
    // It may be goods whose name was not read, so the person is told of it.
    let said = r.rejected.iter().any(|x| x.text.contains("2,400.00"));
    assert!(said, "{:?}", r.rejected);
}

#[test]
fn a_rupee_sign_its_font_does_not_name_leaves_the_total() {
    let r = read(&tally_bill("CGST @ 6%", "SGST @ 6%", "\u{fffd} 2,800.00"));
    let whole = r.draft.document_total.as_ref().unwrap();
    // What the sign was is not known, so the person confirms the figure.
    assert_eq!((whole.value.get(), whole.confidence_permille), (280_000, 0));
}

#[test]
fn a_character_not_named_inside_a_figure_leaves_it_out() {
    let r = read(&tally_bill("CGST @ 6%", "SGST @ 6%", "\u{fffd}2,800.00"));
    // It may be a digit: 12,800.00.
    assert_eq!(total(&r), None, "{:?}", r.rejected);
}

/// A licence at 1,000.00 with 18% IGST, its heads each printed as `CGST - 0%`.
fn licence_bill() -> Vec<Text<'static>> {
    vec![
        ("Annexure", 549, 20, 102),
        ("Cauvery Software India Private Limited", 80, 69, 300),
        ("4th Floor, Lake Towers", 80, 91, 226),
        ("TAX INVOICE", 480, 120, 120),
        ("Date:", 706, 69, 38),
        ("May 23, 2026", 911, 69, 96),
        ("Invoice No.:", 706, 95, 83),
        ("CS12002520", 911, 95, 98),
        ("Bill To", 229, 382, 41),
        ("Pamba Stores", 79, 420, 120),
        ("Product Description", 501, 624, 139),
        ("Amount", 956, 624, 55),
        ("Yearly licence", 494, 649, 155),
        ("INR 1,000.00", 997, 649, 112),
        ("Subtotal", 790, 735, 58),
        ("INR 1,000.00", 997, 735, 112),
        ("CGST - 0%", 767, 764, 81),
        ("INR 0.00", 1046, 764, 63),
        ("SGST - 0%", 768, 792, 80),
        ("INR 0.00", 1046, 792, 63),
        ("IGST - IN 18%", 745, 819, 104),
        ("INR 180.00", 1006, 819, 103),
        ("Total", 815, 875, 33),
        ("INR 1,180.00", 997, 875, 112),
        ("Please refer to the quote and/or", 72, 1078, 260),
        (
            "proforma invoice for details of quantity and services provided.",
            336,
            1078,
            500,
        ),
    ]
}

#[test]
fn a_rate_after_a_dash_is_the_rate_of_its_head() {
    let r = read(&licence_bill());
    assert_eq!(tax(&r, "IGST"), Some(18_000), "{:?}", r.rejected);
    assert_eq!(total(&r), Some(118_000), "{:?}", r.rejected);
}

#[test]
fn a_minus_before_an_amount_is_still_refused() {
    let mut texts = licence_bill();
    texts[20].0 = "IGST";
    texts[21].0 = "- 180.00";
    let r = read(&texts);
    assert_eq!(tax(&r, "IGST"), None, "{:?}", r.rejected);
}

#[test]
fn a_page_mark_is_no_supplier_and_a_company_of_india_is() {
    let r = read(&licence_bill());
    assert_eq!(
        supplier(&r),
        Some("Cauvery Software India Private Limited"),
        "{:?}",
        r.rejected
    );
}

#[test]
fn the_end_of_a_companys_name_is_no_name() {
    // The words of a name can stand too far apart to be one text.
    for (start, end) in [
        ("Cauvery Software", "Private Limited"),
        ("Cauvery Pvt.", "LTD."),
    ] {
        let mut texts = licence_bill();
        texts[1] = (start, 80, 69, 140);
        texts.push((end, 420, 69, 100));
        let r = read(&texts);
        assert_ne!(supplier(&r), Some(end), "{:?}", r.rejected);
    }
}

#[test]
fn proforma_in_a_sentence_is_no_title_but_a_title_is() {
    // `licence_bill` is read at all only when the sentence at its foot is no title.
    let _ = read(&licence_bill());
    for title in ["Proforma Invoice", "PROFORMA INVOICE (Original)"] {
        let mut texts = licence_bill();
        // On a row of its own, in place of the sentence.
        texts.truncate(24);
        texts.push((title, 480, 1078, 160));
        let lines = texts
            .iter()
            .map(|(text, x, y, width)| OcrLine {
                page: 1,
                text: (*text).to_owned(),
                bbox: [*x, *y, *width, 18],
                confidence_permille: 900,
                tilt_permille: None,
            })
            .collect();
        let ocr = OcrOutput {
            doc_hash: "5c".repeat(32),
            lines,
        };
        assert!(read_bill(&ocr, &Masters::default()).is_err(), "{title}");
    }
}

#[test]
fn proforma_as_a_piece_of_its_own_in_a_sentence_is_no_title() {
    // A scan's text layer gives every word apart.
    let mut texts = licence_bill();
    texts.truncate(25);
    let words = "Please refer to the quote and/or proforma invoice for details provided.";
    let mut x = 72;
    for word in words.split(' ') {
        let width = 8 * u32::try_from(word.len()).unwrap();
        texts.push((word, x, 1078, width));
        x += width + 24;
    }
    assert_eq!(total(&read(&texts)), Some(118_000));
}

#[test]
fn the_name_a_bill_is_signed_for_stands_in_for_a_heading_that_is_a_picture() {
    let mut texts = licence_bill();
    texts[1].0 = "Regd. Office: 9";
    texts.push(("For Cauvery Software Pvt. Ltd", 80, 1200, 265));
    let r = read(&texts);
    let name = r.draft.party_name.as_ref().unwrap();
    assert_eq!(name.value, "Cauvery Software Pvt. Ltd");
    // Only its place says whose name it is.
    assert_eq!(name.confidence_permille, 0);
}

#[test]
fn a_client_number_heads_no_buyers_block() {
    let mut texts = licence_bill();
    texts.push(("Client ID: PS", 80, 150, 101));
    texts.push(("GSTIN: 29AAGCB7383J1Z4", 80, 180, 219));
    let r = read(&texts);
    let gstin = r.draft.supplier_gstin.as_ref().map(|g| g.value.as_str());
    assert_eq!(gstin, Some("29AAGCB7383J1Z4"), "{:?}", r.rejected);
}

/// `Total` with the value before tax, the tax and the whole on one line, under a small table.
fn summary_bill(figures: [&'static str; 3]) -> Vec<Text<'static>> {
    let mut texts = licence_bill();
    texts.truncate(14);
    texts.extend([
        ("SUMMARY", 125, 665, 103),
        ("Total", 149, 778, 38),
        (figures[0], 633, 778, 112),
        (figures[1], 800, 778, 90),
        (figures[2], 960, 778, 112),
    ]);
    texts
}

#[test]
fn of_several_figures_after_total_the_one_the_others_make_is_the_total() {
    let r = read(&summary_bill([
        "INR 1,000.00",
        "INR 180.00",
        "INR 1,180.00",
    ]));
    let whole = r.draft.document_total.as_ref().unwrap();
    assert_eq!((whole.value.get(), whole.confidence_permille), (118_000, 0));
    // Figures that do not add up are no one's total.
    let r = read(&summary_bill([
        "INR 1,000.00",
        "INR 180.00",
        "INR 1,190.00",
    ]));
    assert_eq!(total(&r), None, "{:?}", r.rejected);
}
