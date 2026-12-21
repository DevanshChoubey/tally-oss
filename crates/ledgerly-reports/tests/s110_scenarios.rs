//! S110: scenarios naming voucher types, and the filters that leave rows out.
//!
//! Sources, pages read 2026-12-21, quoted in `ledgerly_engine::scenario`,
//! `ledgerly_reports::row_filter` and here: help.tallysolutions.com/scenarios/ and
//! `docs/te9rel53/.../Creating_a_Scenario.htm` (chosen provisional and optional vouchers beside the
//! actual ones), `docs/te9rel66/.../Reversing_Journals.htm` (a rent accrual of 30 June "affects the
//! report only for that day, 30th June"), help.tallysolutions.com/filter-reports/ (a filter shows
//! "only the data that matches"; "Difference in Opening Balances may appear" all the same).
//!
//! Provenance: `derived` from the fixture (`tests/s26_fixture`) by plain addition. On 30 September
//! 2026, before any provisional voucher:
//!
//! ```text
//! Cash 50,000 - 30,000 - 10,000 - 5,000                              Dr     5,000
//! First Bank 1,50,000 + 2,00,000 - 60,000 + 1,00,000 + 5,000         Dr  3,95,000
//! Customer One 3,00,000 - 2,00,000                                   Dr  1,00,000
//! Furniture                                                          Dr    60,000
//! Purchases 1,20,000, Freight 10,000, Rent 30,000                    Dr  1,60,000
//!                                                     total debit        7,20,000
//! Capital 2,00,000, Term Loan 1,00,000, Overdraft 20,000,
//! Supplier One 1,20,000 - 20,000 = 1,00,000, Sales 3,00,000     total credit 7,20,000
//! ```
//!
//! Provisional vouchers added here: 20 a memorandum of 31 August, Rent Dr 1,000 / Cash Cr 1,000;
//! 21 a reversing journal, Rent Dr 7,000 / Supplier One Cr 7,000; 22 an optional journal of
//! 15 September, Rent Dr 500 / Cash Cr 500.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use ledgerly_core::{
    Date, Outcome, Paise, Qty, Rate, SignedAmount, StockItemId, UnitId, Unsupported, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::{
    BaseVoucherKind, Books, InventoryLine, LineRefs, Scenario, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::balance_sheet::balance_sheet;
use ledgerly_reports::budgets::{Budget, BudgetBasis, BudgetLine, BudgetTarget, budget_variance};
use ledgerly_reports::drill::drill_down;
use ledgerly_reports::ledger::{group_summary, ledger_vouchers};
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::registers::day_book;
use ledgerly_reports::row_filter::{LEDGERS_SHOWN, VOUCHERS_SHOWN};
use ledgerly_reports::trial_balance::trial_balance;
use ledgerly_reports::{Cell, Detail, Report, ReportError, ReportKind, ReportParams, RowKind};
use rust_decimal::Decimal;
use s26_fixture::*;
use time::macros::date;

fn type_of(books: &Books, base: BaseVoucherKind) -> VoucherTypeId {
    let types = &books.masters.voucher_types;
    types.values().find(|t| t.base == base).unwrap().id
}

/// The fixture with vouchers 20, 21 (dated `reversing`) and 22.
fn with_provisional(reversing: Date) -> Books {
    let mut b = books();
    let memo = type_of(&b, BaseVoucherKind::Memorandum);
    let journal = type_of(&b, BaseVoucherKind::ReversingJournal);
    let mut optional = two_lines(22, date!(2026 - 09 - 15), JOURNAL, RENT, CASH, rs(500));
    for p in &mut optional {
        p.status = VoucherStatus::Optional;
    }
    let mut all = postings();
    all.extend(two_lines(
        20,
        date!(2026 - 08 - 31),
        memo,
        RENT,
        CASH,
        rs(1_000),
    ));
    all.extend(two_lines(21, reversing, journal, RENT, SUPPLIER, rs(7_000)));
    all.extend(optional);
    all.sort_by_key(|p| (p.date, p.voucher));
    b.postings = all.into();
    b
}

fn naming(books: &Books, bases: &[BaseVoucherKind]) -> Scenario {
    Scenario::WithTypes(bases.iter().map(|b| type_of(books, *b)).collect())
}

fn asked(kind: ReportKind, scenario: Scenario) -> ReportParams {
    ReportParams {
        scenario,
        ..params(kind, Detail::Detailed)
    }
}

fn value(outcome: Outcome<Report>) -> Report {
    match outcome {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn refusal(outcome: Outcome<Report>) -> Unsupported {
    match outcome {
        Outcome::Unsupported(u) => u,
        Outcome::Value(r) => panic!("a report: {}", r.title),
    }
}

fn cells<'a>(r: &'a Report, label: &str) -> &'a [Cell] {
    let found = r.rows.iter().find(|row| row.label == label);
    &found.unwrap_or_else(|| panic!("no row {label}")).cells
}

fn dr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(n)))
}

