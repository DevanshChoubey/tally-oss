//! Round s41: Auto Column (Monthly, and the periods of a Comparative) on the balance sheet.
//!
//! Sources, read 2026-12-07: the product's "Balance Sheet" page
//! (`help.tallysolutions.com/balance-sheet-tally/`) offers "Alt+N (Auto Column)" for "Monthly,
//! Weekly, Fortnightly, and so on" and says nothing of what a column holds or how a row nil in one
//! column reads. Ours, written down because the page is silent:
//! - each column is the single-column balance sheet as of that column's last day, with the
//!   closing stock valued at that day;
//! - the rows are every row any column shows, liabilities then assets, in the report's own order;
//!   a row that changes side with its sign (the Profit and Loss A/c) is listed on each side it
//!   stands on, blank in the columns where it stands on the other or is nil;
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
use ledgerly_core::{Outcome, Qty, StockItemId};
use ledgerly_model::ReservedGroup;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Group, Ledger, Masters, Nature,
    NegativeStockPolicy, NumberingConfig, NumberingMethod, Posting, RestartPeriod, Scenario,
    VoucherStatus, VoucherType,
};
use ledgerly_reports::balance_sheet::balance_sheet;
use ledgerly_reports::columns::balance_sheet_columns;
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams, ReportRow,
};
use ledgerly_stock::{StockValuation, ValuationStatus};

const CAPITAL_G: u64 = 1;
const ASSETS_G: u64 = 2;
const EXPENSES_G: u64 = 3;
const LOANS_G: u64 = 4;
const SALES_G: u64 = 5;
const STOCK_G: u64 = 6;
const SALES_L: u64 = 16;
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

/// April: capital 10,000 into cash; 3,000 from cash into the bank; a cash sale of 2,000.
/// May: the 3,000 back from the bank to cash (the bank is nil at the end of May); rent 3,000 from
/// cash. Petty Cash and the Loans group never move.
fn books() -> Books {
    let mut m = Masters::default();
    let mut stock = group(STOCK_G, "Stock-in-Hand", Nature::Asset);
    stock.parent = Some(GroupId(ASSETS_G));
    stock.reserved = Some(ReservedGroup::StockInHand);
    for g in [
        group(CAPITAL_G, "Capital Account", Nature::Liability),
        group(ASSETS_G, "Current Assets", Nature::Asset),
        group(EXPENSES_G, "Indirect Expenses", Nature::Expense),
        group(LOANS_G, "Loans (Liability)", Nature::Liability),
        group(SALES_G, "Sales Accounts", Nature::Income),
        stock,
    ] {
        m.groups.insert(g.id, g);
    }
    for l in [
        ledger(CAPITAL_L, "Capital", CAPITAL_G),
        ledger(RENT_L, "Rent", EXPENSES_G),
        ledger(CASH_L, "Cash", ASSETS_G),
        ledger(BANK_L, "Bank", ASSETS_G),
        ledger(PETTY_L, "Petty Cash", ASSETS_G),
        ledger(SALES_L, "Sales", SALES_G),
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
        post(4, RENT_L, may2, SignedAmount::dr(rs(3_000))),
        post(4, CASH_L, may2, SignedAmount::cr(rs(3_000))),
        post(5, SALES_L, apr2, SignedAmount::cr(rs(2_000))),
        post(5, CASH_L, apr2, SignedAmount::dr(rs(2_000))),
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
        kind: ReportKind::BalanceSheet,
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

fn no_stock(_: Date) -> Outcome<Vec<StockValuation>> {
    Outcome::Value(vec![])
}

/// Closing stock of 500 from May on (none at the end of April).
fn may_stock(as_of: Date) -> Outcome<Vec<StockValuation>> {
    if as_of < d(2026, Month::May, 1) {
        return Outcome::Value(vec![]);
    }
    Outcome::Value(vec![StockValuation {
        item: StockItemId(1),
        as_of,
        qty: Qty::ZERO,
        value: rs(500),
        rate: None,
        status: ValuationStatus::Final,
    }])
}

fn monthly() -> Report {
    balance_sheet_columns(&books(), &params(ColumnSpec::Monthly), no_stock)
        .unwrap()
        .value()
        .expect("the monthly balance sheet is computed")
}

fn labels_and_cells(r: &Report) -> Vec<(String, Vec<Cell>)> {
    r.rows
        .iter()
        .map(|x| (x.label.clone(), x.cells.clone()))
        .collect()
}

#[test]
fn monthly_balance_sheet_has_a_liabilities_and_an_assets_column_for_each_month() {
    // provenance: derived (two months, each with the single report's two columns).
    let r = monthly();
    let labels: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Apr 2026 Liabilities",
            "Apr 2026 Assets",
            "May 2026 Liabilities",
            "May 2026 Assets"
        ]
    );
}

