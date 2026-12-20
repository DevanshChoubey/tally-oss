//! Round s41: Auto Column (Monthly, and the periods of a Comparative) on the trial balance.
//!
//! Sources, read 2026-12-07: the product's "Balance Sheet" page
//! (`help.tallysolutions.com/balance-sheet-tally/`) offers "Alt+N (Auto Column)" for "Monthly,
//! Weekly, Fortnightly, and so on"; its "Dashboard - FAQ" says "Closing Balance is a cumulative
//! balance for each month". The "Trial Balance" page (`.../trial-balance-tally/`) does not mention
//! Auto Column, and no page says what a column holds or how a row nil in one column is shown.
//! Ours, written down because the pages are silent:
//! - each column is the single-column report as of that column's last day (closing balances);
//! - the rows are every row any column shows, in the report's own order; a row nil in one column
//!   shows that column's own cells, which for a nil balance are blank (the single report's cells
//!   for a nil balance), never a figure from another column;
//! - a row nil in every column is not shown, as in the single report.
//!
//! All figures are fictional. Every expected value is derived by hand in the test.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test helpers outside #[test] functions; tests may unwrap and panic (engineering rules B2)"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, Date, GroupId, LedgerId, Month, Paise, Period, SignedAmount, StateCode, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Group, Ledger, Masters, Nature,
    NegativeStockPolicy, NumberingConfig, NumberingMethod, Posting, RestartPeriod, Scenario,
    VoucherStatus, VoucherType,
};
use ledgerly_reports::columns::{group_summary_columns, trial_balance_columns};
use ledgerly_reports::trial_balance::trial_balance;
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, DrillKey, Report, ReportFilter, ReportKind, ReportParams, ReportRow,
};

const CAPITAL_G: u64 = 1;
const ASSETS_G: u64 = 2;
const EXPENSES_G: u64 = 3;
const LOANS_G: u64 = 4;
const CAPITAL_L: u64 = 10;
const RENT_L: u64 = 12;
const CASH_L: u64 = 13;
const BANK_L: u64 = 14;
const PETTY_L: u64 = 15;

fn d(y: i32, m: Month, day: u8) -> Date {
    Date::from_calendar_date(y, m, day).unwrap()
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn group(id: u64, name: &str, nature: Nature) -> Group {
    Group {
        ineligible_itc: None,
        id: GroupId(id),
        name: name.into(),
        aliases: vec![],
        parent: None,
        reserved: None,
        nature: Some(nature),
        affects_gross_profit: false,
        tally: None,
    }
}

fn ledger(id: u64, name: &str, group: u64) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(id),
        name: name.into(),
        aliases: vec![],
        group: Some(GroupId(group)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

/// April: capital 10,000 into cash; 3,000 from cash into the bank.
/// May: the 3,000 back from the bank to cash (the bank is nil at the end of May); rent 1,000 from
/// cash (rent is nil at the end of April). Petty Cash and the Loans group never move.
fn books() -> Books {
    let mut m = Masters::default();
    for g in [
        group(CAPITAL_G, "Capital Account", Nature::Liability),
        group(ASSETS_G, "Current Assets", Nature::Asset),
        group(EXPENSES_G, "Indirect Expenses", Nature::Expense),
        group(LOANS_G, "Loans (Liability)", Nature::Liability),
    ] {
        m.groups.insert(g.id, g);
    }
    for l in [
        ledger(CAPITAL_L, "Capital", CAPITAL_G),
        ledger(RENT_L, "Rent", EXPENSES_G),
        ledger(CASH_L, "Cash", ASSETS_G),
        ledger(BANK_L, "Bank", ASSETS_G),
        ledger(PETTY_L, "Petty Cash", ASSETS_G),
    ] {
        m.ledgers.insert(l.id, l);
    }
    m.voucher_types.insert(
        VoucherTypeId(1),
        VoucherType {
            id: VoucherTypeId(1),
            name: "Journal".to_string(),
            base: BaseVoucherKind::Journal,
            abbreviation: "Jrnl".to_string(),
            numbering: NumberingConfig {
                method: NumberingMethod::Automatic,
                prevent_renumbering: false,
                prefix: String::new(),
                suffix: String::new(),
                width: 0,
                restart: RestartPeriod::Never,
                series: vec![],
                start: 1,
                prefill_zero: true,
            },
            active: true,
            tally: None,
            print_after_save: false,
            renumber: ledgerly_model::Renumbering::Retain,
        },
    );
    let post = |n: u64, ledger: u64, date: Date, amount: SignedAmount| Posting {
        voucher: VoucherId(n),
        date,
        ledger: LedgerId(ledger),
        amount,
        status: VoucherStatus::Regular,
        type_id: VoucherTypeId(1),
    };
    let apr = d(2026, Month::April, 5);
    let apr2 = d(2026, Month::April, 20);
    let may = d(2026, Month::May, 10);
    let may2 = d(2026, Month::May, 25);
    let postings = vec![
        post(1, CAPITAL_L, apr, SignedAmount::cr(rs(10_000))),
        post(1, CASH_L, apr, SignedAmount::dr(rs(10_000))),
        post(2, BANK_L, apr2, SignedAmount::dr(rs(3_000))),
        post(2, CASH_L, apr2, SignedAmount::cr(rs(3_000))),
        post(3, BANK_L, may, SignedAmount::cr(rs(3_000))),
        post(3, CASH_L, may, SignedAmount::dr(rs(3_000))),
        post(4, RENT_L, may2, SignedAmount::dr(rs(1_000))),
        post(4, CASH_L, may2, SignedAmount::cr(rs(1_000))),
    ];
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Fictional Traders".into(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: vec![],
            fy_start: d(2026, Month::April, 1),
            books_begin: d(2026, Month::April, 1),
            entity_kind: EntityKind::Proprietorship,
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Warn,
            keyboard_preset: None,
        },
        masters: m,
        vouchers: BTreeMap::new().into(),
        postings: postings.into(),
        stock_moves: vec![].into(),
    }
}

