//! Round s100: closing stock entered by hand, from the ledger command to the reports, over a
//! company file with no stock items. All data is fictional.
//!
//! Sources, read 2026-12-20: "Stock Items - FAQ" (<https://help.tallysolutions.com/stock-items-faq/>)
//! and "Stock Valuation - FAQ" (<https://help.tallysolutions.com/stock-valuation-faq/>): the
//! Stock-in-Hand ledger's opening is the stock on the books' first day, and closing stock is
//! entered on the ledger with a date and an amount. A date with no entry is refused (the pages do
//! not say what it holds).
//!
//! Books begin 1 April 2026. Godown stock opens at Dr 50,000, Capital at Cr 50,000. April: Cash Dr
//! and Sales Cr 100,000, then Purchases Dr and Cash Cr 30,000. May: Cash Dr and Sales Cr 60,000,
//! then Purchases Dr and Cash Cr 20,000. Entered closing values: 40,000 for 30 April, 45,000 for
//! 31 May.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, ClosingValue, LedgerLine, ReservedGroup, Scenario, Voucher, VoucherMode,
    VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{company, ok, plain, vtype};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(40);
const CAPITAL: LedgerId = LedgerId(41);
const GODOWN: LedgerId = LedgerId(42);
const SALES: LedgerId = LedgerId(43);
const BUYING: LedgerId = LedgerId(44);

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    }
}

fn journal(id: u64, on: time::Date, dr: LedgerId, cr: LedgerId, rupees: i64) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Journal),
        number: Some(format!("{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(dr, SignedAmount::dr(rs(rupees))),
            line(cr, SignedAmount::cr(rs(rupees))),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn value(on: time::Date, rupees: i64) -> ClosingValue {
    ClosingValue {
        date: on,
        amount: rs(rupees),
    }
}

/// A company file with no stock items, the books above, and the closing values entered through
/// the ledger command.
fn company_with_values() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(), clock).unwrap();
    let mut capital = plain(CAPITAL, "Capital", ReservedGroup::CapitalAccount);
    capital.opening = SignedAmount::cr(rs(50_000));
    let mut godown = plain(GODOWN, "Godown stock", ReservedGroup::StockInHand);
    godown.opening = SignedAmount::dr(rs(50_000));
    for l in [
        plain(CASH, "Cash", ReservedGroup::CashInHand),
        capital,
        godown.clone(),
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        plain(BUYING, "Purchases", ReservedGroup::PurchaseAccounts),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    godown.closing_values = vec![
        value(date!(2026 - 04 - 30), 40_000),
        value(date!(2026 - 05 - 31), 45_000),
    ];
    ok(api.execute(Command::AlterLedger(godown)));
    let entries = [
        (1, date!(2026 - 04 - 10), CASH, SALES, 100_000),
        (2, date!(2026 - 04 - 12), BUYING, CASH, 30_000),
        (3, date!(2026 - 05 - 10), CASH, SALES, 60_000),
        (4, date!(2026 - 05 - 12), BUYING, CASH, 20_000),
    ];
    for (id, on, dr, cr, rupees) in entries {
        ok(api.execute(Command::PostVoucher(journal(id, on, dr, cr, rupees))));
    }
    (dir, api)
}

fn params(kind: ReportKind, from: time::Date, to: time::Date, columns: ColumnSpec) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(from, to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn cells(report: &Report, label: &str) -> Vec<Cell> {
    report
        .rows
        .iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("no row {label:?} in {:#?}", report.rows))
        .cells
        .clone()
}

#[test]
fn monthly_columns_and_the_balance_sheet_use_one_stock_figure() {
    let (_dir, api) = company_with_values();
    let pl = ReportKind::ProfitAndLoss;
    let monthly = params(
        pl,
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 31),
        ColumnSpec::Monthly,
    );
    let report = ok(api.report(&monthly));
    // derived: April 100,000 + 40,000 - 50,000 - 30,000 = 60,000; May 60,000 + 45,000 - 40,000 -
    // 20,000 = 45,000.
    assert_eq!(
        cells(&report, "Gross profit"),
        vec![Cell::Signed(rs(60_000)), Cell::Signed(rs(45_000))]
    );
    // derived: on 31 May cash is 110,000 and stock 45,000, so assets are 155,000; liabilities are
    // capital 50,000 and the profit 60,000 + 45,000 = 105,000.
    // Detailed: the condensed sheet folds the closing stock into Current Assets.
    let sheet = ReportParams {
        detail: Detail::Detailed,
        ..params(
            ReportKind::BalanceSheet,
            date!(2026 - 04 - 01),
            date!(2026 - 05 - 31),
            ColumnSpec::Single,
        )
    };
    let report = ok(api.report(&sheet));
    assert_eq!(
        report.totals,
        vec![
            Cell::Amount(SignedAmount::cr(rs(155_000))),
            Cell::Amount(SignedAmount::dr(rs(155_000)))
        ]
    );
    assert_eq!(
        cells(&report, "Closing stock"),
        vec![Cell::Empty, Cell::Amount(SignedAmount::dr(rs(45_000)))]
    );
}

#[test]
fn funds_flow_and_a_missing_date_follow_the_same_values() {
    let (_dir, api) = company_with_values();
    let flow = ReportKind::Analysis(AnalysisKind::FundsFlow);
    let april_may = params(
        flow,
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 31),
        ColumnSpec::Single,
    );
    let report = ok(api.report(&april_may));
    // derived: working capital (Current Assets, which hold the stock) is 50,000 when the books
    // begin, 70,000 cash + 40,000 stock = 110,000 on 30 April and 110,000 cash + 45,000 stock =
    // 155,000 on 31 May: the flows are 60,000 and 45,000, the two months' gross profit.
    let [april, may] = report.rows.as_slice() else {
        panic!("two months expected, got {:#?}", report.rows);
    };
    assert_eq!(
        april.cells,
        vec![
            Cell::Amount(SignedAmount::dr(rs(50_000))),
            Cell::Amount(SignedAmount::dr(rs(110_000))),
            Cell::Signed(rs(60_000))
        ]
    );
    assert_eq!(may.cells[2], Cell::Signed(rs(45_000)));
    // derived: nothing is entered for 30 June, so a profit and loss for June is refused, naming
    // the ledger and the date.
    let june = params(
        ReportKind::ProfitAndLoss,
        date!(2026 - 06 - 01),
        date!(2026 - 06 - 30),
        ColumnSpec::Single,
    );
    match api.report(&june).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("Godown stock") && u.reason.contains("2026-06-30"));
        }
        other @ Outcome::Value(_) => panic!("expected a refusal, got {other:?}"),
    }
}
