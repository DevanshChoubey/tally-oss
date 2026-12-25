//! S111: a report with any number of columns prints with every figure whole, or not at all.
//!
//! Provenance: `derived` from the rule itself (never a wrong number: a figure broken over two lines
//! reads as another) and from A4's 595 points less two margins of 36, 523 points: six columns of
//! eleven-character figures at 9 points (about 50 points each with their padding) fit it, thirty do
//! not.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_print::pdf::{ColumnAlign, PageItem, ReportPage, render_wide_report_pages_with};
use ledgerly_print::setup::PrintSetup;
use ledgerly_print::template::PrintError;

const FIGURE: &str = "1,06,715.00";

fn page(figures: usize) -> ReportPage {
    let mut headings = vec!["Particulars".to_owned()];
    headings.extend((0..figures).map(|n| format!("Ledger {n}")));
    let mut row = vec!["Shree Ganesh Traders".to_owned()];
    row.extend(std::iter::repeat_n(FIGURE.to_owned(), figures));
    let mut aligns = vec![ColumnAlign::Left];
    aligns.extend(std::iter::repeat_n(ColumnAlign::Right, figures));
    ReportPage {
        company: "Test Traders".to_owned(),
        title: "Sales Register".to_owned(),
        period: "01-05-2026 to 31-05-2026".to_owned(),
        headings,
        rows: vec![row],
        notes: Vec::new(),
        aligns,
        styles: Vec::new(),
    }
}

#[test]
fn figures_that_fit_are_printed_whole() {
    let doc = render_wide_report_pages_with(&page(6), &PrintSetup::default()).unwrap();
    let items = doc.pages.iter().flat_map(|p| p.items.iter());
    let whole = items
        .filter(|i| matches!(i, PageItem::Text { text, .. } if text == FIGURE))
        .count();
    assert_eq!(whole, 6);
}

#[test]
fn more_columns_than_the_page_is_wide_are_refused() {
    match render_wide_report_pages_with(&page(30), &PrintSetup::default()) {
        Err(PrintError::Unsupported { reason }) => {
            assert!(reason.contains("31 columns"), "{reason}");
            assert!(reason.contains("CSV"), "{reason}");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}