fn cr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(rs(n)))
}

#[test]
fn the_types_named_are_added_to_the_trial_balance_and_no_others() {
    let b = with_provisional(as_of());
    let run = |s: Scenario| value(trial_balance(&b, &asked(ReportKind::TrialBalance, s)).unwrap());

    let actual = run(Scenario::Actual);
    assert_eq!(cells(&actual, "Rent"), [dr(30_000), Cell::Empty]);
    assert_eq!(actual.totals, [dr(720_000), cr(720_000)]);

    // The memorandum: Rent 30,000 + 1,000; Cash 5,000 - 1,000. The debits only change places.
    let memo = run(naming(&b, &[BaseVoucherKind::Memorandum]));
    assert_eq!(cells(&memo, "Rent"), [dr(31_000), Cell::Empty]);
    assert_eq!(cells(&memo, "Cash"), [dr(4_000), Cell::Empty]);
    assert_eq!(memo.totals, [dr(720_000), cr(720_000)]);
    assert!(memo.notes[0].contains("Memorandum"));

    // The reversing journal of 30 September on that day: Rent 37,000; Supplier One 1,07,000.
    let accrued = run(naming(&b, &[BaseVoucherKind::ReversingJournal]));
    assert_eq!(cells(&accrued, "Rent"), [dr(37_000), Cell::Empty]);
    assert_eq!(cells(&accrued, "Supplier One"), [Cell::Empty, cr(107_000)]);
    assert_eq!(accrued.totals, [dr(727_000), cr(727_000)]);

    // The optional journal: Rent 30,500; Cash 4,500.
    let optional = run(Scenario::WithTypes(vec![JOURNAL]));
    assert_eq!(cells(&optional, "Rent"), [dr(30_500), Cell::Empty]);
    assert_eq!(cells(&optional, "Cash"), [dr(4_500), Cell::Empty]);

    // Naming no type is the actual books.
    assert_eq!(run(Scenario::WithTypes(vec![])).totals, actual.totals);
}

#[test]
fn a_reversing_journal_dated_before_the_report_is_not_guessed() {
    // Its last applicable date is not stored, so whether it still counts on 30 September is unknown.
    let b = with_provisional(date!(2026 - 06 - 30));
    let p = asked(
        ReportKind::TrialBalance,
        naming(&b, &[BaseVoucherKind::ReversingJournal]),
    );
    let u = refusal(trial_balance(&b, &p).unwrap());
    assert!(u.reason.contains("last applicable date"), "{}", u.reason);

    // On its own date it counts. Rent: voucher 4 of 30 June 30,000 + 7,000.
    let on_the_day = ReportParams {
        as_of: date!(2026 - 06 - 30),
        ..p
    };
    let r = value(trial_balance(&b, &on_the_day).unwrap());
    assert_eq!(cells(&r, "Rent"), [dr(37_000), Cell::Empty]);
}

#[test]
fn a_type_that_does_not_exist_is_an_error() {
    let p = asked(
        ReportKind::TrialBalance,
        Scenario::WithTypes(vec![VoucherTypeId(9_999)]),
    );
    assert!(matches!(
        trial_balance(&books(), &p),
        Err(ReportError::NotFound { .. })
    ));
}

