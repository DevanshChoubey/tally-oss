//! Round s39: the profit and loss with Auto Column (Monthly, and the periods of a Comparative).
//!
//! Source, read 2026-12-07: `help.tallysolutions.com/profit-and-loss-statement-tally/` says
//! "Profit & Loss A/c > Alt+N (Auto Column)" and "Select Quarterly in the Auto Column field"; it
//! does not say what each column holds. Ours, written down because the page is silent: each
//! column is the same report run for that column's period alone (its own opening and closing
//! stock), and a row whose wording turns on the sign (profit or loss) reads both wordings,
//! joined with " / ", when its columns differ; the side of the figure still says which it is.
//!
//! All figures are fictional. Every expected value is derived by hand in the test.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test helpers outside #[test] functions; tests may unwrap and panic (engineering rules B2)"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, Date, GroupId, LedgerId, Month, Outcome, Paise, Period, Qty, SignedAmount,
    StateCode, StockItemId, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, Group, Ledger, Masters, Nature,
    NegativeStockPolicy, Posting, Scenario, VoucherStatus,
};
use ledgerly_reports::columns::{merge_columns, profit_loss_columns};
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::{
    Cell, ColumnHeader, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams,
    ReportRow, RowKind,
};
use ledgerly_stock::{StockValuation, ValuationStatus};

const SALES_G: u64 = 1;
const PURCHASE_G: u64 = 2;
const INDIRECT_EXP_G: u64 = 3;
const ASSETS_G: u64 = 4;
const SALES_L: u64 = 10;
const PURCHASES_L: u64 = 11;
const RENT_L: u64 = 12;
const CASH_L: u64 = 13;