#[test]
fn each_month_holds_the_sheet_at_its_end_and_the_profit_row_follows_its_side() {
    // provenance: derived (header). End of April: capital Cr 10,000; cash 10,000 - 3,000 + 2,000
    // = Dr 9,000; bank Dr 3,000; profit = sales 2,000, a credit on the liabilities side; totals
    // 12,000. End of May: cash 9,000 + 3,000 - 3,000 = Dr 9,000; bank nil; profit = 2,000 -
    // rent 3,000 = a loss of 1,000, a debit on the assets side; totals 10,000. The profit row is
    // listed on each side it stands on, blank in the other month; the bank is blank in May.
    let r = monthly();
    assert_eq!(
        labels_and_cells(&r),
        [
            (
                "Capital Account".to_owned(),
                vec![cr(10_000), E, cr(10_000), E]
            ),
            ("Capital".to_owned(), vec![cr(10_000), E, cr(10_000), E]),
            ("Profit and Loss A/c".to_owned(), vec![cr(2_000), E, E, E]),
            (
                "Current Assets".to_owned(),
                vec![E, dr(12_000), E, dr(9_000)]
            ),
            ("Cash".to_owned(), vec![E, dr(9_000), E, dr(9_000)]),
            ("Bank".to_owned(), vec![E, dr(3_000), E, E]),
            ("Profit and Loss A/c".to_owned(), vec![E, E, E, dr(1_000)]),
        ]
    );
    assert_eq!(r.totals, [cr(12_000), dr(12_000), cr(10_000), dr(10_000)]);
}

#[test]
fn closing_stock_in_some_months_only_is_listed_where_the_stock_group_stands() {
    // provenance: derived (header). No stock at the end of April: as above. End of May: closing
    // stock 500, so the loss is 1,000 - 500 = 500; Current Assets = cash 9,000 + stock 500 =
    // 9,500; the closing stock row stands where Stock-in-Hand does, after Current Assets' own
    // ledgers, blank in April.
    let r = balance_sheet_columns(&books(), &params(ColumnSpec::Monthly), may_stock)
        .unwrap()
        .value()
        .expect("the monthly balance sheet with stock is computed");
    let assets: Vec<(String, Vec<Cell>)> = labels_and_cells(&r).into_iter().skip(3).collect();
    assert_eq!(
        assets,
        [
            (
                "Current Assets".to_owned(),
                vec![E, dr(12_000), E, dr(9_500)]
            ),
            ("Cash".to_owned(), vec![E, dr(9_000), E, dr(9_000)]),
            ("Bank".to_owned(), vec![E, dr(3_000), E, E]),
            ("Closing stock".to_owned(), vec![E, E, E, dr(500)]),
            ("Profit and Loss A/c".to_owned(), vec![E, E, E, dr(500)]),
        ]
    );
}

#[test]
fn every_month_agrees_with_the_single_balance_sheet_at_its_end() {
    // provenance: derived: each column is the single report as of the column's last day.
    for stock in [
        no_stock as fn(Date) -> Outcome<Vec<StockValuation>>,
        may_stock,
    ] {
        let r = balance_sheet_columns(&books(), &params(ColumnSpec::Monthly), stock)
            .unwrap()
            .value()
            .unwrap();
        for (index, end) in [d(2026, Month::April, 30), d(2026, Month::May, 31)]
            .into_iter()
            .enumerate()
        {
            let mut one = params(ColumnSpec::Single);
            one.as_of = end;
            let single = balance_sheet(&books(), &one, &stock(end))
                .unwrap()
                .value()
                .unwrap();
            let shown: Vec<&ReportRow> = r
                .rows
                .iter()
                .filter(|m| m.cells[index * 2..index * 2 + 2].iter().any(|c| *c != E))
                .collect();
            assert_eq!(shown.len(), single.rows.len(), "rows at {end}");
            for (m, s) in shown.iter().zip(&single.rows) {
                assert_eq!(
                    (&m.label, &m.cells[index * 2..index * 2 + 2]),
                    (&s.label, &s.cells[..])
                );
            }
            assert_eq!(r.totals[index * 2..index * 2 + 2], single.totals[..]);
        }
    }
}

#[test]
fn a_single_column_is_the_balance_sheet_itself() {
    // provenance: derived: Single is the frozen report unchanged.
    let p = params(ColumnSpec::Single);
    assert_eq!(
        balance_sheet_columns(&books(), &p, no_stock).unwrap(),
        balance_sheet(&books(), &p, &no_stock(p.as_of)).unwrap()
    );
}
