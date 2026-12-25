//! Round s111: a ledger's interest settings over a company file, and the report read from them.
//!
//! Provenance: `derived`. The settings are the ones stated here. The bill is 1,000.00 owed to the
//! supplier; at 36.5% for a 365-day year that is 1.00 a day.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

mod s23_fixture;

use ledgerly_api::{AnalysisKind, Api, Command, ReportKind, default_report_params};
use ledgerly_core::{Date, Decimal, Outcome, Paise, Period, Rate, SignedAmount};
use ledgerly_model::{
    BaseVoucherKind, InterestBalances, InterestBasis, InterestRate, InterestStyle, InterestTerms,
    LedgerLine, LineRare, RateStart, VoucherMode,
};
use ledgerly_reports::Cell;
use s23_fixture::{PURCHASE, SALES, SUPPLIER, company_file, invoice, ok};
use time::Duration;

fn terms() -> InterestTerms {
    InterestTerms {
        basis: InterestBasis::Balance,
        count_day_added: false,
        count_day_deducted: false,
        balances: InterestBalances::All,
        rates: vec![InterestRate {
            start: RateStart::Always,
            percent: Rate(Decimal::new(365, 1)),
            style: InterestStyle::Year365,
        }],
        rounding: None,
        free_bills: Vec::new(),
    }
}

/// Books 1,000.00 owed to the supplier, and gives the day.
fn owe(api: &mut Api) -> Date {
    let line = |ledger, amount| LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: LineRare::new(),
    };
    let mut v = invoice(
        BaseVoucherKind::Journal,
        VoucherMode::AsVoucher,
        SUPPLIER,
        None,
        vec![
            line(PURCHASE, SignedAmount::dr(Paise::new(100_000))),
            line(SUPPLIER, SignedAmount::cr(Paise::new(100_000))),
        ],
    );
    v.number = Some("JV/1".into());
    let on = v.date;
    ok(api.execute(Command::PostVoucher(v)));
    on
}

#[test]
fn settings_are_kept_cleared_and_refused_where_a_ledger_cannot_have_them() {
    let (_dir, mut api) = company_file();
    assert!(api.interest_terms().unwrap().is_empty());
    ok(api.set_interest_terms(SUPPLIER, Some(&terms())));
    assert_eq!(api.interest_terms().unwrap().get(&SUPPLIER), Some(&terms()));

    // Sales is not carried from year to year; a rate below zero is no rate. Neither is kept.
    let mut below = terms();
    below.rates[0].percent = Rate(Decimal::new(-1, 0));
    for (ledger, terms) in [(SALES, terms()), (SUPPLIER, below)] {
        assert!(matches!(
            api.set_interest_terms(ledger, Some(&terms)),
            Ok(Outcome::Unsupported(_))
        ));
    }
    assert_eq!(api.interest_terms().unwrap().len(), 1);

    let listed = ok(api.interest_ledgers());
    let with: Vec<_> = listed.iter().filter(|l| l.terms.is_some()).collect();
    assert_eq!(with.len(), 1);
    assert!(listed.iter().all(|l| l.ledger != SALES));

    ok(api.set_interest_terms(SUPPLIER, None));
    assert!(api.interest_terms().unwrap().is_empty());
}

#[test]
fn the_report_reads_the_settings_of_the_company() {
    let (_dir, mut api) = company_file();
    let on = owe(&mut api);
    ok(api.set_interest_terms(SUPPLIER, Some(&terms())));
    let books = ok(api.books());
    let mut p =
        default_report_params(ReportKind::Analysis(AnalysisKind::Interest), &books).unwrap();
    p.period = Period::new(on, on + Duration::days(10)).unwrap();
    p.as_of = p.period.to();
    let report = ok(api.report(&p));
    // The ten days after the journal's own: 10 x 1.00 = 10.00, owed to the supplier.
    assert_eq!(report.rows.len(), 1);
    assert_eq!(
        report.rows[0].cells,
        [
            Cell::Amount(SignedAmount::cr(Paise::new(100_000))),
            Cell::Empty,
            Cell::Amount(SignedAmount::cr(Paise::new(1_000))),
        ]
    );
}
