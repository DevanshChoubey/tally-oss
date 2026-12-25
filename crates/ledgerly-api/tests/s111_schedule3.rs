//! Round s111: the Schedule III, Division I Balance Sheet and Statement of Profit and Loss, over a
//! company file.
//!
//! Provenance: `derived`. The form is Schedule III to the Companies Act, 2013, Division I, Parts I
//! and II, in India Code's copy of the Act as on 1 September 2026 (item 123456789/496128 of
//! indiacode.gov.in, read 2026-12-25). The figures are worked out by hand.
//!
//! The books begin on 1 April 2026: Cash Dr 13,000, Stock Dr 2,000, Capital Cr 10,000, Term loan
//! Cr 5,000 (15,000 on each side). During 2026-27: goods bought from the supplier for 4,000 and
//! sold to the buyer for 9,000; the buyer pays 3,000; salaries of 1,500 are paid; interest of 500
//! is added to the loan. The stock on 31 March 2027 is entered as 3,000.
//!
//! Profit = 9,000 + 3,000 - 2,000 - 4,000 - 1,500 - 500 = 4,000.
//! Equity and liabilities: 10,000 + 4,000 + loan 5,500 + supplier 4,000 = 23,500.
//! Assets: cash 13,000 + 3,000 - 1,500 = 14,500; buyer 9,000 - 3,000 = 6,000; stock 3,000: 23,500.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::schedule3_form::{Head, Part, Target};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, ClosingValue, EnterpriseClass, LedgerLine, MsmeFact, MsmeHistory,
    ReservedGroup, Scenario, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{company, group, ok, plain, vtype};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(40);
const CAPITAL: LedgerId = LedgerId(41);
const STOCK: LedgerId = LedgerId(42);
const SALES: LedgerId = LedgerId(43);
const BUYING: LedgerId = LedgerId(44);
const LOAN: LedgerId = LedgerId(45);
const SUPPLIER: LedgerId = LedgerId(46);
const BUYER: LedgerId = LedgerId(47);
const SALARIES: LedgerId = LedgerId(48);
const INTEREST: LedgerId = LedgerId(49);

const YEAR_END: time::Date = date!(2027 - 03 - 31);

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

fn journal(id: u64, dr: LedgerId, cr: LedgerId, rupees: i64) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Journal),
        number: Some(format!("{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 06 - 15),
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

/// The books of the module's comment, nothing mapped.
fn books() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(), clock).unwrap();
    let opening = |id, name, kind, amount| {
        let mut ledger = plain(id, name, kind);
        ledger.opening = amount;
        ledger
    };
    let dr = |n| SignedAmount::dr(rs(n));
    let cr = |n| SignedAmount::cr(rs(n));
    let mut stock = opening(STOCK, "Shop stock", ReservedGroup::StockInHand, dr(2_000));
    stock.closing_values = vec![ClosingValue {
        date: YEAR_END,
        amount: rs(3_000),
    }];
    for l in [
        opening(CASH, "Cash", ReservedGroup::CashInHand, dr(13_000)),
        opening(
            CAPITAL,
            "Capital",
            ReservedGroup::CapitalAccount,
            cr(10_000),
        ),
        stock,
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        plain(BUYING, "Purchases", ReservedGroup::PurchaseAccounts),
        opening(LOAN, "Term loan", ReservedGroup::Loans, cr(5_000)),
        plain(SUPPLIER, "Supplier", ReservedGroup::SundryCreditors),
        plain(BUYER, "Buyer", ReservedGroup::SundryDebtors),
        plain(SALARIES, "Salaries", ReservedGroup::IndirectExpenses),
        plain(INTEREST, "Interest", ReservedGroup::IndirectExpenses),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    for (id, dr, cr, rupees) in [
        (1, BUYING, SUPPLIER, 4_000),
        (2, BUYER, SALES, 9_000),
        (3, CASH, BUYER, 3_000),
        (4, SALARIES, CASH, 1_500),
        (5, INTEREST, LOAN, 500),
    ] {
        ok(api.execute(Command::PostVoucher(journal(id, dr, cr, rupees))));
    }
    (dir, api)
}

fn map(api: &mut Api, target: Target, head: Head) {
    ok(api.set_schedule3_head(target, Some(head)));
}

/// [`books`] with every head chosen, the supplier's line by its MSME entry.
fn mapped_books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = books();
    let of = |kind| Target::Group(group(kind));
    for (target, head) in [
        (of(ReservedGroup::CapitalAccount), Head::ShareCapital),
        (of(ReservedGroup::Loans), Head::LongTermBorrowings),
        (
            of(ReservedGroup::SundryCreditors),
            Head::TradePayablesByClass,
        ),
        (of(ReservedGroup::CurrentAssets), Head::OtherCurrentAssets),
        (of(ReservedGroup::CashInHand), Head::CashAndCashEquivalents),
        (of(ReservedGroup::SundryDebtors), Head::TradeReceivables),
        (
            of(ReservedGroup::SalesAccounts),
            Head::RevenueFromOperations,
        ),
        (
            of(ReservedGroup::PurchaseAccounts),
            Head::PurchasesOfStockInTrade,
        ),
        (of(ReservedGroup::IndirectExpenses), Head::EmployeeBenefits),
        // The ledger's own head stands before its group's.
        (Target::Ledger(INTEREST), Head::FinanceCosts),
        (Target::AllStock, Head::ChangesInInventories),
    ] {
        map(&mut api, target, head);
    }
    supplier_is(&mut api, EnterpriseClass::Micro);
    (dir, api)
}