fn d(y: i32, m: Month, day: u8) -> Date {
    Date::from_calendar_date(y, m, day).unwrap()
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn group(id: u64, name: &str, nature: Nature, gp: bool) -> Group {
    Group {
        ineligible_itc: None,
        id: GroupId(id),
        name: name.into(),
        aliases: vec![],
        parent: None,
        reserved: None,
        nature: Some(nature),
        affects_gross_profit: gp,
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

fn books() -> Books {
    let mut m = Masters::default();
    // The postings' voucher type: a voucher counts by its type as well as its status (round s110).
    for t in ledgerly_model::seed_voucher_types::default_voucher_types() {
        m.voucher_types.insert(t.id, t);
    }
    for g in [
        group(SALES_G, "Sales Accounts", Nature::Income, true),
        group(PURCHASE_G, "Purchase Accounts", Nature::Expense, true),
        group(INDIRECT_EXP_G, "Indirect Expenses", Nature::Expense, false),
        group(ASSETS_G, "Current Assets", Nature::Asset, false),
    ] {
        m.groups.insert(g.id, g);
    }
    for l in [
        ledger(SALES_L, "Sales", SALES_G),
        ledger(PURCHASES_L, "Purchases", PURCHASE_G),
        ledger(RENT_L, "Rent", INDIRECT_EXP_G),
        ledger(CASH_L, "Cash", ASSETS_G),
    ] {
        m.ledgers.insert(l.id, l);
    }
    let reg = VoucherStatus::Regular;
    let post = |n: u64, ledger: u64, date: Date, amount: SignedAmount| Posting {
        voucher: VoucherId(n),
        date,
        ledger: LedgerId(ledger),
        amount,
        status: reg,
        type_id: VoucherTypeId(1),
    };
    let apr = d(2026, Month::April, 10);
    let may = d(2026, Month::May, 20);
    let postings = vec![
        // April: sales 10,000, purchases 4,000.
        post(1, SALES_L, apr, SignedAmount::cr(rs(10_000))),
        post(1, CASH_L, apr, SignedAmount::dr(rs(10_000))),
        post(2, PURCHASES_L, apr, SignedAmount::dr(rs(4_000))),
        post(2, CASH_L, apr, SignedAmount::cr(rs(4_000))),
        // May: sales 2,000, rent 5,000.
        post(3, SALES_L, may, SignedAmount::cr(rs(2_000))),
        post(3, CASH_L, may, SignedAmount::dr(rs(2_000))),
        post(4, RENT_L, may, SignedAmount::dr(rs(5_000))),
        post(4, CASH_L, may, SignedAmount::cr(rs(5_000))),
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
        kind: ReportKind::ProfitAndLoss,
        period: april_to_may(),
        as_of: d(2026, Month::May, 31),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn stock_at(as_of: Date, value: Paise) -> Outcome<Vec<StockValuation>> {
    Outcome::Value(vec![StockValuation {
        item: StockItemId(1),
        as_of,
        qty: Qty::ZERO,
        value,
        rate: None,
        status: ValuationStatus::Final,
    }])
}

/// No stock at all: every valuation is an empty list dated nowhere.
fn no_stock(_: Period) -> (Outcome<Vec<StockValuation>>, Outcome<Vec<StockValuation>>) {
    (Outcome::Value(vec![]), Outcome::Value(vec![]))
}

fn row<'a>(r: &'a Report, label: &str) -> &'a ReportRow {
    r.rows
        .iter()
        .find(|x| x.label == label)
        .unwrap_or_else(|| panic!("no row {label:?} in {:?}", r.rows))
}

#[test]
fn monthly_has_one_column_per_month_each_holding_that_months_own_figures() {
    // provenance: derived (spec 6.2 trading form; our column rule in the header).
    // April: GP = sales 10,000 - purchases 4,000 = 6,000; NP = 6,000 (no indirect expense).
    // May: GP = sales 2,000; NP = 2,000 - rent 5,000 = -3,000 (a loss).
    let r = profit_loss_columns(&books(), &params(ColumnSpec::Monthly), no_stock)
        .unwrap()
        .value()
        .expect("supported");
    let labels: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Apr 2026", "May 2026"]);
    assert_eq!(
        row(&r, "Gross profit").cells,
        [Cell::Signed(rs(6_000)), Cell::Signed(rs(2_000))]
    );
    assert_eq!(
        row(&r, "Net profit").cells,
        [Cell::Signed(rs(6_000)), Cell::Signed(rs(-3_000))]
    );
    assert_eq!(
        r.totals,
        [Cell::Signed(rs(6_000)), Cell::Signed(rs(-3_000))]
    );
    // Indirect Expenses: nothing in April, rent 5,000 Dr in May.
    assert_eq!(
        row(&r, "Indirect Expenses").cells,
        [
            Cell::Amount(SignedAmount::dr(Paise::ZERO)),
            Cell::Amount(SignedAmount::dr(rs(5_000)))
        ]
    );
    // April's net profit c/o stands on the debit side, May's net loss on the credit side.
    assert_eq!(
        row(&r, "Net profit c/o / Net loss c/o").cells,
        [
            Cell::Amount(SignedAmount::dr(rs(6_000))),
            Cell::Amount(SignedAmount::cr(rs(3_000)))
        ]
    );
    assert_eq!(r.params.columns, ColumnSpec::Monthly);
    assert_eq!(r.params.period, april_to_may());
}

#[test]
fn each_month_takes_its_own_opening_and_closing_stock() {
    // provenance: derived. Stock 1,000 at 31-Mar, 3,000 at 30-Apr, 2,500 at 31-May.
    // April GP = 10,000 + closing 3,000 - opening 1,000 - 4,000 = 8,000.
    // May GP = 2,000 + closing 2,500 - opening 3,000 = 1,500.
    let value_at = |date: Date| {
        if date == d(2026, Month::March, 31) {
            rs(1_000)
        } else if date == d(2026, Month::April, 30) {
            rs(3_000)
        } else if date == d(2026, Month::May, 31) {
            rs(2_500)
        } else {
            panic!("stock asked for at {date}")
        }
    };
    let stock = |p: Period| {
        let before = p.from().previous_day().unwrap();
        (
            stock_at(before, value_at(before)),
            stock_at(p.to(), value_at(p.to())),
        )
    };
    let r = profit_loss_columns(&books(), &params(ColumnSpec::Monthly), stock)
        .unwrap()
        .value()
        .expect("supported");
    assert_eq!(
        row(&r, "Opening stock").cells,
        [
            Cell::Amount(SignedAmount::dr(rs(1_000))),
            Cell::Amount(SignedAmount::dr(rs(3_000)))
        ]
    );
    assert_eq!(
        row(&r, "Gross profit").cells,
        [Cell::Signed(rs(8_000)), Cell::Signed(rs(1_500))]
    );
}

#[test]
fn a_column_that_cannot_be_computed_makes_the_report_unsupported_naming_it() {
    // provenance: derived (rule A1: never a wrong number). May's closing stock cannot be valued,
    // so May has no gross profit; the report is refused and names the month.
    let stock = |p: Period| {
        let before = p.from().previous_day().unwrap();
        if p.to() == d(2026, Month::May, 31) {
            (
                stock_at(before, rs(0)),
                Outcome::unsupported("valuation: standard cost", "no standard cost entered"),
            )
        } else {
            (stock_at(before, rs(0)), stock_at(p.to(), rs(0)))
        }
    };
    let out = profit_loss_columns(&books(), &params(ColumnSpec::Monthly), stock).unwrap();
    match out {
        Outcome::Unsupported(u) => {
            assert!(u.what.contains("May 2026"), "{u:?}");
            assert!(u.reason.contains("no standard cost entered"), "{u:?}");
        }
        Outcome::Value(r) => panic!("expected Unsupported, got {:?}", r.columns),
    }
}

#[test]
fn comparative_periods_are_columns_too() {
    // provenance: derived. The two quarters of a half-year as a Comparative: Q1 holds April and
    // May (GP 6,000 + 2,000 = 8,000), Q2 (July to September) has no postings (GP 0).
    let q1 = Period::new(d(2026, Month::April, 1), d(2026, Month::June, 30)).unwrap();
    let q2 = Period::new(d(2026, Month::July, 1), d(2026, Month::September, 30)).unwrap();
    let mut p = params(ColumnSpec::Comparative(vec![q1, q2]));
    p.period = Period::new(q1.from(), q2.to()).unwrap();
    let r = profit_loss_columns(&books(), &p, no_stock)
        .unwrap()
        .value()
        .expect("supported");
    assert_eq!(r.columns.len(), 2);
    assert_eq!(r.columns[0].period, Some(q1));
    assert_eq!(
        row(&r, "Gross profit").cells,
        [Cell::Signed(rs(8_000)), Cell::Signed(Paise::ZERO)]
    );
}

#[test]
fn single_is_the_report_itself() {
    // provenance: derived. Single needs no merge: GP over April and May = 12,000 - 4,000.
    let r = profit_loss_columns(&books(), &params(ColumnSpec::Single), no_stock)
        .unwrap()
        .value()
        .expect("supported");
    let direct = profit_loss(
        &books(),
        &params(ColumnSpec::Single),
        &Outcome::Value(vec![]),
        &Outcome::Value(vec![]),
    )
    .unwrap()
    .value()
    .unwrap();
    assert_eq!(row(&r, "Gross profit").cells, [Cell::Signed(rs(8_000))]);
    assert_eq!(r, direct);
}

fn one(label: &str, kind: RowKind, cell: Cell) -> ReportRow {
    ReportRow {
        key: None,
        label: label.to_owned(),
        depth: 0,
        kind,
        cells: vec![cell],
    }
}

fn part(rows: Vec<ReportRow>, notes: &[&str]) -> Outcome<Report> {
    Outcome::Value(Report {
        title: "Profit and loss account".to_owned(),
        params: params(ColumnSpec::Single),
        columns: vec![ColumnHeader {
            label: "x".to_owned(),
            period: None,
        }],
        rows,
        totals: vec![Cell::Empty],
        notes: notes.iter().map(|n| (*n).to_owned()).collect(),
    })
}

fn header(label: &str) -> ColumnHeader {
    ColumnHeader {
        label: label.to_owned(),
        period: None,
    }
}

#[test]
fn rows_that_do_not_line_up_are_refused_not_guessed() {
    // provenance: derived (rule A1): a figure placed against another column's row would be a
    // wrong number, so reports whose rows differ in kind are not merged.
    let a = part(vec![one("A", RowKind::Group, Cell::Empty)], &[]);
    let b = part(vec![one("A", RowKind::Ledger, Cell::Empty)], &[]);
    let out = merge_columns(
        &params(ColumnSpec::Monthly),
        vec![header("Apr 2026"), header("May 2026")],
        vec![a, b],
    )
    .unwrap();
    assert!(out.is_unsupported(), "{out:?}");
}

#[test]
fn notes_are_kept_once_each() {
    // provenance: derived: a note shown under any column is shown once under the report.
    let a = part(vec![], &["n1", "n2"]);
    let b = part(vec![], &["n2", "n3"]);
    let r = merge_columns(
        &params(ColumnSpec::Monthly),
        vec![header("Apr 2026"), header("May 2026")],
        vec![a, b],
    )
    .unwrap()
    .value()
    .unwrap();
    assert_eq!(r.notes, ["n1", "n2", "n3"]);
    assert_eq!(r.totals, [Cell::Empty, Cell::Empty]);
}

#[test]
fn quarters_are_three_months_from_the_year_start_clipped_to_the_period() {
    // provenance: derived (calendar): FY 2026-27 starts 1 Apr; its quarters run Apr-Jun, Jul-Sep,
    // Oct-Dec, Jan-Mar. A period of 1 Apr to 20 Nov touches the first three, the last clipped.
    let fy = ledgerly_core::FinancialYear::containing(d(2026, Month::April, 1)).unwrap();
    let period = Period::new(d(2026, Month::April, 1), d(2026, Month::November, 20)).unwrap();
    let got = ledgerly_reports::params::quarter_periods(period, fy).unwrap();
    let want = [
        (d(2026, Month::April, 1), d(2026, Month::June, 30)),
        (d(2026, Month::July, 1), d(2026, Month::September, 30)),
        (d(2026, Month::October, 1), d(2026, Month::November, 20)),
    ]
    .map(|(a, b)| Period::new(a, b).unwrap());
    assert_eq!(got, want);
    // A period starting mid-quarter clips its first quarter; one crossing the year end into
    // the next year is an error, as monthly columns are.
    let mid = Period::new(d(2026, Month::May, 15), d(2027, Month::February, 1)).unwrap();
    let got = ledgerly_reports::params::quarter_periods(mid, fy).unwrap();
    assert_eq!(got.len(), 4);
    assert_eq!(
        got[0],
        Period::new(d(2026, Month::May, 15), d(2026, Month::June, 30)).unwrap()
    );
    assert_eq!(
        got[3],
        Period::new(d(2027, Month::January, 1), d(2027, Month::February, 1)).unwrap()
    );
    let across = Period::new(d(2026, Month::April, 1), d(2027, Month::April, 30)).unwrap();
    assert!(ledgerly_reports::params::quarter_periods(across, fy).is_err());
}
