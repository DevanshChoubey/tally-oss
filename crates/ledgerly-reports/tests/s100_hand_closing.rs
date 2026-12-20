//! Round s100: closing stock entered by hand on a Stock-in-Hand ledger, in the Profit & Loss A/c
//! and the Balance Sheet. All names and figures are fictional.
//!
//! Sources, read 2026-12-20: "Stock Items - FAQ" (<https://help.tallysolutions.com/stock-items-faq/>)
//! and "Stock Valuation - FAQ" (<https://help.tallysolutions.com/stock-valuation-faq/>): the
//! ledger's opening is the stock on the books' first day, closing stock is entered with a date and
//! an amount, and the reports show the amounts as entered. The pages do not say what a date with no
//! entry holds, so such a date is refused and the tests assert the refusal (provenance `pending`
//! for any other reading).
//!
//! Books begin 1 April 2026. Godown stock (Stock-in-Hand) opens at Dr 50,000, Capital opens at Cr
//! 50,000. Journal vouchers, each a balanced pair:
//! - 10 April: Cash Dr 100,000, Sales Cr 100,000;
//! - 12 April: Purchases Dr 30,000, Cash Cr 30,000;
//! - 10 May: Cash Dr 60,000, Sales Cr 60,000;
//! - 12 May: Purchases Dr 20,000, Cash Cr 20,000.
//!
//! Closing values entered on Godown stock: 40,000 for 30 April and 45,000 for 31 May.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, Date, GroupId, LedgerId, Month, Outcome, Paise, Period, SignedAmount, StateCode,
    VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, ClosingValue, Company, EntityKind, Features, Group, Ledger,
    Masters, Nature, NegativeStockPolicy, NumberingConfig, NumberingMethod, Posting, Renumbering,
    ReservedGroup, RestartPeriod, Scenario, VoucherStatus, VoucherType,
};
use ledgerly_reports::balance_sheet::balance_sheet;
use ledgerly_reports::columns::profit_loss_columns;
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::valuation_columns::{balance_sheet_by_method, profit_loss_by_method};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use ledgerly_stock::StockValuation;

const STOCK: u64 = 22;

