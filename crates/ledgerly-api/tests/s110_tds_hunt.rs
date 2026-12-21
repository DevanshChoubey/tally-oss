//! Round s110, the TDS and TCS bug hunt: a bill whose tax a later bill deducted cannot leave the
//! books alone, one challan is for one year, an earlier certificate is not passed over by a
//! catch-up, a post-dated payment is listed, and the return names the sums with no tax.
//!
//! Provenance: `derived`. s.194C (a firm, 2%; one bill above Rs 30,000 or the year's above
//! Rs 1,00,000) and s.194J (10%; the year's above Rs 50,000 from 1-4-2025, on the whole sum), as in
//! `s25_tds_voucher`. The particulars of sums with no tax: Income-tax Rules 1962 r.31A(4), read
//! 2026-12-20. Each test writes its working.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::BTreeMap;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{NatureCertificate, TdsLedgerRole};
use ledgerly_api::tds::reports::ReturnData;
use ledgerly_api::tds::rules::{
    DeducteeType, LowerCertificate, NonResidentAnswers, PayeeAge, TdsNature,
};
use ledgerly_api::tds::untaxed::UntaxedReason;
use ledgerly_api::tds::voucher::TDS_WORKING_KEY;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, Decimal, Outcome, Rate, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Voucher, VoucherStatus};
use s25_tds_fixture::*;
use time::macros::date;

fn bill(api: &mut Api, id: u64, on: Date, expense: ledgerly_core::LedgerId, rupees: i64) {
    let v = applied(api, journal(id, on, expense, BUILDER, rupees));
    post(api, v);
}

fn refusal<T: std::fmt::Debug>(out: Outcome<T>) -> String {
    match out {
        Outcome::Unsupported(u) => format!("{}: {}", u.what, u.reason),
        Outcome::Value(v) => panic!("expected a refusal, got {v:?}"),
    }
}

fn done(api: &mut Api, cmd: Command) {
    let r = api.execute(cmd);
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
}

/// The builder with one certificate.
fn certified(api: &mut Api, nature: TdsNature, rate: Decimal, from: Date, to: Date) {
    let role = TdsLedgerRole::Deductee {
        deductee: DeducteeType::Firm,
        certificates: vec![NatureCertificate {
            nature,
            certificate: LowerCertificate {
                number: "1234AB567C".to_owned(),
                rate: Rate(rate),
                from,
                to,
            },
        }],
        age: PayeeAge::NotRecorded,
        non_filer_years: BTreeMap::new(),
        non_resident: NonResidentAnswers::default(),
    };
    assert_eq!(
        api.set_tds_ledger_role(BUILDER, Some(&role)).unwrap(),
        Outcome::Value(())
    );
}

fn quarter(api: &Api, q: u8) -> ReturnData {
    match api.quarterly_return(TaxKind::Tds, 2025, q).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn draft(api: &Api, from: Date, to: Date, id: u64) -> Outcome<Voucher> {
    api.stat_payment_draft(TaxKind::Tds, from, to, &by_neft(BANK), to, VoucherId(id))
        .unwrap()
}

/// 25,000 + 25,000 + 28,000 = 78,000 is within 1,00,000 and no bill is above 30,000. The fourth,
/// 29,000, makes 1,07,000: 2% is 2,140, of which 500 is on bill 1. Without bill 1 the year is
/// 82,000 and no tax is due at all, so bill 4 would hold 2,140 against a correct nil.
#[test]
fn a_bill_a_later_bill_deducted_on_is_not_cancelled_or_deleted_before_it() {
    let (_dir, mut api) = tds_file();
    for (id, on, r) in [
        (1, date!(2025 - 05 - 01), 25_000),
        (2, date!(2025 - 06 - 01), 25_000),
        (3, date!(2025 - 07 - 01), 28_000),
        (4, date!(2025 - 11 - 01), 29_000),
    ] {
        bill(&mut api, id, on, CONTRACT, r);
    }
    for cmd in [
        Command::CancelVoucher(VoucherId(1)),
        Command::DeleteVoucher(VoucherId(1)),
        Command::DeleteVoucherKeepingNumbers(VoucherId(1)),
    ] {
        let why = refusal(api.execute(cmd).unwrap());
        assert!(why.contains("deducted on voucher 4"), "{why}");
    }
    // The bill that carries the tax goes first; then nothing holds bill 1.
    done(&mut api, Command::CancelVoucher(VoucherId(4)));
    done(&mut api, Command::CancelVoucher(VoucherId(1)));
}

/// 2% of 35,000 is 700 on 10-3-2026 (1961 Act, Form 26Q of 2025-26) and 700 on 10-4-2026 (2025
/// Act, Form 140 of 2026-27). One payment of 1,400 would be claimed whole in both statements.
#[test]
fn one_stat_payment_does_not_span_two_financial_years() {
    let (_dir, mut api) = tds_file();
    bill(&mut api, 1, date!(2026 - 03 - 10), CONTRACT, 35_000);
    bill(&mut api, 2, date!(2026 - 04 - 10), CONTRACT, 35_000);
    let (march, april) = (date!(2026 - 03 - 01), date!(2026 - 04 - 01));
    let (end_march, end_april) = (date!(2026 - 03 - 31), date!(2026 - 04 - 30));
    let why = refusal(draft(&api, march, end_april, 3));
    assert!(why.contains("up to 2026-03-31 first"), "{why}");
    for (from, to) in [(march, end_march), (april, end_april)] {
        match draft(&api, from, to, 3) {
            Outcome::Value(v) => {
                assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(700))));
            }
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    }
}

