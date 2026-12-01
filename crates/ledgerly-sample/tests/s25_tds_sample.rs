//! S25: the TDS sample company carries the mock's `tds.*` figures (design/mock-v2/index.html,
//! `SCREENS.tds`).
//!
//! Provenance: `derived` by hand from the Income-tax Act 2025 s.393(1) Table Sl. 6(i) and
//! Sl. 6(iii), s.397 (no PAN: 20%) and the Income-tax Rules 2026 r.218 (deposit by the 7th of the
//! next month), incometaxindia.gov.in, read 2026-11-29:
//! * JV/0001, 12 Aug 2026: contract 45,000 to a firm with PAN; one bill over 30,000, so 2% =
//!   900.00. Paid by PY/0001 on 5 Sep 2026 (BSR 0510308, challan 00042).
//! * JV/0002, 18 Sep 2026: professional fees 60,000 to a firm with no PAN; over 50,000, so 20% =
//!   12,000.00, due 7 Oct 2026; on 21 Nov 2026 it is 24 + 21 = 45 days late.
//! * JV/0003, 9 Oct 2026: contract 25,000; under 30,000 and the year 70,000, under 1,00,000: nil.
//! * JV/0004, 4 Nov 2026: contract 40,000; 2% = 800.00, and the year (1,10,000) crosses
//!   1,00,000, so JV/0003's 25,000 is caught up: 2% = 500.00; 1,300.00, due 7 Dec 2026.
//! * Pending on 21 Nov 2026: 12,000.00 + 1,300.00 = 13,300.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_core::{Clock, Outcome, Paise};
use time::OffsetDateTime;
use time::macros::date;

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn sample(dir: &std::path::Path) -> Api {
    ledgerly_sample::tds::create_tds(
        &dir.join("indrayani.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

#[test]
fn outstandings_on_21_november_2026_are_13300_rupees() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path());
    let Outcome::Value(o) = api
        .tds_outstandings(TaxKind::Tds, date!(2026 - 11 - 21))
        .unwrap()
    else {
        panic!("outstandings unsupported")
    };
    assert_eq!(o.total_pending, rs(13_300));
    assert_eq!(o.rows.len(), 2);
    let late = &o.rows[0];
    assert_eq!(late.deduction.number.as_deref(), Some("JV/0002"));
    assert_eq!(late.deduction.party_name, "Sahil Joshi & Associates");
    assert_eq!(late.deduction.pending, rs(12_000));
    assert_eq!(late.deduction.due, Outcome::Value(date!(2026 - 10 - 07)));
    assert_eq!(late.overdue_days, Some(45));
    let catch_up = &o.rows[1];
    assert_eq!(catch_up.deduction.number.as_deref(), Some("JV/0004"));
    assert_eq!(catch_up.deduction.pending, rs(1_300));
    assert_eq!(
        catch_up.deduction.due,
        Outcome::Value(date!(2026 - 12 - 07))
    );
    assert_eq!(catch_up.overdue_days, Some(0));
    assert_eq!(
        o.by_section,
        vec![
            ("393(1) Sl. 6(iii)".to_owned(), rs(12_000)),
            ("393(1) Sl. 6(i)".to_owned(), rs(1_300)),
        ]
    );
}

#[test]
fn the_july_to_september_return_has_the_paid_challan_and_flags_the_unpaid_deduction() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path());
    let Outcome::Value(r) = api.quarterly_return(TaxKind::Tds, 2026, 2).unwrap() else {
        panic!("return unsupported")
    };
    assert_eq!(r.form, "Form 140");
    assert_eq!(r.deductees.len(), 2);
    assert_eq!(r.deductees[0].pan, "ZZZZZ0011Z");
    assert_eq!(r.deductees[0].amount, rs(45_000));
    assert_eq!(r.deductees[0].tax, rs(900));
    assert_eq!(r.deductees[1].pan, "PANNOTAVBL");
    assert_eq!(r.deductees[1].tax, rs(12_000));
    assert!(r.deductees[1].challan.is_none());
    assert_eq!(r.challans.len(), 1);
    let c = &r.challans[0];
    assert_eq!(c.date, date!(2026 - 09 - 05));
    assert_eq!(c.bsr_code.as_deref(), Some("0510308"));
    assert_eq!(c.challan_number.as_deref(), Some("00042"));
    assert_eq!(c.amount, rs(900));
    assert_eq!(
        r.uncertain,
        vec!["Voucher JV/0002: TDS deducted but not paid.".to_owned()]
    );
}

#[test]
fn the_not_enabled_variant_has_no_deductor_details() {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::tds::create_tds_not_enabled(
        &dir.path().join("indrayani.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    assert_eq!(api.deductor_details(TaxKind::Tds).unwrap(), None);
    assert!(matches!(
        api.tds_outstandings(TaxKind::Tds, date!(2026 - 11 - 21))
            .unwrap(),
        Outcome::Unsupported(_)
    ));
}

/// The non-resident variant (the mock's `tds.return-abroad`). Provenance: `derived` from Part II
/// of the First Schedule to the Finance Act 2026 (read 2026-12-01 on incometaxindia.gov.in; cited
/// in `ledgerly-tds/tests/s27_non_resident.rs`): a firm, the whole of the other income, 30%:
/// 50,000 x 30% = 15,000.00; surcharge nil within one crore rupees; cess 4% = 600.00; 15,600.00,
/// paid by PY/0002 on 7 Sep 2026 (challan 00043). The resident rows and challan of the base
/// sample stay in Form 140. Written with the sample, so break-checked: with the stat payment
/// left out, the challan assertions failed.
#[test]
fn the_non_resident_variant_has_its_form_144_row_paid() {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::tds::create_tds_abroad_return(
        &dir.path().join("indrayani.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(r) = api.non_resident_return(2026, 2).unwrap() else {
        panic!("return unsupported")
    };
    assert_eq!(r.form, "Form 144");
    assert_eq!(r.deductees.len(), 1);
    let d = &r.deductees[0];
    assert_eq!(
        (d.party_name.as_str(), d.pan.as_str(), d.section.as_str()),
        ("Al Noor Fabrication LLC", "ZZZFZ0021Z", "393(2) Sl. 17")
    );
    assert_eq!((d.amount, d.tax), (rs(50_000), rs(15_600)));
    let a = d.abroad.as_ref().unwrap();
    assert_eq!(
        (a.income_tax, a.surcharge, a.cess),
        (rs(15_000), rs(0), rs(600))
    );
    assert_eq!(a.country, "United Arab Emirates");
    assert_eq!(r.challans.len(), 1);
    assert_eq!(r.challans[0].challan_number.as_deref(), Some("00043"));
    assert_eq!(r.challans[0].amount, rs(15_600));
    assert!(r.uncertain.is_empty(), "{:?}", r.uncertain);
    let Outcome::Value(home) = api.quarterly_return(TaxKind::Tds, 2026, 2).unwrap() else {
        panic!("return unsupported")
    };
    assert_eq!(home.deductees.len(), 2);
    assert_eq!(home.challans.len(), 1);
}
