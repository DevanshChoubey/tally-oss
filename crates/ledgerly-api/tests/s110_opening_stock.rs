//! Round s110: the balance sheet of a company whose stock items have opening stock, through the
//! API.
//!
//! Provenance: `derived`, by hand, from the accounting identity in `ledgerly_reports`
//! (`opening_stock`; the FAQ pages it cites were read 2026-12-21). The books begin 1 April 2026
//! with Capital Cr 1,500.00, Cash Dr 500.00 and 10 Widgets at 100.00 = 1,000.00, which balance.
//! The Widget is taxed at 18 per cent, and both parties are in the company's State.
//! 10 April: 10 bought for 1,200.00 and GST 1,200.00 x 18% = 216.00 (CGST 108.00, SGST 108.00):
//! 1,416.00 owed to the supplier. 10 May: 5 sold for 750.00 and GST 750.00 x 18% = 135.00 (67.50
//! each): 885.00 owed by the buyer. The GST ledgers stand at 216.00 - 135.00 = 81.00 Dr.
//! Left: 10 + 10 - 5 = 15, at average cost 15 x 2,200.00 / 20 = 1,650.00.
//! Gross profit: 750.00 + 1,650.00 - 1,000.00 - 1,200.00 = 200.00.
//! Balance sheet, where Current Liabilities is one net figure of 1,416.00 - 81.00 = 1,335.00:
//! capital 1,500.00 + current liabilities 1,335.00 + profit 200.00 = 3,035.00;
//! cash 500.00 + buyer 885.00 + stock 1,650.00 = 3,035.00.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Decimal, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Ledger, OpeningStock, ReservedGroup, Scenario, StockItem, ValuationMethod,
    Voucher, VoucherMode,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, company_file, invoice, items, ok, plain, save_note,
    widget,
};
use time::macros::date;

const CAPITAL: LedgerId = LedgerId(40);
const CASH: LedgerId = LedgerId(41);

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

/// The Widget with 10 on hand at 100.00 when the books begin.
fn stocked_widget() -> StockItem {
    StockItem {
        opening: vec![OpeningStock {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(10)),
            rate: Rate(Decimal::from(100)),
        }],
        ..widget()
    }
}

/// The company with the Widget's opening stock and no other opening balance.
fn with_opening_stock() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(stocked_widget())));
    (dir, api)
}

/// The books of the module notes.
fn books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = with_opening_stock();
    for (id, name, kind, opening) in [
        (
            CAPITAL,
            "Capital",
            ReservedGroup::CapitalAccount,
            SignedAmount::cr(Paise::new(150_000)),
        ),
        (
            CASH,
            "Till",
            ReservedGroup::CashInHand,
            SignedAmount::dr(Paise::new(50_000)),
        ),
    ] {
        ok(api.execute(Command::CreateLedger(Ledger {
            opening,
            ..plain(id, name, kind)
        })));
    }
    let bought = Voucher {
        id: VoucherId(1),
        date: date!(2026 - 04 - 10),
        inventory_lines: items(10, 120_000, PURCHASE).into(),
        ..invoice(
            BaseVoucherKind::Purchase,
            VoucherMode::ItemInvoice,
            SUPPLIER,
            Some(29),
            Vec::new(),
        )
    };
    let _ = save_note(&mut api, "P/0001", bought);
    let sold = Voucher {
        id: VoucherId(2),
        date: date!(2026 - 05 - 10),
        inventory_lines: items(5, 75_000, SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            KA_BUYER,
            Some(29),
            Vec::new(),
        )
    };
    let _ = save_note(&mut api, "SI/0001", sold);
    (dir, api)
}

fn shown(api: &Api, p: &ReportParams) -> Report {
    match api.report(p).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("refused: {u:?}"),
    }
}

fn cells(report: &Report, label: &str) -> Option<Vec<Cell>> {
    report
        .rows
        .iter()
        .find(|row| row.label == label)
        .map(|row| row.cells.clone())
}

fn dr(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(paise)))
}

fn cr(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(Paise::new(paise)))
}

#[test]
fn the_balance_sheet_carries_the_profit_and_losss_profit() {
    let (_dir, api) = books();
    let profit = shown(&api, &params(ReportKind::ProfitAndLoss));
    assert_eq!(cells(&profit, "Opening stock"), Some(vec![dr(100_000)]));
    assert_eq!(
        cells(&profit, "Net profit"),
        Some(vec![Cell::Signed(Paise::new(20_000))])
    );
    let sheet = shown(&api, &params(ReportKind::BalanceSheet));
    assert_eq!(
        cells(&sheet, "Profit and Loss A/c"),
        Some(vec![cr(20_000), Cell::Empty])
    );
    assert_eq!(cells(&sheet, "Difference in opening balances"), None);
    assert_eq!(sheet.totals, vec![cr(303_500), dr(303_500)]);
}

