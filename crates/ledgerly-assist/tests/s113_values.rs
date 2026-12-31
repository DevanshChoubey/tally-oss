//! Round s113: four faults seen on real bills: a credit-note column or table on a tax invoice, a
//! date followed by its time, the rupee sign read as `?`, and a round-off with its minus after it.
//!
//! provenance: derived. Every bill here is invented; what each line says is read by hand from the
//! line as it is written in the test.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap"
)]

use ledgerly_assist::AssistError;
use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill_on};
use ledgerly_core::Gstin;
use ledgerly_model::Masters;
use time::macros::date;

const OWN: &str = "29ZZZZZ2222Z1ZA";

/// One row: each text with the place its left edge stands at.
type Line<'a> = &'a [(&'a str, u32)];

fn page_at(rows: &[Line<'_>], confidence: u16) -> OcrOutput {
    let mut lines = Vec::new();
    for (y, row) in (0_u32..).zip(rows) {
        for (text, x) in *row {
            lines.push(OcrLine {
                page: 1,
                text: (*text).to_owned(),
                bbox: [
                    *x,
                    60 + y * 26,
                    7 * u32::try_from(text.chars().count()).unwrap(),
                    12,
                ],
                confidence_permille: confidence,
                tilt_permille: None,
            });
        }
    }
    OcrOutput {
        doc_hash: "ab".repeat(32),
        lines,
    }
}

fn try_read_at(rows: &[Line<'_>], confidence: u16) -> Result<OcrReading, AssistError> {
    let own = [Gstin::parse(OWN).unwrap()];
    read_bill_on(
        &page_at(rows, confidence),
        &Masters::default(),
        &own,
        Some(date!(2026 - 12 - 26)),
    )
}

fn read_at(rows: &[Line<'_>], confidence: u16) -> OcrReading {
    try_read_at(rows, confidence).unwrap()
}

fn refused(rows: &[Line<'_>]) -> bool {
    matches!(try_read_at(rows, 0), Err(AssistError::Unsupported(_)))
}

fn one_per_row<'a>(texts: &'a [&'a str]) -> Vec<Vec<(&'a str, u32)>> {
    texts.iter().map(|t| vec![(*t, 60)]).collect()
}

fn lines_refused(texts: &[&str]) -> bool {
    let rows = one_per_row(texts);
    let rows: Vec<Line<'_>> = rows.iter().map(Vec::as_slice).collect();
    refused(&rows)
}

// --- 1. a credit note is a title, not any line that starts with the words ------------------------

const HEAD: [Line<'static>; 3] = [
    &[("TAX INVOICE", 300)],
    &[("Invoice No: KS/42", 60)],
    &[("Invoice Date: 15/09/2026", 60)],
];
const ITEMS: [Line<'static>; 2] = [
    &[
        ("Description", 60),
        ("Qty", 250),
        ("Rate", 330),
        ("Credit Note Amt", 430),
        ("Amount", 620),
    ],
    &[
        ("Steel bracket", 60),
        ("2", 250),
        ("500.00", 330),
        ("0.00", 430),
        ("1,000.00", 620),
    ],
];
const TOTALS: [Line<'static>; 4] = [
    &[("Taxable Value", 330), ("1,000.00", 620)],
    &[("CGST @ 9%", 330), ("90.00", 620)],
    &[("SGST @ 9%", 330), ("90.00", 620)],
    &[("Grand Total", 330), ("1,180.00", 620)],
];
const NOTES: [Line<'static>; 2] = [
    &[
        ("Credit Note Number", 60),
        ("Date", 250),
        ("Particulars", 380),
        ("Amount", 560),
    ],
    &[
        ("CN/7", 60),
        ("02/08/2026", 250),
        ("Rate difference", 380),
        ("75.00", 560),
    ],
];

fn assert_the_invoice(r: &OcrReading) {
    let draft = &r.draft;
    assert_eq!(draft.invoice_number.as_ref().unwrap().value, "KS/42");
    assert_eq!(draft.date.as_ref().unwrap().value, date!(2026 - 09 - 15));
    // 1,000.00 + 90.00 + 90.00 = 1,180.00.
    assert_eq!(
        draft.document_total.as_ref().unwrap().value.get(),
        118_000,
        "{:?}",
        r.rejected
    );
}

#[test]
fn a_column_headed_credit_note_amt_does_not_refuse_a_tax_invoice() {
    let rows: Vec<Line<'_>> = [&HEAD[..], &ITEMS, &TOTALS].concat();
    let r = read_at(&rows, 0);
    assert_the_invoice(&r);
    for item in &r.draft.items {
        assert_eq!(item.name.value, "Steel bracket");
        assert!(item.amount.iter().all(|a| a.value.get() == 100_000));
    }
}

/// An OCR engine lost the first letter of the title; the row of column headings is as clear as before.
#[test]
fn a_title_with_its_first_letter_misread_still_says_tax_invoice() {
    let title: [Line<'_>; 1] = [&[("lax Invoice", 300)]];
    let gap: [Line<'_>; 1] = [&[]];
    let rows: Vec<Line<'_>> = [&title[..], &HEAD[1..], &ITEMS, &TOTALS, &gap, &NOTES].concat();
    assert_the_invoice(&read_at(&rows, 0));
    // Another word before `Invoice` is no such title, and a credit note stays refused.
    let other: [Line<'_>; 1] = [&[("Old Invoice", 300)]];
    let rows: Vec<Line<'_>> = [&other[..], &HEAD[1..], &ITEMS, &TOTALS, &gap, &NOTES].concat();
    assert!(refused(&rows));
    assert!(lines_refused(&["lax Invoice", "Credit Note No: CN/12"]));
}

#[test]
fn a_small_table_of_credit_notes_does_not_refuse_and_gives_no_value() {
    let gap: [Line<'_>; 1] = [&[]];
    let rows: Vec<Line<'_>> = [&HEAD[..], &ITEMS, &TOTALS, &gap, &NOTES].concat();
    let r = read_at(&rows, 0);
    assert_the_invoice(&r);
    assert!(
        r.draft
            .items
            .iter()
            .all(|i| i.name.value == "Steel bracket"),
        "{:?}",
        r.draft.items
    );
    assert!(r.rejected.iter().any(|x| x.field == "credit_note_table"));
}

#[test]
fn the_date_of_a_credit_note_in_a_table_is_never_the_bills() {
    let head: [Line<'_>; 2] = [&[("TAX INVOICE", 300)], &[("Invoice No: KS/42", 60)]];
    let rows: Vec<Line<'_>> = [&head[..], &NOTES].concat();
    let r = read_at(&rows, 0);
    assert_eq!(r.draft.date, None);
    assert_eq!(r.draft.document_total, None);
    assert_eq!(r.draft.lines, []);
    assert_eq!(r.draft.items, []);
}

#[test]
fn a_heading_row_read_as_one_text_does_not_refuse() {
    let rows: [Line<'_>; 2] = [
        &[("TAX INVOICE", 300)],
        &[("Credit Note Number Date Particulars Amount", 60)],
    ];
    assert!(!refused(&rows));
    let debit: [Line<'_>; 2] = [
        &[("Tax Invoice (Original)", 300)],
        &[("Debit Note No", 60), ("Date", 250), ("Amount", 380)],
    ];
    assert!(!refused(&debit));
}

#[test]
fn a_credit_note_by_its_title_is_still_refused() {
    for title in [
        "CREDIT NOTE",
        "CREDIT NOTE (Original)",
        "Credit Note No: CN/12",
        "Credit Note No. CN/12",
        "Credit Note Number",
        "Credit Note Amount: 500.00",
        "Credit Note Amt",
        "GST CREDIT NOTE",
        "Tax Credit Note",
        "(Credit Note)",
        "CREDIT / DEBIT NOTE",
        "Debit/Credit Note",
        "Sales Return / Credit Note",
        "DEBIT NOTE",
        "PRO-FORMA INVOICE",
        "Pro Forma Invoice",
        "Sales Quotation",
        "ESTIMATE No. 4",
        "CREDIT NOT",
        "REDIT NOTE",
    ] {
        // At the top, and low on a page that names the invoice it is against.
        assert!(lines_refused(&[title, "Invoice No: KS/42"]), "{title}");
        assert!(
            lines_refused(&["Against Tax Invoice No: KS/42", "Total 500.00", title]),
            "{title}"
        );
    }
}

#[test]
fn a_title_cut_into_pieces_is_refused() {
    let apart: [Line<'_>; 1] = [&[("CREDIT", 200), ("NOTE", 400)]];
    assert!(refused(&apart));
    let close: [Line<'_>; 1] = [&[("CREDIT", 200), ("NOTE", 248)]];
    assert!(refused(&close));
}

#[test]
fn a_credit_note_is_refused_when_the_table_heading_is_not_clearly_a_tables() {
    let header: Line<'_> = &[
        ("Credit Note Number", 60),
        ("Date", 250),
        ("Particulars", 380),
        ("Amount", 560),
    ];
    let title: Line<'_> = &[("TAX INVOICE", 300)];
    // No title `Tax Invoice`: the credit note's own title may be the part that was cut off.
    assert!(refused(&[header]));
    assert!(refused(&[&[("Against Tax Invoice No: KS/42", 60)], header]));
    // The words `Tax Invoice` below the heading, or heading a column, are no title of the page.
    assert!(refused(&[header, title]));
    assert!(refused(&[
        &[("Tax Invoice", 60), ("Date", 250), ("Amount", 380)],
        header
    ]));
    // A label with its value, not a heading row.
    assert!(refused(&[
        title,
        &[("Credit Note No", 60), ("CN/12", 250), ("Date", 380)]
    ]));
    assert!(refused(&[title, &[("Credit Note No", 60), ("Date", 250)]]));
    // The title itself is never a heading, whatever stands beside it.
    assert!(refused(&[
        title,
        &[("CREDIT NOTE", 60), ("Date", 250), ("Amount", 380)]
    ]));
}

// --- 2. a date followed by its time --------------------------------------------------------------

#[test]
fn a_date_followed_by_a_time_is_read() {
    for text in [
        "Bill Date : 29/07/2025 16:02:29",
        "Bill Date : 29-Jul-2025 4:02 PM",
        "Bill Date : 29 Jul 2025 04:02PM",
        "Bill Date : 29/07/2025 4:02:29 am",
        "Bill Date : 29/07/2025 00:00:00",
    ] {
        let r = read_at(&[&[(text, 60)]], 900);
        let read = r.draft.date.as_ref().map(|d| d.value);
        assert_eq!(read, Some(date!(2025 - 07 - 29)), "{text} {:?}", r.rejected);
    }
}

#[test]
fn anything_but_a_well_formed_time_after_a_date_is_refused() {
    for tail in [
        "24:00:00",
        "16:60:00",
        "16:02:60",
        "16:2:29",
        "160229",
        "16:02:29 PM",
        "0:02 PM",
        "13:02 PM",
        "4 PM",
        "PM",
        "16:02:29 30",
        "16:02:29 to 30/07/2025",
        "4:02 PM IST",
        // With no seconds and no AM or PM it stays refused, as `a3_ocr.rs` has it.
        "10:30",
    ] {
        let text = format!("Bill Date : 29/07/2025 {tail}");
        let r = read_at(&[&[(text.as_str(), 60)]], 900);
        assert_eq!(r.draft.date, None, "{text}");
        assert!(r.rejected.iter().any(|x| x.field == "date"), "{text}");
    }
}

// --- 3. the rupee sign read as `?` ---------------------------------------------------------------

fn total_of(text: &str, confidence: u16) -> Option<i64> {
    read_at(&[&[(text, 60)]], confidence)
        .draft
        .document_total
        .map(|t| t.value.get())
}

#[test]
fn a_lone_question_mark_before_an_amount_is_passed_over_only_where_the_person_looks() {
    // 52,081.00 rupees are 52,08,100 paise.
    assert_eq!(
        total_of("TOTAL BILL AMOUNT: ? 52081.00", 0),
        Some(5_208_100)
    );
    assert_eq!(
        total_of("TOTAL BILL AMOUNT: ? 52,081.00", 0),
        Some(5_208_100)
    );
    assert_eq!(total_of("TOTAL BILL AMOUNT: ? 52081.00", 900), None);
}

#[test]
fn nothing_else_is_passed_over_before_an_amount() {
    for text in [
        // A `1` may be a digit of the figure.
        "TOTAL BILL AMOUNT: 1 52081.00",
        "TOTAL BILL AMOUNT: ?52081.00",
        "TOTAL BILL AMOUNT: ?? 52081.00",
        "TOTAL BILL AMOUNT: 5 ? 2081.00",
        "TOTAL BILL AMOUNT: ? 52081",
        "TOTAL BILL AMOUNT: ? 52O81.00",
        "TOTAL BILL AMOUNT: 52081.00 ?",
    ] {
        assert_eq!(total_of(text, 0), None, "{text}");
    }
}

// --- 4. a round-off with its minus after the figure ----------------------------------------------

#[test]
fn a_round_off_with_its_minus_after_the_figure_is_taken_off() {
    let off = |text: &str| {
        read_at(&[&[(text, 60)]], 0)
            .draft
            .round_off
            .map(|r| r.value.get())
    };
    // 0.04 rupees are 4 paise.
    assert_eq!(off("Round Off: 0.04-"), Some(-4));
    assert_eq!(off("Round Off: 0.04 -"), Some(-4));
    assert_eq!(off("Less Round Off: 0.04-"), Some(-4));
    // `/-` closes a figure in rupees and says no direction; two signs say two things.
    for text in [
        "Round Off: 0.04/-",
        "Round Off: +0.04-",
        "Round Off: -0.04-",
        "Round Off: (+)0.04-",
        "Round Off: 0.04--",
        "Round Off: 40.00-",
    ] {
        assert_eq!(off(text), None, "{text}");
    }
    let beside: [Line<'_>; 1] = [&[("Round Off", 60), ("0.04-", 400)]];
    let r = read_at(&beside, 0);
    assert_eq!(r.draft.round_off.map(|r| r.value.get()), Some(-4));
}
