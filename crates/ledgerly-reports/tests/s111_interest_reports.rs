//! Round s111: the Interest Receivable and Payable and the Ledger Interest reports.
//!
//! Provenance: `derived` by hand; the rules and their sources are in
//! `ledgerly-engine/src/interest.rs`. The books are those of `s26_fixture`, over 1 April to
//! 30 September 2026. At 36.5% for a 365-day year a day's interest is 1/1000 of the balance.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

mod s26_fixture;

use ledgerly_core::{Date, LedgerId, Outcome, Rate, SignedAmount};
use ledgerly_model::{InterestBalances, InterestBasis, InterestRate, InterestStyle, InterestTerms};
use ledgerly_model::{RateStart, ReservedGroup};
use ledgerly_reports::analysis::{AnalysisDrill, AnalysisKind};
use ledgerly_reports::drill::drill_down;
use ledgerly_reports::interest::{Terms, interest_receivable_payable, ledger_interest_report};
use ledgerly_reports::{Cell, Detail, DrillKey, Report, ReportKind};
use rust_decimal::Decimal;
use s26_fixture::{CUSTOMER, OVERDRAFT, SUPPLIER, books, params, rs};
use time::macros::date;

/// `percent` in thousandths, for a 365-day year on the whole balance, without rounding.
fn terms(thousandths: i64) -> InterestTerms {
    InterestTerms {
        basis: InterestBasis::Balance,
        count_day_added: false,
        count_day_deducted: false,
        balances: InterestBalances::All,
        rates: vec![InterestRate {
            start: RateStart::Always,
            percent: Rate(Decimal::new(thousandths, 3)),
            style: InterestStyle::Year365,
        }],
        rounding: None,
        free_bills: Vec::new(),
    }
}

fn value(out: Outcome<Report>) -> Report {
    match out {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn dr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(rupees)))
}

fn cr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(rs(rupees)))
}

fn summary(terms: &Terms) -> Report {
    let p = params(
        ReportKind::Analysis(AnalysisKind::Interest),
        Detail::Condensed,
    );
    value(interest_receivable_payable(&books(), &p, terms).unwrap())
}

#[test]
fn interest_receivable_and_payable_stand_apart_and_are_not_set_off() {
    let settings = Terms::from([(CUSTOMER, terms(36_500)), (OVERDRAFT, terms(36_500))]);
    let r = summary(&settings);
    let names: Vec<&str> = r.rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(names, ["Customer One", "Overdraft A/c"]);
    // Customer: 3,00,000 from 6 May to 1 June is 26 + 1 = 27 days at 300.00: 8,100.00. Then
    // 1,00,000 from 2 June to 30 September is 29 + 31 + 31 + 30 = 121 days at 100.00: 12,100.00.
    // Together 20,200.00.
    assert_eq!(r.rows[0].cells, [dr(100_000), dr(20_200), Cell::Empty]);
    // Overdraft: 20,000 from 21 August to 30 September is 11 + 30 = 41 days at 20.00: 820.00.
    assert_eq!(r.rows[1].cells, [cr(20_000), Cell::Empty, cr(820)]);
    assert_eq!(r.totals, [Cell::Empty, dr(20_200), cr(820)]);
}

#[test]
fn a_ledger_opens_its_workings() {
    let settings = Terms::from([(CUSTOMER, terms(36_500))]);
    let r = summary(&settings);
    assert_eq!(
        r.rows[0].key,
        Some(DrillKey::Analysis(AnalysisDrill::LedgerInterest(CUSTOMER)))
    );
    let p = drill_down(&r, 0).unwrap();
    assert_eq!(
        p.kind,
        ReportKind::Analysis(AnalysisKind::LedgerInterest(CUSTOMER))
    );
    let r = value(ledger_interest_report(&books(), &p, &settings).unwrap());
    let line = |balance: i64, first: Date, last: Date, days: &str, interest: i64| {
        vec![
            dr(balance),
            Cell::Date(first),
            Cell::Date(last),
            Cell::Text(days.to_owned()),
            Cell::Text("36.5".to_owned()),
            Cell::Text("365-day year".to_owned()),
            dr(interest),
            Cell::Empty,
        ]
    };
    assert_eq!(r.rows.len(), 3);
    assert_eq!(r.rows[0].label, "Customer One");
    assert_eq!(r.rows[0].cells[0], dr(100_000));
    assert_eq!(
        r.rows[1].cells,
        line(
            300_000,
            date!(2026 - 05 - 06),
            date!(2026 - 06 - 01),
            "27",
            8_100
        )
    );
    assert_eq!(
        r.rows[2].cells,
        line(
            100_000,
            date!(2026 - 06 - 02),
            date!(2026 - 09 - 30),
            "121",
            12_100
        )
    );
    assert_eq!(r.totals[6], dr(20_200));
    assert_eq!(r.totals[7], Cell::Empty);
}

#[test]
fn a_figure_that_is_refused_refuses_the_total_and_leaves_the_other_ledgers() {
    // Supplier: 1,20,000 at 10% is 12,000 a year; from 11 April to 20 August (20 + 31 + 30 + 31 +
    // 20 = 132 days) it is 12,000 x 132 / 365 = 4,339.7260, not whole paise.
    let settings = Terms::from([(SUPPLIER, terms(10_000)), (OVERDRAFT, terms(36_500))]);
    let r = summary(&settings);
    assert_eq!(r.rows[0].cells[2], cr(820));
    assert!(matches!(r.rows[1].cells[2], Cell::Unsupported(_)));
    assert!(matches!(r.totals[2], Cell::Unsupported(_)));
}

#[test]
fn a_ledger_whose_settings_no_longer_fit_says_so_in_its_row() {
    // The overdraft is moved under Indirect Expenses after its settings were made.
    let mut b = books();
    let expenses = b
        .masters
        .groups
        .values()
        .find(|g| g.reserved == Some(ReservedGroup::IndirectExpenses))
        .unwrap()
        .id;
    b.masters.ledgers.get_mut(&OVERDRAFT).unwrap().group = Some(expenses);
    let settings = Terms::from([(CUSTOMER, terms(36_500)), (OVERDRAFT, terms(36_500))]);
    let p = params(
        ReportKind::Analysis(AnalysisKind::Interest),
        Detail::Condensed,
    );
    let r = value(interest_receivable_payable(&b, &p, &settings).unwrap());
    assert_eq!(r.rows[0].cells[1], dr(20_200));
    assert!(matches!(&r.rows[1].cells[1], Cell::Unsupported(u)
        if u.reason.contains("assets or liabilities")));
}

#[test]
fn a_ledger_without_settings_has_no_workings() {
    let p = params(
        ReportKind::Analysis(AnalysisKind::LedgerInterest(CUSTOMER)),
        Detail::Condensed,
    );
    let none = Terms::new();
    assert!(matches!(
        ledger_interest_report(&books(), &p, &none).unwrap(),
        Outcome::Unsupported(_)
    ));
    let unknown = params(
        ReportKind::Analysis(AnalysisKind::LedgerInterest(LedgerId(999))),
        Detail::Condensed,
    );
    assert!(ledger_interest_report(&books(), &unknown, &none).is_err());
}
