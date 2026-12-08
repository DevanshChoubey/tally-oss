//! Round s61: TCS in financial year 2023-24.
//!
//! provenance: derived from the Income-tax Act 1961 as it stood in 2023 (the "Year 2023" text of
//! each section on wm.incometaxindia.gov.in, read 2026-12-08 in the browser pane):
//! - s.206C (section-206c-33): (1) Table: (i) liquor one per cent, (ii) tendu leaves five per
//!   cent, (iii) timber under a forest lease, (iv) timber by any other mode and (v) any other
//!   forest produce not being timber or tendu leaves two and one-half per cent each, (vi) scrap
//!   and (vii) coal, lignite or iron ore one per cent; (1C) Table: parking lot, toll plaza, mining
//!   and quarrying two per cent each; (1H): 0.1 per cent of the consideration above fifty lakh
//!   rupees in the year, and its first proviso reads s.206CC(1)(ii) as "one per cent"; (9) names
//!   only sub-sections (1) and (1C). The only amendments reaching back into 2023-24 (Act 8 of
//!   2024, footnotes of section-206c-34) are to sub-section (1G), not built;
//! - s.206C(1)(v) is the same in both 2024 texts (section-206c-34 and -35), so other forest
//!   produce takes two and one-half per cent in 2024-25 too;
//! - s.206CC (section-206cc-5): without a PAN the higher of twice the rate and five per cent, not
//!   above twenty per cent;
//! - s.206CCA (section-206cca-2): from a specified person the higher of twice the rate and five
//!   per cent, not above twenty per cent;
//! - Income-tax Rules 1962 r.37CA(2) (wm.incometaxindia.gov.in/w/rule-37ca; its footnotes show
//!   the last amendment in 2020): within one week from the last day of the month of collection,
//!   with no March exception.
//!
//! Every figure below is the amount times the rate, worked out by hand.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::{
    DeducteeType, DeductorOffice, LowerCertificate, RateBasis, ReceiptTcsInput, Regime, TcsInput,
    TcsNature, TcsStatus, TcsWorking, collect_tcs, collect_tcs_on_receipt, deposit_due_date,
};
use time::macros::date;

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn sale(date: time::Date, nature: TcsNature, amount: Paise) -> TcsInput {
    TcsInput {
        date,
        nature,
        buyer: DeducteeType::Company,
        pan_furnished: true,
        manufacturing_declaration: false,
        certificate: None,
        amount,
        non_filer: Some(false),
    }
}

