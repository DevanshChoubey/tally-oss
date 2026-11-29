//! S25: the cost centre sample carries the mock's `cost-centres.*` figures.
//!
//! Provenance: `derived` by hand, the same working as the mock's `COST_ALLOC` comment
//! (design/mock-v2/index.html): Pune Dr 7,500.00 and Cr 2,000.00, closing 5,500.00 Dr; Nashik
//! Dr 4,500.00; Branches, holding both, Dr 12,000.00 Cr 2,000.00 closing 10,000.00 Dr; Head Office
//! Dr 6,000.00; the category Dr 18,000.00 Cr 2,000.00 closing 16,000.00 Dr.
//!
//! Seen failing (2026-11-29) against one mutation, then restored: the sample's first journal in
//! `src/cost_centres.rs` allocating 7,400 to Pune instead of 7,500.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Cell, ReportKind, ReportRow, default_report_params};
use ledgerly_core::{Clock, Outcome, Paise, SignedAmount};
use time::OffsetDateTime;

fn rs(n: i64) -> Paise {
    Paise::new(n * 100)
}

fn cells(row: &ReportRow) -> Vec<Option<SignedAmount>> {
    row.cells
        .iter()
        .map(|c| match c {
            Cell::Amount(a) => Some(*a),
            Cell::Empty => None,
            other @ (Cell::Signed(_)
            | Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Provisional { .. }
            | Cell::Unsupported(_)) => panic!("unexpected cell {other:?}"),
        })
        .collect()
}

#[test]
fn the_cost_category_summary_of_the_sample_matches_the_mock() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cost.ledgerly");
    let api = ledgerly_sample::cost_centres::create_with_cost_centres(
        &path,
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported")
    };
    let mut params = default_report_params(ReportKind::CostCategorySummary, &books).unwrap();
    let today = ledgerly_sample::today().unwrap();
    params.period = ledgerly_core::Period::new(books.company.fy_start, today).unwrap();
    params.as_of = today;
    let Outcome::Value(report) = api.report(&params).unwrap() else {
        panic!("report unsupported")
    };
    let got: Vec<(String, u8, Vec<Option<SignedAmount>>)> = report
        .rows
        .iter()
        .map(|r| (r.label.clone(), r.depth, cells(r)))
        .collect();
    let dr = |n| Some(SignedAmount::dr(rs(n)));
    let cr = |n| Some(SignedAmount::cr(rs(n)));
    assert_eq!(
        got,
        vec![
            (
                "Primary Cost Category".to_owned(),
                0,
                vec![dr(18_000), cr(2_000), dr(16_000)]
            ),
            (
                "Branches".to_owned(),
                1,
                vec![dr(12_000), cr(2_000), dr(10_000)]
            ),
            ("Nashik".to_owned(), 2, vec![dr(4_500), None, dr(4_500)]),
            ("Pune".to_owned(), 2, vec![dr(7_500), cr(2_000), dr(5_500)]),
            (
                "Head Office".to_owned(),
                1,
                vec![dr(6_000), None, dr(6_000)]
            ),
        ]
    );
}
