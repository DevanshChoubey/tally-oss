//! S110: a stat payment deposits whole rupees, with the interest of a late payment.
//!
//! Provenance: `derived`, by hand in each test. Tax year 2026-27, Income-tax Act 2025 s.393(1)
//! Table Sl. 6(i): 2% on a contract of a firm above Rs 30,000 for one sum (`pack.rs`). Interest:
//! s.398(3)(a)(ii), 1.5% for every month or part of a month from the deduction to the payment.
//! Whole rupees: Form 140 (file format of 22-7-2026, version 1.1) CD fields 8, 9, 10 and 12,
//! tinpan.proteantech.in/downloads/e-tds, read 2026-12-21.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::deposit::DepositDetails;
use ledgerly_api::tds::masters::{DeductorDetails, StatementContact};
use ledgerly_api::tds::payment::CHALLAN_KEY;
use ledgerly_api::tds::statement::StatementOptions;
use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, Date, LedgerId, Outcome, Paise, Pan, SignedAmount, StateCode, VoucherId,
};
use ledgerly_model::{Address, Company, ReservedGroup, Voucher};
use s25_tds_fixture::*;
use time::macros::{date, datetime};

const ROUND_OFF: LedgerId = LedgerId(80);
const INTEREST: LedgerId = LedgerId(81);

fn full_company() -> Company {
    let mut c = company();
    c.pan = Some(Pan::parse("AAACF1234A").unwrap());
    c.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    c
}

fn full_details() -> DeductorDetails {
    DeductorDetails {
        statement: Box::new(StatementContact {
            branch: "Pune works".to_owned(),
            email: "accounts@fictional.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2027120000".to_owned(),
            responsible_pan: "ABCPK1234D".to_owned(),
            responsible_address: vec!["7 Lake View".to_owned()],
            responsible_state: Some(StateCode::new(27).unwrap()),
            responsible_pin: "411001".to_owned(),
            responsible_email: "asha@fictional.example".to_owned(),
            responsible_country: String::new(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000001".to_owned(),
        }),
        ..deductor()
    }
}

/// A company with a contract bill of `rupees` to Shah Builders on 4-5-2026 and two expense
/// ledgers for the deposit's own costs.
fn file_with_bill(rupees: i64) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file_with(&full_company(), &full_details());
    for l in [
        ledger(ROUND_OFF, "Round Off", ReservedGroup::IndirectExpenses),
        ledger(INTEREST, "Interest on TDS", ReservedGroup::IndirectExpenses),
    ] {
        let r = api.execute(Command::CreateLedger(l));
        assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
    }
    let v = applied(
        &api,
        journal(1, date!(2026 - 05 - 04), CONTRACT, BUILDER, rupees),
    );
    post(&mut api, v);
    (dir, api)
}

fn draft(api: &Api, on: Date, deposit: Option<DepositDetails>) -> Outcome<Voucher> {
    api.stat_payment_draft_with(
        TaxKind::Tds,
        (date!(2026 - 05 - 01), date!(2026 - 05 - 31)),
        &by_neft(BANK),
        on,
        VoucherId(2),
        deposit,
    )
    .unwrap()
}

