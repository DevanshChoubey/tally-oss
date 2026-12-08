//! Round s58: the group ledgers report with Auto Column through the API.
//!
//! Source, read 2026-12-08: the product's How to Use Reports page
//! (<https://help.tallysolutions.com/working-with-reports/>): "Press Alt+N (Auto Column) to repeat
//! the columns of the current report based on the selected option." Each Monthly column repeats
//! GSTIN, Opening, Debit, Credit and Closing for its month.
//!
//! The books are the S23 fixture with SI/0001 of 5 Oct 2026 to the Karnataka buyer: 10 Widgets
//! for Rs 10,000.00, CGST 900.00 and SGST 900.00, value 11,800.00 (derived in
//! `s23_einvoice_notes.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_core::{Outcome, Paise, Period, SignedAmount};
use ledgerly_model::{BaseVoucherKind, ReservedGroup, Scenario};
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, DrillKey, ReportFilter, ReportKind, ReportParams,
};
use s23_fixture::{KA_BUYER, company_file, group, note_of, save_note};
use time::macros::date;

fn amount(c: &Cell) -> Option<SignedAmount> {
    if let Cell::Amount(a) = c {
        Some(*a)
    } else {
        None
    }
}

// provenance: derived: SI/0001 debits the buyer 11,800.00 on 5 Oct. October opens nil, debits
// 11,800.00 and closes 11,800.00 Dr; November opens at October's closing, has no movement and
// closes 11,800.00 Dr.
#[test]
fn the_group_ledgers_report_repeats_its_columns_per_month() {
    let (_dir, mut api) = company_file();
    save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let params = ReportParams {
        kind: ReportKind::GroupLedgers(group(ReservedGroup::SundryDebtors)),
        period: Period::new(date!(2026 - 10 - 01), date!(2026 - 11 - 30)).unwrap(),
        as_of: date!(2026 - 11 - 30),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Monthly,
        filter: ReportFilter::default(),
        exceptions_only: false,
    };
    let report = match api.report(&params).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("expected the columns, got {u:?}"),
    };
    let heads: Vec<&str> = report.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        heads,
        [
            "Oct 2026 GSTIN",
            "Oct 2026 Opening",
            "Oct 2026 Debit",
            "Oct 2026 Credit",
            "Oct 2026 Closing",
            "Nov 2026 GSTIN",
            "Nov 2026 Opening",
            "Nov 2026 Debit",
            "Nov 2026 Credit",
            "Nov 2026 Closing",
        ]
    );
    let row = report
        .rows
        .iter()
        .find(|r| r.key == Some(DrillKey::Ledger(KA_BUYER)))
        .unwrap();
    let total = SignedAmount::dr(Paise::new(1_180_000));
    assert_eq!(amount(&row.cells[1]), Some(SignedAmount::dr(Paise::ZERO)));
    assert_eq!(amount(&row.cells[2]), Some(total));
    assert_eq!(amount(&row.cells[4]), Some(total));
    assert_eq!(amount(&row.cells[6]), Some(total));
    assert_eq!(amount(&row.cells[7]), None);
    assert_eq!(amount(&row.cells[9]), Some(total));
}
