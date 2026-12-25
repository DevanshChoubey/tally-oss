//! Round s111: a statement shown in a foreign currency at the rate the user gives.
//!
//! Provenance: `derived`. "If the exchange rate isn't specified, you can enter it here ... You can
//! also observe the exchange rate in the report"
//! (<https://help.tallysolutions.com/view-reports-with-foreign-currency/>, read 2026-12-25). Each
//! figure is the rupee figure divided by the rate, to the nearest cent.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

#[path = "../../ledgerly-engine/tests/s26_fixture/mod.rs"]
mod s26_fixture;

use ledgerly_core::{Outcome, Paise, Period, SignedAmount};
use ledgerly_model::{Books, Scenario};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::in_currency::{CurrencyStatement, base_params, in_currency};
use ledgerly_reports::{
    Cell, ColumnHeader, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams,
    ReportRow, RowKind,
};
use s26_fixture::{USD, books, books_with_usd, rate};
use time::macros::date;

fn params(at: &str) -> ReportParams {
    ReportParams {
        kind: ReportKind::Analysis(AnalysisKind::InCurrency(
            CurrencyStatement::TrialBalance,
            USD,
            rate(at),
        )),
        period: Period::new(date!(2021 - 04 - 01), date!(2021 - 05 - 31)).unwrap(),
        as_of: date!(2021 - 05 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

/// A statement of two rows of 100.00 and their total, a loss, a provisional value and a date.
fn base(at: &str) -> Report {
    let dr = |p| Cell::Amount(SignedAmount::dr(Paise::new(p)));
    let row = |label: &str, cells| ReportRow {
        key: None,
        label: label.to_owned(),
        depth: 0,
        kind: RowKind::Ledger,
        cells,
    };
    Report {
        title: "Trial Balance".to_owned(),
        params: base_params(&params(at)).unwrap(),
        columns: vec![ColumnHeader {
            label: "Closing".to_owned(),
            period: None,
        }],
        rows: vec![
            row("A", vec![dr(10_000)]),
            row(
                "B",
                vec![Cell::Amount(SignedAmount::cr(Paise::new(10_000)))],
            ),
            row("Loss", vec![Cell::Signed(Paise::new(-10_000))]),
            row(
                "Stock",
                vec![Cell::Provisional {
                    amount: SignedAmount::dr(Paise::new(10_000)),
                    reason: "the stock is not counted yet".to_owned(),
                }],
            ),
            row("Day", vec![Cell::Date(date!(2021 - 05 - 31))]),
        ],
        totals: vec![dr(20_000)],
        notes: Vec::new(),
    }
}

fn shown(books: &Books, at: &str) -> Report {
    match in_currency(books, &params(at), &base(at)).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn text(t: &str) -> Cell {
    Cell::Text(t.to_owned())
}

#[test]
fn each_figure_is_divided_by_the_rate_and_the_rate_is_on_the_report() {
    let r = shown(&books_with_usd(Vec::new()), "75");
    // 100 / 75 = 1.3333 -> 1.33. The total is 200 / 75 = 2.6667 -> 2.67, not 1.33 + 1.33.
    let cells: Vec<&Cell> = r.rows.iter().map(|row| &row.cells[0]).collect();
    assert_eq!(cells[0], &text("1.33 Dr"));
    assert_eq!(cells[1], &text("1.33 Cr"));
    assert_eq!(cells[2], &text("-1.33"));
    assert_eq!(cells[3], &text("1.33 Dr"));
    assert_eq!(cells[4], &Cell::Date(date!(2021 - 05 - 31)));
    assert_eq!(r.totals, [text("2.67 Dr")]);
    assert_eq!(r.title, "Trial Balance in a Foreign Currency");
    assert!(r.notes[0].contains("USD") && r.notes[0].contains("75"));
    assert!(r.notes.iter().any(|n| n == "the stock is not counted yet"));
    assert_eq!(r.params, params("75"));
}

#[test]
fn a_half_cent_is_rounded_away_from_zero() {
    // 100 / 800 = 0.125 -> 0.13; 200 / 800 = 0.25.
    let r = shown(&books_with_usd(Vec::new()), "800");
    assert_eq!(r.rows[0].cells[0], text("0.13 Dr"));
    assert_eq!(r.totals, [text("0.25 Dr")]);
}

#[test]
fn a_rate_of_nothing_and_an_unknown_currency_are_refused() {
    assert!(matches!(
        in_currency(&books_with_usd(Vec::new()), &params("0"), &base("0")).unwrap(),
        Outcome::Unsupported(_)
    ));
    assert!(in_currency(&books(), &params("75"), &base("75")).is_err());
}

#[test]
fn the_statement_is_worked_out_in_the_companys_currency_first() {
    let p = base_params(&params("75")).unwrap();
    assert_eq!(p.kind, ReportKind::TrialBalance);
    assert_eq!(base_params(&p), None);
}