#[test]
fn the_profit_and_the_balance_sheet_take_the_same_vouchers() {
    let b = with_provisional(as_of());
    let run = |s: Scenario| {
        let p = asked(ReportKind::ProfitAndLoss, s);
        value(profit_loss(&b, &p, &no_stock(), &stock(as_of(), rs(40_000))).unwrap())
    };
    // GP = 3,00,000 + 40,000 - 1,20,000 - 10,000 = 2,10,000; NP = 2,10,000 - 30,000 = 1,80,000.
    // The memorandum is not in the actual profit (it was before round s110).
    let net = |r: &Report| r.totals[0].clone();
    assert_eq!(net(&run(Scenario::Actual)), Cell::Signed(rs(180_000)));
    // With the reversing journal the rent is 37,000 and the net profit 1,73,000.
    let accrued = run(naming(&b, &[BaseVoucherKind::ReversingJournal]));
    assert_eq!(net(&accrued), Cell::Signed(rs(173_000)));
    assert!(accrued.notes.iter().any(|n| n.starts_with("Scenario: ")));

    // Balance sheet. Assets: Cash 5,000 + Bank 3,95,000 + Customer 1,00,000 + Furniture 60,000 +
    // stock 40,000 = 6,00,000. Liabilities: Capital 2,00,000 + Loan 1,00,000 + Overdraft 20,000 +
    // Supplier 1,07,000 + profit 1,73,000 = 6,00,000.
    let p = asked(
        ReportKind::BalanceSheet,
        naming(&b, &[BaseVoucherKind::ReversingJournal]),
    );
    let sheet = value(balance_sheet(&b, &p, &stock(as_of(), rs(40_000))).unwrap());
    assert_eq!(
        sheet.totals,
        [
            Cell::Amount(SignedAmount::cr(rs(600_000))),
            Cell::Amount(SignedAmount::dr(rs(600_000)))
        ]
    );
}

#[test]
fn a_ledgers_vouchers_agree_with_the_trial_balance_and_the_day_book_has_no_scenario() {
    let b = with_provisional(as_of());
    let scenario = naming(&b, &[BaseVoucherKind::ReversingJournal]);
    let tb = value(trial_balance(&b, &asked(ReportKind::TrialBalance, scenario.clone())).unwrap());
    let at = tb.rows.iter().position(|r| r.label == "Rent").unwrap();
    let p = drill_down(&tb, at).unwrap();
    let r = value(ledger_vouchers(&b, &p, RENT).unwrap());
    // Voucher 4, 30,000, then voucher 21, 7,000: closing Dr 37,000.
    assert_eq!(r.totals[4..], [dr(37_000), cr(0), dr(37_000)]);
    let book = day_book(&b, &asked(ReportKind::DayBook, scenario)).unwrap();
    assert!(refusal(book).reason.contains("statements"));
}

#[test]
fn a_ledger_or_group_filter_lists_the_ledgers_and_keeps_the_whole_totals() {
    let b = books();
    let mut p = params(ReportKind::TrialBalance, Detail::Condensed);
    p.filter.groups = vec![CURRENT_ASSETS];
    let r = value(trial_balance(&b, &p).unwrap());
    let names: Vec<&str> = r.rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(names.len(), 4, "{names:?}");
    // 5,000 + 3,95,000 + 1,00,000 = 5,00,000 of the whole 7,20,000.
    assert_eq!(cells(&r, "Cash"), [dr(5_000), Cell::Empty]);
    assert_eq!(cells(&r, "First Bank"), [dr(395_000), Cell::Empty]);
    assert_eq!(cells(&r, "Customer One"), [dr(100_000), Cell::Empty]);
    assert_eq!(cells(&r, LEDGERS_SHOWN), [dr(500_000), cr(0)]);
    assert_eq!(r.totals, [dr(720_000), cr(720_000)]);
    assert!(r.notes.iter().any(|n| n.starts_with("Filtered: ")));
    // A listed ledger still opens.
    let at = r.rows.iter().position(|row| row.label == "Cash").unwrap();
    let cash = value(ledger_vouchers(&b, &drill_down(&r, at).unwrap(), CASH).unwrap());
    assert_eq!(cash.totals[6], dr(5_000));

    // Both filters: the ledger must pass each. Sales is not under Current Assets.
    p.filter.ledgers = vec![CASH, SALES];
    let r = value(trial_balance(&b, &p).unwrap());
    assert_eq!(cells(&r, LEDGERS_SHOWN), [dr(5_000), cr(0)]);
    assert!(r.rows.iter().all(|row| row.label != "Sales"));

    p.filter.ledgers = vec![ledgerly_core::LedgerId(9_999)];
    assert!(matches!(
        trial_balance(&b, &p),
        Err(ReportError::NotFound { .. })
    ));
}

