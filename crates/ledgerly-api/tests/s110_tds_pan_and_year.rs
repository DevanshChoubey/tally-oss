//! Round s110: the PAN inside a party's GSTIN, and the year's TCS sums without the tax in them.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TcsSurchargeAnswer;
use ledgerly_api::tds::rules::RateBasis;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Gstin, Outcome, SignedAmount, gstin_check_character};
use ledgerly_model::{BaseVoucherKind, Ledger, RegistrationType, Voucher};
use s25_tds_fixture::*;
use time::Date;
use time::macros::date;

fn alter(api: &mut Api, id: ledgerly_core::LedgerId, change: impl FnOnce(&mut Ledger)) {
    let mut ledger = match api.books().unwrap() {
        Outcome::Value(b) => b.masters.ledgers.get(&id).unwrap().clone(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    change(&mut ledger);
    let r = api.execute(Command::AlterLedger(ledger));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
}

/// provenance: derived. CGST Rules, rule 10(1)(b): characters 3 to 12 of a GSTIN are the PAN
/// (cbic-gst.gov.in's print of the Rules), and 1961 s.206AA(1) has the higher rate only where the
/// PAN has not been furnished. Rao Consultants has no PAN typed; its GSTIN 27AAAFR1234K1Z? holds
/// AAAFR1234K. Fees of 60,000.00 in 2025-26 are above the 50,000.00 of s.194J, at 10 per cent:
/// 60,000 x 10 / 100 = 6,000.00, not the 12,000.00 of 20 per cent; the party is credited
/// 54,000.00. The return's row names the PAN.
#[test]
fn a_party_whose_gstin_holds_its_pan_is_not_taxed_as_without_one() {
    let (_dir, mut api) = tds_file();
    let first14 = "27AAAFR1234K1Z";
    let check = gstin_check_character(first14).unwrap();
    alter(&mut api, CONSULTANT_NO_PAN, |l| {
        let p = l.party.as_mut().unwrap();
        p.registration = RegistrationType::Regular;
        p.gstin = Some(Gstin::parse(&format!("{first14}{check}")).unwrap());
    });
    let bill = applied(
        &api,
        journal(
            1,
            date!(2025 - 09 - 01),
            PROFESSIONAL,
            CONSULTANT_NO_PAN,
            60_000,
        ),
    );
    assert_eq!(amount_on(&bill, TDS_ANY), Some(SignedAmount::cr(rs(6_000))));
    assert_eq!(
        amount_on(&bill, CONSULTANT_NO_PAN),
        Some(SignedAmount::cr(rs(54_000)))
    );
    post(&mut api, bill);
    let Outcome::Value(data) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!("the return")
    };
    assert_eq!(
        (data.deductees[0].pan.as_str(), data.deductees[0].rate_basis),
        ("AAAFR1234K", RateBasis::Normal)
    );
}

/// A row taxed as without a PAN before the GSTIN was entered keeps saying so: the tax on it is the
/// 20 per cent of a deductee without a PAN (60,000 x 20 / 100 = 12,000.00).
#[test]
fn a_row_already_taxed_without_a_pan_does_not_take_the_one_in_a_later_gstin() {
    let (_dir, mut api) = tds_file();
    let bill = applied(
        &api,
        journal(
            1,
            date!(2025 - 09 - 01),
            PROFESSIONAL,
            CONSULTANT_NO_PAN,
            60_000,
        ),
    );
    assert_eq!(
        amount_on(&bill, TDS_ANY),
        Some(SignedAmount::cr(rs(12_000)))
    );
    post(&mut api, bill);
    let first14 = "27AAAFR1234K1Z";
    let check = gstin_check_character(first14).unwrap();
    alter(&mut api, CONSULTANT_NO_PAN, |l| {
        let p = l.party.as_mut().unwrap();
        p.registration = RegistrationType::Regular;
        p.gstin = Some(Gstin::parse(&format!("{first14}{check}")).unwrap());
    });
    let Outcome::Value(data) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!("the return")
    };
    assert_eq!(data.deductees[0].pan, "PANNOTAVBL");
}

/// A scrap sale of `rupees` to the buyer with its TCS worked.
fn scrap_sale(api: &Api, id: u64, on: Date, rupees: i64) -> Outcome<Voucher> {
    let mut sale = voucher(
        id,
        BaseVoucherKind::Sales,
        on,
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(rupees))),
            line(SCRAP_SALES, SignedAmount::cr(rs(rupees))),
        ],
    );
    sale.party = Some(SCRAP_BUYER);
    api.apply_tcs(sale).unwrap()
}

/// provenance: derived. Scrap is 1 per cent (1961 s.206C(1)). A company outside India pays the
/// surcharge once the year's "amounts ... collected and subject to the collection" exceed
/// 1,00,00,000.00 (Finance Act 2025 s.2(8), read 2026-12-18 at wm.incometaxindia.gov.in), and
/// always the 4 per cent cess. Sales of 99,00,000.00 and 1,00,000.00 make exactly 1,00,00,000.00,
/// which does not exceed it, so the second is collected at 1,000.00 + 40.00 = 1,040.00.
///
/// The first sale's tax is 99,000.00 + 3,960.00 = 1,02,960.00 and is in the buyer's debit
/// (1,00,02,960.00): counted with it the year passed the threshold and the second was refused.
#[test]
fn the_years_sales_to_a_buyer_abroad_are_counted_without_the_tax() {
    let (_dir, mut api) = tds_file();
    alter(&mut api, SCRAP_BUYER, |l| {
        "United Arab Emirates".clone_into(&mut l.party.as_mut().unwrap().address.country);
    });
    api.set_tcs_surcharge_answer(
        SCRAP_BUYER,
        2025,
        Some(TcsSurchargeAnswer {
            within_surcharge_threshold: true,
            past_threshold: None,
        }),
    )
    .unwrap();
    let Outcome::Value(first) = scrap_sale(&api, 1, date!(2025 - 08 - 01), 9_900_000) else {
        panic!("the first sale")
    };
    assert_eq!(
        amount_on(&first, SCRAP_BUYER),
        Some(SignedAmount::dr(rs(10_002_960)))
    );
    post(&mut api, first);
    let second = match scrap_sale(&api, 2, date!(2025 - 09 - 01), 100_000) {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(
        amount_on(&second, TCS_ANY),
        Some(SignedAmount::cr(rs(1_040)))
    );
    // One rupee more is past the threshold, and the answer no longer holds.
    assert!(matches!(
        scrap_sale(&api, 2, date!(2025 - 09 - 01), 100_001),
        Outcome::Unsupported(_)
    ));
}