/// Bills of 25,000 (May), 28,000 (July), 28,000 (August) and 25,000 (September) make 1,06,000,
/// past 1,00,000 at the last. A 1% certificate covered May only: the engine took 2% of 25,000 =
/// 500 on that bill where the certificate would give 250. Neither is settled, so it is refused.
/// With the certificate over days that hold no bill, 2% of 1,06,000 = 2,120.
#[test]
fn a_catch_up_does_not_pass_over_an_earlier_certificate() {
    for (until, taxed) in [
        (date!(2025 - 05 - 31), false),
        (date!(2025 - 04 - 30), true),
    ] {
        let (_dir, mut api) = tds_file();
        certified(
            &mut api,
            TdsNature::Contractor,
            Decimal::ONE,
            date!(2025 - 04 - 01),
            until,
        );
        for (id, on, r) in [
            (1, date!(2025 - 05 - 10), 25_000),
            (2, date!(2025 - 07 - 10), 28_000),
            (3, date!(2025 - 08 - 10), 28_000),
        ] {
            bill(&mut api, id, on, CONTRACT, r);
        }
        let last = journal(4, date!(2025 - 09 - 10), CONTRACT, BUILDER, 25_000);
        if taxed {
            assert_eq!(
                amount_on(&applied(&api, last), TDS_CONTRACT),
                Some(SignedAmount::cr(rs(2_120)))
            );
        } else {
            let why = refusal(api.apply_tds(last).unwrap());
            assert!(why.contains("1234AB567C at 1%"), "{why}");
        }
    }
}

/// 60,000 of professional fees under a certificate at nil: tax 0, so no duty line, though
/// r.31A(4) asks for the particulars. The return names it, and the file, once without a word about
/// it, holds it under a nil challan (`s110_tds_transporter` reads the file).
#[test]
fn a_sum_under_a_nil_certificate_is_named_by_the_return() {
    let (_dir, mut api) = tds_file();
    certified(
        &mut api,
        TdsNature::ProfessionalFees,
        Decimal::ZERO,
        date!(2025 - 04 - 01),
        date!(2026 - 03 - 31),
    );
    bill(&mut api, 1, date!(2025 - 08 - 01), PROFESSIONAL, 60_000);
    let r = quarter(&api, 2);
    assert_eq!(r.deductees, Vec::new());
    assert_eq!(r.untaxed.len(), 1);
    assert_eq!(
        (r.untaxed[0].amount, &r.untaxed[0].reason),
        (
            rs(60_000),
            &UntaxedReason::NilCertificate("1234AB567C".to_owned())
        )
    );
    assert!(r.untaxed[0].needed_in_statement());
}

/// 40,000 alone is within 50,000: listed as such, and not a reason to hold the file. Saved after
/// the 60,000 of September (tax 6,000) but dated before it, the 40,000 of August has no tax while
/// the year is 1,00,000: listed with the voucher that passed the limit. October's 10,000 then
/// deducts on it, 10% of 50,000 = 5,000, and it is listed no more.
#[test]
fn a_sum_within_the_limit_is_listed_until_a_later_bill_deducts_on_it() {
    let (_dir, mut api) = tds_file();
    bill(&mut api, 1, date!(2025 - 08 - 01), PROFESSIONAL, 40_000);
    let r = quarter(&api, 2);
    assert_eq!(r.untaxed.len(), 1);
    assert_eq!(r.untaxed[0].reason, UntaxedReason::WithinLimit);
    assert!(!r.untaxed[0].needed_in_statement());

    let (_dir, mut api) = tds_file();
    bill(&mut api, 1, date!(2025 - 09 - 01), PROFESSIONAL, 60_000);
    bill(&mut api, 2, date!(2025 - 08 - 01), PROFESSIONAL, 40_000);
    let r = quarter(&api, 2);
    assert_eq!(r.deductees.len(), 1);
    assert_eq!(r.deductees[0].tax, rs(6_000));
    assert_eq!(r.untaxed.len(), 1);
    assert_eq!(
        (r.untaxed[0].amount, &r.untaxed[0].reason),
        (rs(40_000), &UntaxedReason::LimitPassedOn("1".to_owned()))
    );
    let october = applied(
        &api,
        journal(3, date!(2025 - 10 - 01), PROFESSIONAL, BUILDER, 10_000),
    );
    assert!(october.rare.extra.contains_key(TDS_WORKING_KEY));
    assert_eq!(
        amount_on(&october, TDS_ANY),
        Some(SignedAmount::cr(rs(5_000)))
    );
    post(&mut api, october);
    assert_eq!(quarter(&api, 2).untaxed, Vec::new());
}