fn supplier_is(api: &mut Api, class: EnterpriseClass) {
    let fact = MsmeFact {
        from: date!(2026 - 04 - 01),
        class,
        udyam: None,
        trader: None,
        agreed_days: None,
    };
    ok(api.set_msme_supplier(SUPPLIER, &MsmeHistory::new(vec![fact]).unwrap()));
}

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), YEAR_END).unwrap(),
        as_of: YEAR_END,
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn sheet(api: &Api) -> Report {
    ok(api.report(&params(ReportKind::Analysis(
        AnalysisKind::Schedule3BalanceSheet,
    ))))
}

fn profit(api: &Api) -> Report {
    ok(api.report(&params(ReportKind::Analysis(
        AnalysisKind::Schedule3ProfitAndLoss,
    ))))
}

/// The rupees on every row labelled `label`, one list of columns for each row.
fn all(report: &Report, label: &str) -> Vec<Vec<i64>> {
    let rows = report.rows.iter().filter(|r| r.label == label);
    rows.map(|r| {
        let cells = r.cells.iter();
        cells
            .map(|c| match c {
                Cell::Signed(p) => p.get() / 100,
                Cell::Amount(a) => a.to_signed().unwrap().get() / 100,
                other => panic!("{label}: {other:?}"),
            })
            .collect()
    })
    .collect()
}

fn one(report: &Report, label: &str) -> Vec<i64> {
    let mut rows = all(report, label);
    assert_eq!(rows.len(), 1, "{label} in {:#?}", report.rows);
    rows.remove(0)
}

#[test]
fn with_nothing_mapped_every_balance_is_listed_and_no_statement_is_shown() {
    let (_dir, api) = books();
    let report = sheet(&api);
    // This year's balance and the opening one, debit positive.
    assert_eq!(all(&report, "Cash"), [[14_500, 13_000]]);
    assert_eq!(all(&report, "Term loan"), [[-5_500, -5_000]]);
    assert_eq!(one_cell(&report, "Buyer", 0), Some(6_000));
    assert_eq!(one_cell(&report, "Supplier", 0), Some(-4_000));
    // The Schedule itself says where the profit and the stock go, so neither is asked for.
    assert!(report.rows.iter().all(|r| r.label != "Closing stock"));
    assert!(report.rows.iter().all(|r| r.label != "TOTAL"));
    let last = report.rows.last().unwrap();
    assert!(
        last.cells.iter().all(|c| matches!(c, Cell::Unsupported(_))),
        "{last:?}"
    );
    let report = profit(&api);
    assert_eq!(all(&report, "Sales"), [[-9_000]]);
    // Opening stock less closing stock: 2,000 - 3,000.
    assert_eq!(all(&report, "Stock kept on ledgers"), [[-1_000]]);
    assert!(!report.rows.iter().any(|r| r.label.starts_with("XV.")));
}

fn one_cell(report: &Report, label: &str, at: usize) -> Option<i64> {
    let row = report.rows.iter().find(|r| r.label == label)?;
    match &row.cells[at] {
        Cell::Amount(a) => Some(a.to_signed().unwrap().get() / 100),
        _ => None,
    }
}

