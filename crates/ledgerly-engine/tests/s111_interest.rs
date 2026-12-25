//! Round s111: interest on bills and balances, case by case.
//!
//! Provenance: every expected figure is `derived` by hand from the rules on the product's help
//! pages cited in `ledgerly-engine/src/interest.rs` (read 2026-12-25); the arithmetic stands next
//! to it. Interest = balance x rate / 100 x days / days of the style. The books begin on
//! 1 April 2021.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests may unwrap, index and panic (engineering rule B2)"
)]

mod s26_fixture;

use ledgerly_core::{Date, LedgerId, Outcome, Paise, Period, SignedAmount};
use ledgerly_engine::EngineError;
use ledgerly_engine::interest::{InterestLine, LedgerInterest, ledger_interest};
use ledgerly_model::{
    BillRefKind, Books, InterestBalances, InterestBasis, InterestRate, InterestRounding,
    InterestRoundingMethod, InterestStyle, InterestTerms, RateStart, Voucher,
};
use ledgerly_store::Event;
use ledgerly_store::follow::{Followed, follow};
use s26_fixture::{
    BANK, DEBTOR, SALES, T_PAYMENT, T_RECEIPT, T_SALES, bill, books, books_with_usd, fx, line,
    on_bill, on_line, rate, voucher,
};
use time::macros::date;

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn dr(rupees: i64) -> SignedAmount {
    SignedAmount::dr(rs(rupees))
}

fn cr(rupees: i64) -> SignedAmount {
    SignedAmount::cr(rs(rupees))
}

/// `books` with `vouchers` saved, their postings the store's own.
fn posted(mut books: Books, vouchers: Vec<Voucher>) -> Books {
    let events: Vec<Event> = vouchers.into_iter().map(Event::VoucherPosted).collect();
    assert_eq!(follow(&mut books, &events).unwrap(), Followed::Current);
    books
}

/// A sale of `rupees` to the debtor on bill `S<id>`, due on `due`.
fn sale(id: u64, on: Date, rupees: i64, due: Option<Date>) -> Voucher {
    let mut new = bill(BillRefKind::New, &format!("S{id}"), dr(rupees));
    new.due_date = due;
    voucher(
        id,
        T_SALES,
        on,
        vec![
            line(DEBTOR, dr(rupees), vec![new]),
            line(SALES, cr(rupees), Vec::new()),
        ],
    )
}

/// A receipt of `rupees` from the debtor against `name`, or on account.
fn receipt(id: u64, on: Date, rupees: i64, name: Option<&str>) -> Voucher {
    let kind = match name {
        Some(_) => BillRefKind::Against,
        None => BillRefKind::OnAccount,
    };
    let set = bill(kind, name.unwrap_or_default(), cr(rupees));
    voucher(
        id,
        T_RECEIPT,
        on,
        vec![
            line(BANK, dr(rupees), Vec::new()),
            line(DEBTOR, cr(rupees), vec![set]),
        ],
    )
}

fn at(start: RateStart, percent: &str, style: InterestStyle) -> InterestRate {
    InterestRate {
        start,
        percent: rate(percent),
        style,
    }
}

/// One rate from the start, on every balance, with neither day included and no rounding.
fn terms(basis: InterestBasis, percent: &str, style: InterestStyle) -> InterestTerms {
    InterestTerms {
        basis,
        count_day_added: false,
        count_day_deducted: false,
        balances: InterestBalances::All,
        rates: vec![at(RateStart::Always, percent, style)],
        rounding: None,
        free_bills: Vec::new(),
    }
}

fn rounded(mut terms: InterestTerms, method: InterestRoundingMethod, paise: i64) -> InterestTerms {
    terms.rounding = Some(InterestRounding {
        method,
        limit: Paise::new(paise),
    });
    terms
}

/// To the nearest paisa.
fn to_paisa(terms: InterestTerms) -> InterestTerms {
    rounded(terms, InterestRoundingMethod::Normal, 1)
}