/// 700 deducted in August and paid by a post-dated payment: the deduction is no longer pending,
/// so the payment that pays it must be on the list. It was not, and the statement called it "not a
/// TDS or TCS payment".
#[test]
fn a_post_dated_stat_payment_is_on_the_list_of_payments() {
    let (_dir, mut api) = tds_file();
    bill(&mut api, 1, date!(2025 - 08 - 01), CONTRACT, 35_000);
    let Outcome::Value(mut v) = draft(&api, date!(2025 - 08 - 01), date!(2025 - 08 - 31), 2) else {
        panic!("no draft")
    };
    v.status = VoucherStatus::PostDated;
    post(&mut api, v);
    assert_eq!(
        api.pending_deductions(TaxKind::Tds).unwrap(),
        Outcome::Value(Vec::new())
    );
    let Outcome::Value(paid) = api.stat_payments(TaxKind::Tds).unwrap() else {
        panic!("refused")
    };
    assert_eq!(paid.len(), 1);
    assert_eq!((paid[0].payment, paid[0].amount), (VoucherId(2), rs(700)));
}

/// A bill of 40,000 of August is saved as optional: "An optional voucher does not affect the
/// books" (help.tallysolutions.com/create-optional-voucher/, read 2026-12-21). September's 45,000
/// is within 50,000, so it was worked without it. The optional bill then opens and is made
/// regular, as a bill of August entered now would be: 40,000 is within the limit on its date, no
/// tax. October's 10,000 finds 95,000 a year and takes 10% of all of it, 9,500.
#[test]
fn an_optional_bill_is_made_regular_after_later_bills() {
    let (_dir, mut api) = tds_file();
    let mut august = journal(1, date!(2025 - 08 - 01), PROFESSIONAL, BUILDER, 40_000);
    august.status = VoucherStatus::Optional;
    let august = applied(&api, august);
    post(&mut api, august);
    bill(&mut api, 2, date!(2025 - 09 - 01), PROFESSIONAL, 45_000);
    let Outcome::Value(mut opened) = api.tax_at_source_alteration(VoucherId(1)).unwrap() else {
        panic!("the optional bill did not open")
    };
    opened.status = VoucherStatus::Regular;
    let Outcome::Value(regular) = api.apply_tax_at_source_altered(opened).unwrap() else {
        panic!("the optional bill cannot be made regular")
    };
    assert_eq!(amount_on(&regular, TDS_ANY), None);
    done(&mut api, Command::AlterVoucher(regular));
    let october = applied(
        &api,
        journal(3, date!(2025 - 10 - 01), PROFESSIONAL, BUILDER, 10_000),
    );
    assert_eq!(
        amount_on(&october, TDS_ANY),
        Some(SignedAmount::cr(rs(9_500)))
    );
}

#[test]
fn a_returned_bill_leaves_its_deducted_tax_to_be_paid() {
    // derived: 35,000 on contract: 2% is 700, deducted when the bill was credited. 2025 s.397(3)(a)
    // and 1961 s.200(1) have the amount deducted paid, and say nothing of a bill returned before
    // that. So a return of 35,000 is refused on the contract ledger, saying so, and 700 stays due.
    let (_dir, mut api) = tds_file();
    let bill = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, bill);
    let returned = voucher(
        2,
        BaseVoucherKind::Journal,
        date!(2025 - 08 - 05),
        vec![
            line(BUILDER, SignedAmount::dr(rs(35_000))),
            line(CONTRACT, SignedAmount::cr(rs(35_000))),
        ],
    );
    match api.apply_tax_at_source(returned).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("s.397(3)(a)"), "{u:?}"),
        Outcome::Value(v) => panic!("worked: {v:?}"),
    }
    let Outcome::Value(pending) = api.pending_deductions(TaxKind::Tds).unwrap() else {
        panic!("no pending list")
    };
    let sums: Vec<_> = pending.iter().map(|p| p.pending).collect();
    assert_eq!(sums, [rs(700)]);
}
