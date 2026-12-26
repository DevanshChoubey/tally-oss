//! Round s111: the shapes of a TAN, a BSR code and a challan number are checked when entered, and
//! what a file already holds still opens and is kept.
//!
//! Provenance: `derived` from Protean's "Dos and Don'ts" 2(b), "Bank Branch Code (BSR code) 7
//! digits, Challan serial number upto 5 digits" (tinpan.proteantech.in, read 2026-12-25). The TANs:
//! `observed` in the File Validation Utility 9.5 on 2026-12-25, which takes a TAN of four
//! letters, five digits and a letter, and one with a digit in the fourth place, and answers a digit in
//! the third place, a letter in the fifth and a digit in the last with T-FV-1010. Those here are
//! invented ones of the same shapes.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, TDS_DEDUCTOR_KEY};
use ledgerly_api::tds::patterns::{bsr_problem, challan_number_problem, tan_problem};
use ledgerly_api::tds::payment::{ChallanDetails, stored_challan};
use ledgerly_core::{Outcome, UserId, VoucherId};
use ledgerly_store::{Actor, AuditMeta, Event, SqliteStore, Store};
use s25_tds_fixture::*;
use time::OffsetDateTime;
use time::macros::date;

#[test]
fn the_shapes() {
    for good in ["MUMA12345B", "PNEF12345C", "MUM112345B"] {
        assert_eq!(tan_problem(good), None, "{good}");
    }
    for bad in [
        "",
        "MUMA12345",
        "muma12345b",
        "MU1A12345B",
        "MUMAA2345B",
        "MUMA123450",
        "ABCPK1234D",
        "MUMA१2345B",
    ] {
        assert!(tan_problem(bad).is_some(), "{bad}");
    }
    assert_eq!(bsr_problem("0510308"), None);
    for bad in ["", "510308", "05103081", "05A0308"] {
        assert!(bsr_problem(bad).is_some(), "{bad}");
    }
    // "upto 5 digits": the manual's own example is 115.
    for good in ["1", "115", "00123"] {
        assert_eq!(challan_number_problem(good), None, "{good}");
    }
    for bad in ["", "001234", "12B"] {
        assert!(challan_number_problem(bad).is_some(), "{bad}");
    }
}

#[test]
fn a_tan_kept_from_an_older_file_is_not_refused_until_it_is_changed() {
    let (dir, api) = tds_file();
    drop(api);
    let path = dir.path().join("company.ledgerly");
    let old = DeductorDetails {
        tan: "OLDTAN1234".to_owned(),
        ..deductor()
    };
    // As an older version stored it.
    SqliteStore::open(&path)
        .unwrap()
        .commit(
            &[Event::SettingChanged {
                key: TDS_DEDUCTOR_KEY.to_owned(),
                before: serde_json::to_string(&deductor()).unwrap(),
                after: serde_json::to_string(&old).unwrap(),
            }],
            &AuditMeta {
                actor: Actor::User(UserId(1)),
                at: OffsetDateTime::UNIX_EPOCH,
                reason: None,
                app_version: "test".to_owned(),
            },
        )
        .unwrap();
    let mut api = Api::open(&path).unwrap();
    let read = api.deductor_details(TaxKind::Tds).unwrap().unwrap();
    assert_eq!(read.tan, "OLDTAN1234");
    let renamed = DeductorDetails {
        responsible_name: "Asha Rao".to_owned(),
        ..read
    };
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&renamed))
            .unwrap(),
        Outcome::Value(())
    );
    let changed = DeductorDetails {
        tan: "OLDTAN1235".to_owned(),
        ..renamed
    };
    assert!(
        api.set_deductor_details(TaxKind::Tds, Some(&changed))
            .unwrap()
            .is_unsupported()
    );
}

#[test]
fn a_challan_number_is_checked_when_it_is_entered() {
    let (_dir, mut api) = tds_file();
    // derived: 50,000 to a firm, above 30,000: 2% = 1,000.
    let bill = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 50_000),
    );
    post(&mut api, bill);
    let draft = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 08 - 01),
            date!(2025 - 08 - 31),
            &by_neft(BANK),
            date!(2025 - 09 - 05),
            VoucherId(2),
        )
        .unwrap();
    let Outcome::Value(v) = draft else {
        panic!("{draft:?}")
    };
    post(&mut api, v);
    let on = date!(2025 - 09 - 05);
    for (bsr, number) in [("510308", "00123"), ("0510308", "001234")] {
        assert!(
            api.set_challan(VoucherId(2), bsr, number, on)
                .unwrap()
                .is_unsupported(),
            "{bsr} {number}"
        );
        let details = ChallanDetails {
            bsr_code: bsr.to_owned(),
            challan_number: number.to_owned(),
            challan_date: on,
            cheque: None,
        };
        assert!(
            api.reconcile_challan(VoucherId(2), &details)
                .unwrap()
                .is_unsupported(),
            "{bsr} {number}"
        );
    }
    assert_eq!(
        api.set_challan(VoucherId(2), "0510308", "115", on).unwrap(),
        Outcome::Value(())
    );
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let challan = stored_challan(books.vouchers.get(&VoucherId(2)).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(challan.challan_number.as_deref(), Some("115"));
}
