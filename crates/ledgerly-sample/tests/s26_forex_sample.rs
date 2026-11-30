//! S26: the forex sample carries the mock's `forex.*` figures.
//!
//! Provenance: `derived` by hand, the working of `src/forex.rs` and the mock's `FX_ROWS` comment
//! (design/mock-v2/index.html): at a Standard Rate of 84 on 20 Nov 2026 (the last voucher date, so the day the
//! app opens the report as at), the Dollar Account's $500
//! (booked at 82, 41,000.00) is worth 42,000.00: 1,000.00 Cr on the forex ledger; GAI/01's $1,000
//! (booked at 83, 83,000.00) is worth 84,000.00: 1,000.00 Cr; total 2,000.00 Cr.
//!
//! Seen failing (2026-11-30) against one mutation, then restored: the sample's Standard Rate in
//! `src/forex.rs` set to 85 instead of 84. Seen failing again (2026-11-30) when the test was
//! changed to the app's own report parameters (as at 20 Nov): the rate was then entered on 21 Nov
//! and the report was `Unsupported` ("no Standard Rate is entered for USD on 2026-11-20"), as the
//! app capture showed; the rate was moved to 20 Nov.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Cell, ForexReport, ReportKind, default_report_params};
use ledgerly_core::{Clock, Outcome, Paise, SignedAmount};
use time::OffsetDateTime;

#[test]
fn the_unadjusted_forex_statement_of_the_sample_matches_the_mock() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forex.ledgerly");
    let api =
        ledgerly_sample::forex::create_with_forex(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
            .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported")
    };
    // The parameters the app opens the report with: as at the sample's last voucher date.
    let params = default_report_params(ReportKind::Forex(ForexReport::Unadjusted), &books).unwrap();
    let report = match api.report(&params).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("report unsupported: {u:?}"),
    };
    let cr = |rupees: i64| Cell::Amount(SignedAmount::cr(Paise::new(rupees * 100)));
    let got: Vec<(String, u8, Cell)> = report
        .rows
        .iter()
        .map(|r| (r.label.clone(), r.depth, r.cells[4].clone()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("Dollar Account".to_owned(), 0, cr(1_000)),
            ("Gulf Agro Imports".to_owned(), 0, cr(1_000)),
            ("GAI/01".to_owned(), 1, cr(1_000)),
        ]
    );
    assert_eq!(report.totals[4], cr(2_000));
}