fn day(month: Month, of: u8) -> Date {
    Date::from_calendar_date(2026, month, of).unwrap()
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn group(id: u64, name: &str, parent: Option<u64>, nature: Option<Nature>, gp: bool) -> Group {
    Group {
        ineligible_itc: None,
        id: GroupId(id),
        name: name.into(),
        aliases: vec![],
        parent: parent.map(GroupId),
        reserved: None,
        nature,
        affects_gross_profit: gp,
        tally: None,
    }
}

fn ledger(id: u64, name: &str, group: u64, opening: SignedAmount) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(id),
        name: name.into(),
        aliases: vec![],
        group: Some(GroupId(group)),
        opening,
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

fn journal_type() -> VoucherType {
    VoucherType {
        id: VoucherTypeId(1),
        name: "Journal".to_owned(),
        base: BaseVoucherKind::Journal,
        abbreviation: "Jrnl".to_owned(),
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
        renumber: Renumbering::Retain,
    }
}

fn value(date: Date, rupees: i64) -> ClosingValue {
    ClosingValue {
        date,
        amount: rs(rupees),
    }
}

fn entered() -> Vec<ClosingValue> {
    vec![
        value(day(Month::April, 30), 40_000),
        value(day(Month::May, 31), 45_000),
    ]
}

fn pair(n: u64, date: Date, dr_ledger: u64, cr_ledger: u64, rupees: i64) -> Vec<Posting> {
    let line = |ledger: u64, amount: SignedAmount| Posting {
        voucher: VoucherId(n),
        date,
        ledger: LedgerId(ledger),
        amount,
        status: VoucherStatus::Regular,
        type_id: VoucherTypeId(1),
    };
    vec![
        line(dr_ledger, SignedAmount::dr(rs(rupees))),
        line(cr_ledger, SignedAmount::cr(rs(rupees))),
    ]
}

/// Ledgers 20 Capital, 21 Cash, 22 Godown stock, 23 Sales, 24 Purchases.
fn books(values: Vec<ClosingValue>) -> Books {
    let mut masters = Masters::default();
    let mut stock_group = group(3, "Stock-in-Hand", Some(2), None, false);
    stock_group.reserved = Some(ReservedGroup::StockInHand);
    for g in [
        group(1, "Capital Account", None, Some(Nature::Liability), false),
        group(2, "Current Assets", None, Some(Nature::Asset), false),
        stock_group,
        group(4, "Cash-in-Hand", Some(2), None, false),
        group(5, "Sales Accounts", None, Some(Nature::Income), true),
        group(6, "Purchase Accounts", None, Some(Nature::Expense), true),
    ] {
        masters.groups.insert(g.id, g);
    }
    let mut godown = ledger(STOCK, "Godown stock", 3, SignedAmount::dr(rs(50_000)));
    godown.closing_values = values;
    for l in [
        ledger(20, "Capital", 1, SignedAmount::cr(rs(50_000))),
        ledger(21, "Cash", 4, SignedAmount::dr(Paise::ZERO)),
        godown,
        ledger(23, "Sales", 5, SignedAmount::dr(Paise::ZERO)),
        ledger(24, "Purchases", 6, SignedAmount::dr(Paise::ZERO)),
    ] {
        masters.ledgers.insert(l.id, l);
    }
    masters
        .voucher_types
        .insert(VoucherTypeId(1), journal_type());
    let mut postings = pair(1, day(Month::April, 10), 21, 23, 100_000);
    postings.extend(pair(2, day(Month::April, 12), 24, 21, 30_000));
    postings.extend(pair(3, day(Month::May, 10), 21, 23, 60_000));
    postings.extend(pair(4, day(Month::May, 12), 24, 21, 20_000));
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
            fy_start: day(Month::April, 1),
            books_begin: day(Month::April, 1),
            entity_kind: EntityKind::Proprietorship,
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Warn,
            keyboard_preset: None,
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: postings.into(),
        stock_moves: vec![].into(),
    }
}

fn params(kind: ReportKind, from: Date, to: Date) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(from, to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn no_items() -> Outcome<Vec<StockValuation>> {
    Outcome::Value(vec![])
}

fn pl(books: &Books, from: Date, to: Date) -> Outcome<Report> {
    let p = params(ReportKind::ProfitAndLoss, from, to);
    profit_loss(books, &p, &no_items(), &no_items()).unwrap()
}

fn sheet(books: &Books, on: Date) -> Outcome<Report> {
    // Detailed: the condensed sheet folds the closing stock into Current Assets.
    let p = ReportParams {
        detail: Detail::Detailed,
        ..params(ReportKind::BalanceSheet, day(Month::April, 1), on)
    };
    balance_sheet(books, &p, &no_items()).unwrap()
}

fn cells(report: &Report, label: &str) -> Vec<Cell> {
    report
        .rows
        .iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("no row {label:?}"))
        .cells
        .clone()
}

