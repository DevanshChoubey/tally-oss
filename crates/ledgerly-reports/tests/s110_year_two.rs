//! S110: the trial balance, the group summary and the ledger reports of a year after the first.
//!
//! Provenance: `derived`. The rule and its sources (help.tallysolutions.com, read 2026-12-21) are
//! in `ledgerly_reports::year_start`: the previous year's profit or loss is the opening balance of
//! the Profit & Loss A/c, so an income or expense ledger starts each year at nil. Where no page
//! shows the screen (a period from mid-year, a period over two years, the line for the opening
//! stock) the figures follow from closing the accounts each year, worked in the test, and the
//! presentation is NOT VERIFIED.
//!
//! The books: the chart and ledgers of `tests/s26_fixture` with the predefined Profit & Loss A/c,
//! openings Capital Cr 2,00,000, Cash Dr 50,000, First Bank Dr 1,50,000, and:
//!
//! ```text
//! 1  10 May 2026  Customer One Dr 11,850.00 / Sales Cr 11,850.00
//! 2  10 Jun 2026  Rent Dr 5,000.75 / Cash Cr 5,000.75
//! 3  20 Apr 2027  Customer One Dr 1,000.00 / Sales Cr 1,000.00
//! ```
//!
//! Profit of 2026-27: 11,850.00 - 5,000.75 = 6,849.25. On 31 March 2028:
//!
//! ```text
//! Cash 50,000 - 5,000.75 = 44,999.25; First Bank 1,50,000; Customer One 12,850
//!                                                              total debit  2,07,849.25
//! Capital 2,00,000; Sales 1,000; Profit & Loss A/c 6,849.25    total credit 2,07,849.25
//! ```
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use ledgerly_core::{
    Date, GodownId, GroupId, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount,
    StockItemId, UnitId,
};
use ledgerly_model::seed_ledgers::{PROFIT_AND_LOSS, predefined_ledgers};
use ledgerly_model::{
    Books, ClosingValue, OpeningStock, ReservedGroup, Scenario, StockItem, ValuationMethod,
    VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::balance_sheet::balance_sheet;
use ledgerly_reports::budgets::{Budget, BudgetBasis, BudgetLine, BudgetTarget, budget_variance};
use ledgerly_reports::columns::trial_balance_columns;
use ledgerly_reports::ledger::{
    group_ledgers, group_summary, ledger_vouchers, ledger_vouchers_with_stock,
};
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::trial_balance::{
    LedgerClosing, ledger_closing, trial_balance, trial_balance_with_stock,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, DrillKey, Report, ReportKind, ReportParams};
use ledgerly_stock::{ProvisionalReason, StockValuation, ValuationStatus};
use rust_decimal::Decimal;
use s26_fixture::*;
use time::macros::date;

const P_AND_L: &str = "Profit & Loss A/c";
const APR_26: Date = date!(2026 - 04 - 01);
const MAR_27: Date = date!(2027 - 03 - 31);
const APR_27: Date = date!(2027 - 04 - 01);
const MAR_28: Date = date!(2028 - 03 - 31);

/// `r` rupees and `p` paise.
fn rp(r: i64, p: i64) -> Paise {
    Paise::new(r * 100 + p)
}

/// The books above.
fn traders() -> Books {
    let mut b = books();
    for l in predefined_ledgers() {
        if l.id == PROFIT_AND_LOSS {
            b.masters.ledgers.insert(l.id, l);
        }
    }
    set(&mut b, &[]);
    b
}

/// A two-line journal: date, debit, credit, amount.
type Journal = (Date, LedgerId, LedgerId, Paise);

/// Makes the vouchers above and then `more` the books' postings.
fn set(b: &mut Books, more: &[Journal]) {
    let own = [
        (date!(2026 - 05 - 10), CUSTOMER, SALES, rs(11_850)),
        (date!(2026 - 06 - 10), RENT, CASH, rp(5_000, 75)),
        (date!(2027 - 04 - 20), CUSTOMER, SALES, rs(1_000)),
    ];
    let mut all: Vec<_> = (1u64..)
        .zip(own.iter().chain(more))
        .flat_map(|(id, (on, dr, cr, amount))| two_lines(id, *on, JOURNAL, *dr, *cr, *amount))
        .collect();
    all.sort_by_key(|p| (p.date, p.voucher));
    b.postings = all.into();
}

fn asked(kind: ReportKind, from: Date, to: Date) -> ReportParams {
    ReportParams {
        period: Period::new(from, to).unwrap(),
        as_of: to,
        ..params(kind, Detail::Detailed)
    }
}

fn value(outcome: Outcome<Report>) -> Report {
    match outcome {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn tb(b: &Books, from: Date, to: Date) -> Report {
    value(trial_balance(b, &asked(ReportKind::TrialBalance, from, to)).unwrap())
}

fn find<'a>(r: &'a Report, label: &str) -> Option<&'a [Cell]> {
    r.rows
        .iter()
        .find(|row| row.label == label)
        .map(|row| row.cells.as_slice())
}

/// The debit-positive sum of a row's Debit and Credit cells; nil for a row not listed.
fn net(r: &Report, label: &str) -> Paise {
    find(r, label)
        .unwrap_or_default()
        .iter()
        .fold(Paise::ZERO, |sum, cell| {
            sum.checked_add(signed(cell)).unwrap()
        })
}

/// A cell's debit-positive amount.
fn signed(cell: &Cell) -> Paise {
    match cell {
        Cell::Amount(a) | Cell::Provisional { amount: a, .. } => a.to_signed().unwrap(),
        Cell::Empty => Paise::ZERO,
        other => panic!("{other:?}"),
    }
}

/// A credit as a debit-positive amount.
fn cr(amount: Paise) -> Paise {
    amount.checked_neg().unwrap()
}

/// The two totals, which must be equal.
fn total(r: &Report) -> Paise {
    assert_eq!(signed(&r.totals[0]), cr(signed(&r.totals[1])), "{r:?}");
    signed(&r.totals[0])
}

/// The Net profit of the profit and loss with the stock values given.
fn net_profit(
    b: &Books,
    from: Date,
    to: Date,
    opening: &Outcome<Vec<StockValuation>>,
    closing: &Outcome<Vec<StockValuation>>,
) -> Cell {
    let p = asked(ReportKind::ProfitAndLoss, from, to);
    value(profit_loss(b, &p, opening, closing).unwrap()).totals[0].clone()
}

/// The balance sheet's Profit and Loss A/c, debit positive.
fn sheet_profit(b: &Books, on: Date, closing: &Outcome<Vec<StockValuation>>) -> Paise {
    let p = asked(ReportKind::BalanceSheet, on, on);
    net(
        &value(balance_sheet(b, &p, closing).unwrap()),
        "Profit and Loss A/c",
    )
}

#[test]
fn the_second_year_has_its_own_sales_and_the_first_years_profit_brought_forward() {
    let b = traders();
    let r = tb(&b, APR_27, MAR_28);
    assert_eq!(net(&r, "Sales"), cr(rs(1_000)));
    assert_eq!(net(&r, "Sales Accounts"), cr(rs(1_000)));
    assert_eq!(find(&r, "Rent"), None);
    assert_eq!(net(&r, P_AND_L), cr(rp(6_849, 25)));
    assert_eq!(net(&r, "Cash"), rp(44_999, 25));
    assert_eq!(net(&r, "Customer One"), rs(12_850));
    assert_eq!(total(&r), rp(207_849, 25));
    assert!(r.rows.iter().all(|row| row.key.is_some()), "{:?}", r.rows);

    // Its sales are the profit and loss's of the year, and with the profit brought forward they
    // are the balance sheet's profit: 1,000 + 6,849.25 = 7,849.25.
    assert_eq!(
        net_profit(&b, APR_27, MAR_28, &no_stock(), &no_stock()),
        Cell::Signed(rs(1_000))
    );
    assert_eq!(sheet_profit(&b, MAR_28, &no_stock()), cr(rp(7_849, 25)));

    // The first year is as it was: nothing is brought forward.
    let first = tb(&b, APR_26, MAR_27);
    assert_eq!(net(&first, "Sales"), cr(rs(11_850)));
    assert_eq!(net(&first, "Rent"), rp(5_000, 75));
    assert_eq!(find(&first, P_AND_L), None);
}

#[test]
fn the_ledger_and_its_summaries_open_the_second_year_at_nil() {
    let b = traders();
    let p = asked(ReportKind::LedgerVouchers(SALES), APR_27, MAR_28);
    let last = |r: &Report, label: &str| signed(find(r, label).unwrap().last().unwrap());

    let r = value(ledger_vouchers(&b, &p, SALES).unwrap());
    assert_eq!(last(&r, "Opening Balance"), Paise::ZERO);
    assert_eq!(last(&r, "Closing Balance"), cr(rs(1_000)));

    // Month by month: nil at the start, Cr 1,000 from April on.
    let monthly = ReportParams {
        columns: ColumnSpec::Monthly,
        ..p.clone()
    };
    let r = value(ledger_vouchers(&b, &monthly, SALES).unwrap());
    assert_eq!(last(&r, "Opening Balance"), Paise::ZERO);
    assert_eq!(signed(&r.totals[2]), cr(rs(1_000)));

    // A customer's balance is carried on: Dr 11,850, then Dr 12,850.
    let p = asked(ReportKind::LedgerVouchers(CUSTOMER), APR_27, MAR_28);
    let r = value(ledger_vouchers(&b, &p, CUSTOMER).unwrap());
    assert_eq!(last(&r, "Opening Balance"), rs(11_850));
    assert_eq!(last(&r, "Closing Balance"), rs(12_850));
}

#[test]
fn the_group_summary_and_the_group_ledgers_of_the_second_year_are_its_own() {
    let b = traders();
    let p = asked(ReportKind::GroupSummary(SALES_ACCOUNTS), APR_27, MAR_28);
    let r = value(group_summary(&b, &p, SALES_ACCOUNTS).unwrap());
    assert_eq!(net(&r, "Sales"), cr(rs(1_000)));

    let p = asked(ReportKind::GroupLedgers(SALES_ACCOUNTS), APR_27, MAR_28);
    let r = value(group_ledgers(&b, &p, SALES_ACCOUNTS).unwrap());
    let cells = find(&r, "Sales").unwrap();
    assert_eq!(signed(&cells[1]), Paise::ZERO, "opening");
    assert_eq!(signed(&cells[3]), cr(rs(1_000)), "credit");
    assert_eq!(signed(&cells[4]), cr(rs(1_000)), "closing");
}

#[test]
fn a_period_from_mid_year_opens_income_at_what_was_posted_since_the_year_began() {
    // The sale of 20 April 2027 is before 1 July 2027 and in the same year, so Sales opens the
    // period at Cr 1,000, not at the Cr 12,850 of both years. NOT VERIFIED on a screen.
    let b = traders();
    let from = date!(2027 - 07 - 01);
    let p = asked(ReportKind::GroupLedgers(SALES_ACCOUNTS), from, MAR_28);
    let r = value(group_ledgers(&b, &p, SALES_ACCOUNTS).unwrap());
    let cells = find(&r, "Sales").unwrap();
    assert_eq!(signed(&cells[1]), cr(rs(1_000)));
    assert_eq!(signed(&cells[4]), cr(rs(1_000)));

    let r = tb(&b, from, MAR_28);
    assert_eq!(net(&r, "Sales"), cr(rs(1_000)));
    assert_eq!(net(&r, P_AND_L), cr(rp(6_849, 25)));
}

#[test]
fn a_period_over_two_years_holds_both_years_income_as_its_profit_and_loss_does() {
    // Sales 11,850 + 1,000 = 12,850, Rent 5,000.75: a profit of 7,849.25 and nothing brought
    // forward, because nothing is earlier than the period. NOT VERIFIED on a screen.
    let b = traders();
    let r = tb(&b, APR_26, MAR_28);
    assert_eq!(net(&r, "Sales"), cr(rs(12_850)));
    assert_eq!(net(&r, "Rent"), rp(5_000, 75));
    assert_eq!(find(&r, P_AND_L), None);
    assert_eq!(
        net_profit(&b, APR_26, MAR_28, &no_stock(), &no_stock()),
        Cell::Signed(rp(7_849, 25))
    );
}

#[test]
fn a_third_year_brings_forward_both_years_before_it() {
    // 6,849.25 + 1,000 = 7,849.25, and no income or expense in 2028-29.
    let r = tb(&traders(), date!(2028 - 04 - 01), date!(2029 - 03 - 31));
    assert_eq!(net(&r, P_AND_L), cr(rp(7_849, 25)));
    assert_eq!(find(&r, "Sales"), None);
}

#[test]
fn a_loss_is_brought_forward_as_a_debit() {
    // Rent of 20,000 more in 2026-27: 11,850 - 5,000.75 - 20,000 = a loss of 13,150.75.
    let mut b = traders();
    set(&mut b, &[(MAR_27, RENT, CASH, rs(20_000))]);
    let r = tb(&b, APR_27, MAR_28);
    assert_eq!(net(&r, P_AND_L), rp(13_150, 75));
    total(&r);
}

#[test]
fn books_begun_mid_year_and_an_opening_balance_on_income_close_with_the_first_31_march() {
    // Books begin 1 October 2026 with Sales already Cr 300 (Capital Cr 1,99,700 keeps the openings
    // equal); a sale of 500 on 10 November. To 31 March 2027 Sales is Cr 800, the opening
    // included; on 1 April 2027 that is the profit brought forward.
    let mut b = traders();
    b.company.books_begin = date!(2026 - 10 - 01);
    b.masters.ledgers.get_mut(&SALES).unwrap().opening = SignedAmount::cr(rs(300));
    b.masters.ledgers.get_mut(&CAPITAL).unwrap().opening = SignedAmount::cr(rs(199_700));
    let sale = two_lines(1, date!(2026 - 11 - 10), JOURNAL, CUSTOMER, SALES, rs(500));
    b.postings = sale.to_vec().into();

    let first = tb(&b, date!(2026 - 10 - 01), MAR_27);
    assert_eq!(net(&first, "Sales"), cr(rs(800)));
    assert_eq!(find(&first, P_AND_L), None);
    let second = tb(&b, APR_27, MAR_28);
    assert_eq!(find(&second, "Sales"), None);
    assert_eq!(net(&second, P_AND_L), cr(rs(800)));
    assert_eq!(total(&first), total(&second));

    let p = asked(ReportKind::LedgerVouchers(SALES), APR_27, MAR_28);
    let r = value(ledger_vouchers(&b, &p, SALES).unwrap());
    let closing = find(&r, "Closing Balance").unwrap();
    assert_eq!(signed(closing.last().unwrap()), Paise::ZERO);
}

#[test]
fn a_year_closed_by_hand_does_not_count_its_profit_twice() {
    let closed_to = |on: Date, account: LedgerId| {
        let mut b = traders();
        set(
            &mut b,
            &[
                (on, SALES, account, rs(11_850)),
                (on, account, RENT, rp(5_000, 75)),
            ],
        );
        b
    };
    // To the Profit & Loss A/c on 31 March 2027: 11,850 - 5,000.75 = 6,849.25 is on the ledger
    // itself, the income and expense ledgers net to nil, and nothing more is brought forward.
    let r = tb(&closed_to(MAR_27, PROFIT_AND_LOSS), APR_27, MAR_28);
    assert_eq!(net(&r, P_AND_L), cr(rp(6_849, 25)));
    assert_eq!(total(&r), rp(207_849, 25));

    // To the capital account: 2,00,000 + 6,849.25, and no Profit & Loss A/c.
    let r = tb(&closed_to(MAR_27, CAPITAL), APR_27, MAR_28);
    assert_eq!(net(&r, "Proprietor Capital"), cr(rp(206_849, 25)));
    assert_eq!(find(&r, P_AND_L), None);
    assert_eq!(total(&r), rp(207_849, 25));

    // The same journal dated a day late, 1 April 2027, is an entry of the new year: the profit is
    // brought forward, and the year's ledgers carry the journal, Sales Dr 11,850 - 1,000 = 10,850
    // and Rent Cr 5,000.75. Together 6,849.25 - 10,850 + 5,000.75 = 1,000, the balance sheet's
    // profit, so it is still counted once.
    let b = closed_to(APR_27, CAPITAL);
    let r = tb(&b, APR_27, MAR_28);
    assert_eq!(net(&r, P_AND_L), cr(rp(6_849, 25)));
    assert_eq!(net(&r, "Sales"), rs(10_850));
    assert_eq!(net(&r, "Rent"), cr(rp(5_000, 75)));
    assert_eq!(sheet_profit(&b, MAR_28, &no_stock()), cr(rs(1_000)));
}

/// The books with a ledger under Stock-in-Hand: Dr 4,000 when they begin (Capital Cr 2,04,000).
fn by_hand(values: Vec<ClosingValue>) -> Books {
    let mut b = traders();
    let group: GroupId = b
        .masters
        .groups
        .values()
        .find(|g| g.reserved == Some(ReservedGroup::StockInHand))
        .unwrap()
        .id;
    let mut stock = b.masters.ledgers[&CASH].clone();
    stock.id = LedgerId(120);
    "Godown Stock".clone_into(&mut stock.name);
    stock.group = Some(group);
    stock.opening = SignedAmount::dr(rs(4_000));
    stock.closing_values = values;
    b.masters.ledgers.insert(stock.id, stock);
    b.masters.ledgers.get_mut(&CAPITAL).unwrap().opening = SignedAmount::cr(rs(204_000));
    b
}

#[test]
fn stock_kept_by_hand_is_in_the_profit_brought_forward_and_opens_the_year() {
    // Stock 4,000 when the books began, 6,500 on 31 March 2027, 7,000 on 31 March 2028.
    // Profit of 2026-27: 6,849.25 + 6,500 - 4,000 = 9,349.25.
    // Debit: 44,999.25 + 1,50,000 + 12,850 + stock 6,500 = 2,14,349.25.
    // Credit: 2,04,000 + 1,000 + 9,349.25 = 2,14,349.25.
    let b = by_hand(vec![
        ClosingValue {
            date: MAR_27,
            amount: rs(6_500),
        },
        ClosingValue {
            date: MAR_28,
            amount: rs(7_000),
        },
    ]);
    assert_eq!(
        net_profit(&b, APR_26, MAR_27, &no_stock(), &no_stock()),
        Cell::Signed(rp(9_349, 25))
    );
    let r = tb(&b, APR_27, MAR_28);
    assert_eq!(net(&r, P_AND_L), cr(rp(9_349, 25)));
    assert_eq!(net(&r, "Godown Stock"), rs(6_500));
    assert_eq!(total(&r), rp(214_349, 25));
    // Balance sheet: 9,349.25 + sales 1,000 - opening stock 6,500 + closing stock 7,000.
    assert_eq!(sheet_profit(&b, MAR_28, &no_stock()), cr(rp(10_849, 25)));
}

#[test]
fn without_the_stocks_value_only_what_needs_it_has_no_figure() {
    let b = by_hand(Vec::new());
    let r = tb(&b, APR_27, MAR_28);
    for label in [P_AND_L, "Godown Stock", "Current Assets"] {
        let cells = find(&r, label).unwrap();
        assert!(matches!(cells[0], Cell::Unsupported(_)), "{label}");
    }
    assert!(matches!(r.totals[0], Cell::Unsupported(_)));
    assert_eq!(net(&r, "Sales"), cr(rs(1_000)));
    assert_eq!(net(&r, "Customer One"), rs(12_850));

    let on = |id| ledger_closing(&b, &asked(ReportKind::TrialBalance, MAR_28, MAR_28), id).unwrap();
    assert!(matches!(on(PROFIT_AND_LOSS), Outcome::Unsupported(_)));
    assert_eq!(
        on(SALES).value().unwrap(),
        LedgerClosing::Balance(SignedAmount::cr(rs(1_000)))
    );
}

/// The books with one stock item, 10 at Rs 400 (Rs 4,000) when they begin.
fn with_item() -> Books {
    let mut b = traders();
    b.masters.stock_items.insert(
        StockItemId(1),
        StockItem {
            ineligible_itc: None,
            id: StockItemId(1),
            name: "Widget".to_owned(),
            aliases: vec![],
            group: None,
            unit: UnitId(1),
            alt_unit: None,
            hsn: None,
            gst_history: vec![],
            valuation: ValuationMethod::AverageCost,
            batches_enabled: false,
            track_mfg_date: false,
            use_expiry_dates: false,
            reverse_charge: false,
            opening: vec![OpeningStock {
                godown: GodownId(1),
                batch: None,
                qty: Qty(Decimal::from(10)),
                rate: Rate(Decimal::from(400)),
            }],
            standard_costs: vec![],
            tally: None,
            prices: Vec::new(),
            standard_prices: Vec::new(),
            boms: Vec::new(),
        },
    );
    b
}

/// The item's value: 4,000 when the books begin and 6,500 on 31 March 2027.
fn item_value(on: Date) -> Outcome<Vec<StockValuation>> {
    if on == MAR_27 {
        stock(on, rs(6_500))
    } else {
        assert_eq!(on, date!(2026 - 03 - 31), "asked for another day");
        stock(on, rs(4_000))
    }
}

#[test]
fn the_stock_items_value_opens_the_year_on_a_line_of_its_own() {
    // Profit 9,349.25, as with stock kept by hand. The items' 4,000 stands on no ledger, so the
    // openings differ by it: Dr 4,000 more, shown as a credit difference.
    // Debit: 44,999.25 + 1,50,000 + 12,850 + stock 6,500 = 2,14,349.25.
    // Credit: 2,00,000 + 1,000 + 9,349.25 + difference 4,000 = 2,14,349.25.
    let b = with_item();
    let p = asked(ReportKind::TrialBalance, APR_27, MAR_28);
    let r = value(trial_balance_with_stock(&b, &p, &mut item_value).unwrap());
    assert_eq!(net(&r, P_AND_L), cr(rp(9_349, 25)));
    assert_eq!(net(&r, "Opening stock"), rs(6_500));
    assert_eq!(net(&r, "Difference in opening balances"), cr(rs(4_000)));
    assert_eq!(total(&r), rp(214_349, 25));
    assert_eq!(
        net_profit(
            &b,
            APR_26,
            MAR_27,
            &item_value(date!(2026 - 03 - 31)),
            &item_value(MAR_27)
        ),
        Cell::Signed(rp(9_349, 25))
    );

    // Without values the report says so and the other lines keep their figures.
    let r = value(trial_balance(&b, &p).unwrap());
    assert!(matches!(
        find(&r, "Opening stock").unwrap()[0],
        Cell::Unsupported(_)
    ));
    assert_eq!(net(&r, "Sales"), cr(rs(1_000)));
}

#[test]
fn a_provisional_stock_value_makes_the_profit_brought_forward_provisional() {
    let b = with_item();
    let p = asked(ReportKind::TrialBalance, APR_27, MAR_28);
    let mut provisional = |on: Date| {
        item_value(on).map(|mut all| {
            all[0].status = ValuationStatus::Provisional(ProvisionalReason::NegativeStock {
                item: StockItemId(1),
                date: date!(2026 - 05 - 10),
            });
            all
        })
    };
    let r = value(trial_balance_with_stock(&b, &p, &mut provisional).unwrap());
    let cells = find(&r, P_AND_L).unwrap();
    assert!(matches!(cells[1], Cell::Provisional { .. }), "{cells:?}");
    assert_eq!(net(&r, P_AND_L), cr(rp(9_349, 25)));
    total(&r);
}

#[test]
fn an_optional_voucher_of_the_first_year_changes_the_profit_only_in_its_scenario() {
    // An optional rent of 500 on 1 July 2026: 6,849.25 - 500 = 6,349.25.
    let mut b = traders();
    let mut all: Vec<_> = b.postings.iter().copied().collect();
    let mut optional = two_lines(9, date!(2026 - 07 - 01), JOURNAL, RENT, CASH, rs(500));
    for p in &mut optional {
        p.status = VoucherStatus::Optional;
    }
    all.extend(optional);
    all.sort_by_key(|p| (p.date, p.voucher));
    b.postings = all.into();
    assert_eq!(net(&tb(&b, APR_27, MAR_28), P_AND_L), cr(rp(6_849, 25)));
    let p = ReportParams {
        scenario: Scenario::Including(vec![VoucherStatus::Optional]),
        ..asked(ReportKind::TrialBalance, APR_27, MAR_28)
    };
    let r = value(trial_balance(&b, &p).unwrap());
    assert_eq!(net(&r, P_AND_L), cr(rp(6_349, 25)));
}

#[test]
fn columns_of_two_years_each_start_with_their_own_year() {
    // 2026-27: Sales Cr 11,850, nothing brought forward. 2027-28: Cr 1,000 and Cr 6,849.25.
    let years = vec![
        Period::new(APR_26, MAR_27).unwrap(),
        Period::new(APR_27, MAR_28).unwrap(),
    ];
    let p = ReportParams {
        columns: ColumnSpec::Comparative(years),
        ..asked(ReportKind::TrialBalance, APR_26, MAR_28)
    };
    let r = value(trial_balance_columns(&traders(), &p).unwrap());
    let sales = find(&r, "Sales").unwrap();
    assert_eq!(signed(&sales[1]), cr(rs(11_850)));
    assert_eq!(signed(&sales[3]), cr(rs(1_000)));
    let brought = find(&r, P_AND_L).unwrap();
    assert_eq!(brought[1], Cell::Empty);
    assert_eq!(signed(&brought[3]), cr(rp(6_849, 25)));
}

#[test]
fn a_closing_balance_budget_of_the_second_year_is_measured_on_that_years_balance() {
    // Budget Cr 1,500 on Sales; the year's closing balance is Cr 1,000, so 500 is left. The
    // Profit & Loss A/c needs the stock's value, which the report is not given.
    let basis = BudgetBasis::ClosingBalance;
    let line = |ledger| BudgetLine {
        target: BudgetTarget::Ledger { ledger, basis },
        amount: SignedAmount::cr(rs(1_500)),
    };
    let budget = Budget {
        name: "Second Year".to_owned(),
        under: None,
        period: Period::new(APR_27, MAR_28).unwrap(),
        lines: vec![line(SALES), line(PROFIT_AND_LOSS)],
    };
    let kind = ReportKind::Analysis(AnalysisKind::BudgetVariance(budget.name.clone()));
    let p = asked(kind, APR_27, MAR_28);
    let r = value(budget_variance(&traders(), &p, &budget).unwrap());
    assert_eq!(signed(&find(&r, "Sales").unwrap()[2]), cr(rs(1_000)));
    assert!(matches!(
        find(&r, P_AND_L).unwrap()[2],
        Cell::Unsupported(_)
    ));
}

#[test]
fn one_ledgers_balance_is_the_trial_balances() {
    let b = traders();
    // On 5 April 2027 nothing is sold yet in the new year.
    let on = date!(2027 - 04 - 05);
    let p = asked(ReportKind::TrialBalance, on, on);
    let closing = |id| ledger_closing(&b, &p, id).unwrap().value().unwrap();
    assert_eq!(closing(SALES), LedgerClosing::Nil);
    assert_eq!(
        closing(PROFIT_AND_LOSS),
        LedgerClosing::Balance(SignedAmount::cr(rp(6_849, 25)))
    );
}

#[test]
fn books_without_the_profit_and_loss_ledger_still_show_the_profit_brought_forward() {
    let mut b = traders();
    b.masters.ledgers.remove(&PROFIT_AND_LOSS);
    let r = tb(&b, APR_27, MAR_28);
    assert_eq!(net(&r, P_AND_L), cr(rp(6_849, 25)));
    let row = r.rows.iter().find(|row| row.label == P_AND_L).unwrap();
    assert_eq!(row.key, None::<DrillKey>);
    total(&r);
}

#[test]
fn the_profit_and_loss_ledgers_vouchers_open_with_the_profit_brought_forward() {
    // 6,849.25 of 2026-27 brought forward, and 2,000 of it moved to the capital on 1 May 2027:
    // opening Cr 6,849.25, closing Cr 4,849.25, as on the trial balance. In the first year the
    // ledger opens and ends at nil.
    let mut b = traders();
    let moved = (date!(2027 - 05 - 01), PROFIT_AND_LOSS, CAPITAL, rs(2_000));
    set(&mut b, &[moved]);
    let kind = ReportKind::LedgerVouchers(PROFIT_AND_LOSS);
    let last = |r: &Report, label: &str| signed(find(r, label).unwrap().last().unwrap());
    let p = asked(kind.clone(), APR_27, MAR_28);
    let r = value(ledger_vouchers(&b, &p, PROFIT_AND_LOSS).unwrap());
    assert_eq!(r.rows.len(), 3);
    assert_eq!(last(&r, "Opening Balance"), cr(rp(6_849, 25)));
    assert_eq!(last(&r, "Closing Balance"), cr(rp(4_849, 25)));
    assert_eq!(net(&tb(&b, APR_27, MAR_28), P_AND_L), cr(rp(4_849, 25)));

    let first = asked(kind.clone(), APR_26, MAR_27);
    let r = value(ledger_vouchers(&b, &first, PROFIT_AND_LOSS).unwrap());
    assert_eq!(last(&r, "Closing Balance"), Paise::ZERO);

    // With stock items the profit is 6,849.25 + 6,500 - 4,000 = 9,349.25, and without their value
    // there is no figure.
    let b = with_item();
    let r = ledger_vouchers_with_stock(&b, &p, PROFIT_AND_LOSS, &mut item_value).unwrap();
    assert_eq!(last(&value(r), "Opening Balance"), cr(rp(9_349, 25)));
    assert!(
        ledger_vouchers(&b, &p, PROFIT_AND_LOSS)
            .unwrap()
            .is_unsupported()
    );
}