#[test]
fn a_filtered_trial_balance_keeps_the_difference_in_opening_balances() {
    // Capital opens at Cr 2,10,000 against 50,000 + 1,50,000 debit: a difference of Dr 10,000, so
    // the whole totals are 7,30,000. The ledgers shown are still Cash alone, 5,000.
    let mut b = books();
    let capital = b.masters.ledgers.get_mut(&CAPITAL).unwrap();
    capital.opening = SignedAmount::cr(rs(210_000));
    let mut p = params(ReportKind::TrialBalance, Detail::Detailed);
    p.filter.ledgers = vec![CASH];
    let r = value(trial_balance(&b, &p).unwrap());
    let kinds: Vec<RowKind> = r.rows.iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [RowKind::Ledger, RowKind::Subtotal, RowKind::Difference]
    );
    assert_eq!(cells(&r, LEDGERS_SHOWN), [dr(5_000), cr(0)]);
    assert_eq!(r.rows[2].cells, [dr(10_000), Cell::Empty]);
    assert_eq!(r.totals, [dr(730_000), cr(730_000)]);
}

#[test]
fn a_voucher_type_filter_keeps_every_running_balance_of_the_ledger() {
    // First Bank: opening Dr 1,50,000; receipt 2,00,000 -> 3,50,000; payment 60,000 -> 2,90,000;
    // receipt 1,00,000 -> 3,90,000; contra 5,000 -> 3,95,000.
    let b = books();
    let mut p = params(ReportKind::LedgerVouchers(BANK), Detail::Detailed);
    p.filter.voucher_types = vec![RECEIPT];
    let r = value(ledger_vouchers(&b, &p, BANK).unwrap());
    let shown: Vec<&Cell> = r
        .rows
        .iter()
        .filter(|row| row.kind == RowKind::Voucher)
        .map(|row| &row.cells[6])
        .collect();
    assert_eq!(shown, [&dr(350_000), &dr(390_000)]);
    assert_eq!(cells(&r, "Opening Balance")[6], dr(150_000));
    assert_eq!(cells(&r, "Closing Balance")[6], dr(395_000));
    // Shown: 2,00,000 + 1,00,000. Whole: 3,05,000 debit, 60,000 credit.
    assert_eq!(cells(&r, VOUCHERS_SHOWN)[4..6], [dr(300_000), cr(0)]);
    assert_eq!(r.totals[4..], [dr(305_000), cr(60_000), dr(395_000)]);
}

#[test]
fn a_ledger_outside_the_filter_is_refused() {
    let mut p = params(ReportKind::LedgerVouchers(BANK), Detail::Detailed);
    p.filter.ledgers = vec![CASH];
    let u = refusal(ledger_vouchers(&books(), &p, BANK).unwrap());
    assert!(u.what.contains("filters"));
}