fn collected(input: &TcsInput) -> TcsWorking {
    match collect_tcs(input) {
        Ok(Outcome::Value(w)) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

fn from_2023(w: &TcsWorking) {
    assert_eq!(w.regime, Regime::Act1961);
    assert!(w.citation.contains("2023"), "{}", w.citation);
}

#[test]
fn each_sale_nature_takes_the_2023_24_rate() {
    use TcsNature::{
        Liquor, Minerals, MiningQuarrying, OtherForestProduceLease, ParkingLot, Scrap, TenduLeaves,
        TimberForestLease, TimberOther, TollPlaza,
    };
    // 1,00,000 at 1% = 1,000; 5% = 5,000; 2.5% = 2,500; 2% = 2,000.
    let cases = [
        (Liquor, 1_000),
        (TenduLeaves, 5_000),
        (TimberForestLease, 2_500),
        (TimberOther, 2_500),
        (OtherForestProduceLease, 2_500),
        (Scrap, 1_000),
        (Minerals, 1_000),
        (ParkingLot, 2_000),
        (TollPlaza, 2_000),
        (MiningQuarrying, 2_000),
    ];
    for day in [date!(2023 - 04 - 01), date!(2024 - 03 - 31)] {
        for (nature, tax) in cases {
            let w = collected(&sale(day, nature, rs(100_000)));
            from_2023(&w);
            assert_eq!(w.status, TcsStatus::Collected, "{nature:?}");
            assert_eq!(w.tax, rs(tax), "{nature:?} on {day}");
        }
    }
    for nature in TcsNature::ALL {
        match ledgerly_tds::pack::tcs_rule(nature, date!(2023 - 06 - 30)) {
            Outcome::Value(rule) => assert_eq!(rule.to, Some(date!(2024 - 03 - 31)), "{nature:?}"),
            Outcome::Unsupported(u) => panic!("{nature:?}: {u:?}"),
        }
    }
}

#[test]
fn other_forest_produce_in_2024_25_is_two_and_a_half_per_cent() {
    // s.206C(1)(v) as in both 2024 texts: 1,00,000 x 2.5% = 2,500.
    let w = collected(&sale(
        date!(2024 - 06 - 01),
        TcsNature::OtherForestProduceLease,
        rs(100_000),
    ));
    assert_eq!(w.tax, rs(2_500));
    assert_eq!(w.section, "206C(1)(v)");
    assert!(w.citation.contains("2024"), "{}", w.citation);
}

#[test]
fn without_a_pan_or_from_a_specified_person_the_2023_texts_apply() {
    let day = date!(2023 - 09 - 15);
    // s.206CC: scrap, higher of twice 1% and 5% = 5%: 1,00,000 x 5% = 5,000.
    let mut i = sale(day, TcsNature::Scrap, rs(100_000));
    i.pan_furnished = false;
    let w = collected(&i);
    assert_eq!((w.rate_basis, w.tax), (RateBasis::NoPan, rs(5_000)));
    // Tendu leaves: twice 5% = 10%: 10,000.
    let mut i = sale(day, TcsNature::TenduLeaves, rs(100_000));
    i.pan_furnished = false;
    assert_eq!(collected(&i).tax, rs(10_000));
    // s.206CCA: scrap from a specified person, higher of twice 1% and 5% = 5%: 5,000.
    let mut i = sale(day, TcsNature::Scrap, rs(100_000));
    i.non_filer = Some(true);
    let w = collected(&i);
    assert_eq!((w.rate_basis, w.tax), (RateBasis::NonFiler, rs(5_000)));
    // Not answered: refused, never the normal rate.
    let mut i = sale(day, TcsNature::Scrap, rs(100_000));
    i.non_filer = None;
    assert!(matches!(collect_tcs(&i), Ok(Outcome::Unsupported(_))));
}

fn receipt(earlier: i64, amount: i64) -> ReceiptTcsInput {
    ReceiptTcsInput {
        date: date!(2023 - 11 - 20),
        buyer: DeducteeType::Company,
        pan_furnished: true,
        seller: Some(true),
        non_filer: Some(false),
        buyer_deducted_tds: false,
        certificate: None,
        earlier: rs(earlier),
        amount: rs(amount),
    }
}

fn received(input: &ReceiptTcsInput) -> TcsWorking {
    match collect_tcs_on_receipt(input) {
        Ok(Outcome::Value(Some(w))) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

#[test]
fn a_2023_24_receipt_collects_on_the_part_above_fifty_lakh() {
    // 45,00,000 received before, 10,00,000 now: 5,00,000 above the limit x 0.1% = 500.
    let w = received(&receipt(4_500_000, 1_000_000));
    from_2023(&w);
    assert_eq!((w.taxed, w.tax), (Some(rs(500_000)), rs(500)));
    // Without a PAN: the first proviso reads s.206CC(1)(ii) as 1%; higher of 0.2% and 1% = 1%:
    // 5,000.
    let mut i = receipt(4_500_000, 1_000_000);
    i.pan_furnished = false;
    assert_eq!(received(&i).tax, rs(5_000));
    // A specified person: higher of 0.2% and 5% = 5%: 25,000.
    let mut i = receipt(4_500_000, 1_000_000);
    i.non_filer = Some(true);
    assert_eq!(received(&i).tax, rs(25_000));
    // Within the limit: nothing.
    let w = received(&receipt(1_000_000, 1_000_000));
    assert_eq!((w.status, w.tax), (TcsStatus::BelowThreshold, Paise::ZERO));
}

#[test]
fn a_certificate_cannot_lower_a_2023_24_receipt() {
    // s.206C(9) as in 2023 names only sub-sections (1) and (1C).
    let mut i = receipt(4_500_000, 1_000_000);
    i.certificate = Some(LowerCertificate {
        number: "CERT0001".to_owned(),
        rate: Rate(Decimal::new(5, 2)),
        from: date!(2023 - 04 - 01),
        to: date!(2024 - 03 - 31),
    });
    match collect_tcs_on_receipt(&i) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("1-10-2024"), "{}", u.reason),
        other => panic!("{other:?}"),
    }
}

#[test]
fn tcs_collected_in_2023_24_is_due_by_rule_37ca() {
    let due = |d| deposit_due_date(d, true, DeductorOffice::Other);
    assert!(
        matches!(due(date!(2023 - 05 - 10)), Ok(Outcome::Value(d)) if d == date!(2023 - 06 - 07))
    );
    // No March exception for TCS: 7 April.
    assert!(
        matches!(due(date!(2024 - 03 - 15)), Ok(Outcome::Value(d)) if d == date!(2024 - 04 - 07))
    );
}

#[test]
fn before_2023_24_tcs_is_still_refused() {
    match collect_tcs(&sale(date!(2023 - 03 - 31), TcsNature::Scrap, rs(100_000))) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("2023-24"), "{}", u.reason),
        other => panic!("{other:?}"),
    }
}
