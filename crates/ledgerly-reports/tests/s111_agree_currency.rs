//! Round s111, review: a figure too small for the foreign currency's last place is a nil there,
//! written as a nil: no minus sign and no side.
//!
//! Provenance: `derived`. At 75 rupees for one dollar a paisa is 0.01 / 75 = 0.000133 dollars, which
//! is 0.00 to the nearest cent; 37 paise is 0.37 / 75 = 0.00493, 0.00 too, and 38 paise is 0.38 / 75
//! = 0.00507, 0.01. Nothing is owed in dollars on either side when the figure is nil.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

#[path = "../../ledgerly-engine/tests/s26_fixture/mod.rs"]
mod s26_fixture;

use ledgerly_core::{Outcome, Paise, Period, SignedAmount};
use ledgerly_model::Scenario;
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::in_currency::{CurrencyStatement, base_params, in_currency};
use ledgerly_reports::{
    Cell, ColumnHeader, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams,
    ReportRow, RowKind,
};
use s26_fixture::{USD, books_with_usd, rate};
use time::macros::date;

#[test]
fn a_figure_that_rounds_to_nothing_is_a_plain_nil() {
    let kind = AnalysisKind::InCurrency(CurrencyStatement::ProfitAndLoss, USD, rate("75"));
    let params = ReportParams {
        kind: ReportKind::Analysis(kind),
        period: Period::new(date!(2021 - 04 - 01), date!(2021 - 05 - 31)).unwrap(),
        as_of: date!(2021 - 05 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    };
    let p = Paise::new;
    let cells = vec![
        Cell::Signed(p(-1)),
        Cell::Signed(p(-37)),
        Cell::Signed(p(-38)),
        Cell::Amount(SignedAmount::dr(p(1))),
        Cell::Amount(SignedAmount::cr(p(37))),
        Cell::Amount(SignedAmount::cr(p(38))),
        Cell::Amount(SignedAmount::cr(p(0))),
        Cell::Provisional {
            amount: SignedAmount::cr(p(1)),
            reason: "not counted yet".to_owned(),
        },
    ];
    let base = Report {
        title: "Profit & Loss A/c".to_owned(),
        params: base_params(&params).unwrap(),
        columns: cells
            .iter()
            .map(|_| ColumnHeader {
                label: "Amount".to_owned(),
                period: None,
            })
            .collect(),
        rows: vec![ReportRow {
            key: None,
            label: "Loss".to_owned(),
            depth: 0,
            kind: RowKind::Ledger,
            cells: cells.clone(),
        }],
        totals: cells,
        notes: Vec::new(),
    };
    let shown = match in_currency(&books_with_usd(Vec::new()), &params, &base).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let wanted: Vec<Cell> = [
        "0.00", "0.00", "-0.01", "0.00", "0.00", "0.01 Cr", "0.00", "0.00",
    ]
    .iter()
    .map(|t| Cell::Text((*t).to_owned()))
    .collect();
    assert_eq!(shown.rows[0].cells, wanted);
    assert_eq!(shown.totals, wanted);
}