#[test]
fn the_balance_sheet_has_the_schedules_lines_and_our_own_totals() {
    let (_dir, api) = mapped_books();
    let report = sheet(&api);
    let headings: Vec<&str> = report.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(headings, ["As at 31-Mar-2027", "As at 31-Mar-2026"]);
    for (label, now, before) in [
        ("(a) Share capital", 10_000, 10_000),
        ("(b) Reserves and surplus", 4_000, 0),
        ("(a) Long-term borrowings", 5_500, 5_000),
        ("(a) Short-term borrowings", 0, 0),
        (
            "(A) total outstanding dues of micro enterprises and small enterprises; and",
            4_000,
            0,
        ),
        (
            "(B) total outstanding dues of creditors other than micro enterprises and small enterprises.",
            0,
            0,
        ),
        ("(b) Inventories", 3_000, 2_000),
        ("(c) Trade receivables", 6_000, 0),
        ("(d) Cash and cash equivalents", 14_500, 13_000),
        ("(f) Other current assets", 0, 0),
    ] {
        assert_eq!(one(&report, label), [now, before], "{label}");
    }
    assert_eq!(all(&report, "TOTAL"), [[23_500, 15_000], [23_500, 15_000]]);
    // The totals are those of our own Balance Sheet.
    let ours = ok(api.report(&params(ReportKind::BalanceSheet)));
    let totals: Vec<i64> = ours
        .totals
        .iter()
        .map(|c| match c {
            Cell::Amount(a) => a.amount.get() / 100,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(totals, [23_500, 23_500]);
}

#[test]
fn the_statement_of_profit_and_loss_ends_in_our_own_nett_profit() {
    let (_dir, api) = mapped_books();
    let report = profit(&api);
    // The books begin on the first day of the year, so there is no previous period.
    assert_eq!(report.columns.len(), 1);
    for (label, rupees) in [
        ("I. Revenue from operations", 9_000),
        ("II. Other income", 0),
        ("III. Total Income (I + II)", 9_000),
        ("Purchases of Stock-in-Trade", 4_000),
        // 2,000 at the start less 3,000 at the end.
        (
            "Changes in inventories of finished goods, work-in-progress and Stock-in-Trade",
            -1_000,
        ),
        ("Employee benefits expense", 1_500),
        ("Finance costs", 500),
        // 4,000 - 1,000 + 1,500 + 500.
        ("Total expenses", 5_000),
        ("IX. Profit before tax (VII - VIII)", 4_000),
        ("XV. Profit (Loss) for the period (XI + XIV)", 4_000),
    ] {
        assert_eq!(one(&report, label), [rupees], "{label}");
    }
    let ours = ok(api.report(&params(ReportKind::ProfitAndLoss)));
    assert_eq!(ours.totals, [Cell::Signed(rs(4_000))]);
    let basic = report.rows.iter().find(|r| r.label == "(1) Basic").unwrap();
    assert_eq!(basic.cells, [Cell::Text("Not given".to_owned())]);
}

#[test]
fn a_tax_expense_comes_off_before_the_profit_for_the_period() {
    let (_dir, mut api) = mapped_books();
    // Income tax of 1,000 provided: 4,000 before tax, 3,000 after it.
    let tax = LedgerId(50);
    let provision = LedgerId(51);
    ok(api.execute(Command::CreateLedger(plain(
        tax,
        "Income tax",
        ReservedGroup::IndirectExpenses,
    ))));
    ok(api.execute(Command::CreateLedger(plain(
        provision,
        "Provision for tax",
        ReservedGroup::CurrentLiabilities,
    ))));
    ok(api.execute(Command::PostVoucher(journal(6, tax, provision, 1_000))));
    map(&mut api, Target::Ledger(tax), Head::CurrentTax);
    map(
        &mut api,
        Target::Ledger(provision),
        Head::ShortTermProvisions,
    );
    let report = profit(&api);
    assert_eq!(one(&report, "IX. Profit before tax (VII - VIII)"), [4_000]);
    assert_eq!(one(&report, "(1) Current tax"), [1_000]);
    let xi = "XI. Profit (Loss) for the period from continuing operations";
    assert_eq!(one(&report, xi), [3_000]);
    assert_eq!(
        one(&report, "XV. Profit (Loss) for the period (XI + XIV)"),
        [3_000]
    );
    assert_eq!(one(&sheet(&api), "(b) Reserves and surplus"), [3_000, 0]);
}

#[test]
fn the_part_of_a_loan_due_within_a_year_moves_on_that_date_alone() {
    let (_dir, mut api) = mapped_books();
    let asked = |r: &Report| {
        r.notes
            .iter()
            .any(|n| n.ends_with("stated for: Term loan."))
    };
    assert!(asked(&sheet(&api)));
    let part = |rupees| {
        Some(Part {
            head: Head::ShortTermBorrowings,
            amount: rs(rupees),
        })
    };
    ok(api.set_schedule3_part(LOAN, YEAR_END, part(1_500)));
    let report = sheet(&api);
    assert!(!asked(&report));
    assert_eq!(one(&report, "(a) Long-term borrowings"), [4_000, 5_000]);
    assert_eq!(one(&report, "(a) Short-term borrowings"), [1_500, 0]);
    assert_eq!(all(&report, "TOTAL"), [[23_500, 15_000], [23_500, 15_000]]);
    // More than the 5,500 owed is refused, naming the ledger.
    ok(api.set_schedule3_part(LOAN, YEAR_END, part(5_501)));
    let kind = ReportKind::Analysis(AnalysisKind::Schedule3BalanceSheet);
    match api.report(&params(kind)).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("Term loan"), "{}", u.reason),
        Outcome::Value(r) => panic!("{r:#?}"),
    }
    // The part cannot stand under the head the ledger already has.
    let same = Some(Part {
        head: Head::LongTermBorrowings,
        amount: rs(1),
    });
    assert!(matches!(
        api.set_schedule3_part(LOAN, YEAR_END, same).unwrap(),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn a_supplier_whose_msme_entry_does_not_agree_holds_the_statement_back() {
    let (_dir, mut api) = mapped_books();
    supplier_is(&mut api, EnterpriseClass::Medium);
    let report = sheet(&api);
    let others = "(B) total outstanding dues of creditors other than micro enterprises and small enterprises.";
    assert_eq!(one(&report, others), [4_000, 0]);
    // Said to be micro or small, recorded as medium.
    map(&mut api, Target::Ledger(SUPPLIER), Head::TradePayablesMse);
    let report = sheet(&api);
    assert_eq!(one_cell(&report, "Supplier", 0), Some(-4_000));
    assert!(report.rows.iter().all(|r| r.label != "TOTAL"));
    // With no entry at all, the choice by class cannot be made.
    ok(api.set_schedule3_head(Target::Ledger(SUPPLIER), None));
    ok(api.set_msme_supplier(SUPPLIER, &MsmeHistory::default()));
    let report = sheet(&api);
    assert_eq!(one_cell(&report, "Supplier", 0), Some(-4_000));
    assert!(report.rows.iter().all(|r| r.label != "TOTAL"));
}

#[test]
fn a_head_of_the_other_statement_is_refused() {
    let (_dir, mut api) = books();
    for (target, head) in [
        (Target::Ledger(CASH), Head::OtherIncome),
        (Target::Ledger(SALES), Head::TradeReceivables),
        (Target::AllStock, Head::Inventories),
        (Target::Ledger(LedgerId(999)), Head::ShareCapital),
    ] {
        let out = api.set_schedule3_head(target, Some(head)).unwrap();
        assert!(matches!(out, Outcome::Unsupported(_)), "{target:?}");
    }
    assert!(ok(api.schedule3_heads()).heads.is_empty());
}

#[test]
fn a_renamed_group_is_unmapped_until_its_head_is_chosen_again() {
    let (_dir, mut api) = mapped_books();
    let id = group(ReservedGroup::Loans);
    let mut loans = ok(api.books()).masters.groups.get(&id).unwrap().clone();
    loans.name = "Borrowings of the company".to_owned();
    ok(api.execute(Command::AlterGroup(loans)));
    assert!(
        !ok(api.schedule3_heads())
            .heads
            .contains_key(&Target::Group(id))
    );
    map(&mut api, Target::Group(id), Head::LongTermBorrowings);
    assert_eq!(
        one(&sheet(&api), "(a) Long-term borrowings"),
        [5_500, 5_000]
    );
}

#[test]
fn the_detailed_form_lists_the_ledgers_of_each_line() {
    let (_dir, api) = mapped_books();
    let mut p = params(ReportKind::Analysis(AnalysisKind::Schedule3ProfitAndLoss));
    p.detail = Detail::Detailed;
    let report = ok(api.report(&p));
    let at = |label: &str| report.rows.iter().position(|r| r.label == label).unwrap();
    assert_eq!(at("Salaries"), at("Employee benefits expense") + 1);
    assert_eq!(at("Interest"), at("Finance costs") + 1);
    assert_eq!(one(&report, "Salaries"), [1_500]);
}