fn pay(api: &mut Api, on: Date, deposit: Option<DepositDetails>) {
    let v = match draft(api, on, deposit) {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    post(api, v);
    assert_eq!(
        api.set_challan(VoucherId(2), "0510308", "00789", on)
            .unwrap(),
        Outcome::Value(())
    );
    api.set_clock(Clock::Fixed(datetime!(2026-10-15 10:00 UTC)));
}

fn rounding(ledger: LedgerId) -> DepositDetails {
    DepositDetails {
        rounding_ledger: Some(ledger),
        ..DepositDetails::default()
    }
}

fn stored(api: &Api, id: u64) -> Voucher {
    match api.books().unwrap() {
        Outcome::Value(b) => b.vouchers.get(&VoucherId(id)).unwrap().clone(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn statement(api: &Api) -> Outcome<String> {
    let options = StatementOptions {
        sequence: 1,
        ..StatementOptions::default()
    };
    match api.statement_file(TaxKind::Tds, 2026, 1, &options).unwrap() {
        Outcome::Value(f) => Outcome::Value(f.text),
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    }
}

fn why<T: std::fmt::Debug>(o: Outcome<T>) -> String {
    match o {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(v) => panic!("expected a refusal: {v:?}"),
    }
}

/// CD fields `ns` (numbered from 1) of the statement.
fn cd(api: &Api, ns: &[usize]) -> Vec<String> {
    let text = match statement(api) {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let line = text.split("\r\n").nth(2).unwrap();
    let all: Vec<&str> = line.split('^').collect();
    ns.iter().map(|n| all[n - 1].to_owned()).collect()
}

#[test]
fn a_payment_rounds_the_tax_up_to_the_ledger_named() {
    // derived: 2% of 33,333 is 666.66; the least whole-rupee deposit that pays it is 667, and
    // 0.34 is the deductor's cost.
    let (_dir, mut api) = file_with_bill(33_333);
    let on = date!(2026 - 06 - 05);
    let refused = why(draft(&api, on, None));
    assert!(refused.contains("0.34"), "{refused}");
    pay(&mut api, on, Some(rounding(ROUND_OFF)));
    let v = stored(&api, 2);
    let dr = |p| Some(SignedAmount::dr(Paise::new(p)));
    assert_eq!(amount_on(&v, TDS_CONTRACT), dr(66_666));
    assert_eq!(amount_on(&v, ROUND_OFF), dr(34));
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(667))));
    // CD 8 the tax, 9 interest, 10 fee, 12 total; 21 the rows' tax, which may carry paise.
    assert_eq!(
        cd(&api, &[8, 9, 10, 12, 21]),
        ["667.00", "0.00", "0.00", "667.00", "666.66"]
    );
}

#[test]
fn a_payment_posted_with_paise_is_put_right_from_its_challan() {
    // As posted before round s110: 666.66 to the bank, nothing said of the rest.
    let (_dir, mut api) = file_with_bill(33_333);
    let on = date!(2026 - 06 - 05);
    let Outcome::Value(mut old) = draft(&api, on, Some(rounding(ROUND_OFF))) else {
        panic!()
    };
    old.ledger_lines = old
        .ledger_lines
        .iter()
        .filter(|l| l.ledger != ROUND_OFF)
        .cloned()
        .map(|mut l| {
            if l.ledger == BANK {
                l.amount = SignedAmount::cr(Paise::new(66_666));
            }
            l
        })
        .collect::<Vec<_>>()
        .into();
    let mut challan: serde_json::Value =
        serde_json::from_str(old.rare.extra.get(CHALLAN_KEY).unwrap()).unwrap();
    challan.as_object_mut().unwrap().remove("deposit");
    old.rare
        .extra
        .insert(CHALLAN_KEY.to_owned(), challan.to_string());
    post(&mut api, old);
    api.set_challan(VoucherId(2), "0510308", "00789", on)
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2026-07-15 10:00 UTC)));

    let refused = why(statement(&api));
    assert!(refused.contains("Challans tab"), "{refused}");
    assert_eq!(
        api.set_deposit(VoucherId(2), &rounding(ROUND_OFF)).unwrap(),
        Outcome::Value(())
    );
    let v = stored(&api, 2);
    assert_eq!(
        amount_on(&v, ROUND_OFF),
        Some(SignedAmount::dr(Paise::new(34)))
    );
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(667))));
    assert_eq!(cd(&api, &[8, 12]), ["667.00", "667.00"]);
}

#[test]
fn a_late_payment_needs_its_interest_before_the_statement() {
    // derived: 2% of 40,000 is 800, deducted on 4-5-2026 and due on 7-6-2026. Paid on 10-9-2026:
    // four months to 4 September and a part, 5; May to September, 5. 800 x 7.5% = 60.
    let (_dir, mut api) = file_with_bill(40_000);
    pay(&mut api, date!(2026 - 09 - 10), None);
    let Outcome::Value(Some(late)) = api.late_deposit(VoucherId(2)).unwrap() else {
        panic!()
    };
    assert_eq!(late.tax, rs(800));
    let Outcome::Value(i) = late.interest else {
        panic!()
    };
    assert_eq!((i.from_day, i.by_calendar), (rs(60), rs(60)));
    let refused = why(statement(&api));
    assert!(refused.contains("60.00"), "{refused}");

    let with_interest = DepositDetails {
        interest: Some(rs(60)),
        charges_ledger: Some(INTEREST),
        ..DepositDetails::default()
    };
    // The interest needs a ledger that is not the duty ledger, and whole rupees.
    for bad in [
        DepositDetails {
            charges_ledger: None,
            ..with_interest.clone()
        },
        DepositDetails {
            charges_ledger: Some(TDS_CONTRACT),
            ..with_interest.clone()
        },
        DepositDetails {
            interest: Some(Paise::new(5_950)),
            ..with_interest.clone()
        },
    ] {
        why(api.set_deposit(VoucherId(2), &bad).unwrap());
    }
    assert_eq!(
        api.set_deposit(VoucherId(2), &with_interest).unwrap(),
        Outcome::Value(())
    );
    let v = stored(&api, 2);
    assert_eq!(amount_on(&v, INTEREST), Some(SignedAmount::dr(rs(60))));
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(860))));
    // CD 24 repeats field 9.
    assert_eq!(
        cd(&api, &[8, 9, 10, 12, 24]),
        ["800.00", "60.00", "0.00", "860.00", "60.00"]
    );

    // Zero is an answer, and puts the payment back to the tax alone.
    let none = DepositDetails {
        interest: Some(Paise::ZERO),
        ..DepositDetails::default()
    };
    assert_eq!(
        api.set_deposit(VoucherId(2), &none).unwrap(),
        Outcome::Value(())
    );
    let v = stored(&api, 2);
    assert_eq!(amount_on(&v, INTEREST), None);
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(800))));
    assert_eq!(cd(&api, &[9, 12]), ["0.00", "800.00"]);
}

#[test]
fn a_payment_on_its_due_date_is_not_late() {
    let (_dir, mut api) = file_with_bill(40_000);
    pay(&mut api, date!(2026 - 06 - 07), None);
    assert_eq!(
        api.late_deposit(VoucherId(2)).unwrap(),
        Outcome::Value(None)
    );
    assert_eq!(cd(&api, &[9, 12]), ["0.00", "800.00"]);
}