fn april_to_may() -> Period {
    Period::new(d(2026, Month::April, 1), d(2026, Month::May, 31)).unwrap()
}

fn params(columns: ColumnSpec) -> ReportParams {
    ReportParams {
        kind: ReportKind::TrialBalance,
        period: april_to_may(),
        as_of: d(2026, Month::May, 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn dr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(rupees)))
}

fn cr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(rs(rupees)))
}

const E: Cell = Cell::Empty;

fn row<'a>(r: &'a Report, label: &str) -> &'a ReportRow {
    r.rows
        .iter()
        .find(|x| x.label == label)
        .unwrap_or_else(|| panic!("no row {label:?} in {:?}", r.rows))
}

fn monthly() -> Report {
    trial_balance_columns(&books(), &params(ColumnSpec::Monthly))
        .unwrap()
        .value()
        .expect("the monthly trial balance is computed")
}

#[test]
fn monthly_trial_balance_has_a_debit_and_a_credit_column_for_each_month() {
    // provenance: derived (two months, April and May 2026, each with the single report's
    // Debit and Credit columns).
    let r = monthly();
    let labels: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Apr 2026 Debit",
            "Apr 2026 Credit",
            "May 2026 Debit",
            "May 2026 Credit"
        ]
    );
    let april = Period::new(d(2026, Month::April, 1), d(2026, Month::April, 30)).unwrap();
    let may = Period::new(d(2026, Month::May, 1), d(2026, Month::May, 31)).unwrap();
    let periods: Vec<Option<Period>> = r.columns.iter().map(|c| c.period).collect();
    assert_eq!(periods, [Some(april), Some(april), Some(may), Some(may)]);
}

#[test]
fn each_month_holds_closing_balances_at_its_end() {
    // provenance: derived (header): closing at 30 April: capital Cr 10,000, cash Dr 10,000 -
    // 3,000 = 7,000, bank Dr 3,000. Closing at 31 May: capital Cr 10,000, cash 7,000 + 3,000 -
    // 1,000 = Dr 9,000, bank 3,000 - 3,000 = nil, rent Dr 1,000.
    let r = monthly();
    assert_eq!(row(&r, "Capital").cells, [E, cr(10_000), E, cr(10_000)]);
    assert_eq!(row(&r, "Cash").cells, [dr(7_000), E, dr(9_000), E]);
    assert_eq!(
        row(&r, "Current Assets").cells,
        [dr(10_000), E, dr(9_000), E]
    );
    assert_eq!(r.totals, [dr(10_000), cr(10_000), dr(10_000), cr(10_000)]);
}

#[test]
fn a_row_nil_in_one_month_is_listed_with_that_month_blank() {
    // provenance: derived (header): the bank is nil at the end of May and rent is nil at the end
    // of April; each is listed because the other month shows it, blank where it is nil.
    let r = monthly();
    assert_eq!(row(&r, "Bank").cells, [dr(3_000), E, E, E]);
    assert_eq!(row(&r, "Rent").cells, [E, E, dr(1_000), E]);
    assert_eq!(row(&r, "Indirect Expenses").cells, [E, E, dr(1_000), E]);
}