fn refusal(out: &Outcome<Report>) -> String {
    match out {
        Outcome::Unsupported(u) => format!("{} {}", u.what, u.reason),
        other @ Outcome::Value(_) => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_year_end_value_alone_closes_the_first_period() {
    // derived: one value, 40,000 for 30 April. April: Sales 100,000 + closing 40,000 - opening
    // 50,000 (the ledger's opening, books' first day) - purchases 30,000 = 60,000.
    let b = books(entered());
    let r = pl(&b, day(Month::April, 1), day(Month::April, 30))
        .value()
        .unwrap();
    assert_eq!(
        cells(&r, "Opening stock"),
        vec![Cell::Amount(SignedAmount::dr(rs(50_000)))]
    );
    assert_eq!(
        cells(&r, "Closing stock"),
        vec![Cell::Amount(SignedAmount::cr(rs(40_000)))]
    );
    assert_eq!(cells(&r, "Gross profit"), vec![Cell::Signed(rs(60_000))]);
}

#[test]
fn a_later_month_opens_on_the_value_entered_for_the_day_before() {
    // derived: May opens on 40,000 (entered for 30 April) and closes on 45,000: Sales 60,000 +
    // 45,000 - 40,000 - purchases 20,000 = 45,000.
    let b = books(entered());
    let r = pl(&b, day(Month::May, 1), day(Month::May, 31))
        .value()
        .unwrap();
    assert_eq!(
        cells(&r, "Opening stock"),
        vec![Cell::Amount(SignedAmount::dr(rs(40_000)))]
    );
    assert_eq!(cells(&r, "Gross profit"), vec![Cell::Signed(rs(45_000))]);
}

#[test]
fn monthly_columns_each_use_their_own_values() {
    // derived: April 60,000 and May 45,000 as above.
    let b = books(entered());
    let mut p = params(
        ReportKind::ProfitAndLoss,
        day(Month::April, 1),
        day(Month::May, 31),
    );
    p.columns = ColumnSpec::Monthly;
    let out = profit_loss_columns(&b, &p, |_| (no_items(), no_items())).unwrap();
    let r = out.value().unwrap();
    assert_eq!(
        cells(&r, "Gross profit"),
        vec![Cell::Signed(rs(60_000)), Cell::Signed(rs(45_000))]
    );
}

#[test]
fn a_month_with_no_value_is_refused_naming_the_ledger_and_the_date() {
    // derived: nothing is entered for 30 June, so June cannot be closed; the ledger and the date
    // to enter are named. July cannot open either.
    let b = books(entered());
    let june = refusal(&pl(&b, day(Month::June, 1), day(Month::June, 30)));
    assert!(
        june.contains("Godown stock") && june.contains("2026-06-30"),
        "{june}"
    );
    let july = refusal(&pl(&b, day(Month::July, 1), day(Month::July, 31)));
    assert!(
        july.contains("Godown stock") && july.contains("2026-06-30"),
        "{july}"
    );
    let part = refusal(&pl(&b, day(Month::April, 1), day(Month::May, 15)));
    assert!(part.contains("2026-05-15"), "{part}");
}

#[test]
fn a_changed_value_changes_the_profit_and_a_removed_value_goes_back() {
    // derived: 45,000 changed to 50,000 makes May 60,000 + 50,000 - 40,000 - 20,000 = 50,000.
    let mut b = books(entered());
    b.masters
        .ledgers
        .get_mut(&LedgerId(STOCK))
        .unwrap()
        .closing_values = vec![
        value(day(Month::April, 30), 40_000),
        value(day(Month::May, 31), 50_000),
    ];
    let r = pl(&b, day(Month::May, 1), day(Month::May, 31))
        .value()
        .unwrap();
    assert_eq!(cells(&r, "Gross profit"), vec![Cell::Signed(rs(50_000))]);
    // derived: with every value removed the ledger is as before this round: April closes on
    // nothing, 100,000 - 50,000 - 30,000 = 20,000, and May has no stated opening stock.
    b.masters
        .ledgers
        .get_mut(&LedgerId(STOCK))
        .unwrap()
        .closing_values = Vec::new();
    let april = pl(&b, day(Month::April, 1), day(Month::April, 30))
        .value()
        .unwrap();
    assert_eq!(
        cells(&april, "Gross profit"),
        vec![Cell::Signed(rs(20_000))]
    );
    let may = refusal(&pl(&b, day(Month::May, 1), day(Month::May, 31)));
    assert!(may.contains("opening stock after the books begin"), "{may}");
}

#[test]
fn the_balance_sheet_balances_and_agrees_with_the_profit_and_loss() {
    // derived: on 31 May cash is 100,000 - 30,000 + 60,000 - 20,000 = 110,000 and the stock is the
    // 45,000 entered; assets 155,000. Liabilities: capital 50,000 and the profit since the books
    // began, 60,000 + 45,000 = 105,000 (the profit and loss for both months: 160,000 + 45,000 -
    // 50,000 - 50,000). 50,000 + 105,000 = 155,000.
    let b = books(entered());
    let whole = pl(&b, day(Month::April, 1), day(Month::May, 31))
        .value()
        .unwrap();
    assert_eq!(
        cells(&whole, "Gross profit"),
        vec![Cell::Signed(rs(105_000))]
    );
    let r = sheet(&b, day(Month::May, 31)).value().unwrap();
    assert_eq!(
        cells(&r, "Closing stock"),
        vec![Cell::Empty, Cell::Amount(SignedAmount::dr(rs(45_000)))]
    );
    assert_eq!(
        cells(&r, "Profit and Loss A/c"),
        vec![Cell::Amount(SignedAmount::cr(rs(105_000))), Cell::Empty]
    );
    assert_eq!(
        r.totals,
        vec![
            Cell::Amount(SignedAmount::cr(rs(155_000))),
            Cell::Amount(SignedAmount::dr(rs(155_000)))
        ]
    );
}

#[test]
fn a_balance_sheet_date_with_no_value_is_refused() {
    // derived: nothing is entered for 15 May.
    let b = books(entered());
    let text = refusal(&sheet(&b, day(Month::May, 15)));
    assert!(
        text.contains("Godown stock") && text.contains("2026-05-15"),
        "{text}"
    );
}

#[test]
fn values_beside_valued_stock_items_are_refused() {
    // derived: a company that values its stock items counts them already; a hand value beside
    // them would count the stock twice, so both reports refuse and name the ledger.
    let mut b = books(entered());
    b.company.features.inventory = true;
    let april = refusal(&pl(&b, day(Month::April, 1), day(Month::April, 30)));
    assert!(april.contains("Godown stock"), "{april}");
    let may = refusal(&sheet(&b, day(Month::May, 31)));
    assert!(may.contains("Godown stock"), "{may}");
}

#[test]
fn a_company_that_values_its_items_and_enters_no_value_is_unchanged() {
    // derived: with no value entered the reports are what they were: April closes on the injected
    // valuation alone (nothing), so GP = 100,000 - 50,000 (the ledger opening) - 30,000 = 20,000.
    let mut b = books(Vec::new());
    b.company.features.inventory = true;
    let r = pl(&b, day(Month::April, 1), day(Month::April, 30))
        .value()
        .unwrap();
    assert_eq!(cells(&r, "Gross profit"), vec![Cell::Signed(rs(20_000))]);
}

// Round s101: the Stock Valuation Methods columns have no items to value in a company that keeps
// its closing stock by hand, so they are refused, whichever the report.
#[test]
fn valuation_method_columns_are_refused_when_the_stock_is_entered_by_hand() {
    // derived: the ledger holds entered closing values, so no item is valued by a method and each
    // column would repeat the figure entered; the refusal says the stock is entered by hand.
    let b = books(entered());
    let mut p = params(
        ReportKind::ProfitAndLoss,
        day(Month::April, 1),
        day(Month::April, 30),
    );
    p.columns = ColumnSpec::ValuationMethods;
    let out = profit_loss_by_method(&b, &p, |_, _| (no_items(), no_items())).unwrap();
    let text = refusal(&out);
    assert!(text.contains("entered by hand"), "{text}");
    let mut sheet_params = params(
        ReportKind::BalanceSheet,
        day(Month::April, 1),
        day(Month::April, 30),
    );
    sheet_params.columns = ColumnSpec::ValuationMethods;
    let out = balance_sheet_by_method(&b, &sheet_params, |_, _| no_items()).unwrap();
    let text = refusal(&out);
    assert!(text.contains("entered by hand"), "{text}");
}

#[test]
fn valuation_method_columns_are_refused_for_a_company_with_no_stock_items() {
    // derived: no value entered and no stock item, so there is nothing to value by a method.
    let b = books(Vec::new());
    let mut p = params(
        ReportKind::ProfitAndLoss,
        day(Month::April, 1),
        day(Month::April, 30),
    );
    p.columns = ColumnSpec::ValuationMethods;
    let out = profit_loss_by_method(&b, &p, |_, _| (no_items(), no_items())).unwrap();
    let text = refusal(&out);
    assert!(text.contains("no stock items"), "{text}");
}
