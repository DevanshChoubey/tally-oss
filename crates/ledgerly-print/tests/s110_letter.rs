//! Round s110: letters to a party (`ledgerly_print::letter`).
//!
//! Provenance: derived. The texts a letter must hold are the ones each test puts in it; the
//! refusals are the rules in the module's docs. Nothing is computed by a letter.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_print::letter::{
    Letter, LetterBlock, LetterColumn, LetterRow, LetterTable, render_letter,
};
use ledgerly_print::template::PrintError;

fn row(cells: &[&str]) -> LetterRow {
    LetterRow {
        cells: cells.iter().map(|c| (*c).to_owned()).collect(),
        bold: false,
    }
}

fn letter(rows: Vec<LetterRow>) -> Letter {
    Letter {
        company: "Test Traders".to_owned(),
        company_lines: vec!["Pune".to_owned()],
        title: "Statement of account".to_owned(),
        date_line: "01-06-2026 to 30-06-2026".to_owned(),
        to: vec!["Asha Stores".to_owned()],
        body: vec![LetterBlock::Table(LetterTable {
            headings: vec!["Particulars".to_owned(), "Balance".to_owned()],
            columns: vec![LetterColumn::Text, LetterColumn::Figure],
            rows,
        })],
    }
}

/// How many times `wanted` is written in the PDF's uncompressed text.
fn count(pdf: &[u8], wanted: &str) -> usize {
    let wanted = format!("({wanted})");
    pdf.windows(wanted.len())
        .filter(|w| *w == wanted.as_bytes())
        .count()
}

#[test]
fn a_figure_stays_whole_and_the_heading_repeats_on_each_page() {
    // 200 rows of at least one 9 point line each need at least 1,800 points, more than two A4
    // pages of 842 points, so there are three pages or more and as many headings.
    let rows = (0..200).map(|_| row(&["Sale", "1,23,456.00 Dr"])).collect();
    let doc = render_letter(&letter(rows)).unwrap();
    assert_eq!(count(&doc.pdf, "1,23,456.00 Dr"), 200);
    assert!(count(&doc.pdf, "Balance") >= 3);
    assert_eq!(count(&doc.pdf, "Asha Stores"), 1);
}

#[test]
fn a_row_with_a_missing_cell_is_refused() {
    // A figure would print under another heading.
    let out = render_letter(&letter(vec![row(&["Sale"])]));
    assert!(matches!(out, Err(PrintError::Render { .. })), "{out:?}");
}

#[test]
fn amounts_too_wide_for_the_page_are_refused() {
    // 300 digits of about 4 to 5 points each are over 1,000 points; A4 is 595 points wide.
    let out = render_letter(&letter(vec![row(&["Sale", &"9".repeat(300)])]));
    assert!(
        matches!(out, Err(PrintError::Unsupported { .. })),
        "{out:?}"
    );
}
