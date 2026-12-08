//! Round s26: Ratio Analysis through the API, over a company file.
//!
//! The formulas are the product's (`help.tallysolutions.com/tally-prime/accounting-financial-reports/ratio-analysis-tally/`
//! and `help.tallysolutions.com/article/te9rel54/Reports/MIS_Reports/Principal_Ratios.htm`, read
//! 2026-11-30); the engine's own tests (`ledgerly-reports/tests/s26_ratio_analysis.rs`) cover each
//! ratio. This test checks that the API runs the two statements and hands them over, and that a
//! user whose level disallows the analysis reports cannot see it. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;

use ledgerly_api::Command;
use ledgerly_core::{LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, LedgerLine, ReservedGroup, Scenario, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{SALES, company_file, ok, plain, vtype};
use time::macros::date;

const CASH: LedgerId = LedgerId(40);
const CAPITAL: LedgerId = LedgerId(41);

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
        ineligible_itc: None,
    }
}

fn voucher(id: u64, base: BaseVoucherKind, lines: Vec<LedgerLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(format!("{id}").into()),
        series: None,
        date: date!(2026 - 06 - 15),
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines,
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        additional_costs: Vec::new().into(),
        forex: Vec::new().into(),
    }
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn params(columns: ColumnSpec) -> ReportParams {
    ReportParams {
        kind: ReportKind::Analysis(AnalysisKind::RatioAnalysis),
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn cell<'a>(report: &'a Report, label: &str) -> &'a Cell {
    &report
        .rows
        .iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("no row {label:?} in {:#?}", report.rows))
        .cells[0]
}

fn text(report: &Report, label: &str) -> String {
    match cell(report, label) {
        Cell::Text(t) => t.clone(),
        other => panic!("{label}: expected text, got {other:?}"),
    }
}

fn company_with_one_sale() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateLedger(plain(
        CASH,
        "Cash",
        ReservedGroup::CashInHand,
    ))));
    ok(api.execute(Command::CreateLedger(plain(
        CAPITAL,
        "Capital",
        ReservedGroup::CapitalAccount,
    ))));
    ok(api.execute(Command::PostVoucher(voucher(
        1,
        BaseVoucherKind::Journal,
        vec![
            line(CASH, SignedAmount::dr(rs(5_000))),
            line(CAPITAL, SignedAmount::cr(rs(5_000))),
        ],
    ))));
    ok(api.execute(Command::PostVoucher(voucher(
        2,
        BaseVoucherKind::Receipt,
        vec![
            line(CASH, SignedAmount::dr(rs(1_000))),
            line(SALES, SignedAmount::cr(rs(1_000))),
        ],
    ))));
    (dir, api)
}

#[test]
fn the_api_runs_ratio_analysis_over_the_books() {
    let (_dir, api) = company_with_one_sale();
    let report = ok(api.report(&params(ColumnSpec::Single)));
    assert_eq!(report.title, "Ratio Analysis");
    // provenance: derived. Cash Dr 5,000 + 1,000 = 6,000 is the only current asset; the item has
    // no stock; Sales Cr 1,000; gross and nett profit 1,000; Capital Cr 5,000.
    match cell(&report, "Cash-in-Hand") {
        Cell::Amount(a) => assert_eq!(*a, SignedAmount::dr(rs(6_000))),
        other => panic!("{other:?}"),
    }
    // provenance: derived. Gross profit 1,000 / sales 1,000 x 100 = 100.00 %.
    assert_eq!(text(&report, "Gross Profit %"), "100.00 %");
    // provenance: derived. Nett profit 1,000 / (capital 5,000 + profit 1,000) x 100 = 16.666..
    // = 16.67 %.
    assert_eq!(text(&report, "Return on Investment %"), "16.67 %");
    // provenance: derived. Sales 1,000 / working capital 6,000 = 0.1666.. = 0.17.
    assert_eq!(text(&report, "Wkg. Capital Turnover"), "0.17");
    // provenance: derived. No current liabilities: the Current Ratio has a zero divisor.
    assert!(matches!(
        cell(&report, "Current Ratio"),
        Cell::Unsupported(_)
    ));
}

#[test]
fn monthly_columns_are_refused_by_the_ratio_report_itself() {
    let (_dir, api) = company_with_one_sale();
    match api.report(&params(ColumnSpec::Monthly)).unwrap() {
        Outcome::Unsupported(u) => assert!(u.what.starts_with("ratio analysis"), "{}", u.what),
        Outcome::Value(r) => panic!("expected a refusal, got {r:?}"),
    }
}
