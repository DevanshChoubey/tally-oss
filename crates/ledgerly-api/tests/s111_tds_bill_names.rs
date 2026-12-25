//! Round s111: the TDS working on the entry screen named an earlier bill by its id in the file,
//! which is not the number on the bill and can be the number of another voucher.
//!
//! Provenance: `derived`. s.194C for a firm, 2%, on every bill of the year once they pass
//! Rs 1,00,000 (as in `s25_tds_voucher`): three bills of Rs 28,000, 28,000 and 28,000 make 84,000;
//! the fourth, 28,000, makes 1,12,000, so each earlier one is caught up with 560.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::BTreeMap;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{NatureCertificate, TdsLedgerRole};
use ledgerly_api::tds::rules::{
    DeducteeType, LowerCertificate, NonResidentAnswers, PayeeAge, TdsNature,
};
use ledgerly_core::{Date, Decimal, Outcome, Rate, VoucherId};
use ledgerly_model::Voucher;
use s25_tds_fixture::*;
use time::macros::date;

/// A journal bill of Rs 28,000 stored under `id` and numbered `number`.
fn bill(id: u64, number: &str, on: Date) -> Voucher {
    Voucher {
        number: Some(number.into()),
        ..journal(id, on, CONTRACT, BUILDER, 28_000)
    }
}

fn three_bills() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    for (id, number, on) in [
        (501, "J/1", date!(2025 - 05 - 01)),
        (502, "J/2", date!(2025 - 06 - 01)),
        (503, "J/3", date!(2025 - 07 - 01)),
    ] {
        let v = applied(&api, bill(id, number, on));
        post(&mut api, v);
    }
    (dir, api)
}

#[test]
fn the_working_shown_names_each_earlier_bill_by_its_number() {
    let (_dir, api) = three_bills();
    let fourth = bill(504, "J/4", date!(2025 - 08 - 01));
    let Outcome::Value(shown) = api.tds_workings_to_show(&fourth).unwrap() else {
        panic!("a working");
    };
    let rows: Vec<(String, _)> = shown
        .iter()
        .flat_map(|w| &w.catch_up)
        .map(|c| (c.id.clone(), c.tax))
        .collect();
    let row = |name: &str| (name.to_owned(), rs(560));
    assert_eq!(
        rows,
        [row("Journal J/1"), row("Journal J/2"), row("Journal J/3")]
    );
    // What is stored still holds the ids, which a renumbered bill does not change.
    let stored = applied(&api, fourth);
    let kept = ledgerly_api::tds::voucher::stored_tds_working(&stored)
        .unwrap()
        .unwrap();
    assert_eq!(kept.catch_up.first().unwrap().id, "501");
}

/// A 1% certificate covered the first bill's day only, so its catch-up is not settled. The refusal
/// gives the bill's date and no id.
#[test]
fn a_refused_catch_up_does_not_show_an_id() {
    let (_dir, mut api) = three_bills();
    let role = TdsLedgerRole::Deductee {
        deductee: DeducteeType::Firm,
        certificates: vec![NatureCertificate {
            nature: TdsNature::Contractor,
            certificate: LowerCertificate {
                number: "1234AB567C".to_owned(),
                rate: Rate(Decimal::ONE),
                from: date!(2025 - 05 - 01),
                to: date!(2025 - 05 - 02),
            },
        }],
        age: PayeeAge::NotRecorded,
        non_filer_years: BTreeMap::new(),
        non_resident: NonResidentAnswers::default(),
    };
    api.set_tds_ledger_role(BUILDER, Some(&role)).unwrap();
    let out = api
        .apply_tds(bill(504, "J/4", date!(2025 - 08 - 01)))
        .unwrap();
    let Outcome::Unsupported(u) = out else {
        panic!("expected a refusal");
    };
    let words = format!("{}: {}", u.what, u.reason);
    assert!(words.contains("2025-05-01"), "{words}");
    assert!(!words.contains("501"), "{words}");
}

/// derived: a bill of Rs 40,000 at 2% is 800. The bill is stored under id 501, its payment under
/// id 777 and numbered P/3. The return and the statement file ask for the challan of "Payment P/3".
#[test]
fn a_payment_without_its_challan_is_named_by_its_number() {
    let (_dir, mut api) = tds_file();
    let day = date!(2025 - 05 - 01);
    let v = applied(&api, journal(501, day, CONTRACT, BUILDER, 40_000));
    post(&mut api, v);
    let paid = date!(2025 - 06 - 05);
    let draft = api
        .stat_payment_draft(TaxKind::Tds, day, day, &by_neft(BANK), paid, VoucherId(777))
        .unwrap();
    let Outcome::Value(mut payment) = draft else {
        panic!("a payment");
    };
    payment.number = Some("P/3".into());
    post(&mut api, payment);
    let Outcome::Value(data) = api.quarterly_return(TaxKind::Tds, 2025, 1).unwrap() else {
        panic!("a return");
    };
    let words = data.uncertain.join(" ");
    assert!(words.contains("Payment P/3: enter the BSR code"), "{words}");
    assert!(!words.contains("777"), "{words}");
}