#[test]
fn rows_keep_the_single_reports_order_and_a_row_nil_in_every_month_is_left_out() {
    // provenance: derived: groups by their order in the books (Capital Account, Current Assets,
    // Indirect Expenses), each followed by its ledgers in theirs (Cash before Bank); Petty Cash
    // and Loans (Liability) never move, so neither is listed.
    let r = monthly();
    let keys: Vec<Option<DrillKey>> = r.rows.iter().map(|x| x.key.clone()).collect();
    assert_eq!(
        keys,
        [
            Some(DrillKey::Group(GroupId(CAPITAL_G))),
            Some(DrillKey::Ledger(LedgerId(CAPITAL_L))),
            Some(DrillKey::Group(GroupId(ASSETS_G))),
            Some(DrillKey::Ledger(LedgerId(CASH_L))),
            Some(DrillKey::Ledger(LedgerId(BANK_L))),
            Some(DrillKey::Group(GroupId(EXPENSES_G))),
            Some(DrillKey::Ledger(LedgerId(RENT_L))),
        ]
    );
}

#[test]
fn every_month_agrees_with_the_single_trial_balance_at_its_end() {
    // provenance: derived: each column is the single report as of the column's last day (header).
    let r = monthly();
    for (index, end) in [d(2026, Month::April, 30), d(2026, Month::May, 31)]
        .into_iter()
        .enumerate()
    {
        let mut one = params(ColumnSpec::Single);
        one.as_of = end;
        let single = trial_balance(&books(), &one).unwrap().value().unwrap();
        for s in &single.rows {
            let merged = r
                .rows
                .iter()
                .find(|m| m.key == s.key && m.label == s.label)
                .unwrap_or_else(|| panic!("{} missing from the merged report", s.label));
            assert_eq!(
                merged.cells[index * 2..index * 2 + 2],
                s.cells[..],
                "{} at {end}",
                s.label
            );
        }
        assert_eq!(r.totals[index * 2..index * 2 + 2], single.totals[..]);
    }
}

#[test]
fn comparative_periods_take_their_own_ends() {
    // provenance: derived: a comparative column of 1 April to 25 May is the report as of 25 May,
    // after rent (25 May) and the bank's return (10 May): cash Dr 9,000, bank nil, rent Dr 1,000.
    let p = params(ColumnSpec::Comparative(vec![
        Period::new(d(2026, Month::April, 1), d(2026, Month::May, 25)).unwrap(),
    ]));
    let r = trial_balance_columns(&books(), &p)
        .unwrap()
        .value()
        .unwrap();
    assert_eq!(row(&r, "Cash").cells, [dr(9_000), E]);
    assert_eq!(row(&r, "Rent").cells, [dr(1_000), E]);
    assert!(r.rows.iter().all(|x| x.label != "Bank"));
}

#[test]
fn a_single_column_is_the_trial_balance_itself() {
    // provenance: derived: Single is the frozen report unchanged.
    let p = params(ColumnSpec::Single);
    assert_eq!(
        trial_balance_columns(&books(), &p).unwrap(),
        trial_balance(&books(), &p).unwrap()
    );
}

#[test]
fn the_note_says_each_columns_balances_are_as_of_its_last_day() {
    // provenance: derived (header): one note for the report rather than one per column.
    assert_eq!(
        monthly().notes,
        ["Scenario: Actual. Balances as of each column's last day."]
    );
}

#[test]
fn a_monthly_group_summary_lists_each_months_closing_balances_one_level_down() {
    // provenance: derived (header): Current Assets holds Cash (Dr 7,000 at the end of April,
    // Dr 9,000 at the end of May), Bank (Dr 3,000, then nil) and Petty Cash (never moves). The
    // net balance is 10,000 then 9,000, and nothing is on the credit side.
    let mut p = params(ColumnSpec::Monthly);
    p.kind = ReportKind::GroupSummary(GroupId(ASSETS_G));
    let r = group_summary_columns(&books(), &p, GroupId(ASSETS_G))
        .unwrap()
        .value()
        .expect("the monthly group summary is computed");
    let lines: Vec<(&str, Vec<Cell>)> = r
        .rows
        .iter()
        .map(|x| (x.label.as_str(), x.cells.clone()))
        .collect();
    assert_eq!(
        lines,
        [
            ("Cash", vec![dr(7_000), E, dr(9_000), E]),
            ("Bank", vec![dr(3_000), E, E, E]),
            (
                "Net balance of Current Assets",
                vec![dr(10_000), E, dr(9_000), E]
            ),
        ]
    );
    assert_eq!(r.totals, [dr(10_000), cr(0), dr(9_000), cr(0)]);
}
