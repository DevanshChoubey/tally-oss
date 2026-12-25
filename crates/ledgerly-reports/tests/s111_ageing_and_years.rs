//! S111: bills aged from the bill date, and the halves and years of Auto Column.
//!
//! Sources, read 2026-12-25: help.tallysolutions.com/manage-receivables-outstanding-tally-2/
//! ("ageing by bill dates or by due dates"; "Ageing indicates the period for which an amount has
//! remained outstanding, based on the invoice date or due date selected in the report"); the TDL
//! reference's Auto Column example, quoted at `ledgerly_reports::params::half_year_periods`.
//!
//! Provenance: `derived`. Bills of Customer One on 30 September 2026 (rupees, days counted on the
//! calendar):
//!
//! ```text
//! A   100  31 Aug, due 30 Sep   30 days old (31 Aug to 30 Sep)          0 days overdue
//! B   200  30 Aug, no due date  31 days old
//! C   400   1 Jul, due 31 Dec   30 + 31 + 30 = 91 days old              not yet due
//! D   800   2 Jul, due  2 Jul   90 days old                             90 days overdue
//! ```
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use ledgerly_core::{Date, FinancialYear, Outcome, Period, SignedAmount, VoucherId};
use ledgerly_model::{
    BillAllocation, BillRefKind, BillWiseConfig, Books, LedgerLine, LineRare, Voucher, VoucherMode,
    VoucherRare, VoucherStatus,
};
use ledgerly_reports::layouts::ReportLayout;
use ledgerly_reports::outstanding::outstanding;
use ledgerly_reports::params::{half_year_periods, quarter_periods, year_periods};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportKind, ReportParams};
use s26_fixture::*;
use time::macros::date;

fn dr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(n)))
}

fn bill(id: u64, name: &str, on: Date, due: Option<Date>, amount: i64) -> Voucher {
    let line = |ledger, amount, bills: Vec<BillAllocation>| LedgerLine {
        rare: LineRare::new(),
        ledger,
        amount,
        bills: bills.into(),
        cost: vec![].into(),
    };
    let owed = SignedAmount::dr(rs(amount));
    let opened = BillAllocation {
        kind: BillRefKind::New,
        name: name.into(),
        due_date: due,
        credit_days: None,
        amount: owed,
    };
    Voucher {
        id: VoucherId(id),
        type_id: SALES_TYPE,
        number: Some(name.into()),
        rare: VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: Some(CUSTOMER),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(CUSTOMER, owed, vec![opened]),
            line(SALES, SignedAmount::cr(rs(amount)), vec![]),
        ]
        .into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

fn with_bills() -> Books {
    let mut b = books();
    let customer = b.masters.ledgers.get_mut(&CUSTOMER).unwrap();
    customer.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let day = Some;
    for v in [
        bill(
            31,
            "A",
            date!(2026 - 08 - 31),
            day(date!(2026 - 09 - 30)),
            100,
        ),
        bill(32, "B", date!(2026 - 08 - 30), None, 200),
        bill(
            33,
            "C",
            date!(2026 - 07 - 01),
            day(date!(2026 - 12 - 31)),
            400,
        ),
        bill(
            34,
            "D",
            date!(2026 - 07 - 02),
            day(date!(2026 - 07 - 02)),
            800,
        ),
    ] {
        b.vouchers.insert(v.id, v);
    }
    b
}

fn receivable(columns: ColumnSpec) -> Report {
    let kind = ReportKind::Outstanding { receivable: true };
    let p = ReportParams {
        columns,
        ..params(kind, Detail::Detailed)
    };
    match outstanding(&with_bills(), &p, true).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

/// The columns and totals after the dates.
fn figures(report: &Report) -> Vec<(&str, Cell)> {
    let labels = report.columns.iter().map(|c| c.label.as_str());
    labels.zip(report.totals.clone()).skip(2).collect()
}

#[test]
fn ageing_by_bill_date_counts_from_the_bill() {
    let report = receivable(ColumnSpec::Layout(ReportLayout::AgeByBillDate));
    assert_eq!(
        figures(&report),
        [
            ("Pending", dr(1_500)),
            ("0-30 days", dr(100)),
            ("31-60 days", dr(200)),
            ("61-90 days", dr(800)),
            ("Over 90 days", dr(400)),
            ("On account", Cell::Empty),
            ("Net outstanding", dr(1_500)),
        ]
    );
    assert!(
        report
            .rows
            .iter()
            .all(|r| r.cells.len() == report.columns.len())
    );
    assert!(report.notes[0].contains("from the bill date"));
}

#[test]
fn ageing_by_due_date_is_as_it_was() {
    let report = receivable(ColumnSpec::Single);
    assert_eq!(
        figures(&report),
        [
            ("Pending", dr(1_500)),
            ("Not yet due", dr(400)),
            ("0-30 days", dr(100)),
            ("31-60 days", Cell::Empty),
            ("61-90 days", dr(800)),
            ("Over 90 days", Cell::Empty),
            ("No due date", dr(200)),
            ("On account", Cell::Empty),
            ("Net outstanding", dr(1_500)),
        ]
    );
}

fn span(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

#[test]
fn a_half_year_is_six_months_from_the_start_of_the_year() {
    let asked = span(date!(2026 - 05 - 10), date!(2027 - 01 - 15));
    let fy = FinancialYear::containing(asked.from()).unwrap();
    assert_eq!(
        half_year_periods(asked, fy).unwrap(),
        [
            span(date!(2026 - 05 - 10), date!(2026 - 09 - 30)),
            span(date!(2026 - 10 - 01), date!(2027 - 01 - 15)),
        ]
    );
    // The quarters are unchanged: April to June, July to September, and so on.
    let quarters = quarter_periods(asked, fy).unwrap();
    assert_eq!(
        quarters[1],
        span(date!(2026 - 07 - 01), date!(2026 - 09 - 30))
    );
    assert_eq!(quarters.len(), 4);
}

#[test]
fn a_year_is_a_financial_year() {
    let asked = span(date!(2025 - 06 - 01), date!(2027 - 04 - 10));
    assert_eq!(
        year_periods(asked).unwrap(),
        [
            span(date!(2025 - 06 - 01), date!(2026 - 03 - 31)),
            span(date!(2026 - 04 - 01), date!(2027 - 03 - 31)),
            span(date!(2027 - 04 - 01), date!(2027 - 04 - 10)),
        ]
    );
    let one = span(date!(2026 - 04 - 01), date!(2026 - 06 - 30));
    assert_eq!(year_periods(one).unwrap(), [one]);
}