#[test]
fn the_budget_variance_takes_a_scenario_and_a_filter() {
    let b = with_provisional(as_of());
    let nett = BudgetBasis::NettTransactions;
    let line = |target, amount| BudgetLine {
        target,
        amount: SignedAmount::dr(rs(amount)),
    };
    let budget = Budget {
        name: "Half Year".to_owned(),
        under: None,
        period: period(),
        lines: vec![
            line(
                BudgetTarget::Group {
                    group: INDIRECT_EXPENSES,
                    basis: nett,
                },
                40_000,
            ),
            line(
                BudgetTarget::Ledger {
                    ledger: FREIGHT,
                    basis: nett,
                },
                12_000,
            ),
        ],
    };
    let kind = ReportKind::Analysis(AnalysisKind::BudgetVariance("Half Year".to_owned()));
    let mut p = asked(kind, naming(&b, &[BaseVoucherKind::ReversingJournal]));
    let r = value(budget_variance(&b, &p, &budget).unwrap());
    // Rent 30,000 + 7,000 = 37,000 of 40,000: 3,000 left. Freight 10,000 of 12,000: 2,000 left.
    assert_eq!(r.rows[0].cells[2..], [dr(37_000), Cell::Signed(rs(3_000))]);
    assert_eq!(r.rows[1].cells[2..], [dr(10_000), Cell::Signed(rs(2_000))]);
    assert!(r.notes.iter().any(|n| n.starts_with("Scenario: ")));

    p.filter.groups = vec![INDIRECT_EXPENSES];
    let r = value(budget_variance(&b, &p, &budget).unwrap());
    assert_eq!(r.rows.len(), 1);
    assert_eq!(r.rows[0].cells[2..], [dr(37_000), Cell::Signed(rs(3_000))]);
    // The line's group opens under the same filter and scenario.
    let open = drill_down(&r, 0).unwrap();
    let group = value(group_summary(&b, &open, INDIRECT_EXPENSES).unwrap());
    assert_eq!(cells(&group, "Rent"), [dr(37_000), Cell::Empty]);

    p.filter.voucher_types = vec![JOURNAL];
    assert!(matches!(
        budget_variance(&b, &p, &budget).unwrap(),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn a_provisional_voucher_that_moves_stock_is_refused_where_stock_is_valued() {
    // Voucher 22 is given an item line. The stock values passed in are the actual stock's, so the
    // profit with it would count its amount and not its stock; the trial balance has no stock.
    let mut b = with_provisional(as_of());
    b.vouchers.insert(VoucherId(22), stock_voucher());
    let scenario = Scenario::WithTypes(vec![JOURNAL]);
    let none = Outcome::Value(vec![]);
    let pl = asked(ReportKind::ProfitAndLoss, scenario.clone());
    let u = refusal(profit_loss(&b, &pl, &no_stock(), &none).unwrap());
    assert!(u.what.contains("moves stock"));
    let bs = asked(ReportKind::BalanceSheet, scenario.clone());
    let u = refusal(balance_sheet(&b, &bs, &none).unwrap());
    assert!(u.what.contains("moves stock"));
    let tb = asked(ReportKind::TrialBalance, scenario);
    let r = value(trial_balance(&b, &tb).unwrap());
    assert_eq!(cells(&r, "Rent"), [dr(30_500), Cell::Empty]);
    let actual = asked(ReportKind::ProfitAndLoss, Scenario::Actual);
    let r = value(profit_loss(&b, &actual, &no_stock(), &none).unwrap());
    // 3,00,000 - 1,20,000 - 10,000 - 30,000 = 1,40,000.
    assert_eq!(r.totals[0], Cell::Signed(Paise::new(14_000_000)));
}

/// Voucher 22 as stored: an optional journal with one item line.
fn stock_voucher() -> Voucher {
    Voucher {
        id: VoucherId(22),
        type_id: JOURNAL,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 09 - 15),
        status: VoucherStatus::Optional,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Box::default(),
        inventory_lines: vec![InventoryLine {
            item: StockItemId(1),
            qty: Qty(Decimal::ONE),
            unit: UnitId(1),
            rate: Rate(Decimal::from(500)),
            discount_percent: None,
            amount: rs(500),
            ledger: None,
            godowns: vec![],
            refs: LineRefs::default(),
        }]
        .into(),
        gst: None,
        tally: None,
    }
}