fn run(
    books: &Books,
    ledger: LedgerId,
    terms: &InterestTerms,
    from: Date,
    to: Date,
) -> LedgerInterest {
    ledger_interest(books, ledger, terms, Period::new(from, to).unwrap()).unwrap()
}

/// The lines of part `at`.
fn lines(interest: &LedgerInterest, at: usize) -> &[InterestLine] {
    match &interest.parts[at].lines {
        Outcome::Value(lines) => lines,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

/// `(first day, last day, days, balance, interest)` of a line that has a figure.
fn facts(line: &InterestLine) -> (Date, Date, i64, SignedAmount, SignedAmount) {
    match &line.interest {
        Outcome::Value(i) => (line.first, line.last, line.days, line.balance, *i),
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

fn reason<T: std::fmt::Debug>(out: &Outcome<T>) -> &str {
    match out {
        Outcome::Unsupported(u) => &u.reason,
        Outcome::Value(v) => panic!("a figure: {v:?}"),
    }
}

const APR_1: Date = date!(2021 - 04 - 01);
const MAY_1: Date = date!(2021 - 05 - 01);

#[test]
fn a_part_payment_leaves_interest_on_the_rest_of_the_bill() {
    let b = posted(
        books(),
        vec![
            sale(1, MAY_1, 50_000, None),
            receipt(2, date!(2021 - 05 - 31), 20_000, Some("S1")),
        ],
    );
    let t = to_paisa(terms(InterestBasis::Bills, "18", InterestStyle::Year365));
    let found = run(&b, DEBTOR, &t, APR_1, date!(2021 - 06 - 30));
    assert_eq!(found.parts.len(), 1);
    assert_eq!(found.parts[0].bill.as_deref(), Some("S1"));
    let l = lines(&found, 0);
    assert_eq!(l.len(), 2);
    // 2 to 31 May: 30 days. 50,000 x 18% = 9,000 a year; 9,000 x 30 / 365 = 739.7260 -> 739.73.
    assert_eq!(
        facts(&l[0]),
        (
            date!(2021 - 05 - 02),
            date!(2021 - 05 - 31),
            30,
            dr(50_000),
            SignedAmount::dr(Paise::new(73_973))
        )
    );
    // 1 to 30 June: 30 days. 30,000 x 18% = 5,400; 5,400 x 30 / 365 = 443.8356 -> 443.84.
    assert_eq!(
        facts(&l[1]),
        (
            date!(2021 - 06 - 01),
            date!(2021 - 06 - 30),
            30,
            dr(30_000),
            SignedAmount::dr(Paise::new(44_384))
        )
    );
    // 739.73 + 443.84 = 1,183.57.
    assert_eq!(found.receivable, Outcome::Value(Paise::new(118_357)));
    assert_eq!(found.payable, Outcome::Value(Paise::ZERO));
    assert_eq!(found.closing, dr(30_000));
}

#[test]
fn a_bill_paid_in_full_bears_interest_until_it_was_paid() {
    // 36,500 at 10% is 3,650 a year, 10.00 a day; 2 to 11 May is 10 days: 100.00.
    let b = posted(
        books(),
        vec![
            sale(1, MAY_1, 36_500, None),
            receipt(2, date!(2021 - 05 - 11), 36_500, Some("S1")),
        ],
    );
    let t = terms(InterestBasis::Bills, "10", InterestStyle::Year365);
    let found = run(&b, DEBTOR, &t, APR_1, date!(2021 - 12 - 31));
    assert_eq!(lines(&found, 0)[0].days, 10);
    assert_eq!(found.receivable, Outcome::Value(rs(100)));
    // Only the days in the period count: 5 to 11 May is 7 days, 70.00.
    let found = run(&b, DEBTOR, &t, date!(2021 - 05 - 05), date!(2021 - 12 - 31));
    assert_eq!(found.receivable, Outcome::Value(rs(70)));
}

#[test]
fn the_days_included_are_the_ones_of_the_help_pages_example() {
    // "if an invoice of Rs. 50,000 and a receipt of Rs. 20,000 are recorded on the same day, you
    // can include the invoice amount and exclude the receipt for that day's interest calculation."
    let b = posted(
        books(),
        vec![
            sale(1, MAY_1, 50_000, None),
            receipt(2, MAY_1, 20_000, Some("S1")),
        ],
    );
    let on_the_day = |added, deducted| {
        let mut t = to_paisa(terms(InterestBasis::Bills, "18", InterestStyle::Year365));
        t.count_day_added = added;
        t.count_day_deducted = deducted;
        run(&b, DEBTOR, &t, MAY_1, MAY_1).receivable
    };
    // The invoice alone: 9,000 / 365 = 24.6575 -> 24.66.
    assert_eq!(on_the_day(true, false), Outcome::Value(Paise::new(2_466)));
    // Both: 30,000 x 18% = 5,400; 5,400 / 365 = 14.7945 -> 14.79.
    assert_eq!(on_the_day(true, true), Outcome::Value(Paise::new(1_479)));
    // Neither: nothing for that day.
    assert_eq!(on_the_day(false, false), Outcome::Value(Paise::ZERO));
}

#[test]
fn a_bill_settled_on_its_own_day_is_never_owed_the_other_way() {
    let b = posted(
        books(),
        vec![
            sale(1, MAY_1, 36_500, None),
            receipt(2, MAY_1, 36_500, Some("S1")),
        ],
    );
    let mut t = terms(InterestBasis::Bills, "10", InterestStyle::Year365);
    t.count_day_deducted = true;
    let found = run(&b, DEBTOR, &t, APR_1, date!(2021 - 05 - 31));
    assert_eq!(found.parts.len(), 0);
    assert_eq!(found.payable, Outcome::Value(Paise::ZERO));
}

#[test]
fn a_calendar_year_counts_each_day_over_its_own_year() {
    // 1,33,590 at 10% is 13,359 a year (1,33,590 = 365 x 366). 22 to 31 December 2023 is 10 days
    // of a year of 365: 13,359 x 10 / 365 = 366.00. 1 to 10 January 2024 is 10 days of a year of
    // 366: 13,359 x 10 / 366 = 365.00. Together 731.00.
    let b = posted(books(), vec![sale(1, date!(2023 - 12 - 21), 133_590, None)]);
    let (from, to) = (date!(2023 - 04 - 01), date!(2024 - 01 - 10));
    let t = terms(InterestBasis::Bills, "10", InterestStyle::CalendarYear);
    let found = run(&b, DEBTOR, &t, from, to);
    assert_eq!(lines(&found, 0)[0].days, 20);
    assert_eq!(found.receivable, Outcome::Value(rs(731)));
    // Over 365 days whatever the year: 13,359 x 20 / 365 = 732.00.
    let t = terms(InterestBasis::Bills, "10", InterestStyle::Year365);
    assert_eq!(
        run(&b, DEBTOR, &t, from, to).receivable,
        Outcome::Value(rs(732))
    );
}

#[test]
fn a_rate_a_month_is_over_30_days_or_the_days_of_the_month() {
    // 10,000 at 2% a month is 200 a month.
    let b = posted(books(), vec![sale(1, date!(2021 - 04 - 15), 10_000, None)]);
    // 16 April to 30 May: 15 + 30 = 45 days; 200 x 45 / 30 = 300.00.
    let t = terms(InterestBasis::Bills, "2", InterestStyle::ThirtyDayMonth);
    assert_eq!(
        run(&b, DEBTOR, &t, APR_1, date!(2021 - 05 - 30)).receivable,
        Outcome::Value(rs(300))
    );
    // 16 to 30 April is 15 of 30 days, 100.00; the whole of May is 31 of 31 days, 200.00.
    let t = terms(InterestBasis::Bills, "2", InterestStyle::CalendarMonth);
    assert_eq!(
        run(&b, DEBTOR, &t, APR_1, date!(2021 - 05 - 31)).receivable,
        Outcome::Value(rs(300))
    );
}

#[test]
fn a_february_day_in_a_calendar_month_is_refused() {
    let b = posted(books(), vec![sale(1, date!(2022 - 01 - 15), 10_000, None)]);
    let t = to_paisa(terms(
        InterestBasis::Bills,
        "2",
        InterestStyle::CalendarMonth,
    ));
    let found = run(&b, DEBTOR, &t, APR_1, date!(2022 - 02 - 10));
    assert!(reason(&found.receivable).contains("February"));
    // Up to 31 January, 16 of 31 days: 200 x 16 / 31 = 103.2258 -> 103.23.
    let found = run(&b, DEBTOR, &t, APR_1, date!(2022 - 01 - 31));
    assert_eq!(found.receivable, Outcome::Value(Paise::new(10_323)));
}

#[test]
fn days_past_the_due_date_start_each_rate() {
    // "interest will be calculated at 5% starting from 10th day after due date and at 10% starting
    // from 60th day after due date."
    let mut t = terms(InterestBasis::Bills, "5", InterestStyle::Year365);
    t.rates = vec![
        at(RateStart::PastDue(60), "10", InterestStyle::Year365),
        at(RateStart::PastDue(10), "5", InterestStyle::Year365),
    ];
    let t = t.checked().unwrap();
    let b = posted(
        books(),
        vec![sale(1, MAY_1, 73_000, Some(date!(2021 - 05 - 10)))],
    );
    let found = run(&b, DEBTOR, &t, APR_1, date!(2021 - 07 - 31));
    let l = lines(&found, 0);
    // Day 10 is 20 May and day 60 is 9 July (21 days left in May, 30 in June: day 51 is 30 June).
    // 20 May to 8 July: 12 + 30 + 8 = 50 days; 73,000 x 5% / 365 = 10.00 a day: 500.00.
    assert_eq!(
        facts(&l[0]),
        (
            date!(2021 - 05 - 20),
            date!(2021 - 07 - 08),
            50,
            dr(73_000),
            dr(500)
        )
    );
    // 9 to 31 July: 23 days at 20.00 a day: 460.00.
    assert_eq!(
        facts(&l[1]),
        (
            date!(2021 - 07 - 09),
            date!(2021 - 07 - 31),
            23,
            dr(73_000),
            dr(460)
        )
    );
    assert_eq!(found.receivable, Outcome::Value(rs(960)));

    // A bill without a due date is refused, and named.
    let b = posted(books(), vec![sale(1, MAY_1, 73_000, None)]);
    let found = run(&b, DEBTOR, &t, APR_1, date!(2021 - 07 - 31));
    assert_eq!(found.parts[0].bill.as_deref(), Some("S1"));
    assert!(reason(&found.parts[0].lines).contains("no due date"));
    assert!(reason(&found.receivable).contains("no due date"));
}

#[test]
fn interest_that_is_not_whole_paise_needs_a_rounding() {
    let b = posted(books(), vec![sale(1, MAY_1, 50_000, None)]);
    let t = terms(InterestBasis::Bills, "18", InterestStyle::Year365);
    // One day: 9,000 / 365 = 24.6575.
    let of = |t: &InterestTerms| {
        run(&b, DEBTOR, t, date!(2021 - 05 - 02), date!(2021 - 05 - 02)).receivable
    };
    assert!(reason(&of(&t)).contains("whole number of paise"));
    let round = |method, paise| of(&rounded(t.clone(), method, paise));
    assert_eq!(
        round(InterestRoundingMethod::Normal, 100),
        Outcome::Value(rs(25))
    );
    assert_eq!(
        round(InterestRoundingMethod::Downward, 100),
        Outcome::Value(rs(24))
    );
    assert_eq!(
        round(InterestRoundingMethod::Upward, 1_000),
        Outcome::Value(rs(30))
    );
    assert_eq!(
        round(InterestRoundingMethod::Downward, 1),
        Outcome::Value(Paise::new(2_465))
    );
}

#[test]
fn a_half_is_rounded_up_and_a_whole_step_is_left_alone() {
    // 36,500 at 10% is 10.00 a day.
    let b = posted(books(), vec![sale(1, MAY_1, 36_500, None)]);
    let t = terms(InterestBasis::Bills, "10", InterestStyle::Year365);
    let one_day = |method, rupees: i64| {
        let t = rounded(t.clone(), method, rupees * 100);
        run(&b, DEBTOR, &t, date!(2021 - 05 - 02), date!(2021 - 05 - 02)).receivable
    };
    // 10 is half of 20.
    assert_eq!(
        one_day(InterestRoundingMethod::Normal, 20),
        Outcome::Value(rs(20))
    );
    assert_eq!(
        one_day(InterestRoundingMethod::Upward, 10),
        Outcome::Value(rs(10))
    );
}

/// The bank: 36,500 paid out on 1 May, 73,000 paid in on 11 May.
fn bank() -> Books {
    let out = voucher(
        1,
        T_PAYMENT,
        MAY_1,
        vec![
            line(SALES, dr(36_500), Vec::new()),
            line(BANK, cr(36_500), Vec::new()),
        ],
    );
    posted(
        books(),
        vec![out, receipt(2, date!(2021 - 05 - 11), 73_000, None)],
    )
}

#[test]
fn an_overdraft_bears_interest_on_its_credit_balance_only() {
    let b = bank();
    let mut t = terms(InterestBasis::Balance, "10", InterestStyle::Year365);
    let to = date!(2021 - 05 - 31);
    // Cr 36,500 from 2 to 11 May: 10 days at 10.00: 100.00 payable. Then Dr 36,500 from 12 to
    // 31 May: 20 days at 10.00: 200.00 receivable.
    let all = run(&b, BANK, &t, APR_1, to);
    let l = lines(&all, 0);
    assert_eq!(
        facts(&l[0]),
        (
            date!(2021 - 05 - 02),
            date!(2021 - 05 - 11),
            10,
            cr(36_500),
            cr(100)
        )
    );
    assert_eq!(all.payable, Outcome::Value(rs(100)));
    assert_eq!(all.receivable, Outcome::Value(rs(200)));

    t.balances = InterestBalances::Credit;
    let credit = run(&b, BANK, &t, APR_1, to);
    assert_eq!(lines(&credit, 0).len(), 1);
    assert_eq!(credit.payable, Outcome::Value(rs(100)));
    assert_eq!(credit.receivable, Outcome::Value(Paise::ZERO));
}

#[test]
fn a_new_rate_takes_over_on_its_date() {
    let mut t = terms(InterestBasis::Balance, "10", InterestStyle::Year365);
    t.balances = InterestBalances::Credit;
    t.rates.push(at(
        RateStart::On(date!(2021 - 05 - 07)),
        "20",
        InterestStyle::Year365,
    ));
    // 2 to 6 May: 5 days at 10.00 = 50.00; 7 to 11 May: 5 days at 20.00 = 100.00.
    let found = run(&bank(), BANK, &t, APR_1, date!(2021 - 05 - 31));
    let l = lines(&found, 0);
    assert_eq!((l[0].days, l[1].days), (5, 5));
    assert_eq!(found.payable, Outcome::Value(rs(150)));
}

#[test]
fn an_opening_balance_bears_interest_from_the_day_the_books_begin() {
    let mut b = books();
    b.masters.ledgers.get_mut(&BANK).unwrap().opening = cr(36_500);
    let t = terms(InterestBasis::Balance, "10", InterestStyle::Year365);
    // 1 to 30 April: 30 days at 10.00, though the period asked for starts a month earlier.
    let found = run(&b, BANK, &t, date!(2021 - 03 - 01), date!(2021 - 04 - 30));
    assert_eq!(lines(&found, 0)[0].first, APR_1);
    assert_eq!(found.payable, Outcome::Value(rs(300)));
}

#[test]
fn an_amount_on_account_is_refused_only_where_it_could_bear_interest() {
    let b = posted(
        books(),
        vec![
            sale(1, MAY_1, 36_500, None),
            receipt(2, date!(2021 - 05 - 11), 36_500, None),
        ],
    );
    let mut t = terms(InterestBasis::Bills, "10", InterestStyle::Year365);
    let to = date!(2021 - 05 - 31);
    let all = run(&b, DEBTOR, &t, APR_1, to);
    assert_eq!(all.parts[1].bill, None);
    assert!(reason(&all.receivable).contains("on account"));
    // On debit balances only, the bill bears 30 days (2 to 31 May) at 10.00 and the credit none.
    t.balances = InterestBalances::Debit;
    let debit = run(&b, DEBTOR, &t, APR_1, to);
    assert_eq!(debit.parts.len(), 1);
    assert_eq!(debit.receivable, Outcome::Value(rs(300)));
}

#[test]
fn a_bill_marked_as_bearing_no_interest_is_left_out() {
    let b = posted(books(), vec![sale(1, MAY_1, 36_500, None)]);
    let mut t = terms(InterestBasis::Bills, "10", InterestStyle::Year365);
    t.free_bills = vec!["S1".to_owned()];
    let found = run(&b, DEBTOR, &t, APR_1, date!(2021 - 05 - 31));
    assert_eq!(found.parts.len(), 0);
}

#[test]
fn a_bill_in_a_foreign_currency_is_refused_and_named() {
    let mut v = sale(1, MAY_1, 7_300, None);
    v.rare.forex = vec![on_line(0, fx("100", "73")), on_bill(0, 0, fx("100", "73"))].into();
    let b = posted(books_with_usd(Vec::new()), vec![v]);
    let t = to_paisa(terms(InterestBasis::Bills, "10", InterestStyle::Year365));
    let found = run(&b, DEBTOR, &t, APR_1, date!(2021 - 05 - 31));
    assert!(reason(&found.parts[0].lines).contains("foreign currency"));
}

fn refusal(books: &Books, ledger: LedgerId, terms: &InterestTerms) -> String {
    let period = Period::new(APR_1, MAY_1).unwrap();
    match ledger_interest(books, ledger, terms, period) {
        Err(EngineError::Invalid { reason, .. }) => reason,
        other => panic!("{other:?}"),
    }
}

#[test]
fn terms_a_ledger_cannot_have_are_refused() {
    let b = books();
    let on_balance = terms(InterestBasis::Balance, "10", InterestStyle::Year365);
    let on_bills = terms(InterestBasis::Bills, "10", InterestStyle::Year365);
    assert!(refusal(&b, SALES, &on_balance).contains("assets or liabilities"));
    assert!(refusal(&b, BANK, &on_bills).contains("bill by bill"));
    // Which side adds to a bank balance is not known, so the two days cannot differ there; for a
    // customer it is the debit.
    let mut one_day = on_balance;
    one_day.count_day_added = true;
    assert!(refusal(&b, BANK, &one_day).contains("adds to the balance"));
    let period = Period::new(APR_1, MAY_1).unwrap();
    assert!(ledger_interest(&b, DEBTOR, &one_day, period).is_ok());
}

#[test]
fn terms_that_do_not_hold_together_are_refused() {
    let base = terms(InterestBasis::Bills, "10", InterestStyle::Year365);
    let with = |rates: Vec<InterestRate>| {
        InterestTerms {
            rates,
            ..base.clone()
        }
        .checked()
    };
    let y = InterestStyle::Year365;
    assert!(with(Vec::new()).is_err());
    assert!(with(vec![at(RateStart::Always, "-1", y)]).is_err());
    assert!(with(vec![at(RateStart::PastDue(0), "1", y)]).is_err());
    assert!(
        with(vec![
            at(RateStart::Always, "1", y),
            at(RateStart::Always, "2", y)
        ])
        .is_err()
    );
    assert!(
        with(vec![
            at(RateStart::Always, "1", y),
            at(RateStart::PastDue(5), "2", y)
        ])
        .is_err()
    );
    assert!(with(vec![at(RateStart::PastDue(1), "1", y)]).is_ok());
    let on_balance = InterestTerms {
        basis: InterestBasis::Balance,
        rates: vec![at(RateStart::PastDue(1), "1", y)],
        ..base.clone()
    };
    assert!(on_balance.checked().is_err());
    assert!(
        rounded(base, InterestRoundingMethod::Normal, 0)
            .checked()
            .is_err()
    );
}