#[test]
fn the_trial_balance_opens_with_the_items_stock_and_has_the_sheets_difference() {
    // derived by hand from the module's books, not from the report. The trial balance does not net a
    // group with ledgers on both sides, so Current Liabilities shows the GST ledgers' 81.00 Dr
    // (CGST 108.00 - 67.50 = 40.50, SGST the same) beside the supplier's 1,416.00 Cr.
    // Debits: till 500.00 + buyer 885.00 + GST 81.00 + purchases 1,200.00 + opening stock 1,000.00
    // = 3,666.00. Credits: capital 1,500.00 + supplier 1,416.00 + sales 750.00 = 3,666.00.
    // Round s110 first wrote 3,585.00, leaving out the tax on the purchase.
    // The openings balance, so there is no difference; without the stock's row the trial balance
    // showed one of 1,000.00 that the balance sheet does not have.
    let (_dir, api) = books();
    let trial = shown(&api, &params(ReportKind::TrialBalance));
    assert_eq!(
        cells(&trial, "Opening stock"),
        Some(vec![dr(100_000), Cell::Empty])
    );
    assert_eq!(cells(&trial, "Difference in opening balances"), None);
    assert_eq!(trial.totals, vec![dr(366_600), cr(366_600)]);
    // The stock alone: 1,000.00 against nothing, as on the balance sheet.
    let (_dir, api) = with_opening_stock();
    let trial = shown(&api, &params(ReportKind::TrialBalance));
    assert_eq!(
        cells(&trial, "Difference in opening balances"),
        Some(vec![Cell::Empty, cr(100_000)])
    );
    assert_eq!(trial.totals, vec![dr(100_000), cr(100_000)]);
}

#[test]
fn opening_stock_that_cannot_be_valued_leaves_the_ledgers_of_the_trial_balance() {
    // derived: 10 Widgets valued at a standard cost that was never entered have no value, so the
    // stock, the difference it makes and the totals have none either. The till's 500.00 stands.
    // The columns of a budget show the same.
    let (_dir, mut api) = books();
    ok(api.execute(Command::AlterStockItem(StockItem {
        valuation: ValuationMethod::StandardCost,
        ..stocked_widget()
    })));
    let year = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    ok(api.add_budget("Plan", None, year));
    let trial = shown(&api, &params(ReportKind::TrialBalance));
    let kind = ReportKind::Analysis(AnalysisKind::TrialBalanceBudget("Plan".to_owned()));
    let budget = shown(&api, &params(kind));
    for (report, column) in [(&trial, 0), (&budget, 1)] {
        for label in ["Opening stock", "Difference in opening balances"] {
            let row = cells(report, label).unwrap();
            assert!(
                matches!(&row[column], Cell::Unsupported(u) if u.what.contains("'Widget'")),
                "{label}: {row:?}"
            );
        }
        assert_eq!(
            cells(report, "Current Assets").unwrap()[column],
            dr(138_500)
        );
    }
    assert!(matches!(trial.totals[0], Cell::Unsupported(_)));
}

#[test]
fn opening_stock_with_nothing_against_it_is_the_difference_in_opening_balances() {
    // derived: 1,000.00 of stock and no other opening balance: no profit, a difference of 1,000.00
    // on the liabilities side, and the stock on the assets side.
    let (_dir, api) = with_opening_stock();
    let sheet = shown(&api, &params(ReportKind::BalanceSheet));
    assert_eq!(cells(&sheet, "Profit and Loss A/c"), None);
    assert_eq!(
        cells(&sheet, "Difference in opening balances"),
        Some(vec![cr(100_000), Cell::Empty])
    );
    assert_eq!(sheet.totals, vec![cr(100_000), dr(100_000)]);
}

#[test]
fn the_funds_flow_starts_from_the_opening_stock() {
    // derived: working capital before 1 April is the till's 500.00 and the stock's 1,000.00 =
    // 1,500.00. On 30 April it is 500.00 + stock 2,200.00 + GST 216.00 - supplier 1,416.00 =
    // 1,500.00.
    let (_dir, api) = books();
    let flow = shown(&api, &params(ReportKind::Analysis(AnalysisKind::FundsFlow)));
    let april = cells(&flow, "Apr 2026").unwrap();
    assert_eq!(april[..2], [dr(150_000), dr(150_000)]);
}

#[test]
fn opening_stock_on_a_ledger_too_is_refused_in_both_statements() {
    // derived: the same stock entered on a Stock-in-Hand ledger and on the item would be taken
    // twice; both statements name the two and say which to remove.
    let (_dir, mut api) = with_opening_stock();
    ok(api.execute(Command::CreateLedger(Ledger {
        opening: SignedAmount::dr(Paise::new(100_000)),
        ..plain(CASH, "Godown stock", ReservedGroup::StockInHand)
    })));
    for kind in [ReportKind::ProfitAndLoss, ReportKind::BalanceSheet] {
        match api.report(&params(kind)).unwrap() {
            Outcome::Unsupported(u) => {
                assert!(u.reason.contains("'Godown stock'"), "{u:?}");
                assert!(u.reason.contains("'Widget'"), "{u:?}");
            }
            Outcome::Value(_) => panic!("expected a refusal"),
        }
    }
}
