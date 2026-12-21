//! Round s110: reports over the whole financial year of a company whose books begin inside it, and
//! a credit limit report under a scenario.
//!
//! Provenance: `derived`, by hand. The books begin 1 October 2026 with Capital Cr 2,000.00, Till
//! Dr 1,500.00 and 500.00 of stock entered on a Stock-in-Hand ledger, which balance, and nothing
//! else. The year is 1 April 2026 to 31 March 2027: six of its months, October to March, hold
//! books. Working capital is 1,500.00 on every date from the first (the stock of a closing date
//! with no value entered is nil, so it is counted before the books begin alone).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, LedgerId, Outcome, Paise, Period, SignedAmount};
use ledgerly_model::{BaseVoucherKind, Company, Ledger, ReservedGroup, Scenario};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{company, ok, plain, vtype};
use time::OffsetDateTime;
use time::macros::date;

fn books() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let company = Company {
        books_begin: date!(2026 - 10 - 01),
        ..company()
    };
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&dir.path().join("c.ledgerly"), &company, clock).unwrap();
    for (id, name, kind, opening) in [
        (
            40,
            "Capital",
            ReservedGroup::CapitalAccount,
            SignedAmount::cr(Paise::new(200_000)),
        ),
        (
            41,
            "Till",
            ReservedGroup::CashInHand,
            SignedAmount::dr(Paise::new(150_000)),
        ),
        (
            42,
            "Stock",
            ReservedGroup::StockInHand,
            SignedAmount::dr(Paise::new(50_000)),
        ),
    ] {
        ok(api.execute(Command::CreateLedger(Ledger {
            opening,
            ..plain(LedgerId(id), name, kind)
        })));
    }
    (dir, api)
}

fn year(kind: ReportKind, columns: ColumnSpec) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn shown(api: &Api, p: &ReportParams) -> Report {
    match api.report(p).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("refused: {u:?}"),
    }
}

#[test]
fn monthly_columns_start_with_the_month_the_books_begin() {
    let (_dir, api) = books();
    for kind in [ReportKind::TrialBalance, ReportKind::BalanceSheet] {
        let report = shown(&api, &year(kind.clone(), ColumnSpec::Monthly));
        // Two columns for each of the six months.
        assert_eq!(report.columns.len(), 12, "{kind:?}");
        assert!(report.columns[0].label.starts_with("Oct 2026"), "{kind:?}");
        let said = "Columns that end before the books begin on 2026-10-01 are left out.";
        assert!(report.notes.iter().any(|n| n == said), "{:?}", report.notes);
    }
}

#[test]
fn the_funds_flow_starts_with_the_month_the_books_begin() {
    let (_dir, api) = books();
    let kind = ReportKind::Analysis(AnalysisKind::FundsFlow);
    let report = shown(&api, &year(kind, ColumnSpec::Single));
    let months: Vec<&str> = report.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        months,
        [
            "Oct 2026", "Nov 2026", "Dec 2026", "Jan 2027", "Feb 2027", "Mar 2027"
        ]
    );
}

#[test]
fn the_whole_years_profit_and_loss_opens_with_the_stock_the_books_began_with() {
    // The year holds nothing before 1 October, so its opening stock is that day's 500.00. The
    // period from 1 October itself always showed it; the whole year was refused.
    let (_dir, api) = books();
    let report = shown(&api, &year(ReportKind::ProfitAndLoss, ColumnSpec::Single));
    let opening = report.rows.iter().find(|r| r.label == "Opening stock");
    assert_eq!(
        opening.unwrap().cells,
        [Cell::Amount(SignedAmount::dr(Paise::new(50_000)))]
    );
}

#[test]
fn credit_limits_under_a_scenario_of_voucher_types_are_refused() {
    // The report counts the vouchers in the books only, so under a scenario that adds others it
    // would show figures of the actual books under the scenario's name.
    let (_dir, api) = books();
    let mut p = year(
        ReportKind::Analysis(AnalysisKind::CreditLimits),
        ColumnSpec::Single,
    );
    assert!(matches!(api.report(&p).unwrap(), Outcome::Value(_)));
    p.scenario = Scenario::WithTypes(vec![vtype(BaseVoucherKind::Memorandum)]);
    let Outcome::Unsupported(u) = api.report(&p).unwrap() else {
        panic!("the scenario was ignored");
    };
    assert!(u.what.contains("scenario"), "{u:?}");
}
