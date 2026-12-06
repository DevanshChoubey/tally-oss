//! S27: challan reconciliation — the stat payments of a tax with their challan details, and the
//! details entered later on a payment posted without them.
//!
//! The product's "Challan Reconciliation" report (help.tallysolutions.com/tds-outstanding-challan/,
//! read 2026-11-30): "Press Alt+G (Go To) > type or select TDS Reports > Challan Reconciliation",
//! "Press F8 (Show All) to show all or pending challan", and for the selected payment the BSR Code,
//! Challan No., Challan Date, Cheque/DD No. and Cheque/DD Date are entered; Alt+R reconciles. The
//! product's e-TDS page
//! (`help.tallysolutions.com/docs/te9rel65/Tax_India/tds/challan-deductee-not-captured_in_etds.htm`,
//! read 2026-11-30) says a cheque number such as 000012
//! is entered in full, so the cheque number keeps its leading zeros.
//!
//! Provenance: `derived`. The figures repeat the hand working of `s25_tds_payment`: the August
//! contract bill deducts 2% of 35,000.00 = 700.00 (s.194C, a firm); the September fee without a
//! PAN deducts 20% of 60,000.00 = 12,000.00 (s.206AA). A payment's amount is the tax it covers.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::payment::{ChallanDetails, ChequeDetails, StatPayment};
use ledgerly_core::{Outcome, VoucherId};
use s25_tds_fixture::*;
use time::macros::date;

/// Posts the August bill (700.00) and the September fee (12,000.00), then two stat payments:
/// PY 3 for August on 5 Sep 2025 with no challan, PY 4 for September on 5 Oct 2025 with no
/// challan.
fn two_payments() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    let v = applied(
        &api,
        journal(
            2,
            date!(2025 - 09 - 01),
            PROFESSIONAL,
            CONSULTANT_NO_PAN,
            60_000,
        ),
    );
    post(&mut api, v);
    for (id, from, to, on) in [
        (
            3,
            date!(2025 - 08 - 01),
            date!(2025 - 08 - 31),
            date!(2025 - 09 - 05),
        ),
        (
            4,
            date!(2025 - 09 - 01),
            date!(2025 - 09 - 30),
            date!(2025 - 10 - 05),
        ),
    ] {
        let Outcome::Value(v) = api
            .stat_payment_draft(TaxKind::Tds, from, to, &by_neft(BANK), on, VoucherId(id))
            .unwrap()
        else {
            panic!("draft {id} unsupported")
        };
        post(&mut api, v);
    }
    (dir, api)
}

fn payments(api: &Api, tax: TaxKind) -> Vec<StatPayment> {
    match api.stat_payments(tax).unwrap() {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn details(cheque: Option<ChequeDetails>) -> ChallanDetails {
    ChallanDetails {
        bsr_code: "0510308".to_owned(),
        challan_number: "00057".to_owned(),
        challan_date: date!(2025 - 09 - 05),
        cheque,
    }
}

#[test]
fn every_stat_payment_is_listed_with_the_tax_it_paid() {
    // provenance: derived — PY 3 pays August's 700.00, PY 4 September's 12,000.00; neither has
    // challan details yet. No TCS was paid.
    let (_dir, api) = two_payments();
    let p = payments(&api, TaxKind::Tds);
    assert_eq!(p.len(), 2);
    assert_eq!(
        (p[0].payment, p[0].date, p[0].amount),
        (VoucherId(3), date!(2025 - 09 - 05), rs(700))
    );
    assert_eq!(
        (p[1].payment, p[1].date, p[1].amount),
        (VoucherId(4), date!(2025 - 10 - 05), rs(12_000))
    );
    assert!(!p[0].challan.is_complete());
    assert!(!p[1].challan.is_complete());
    assert_eq!(payments(&api, TaxKind::Tcs), Vec::new());
}

#[test]
fn reconciling_fills_the_challan_and_the_cheque() {
    let (_dir, mut api) = two_payments();
    let cheque = ChequeDetails {
        number: "000012".to_owned(),
        date: date!(2025 - 09 - 04),
    };
    assert_eq!(
        api.reconcile_challan(VoucherId(3), &details(Some(cheque)))
            .unwrap(),
        Outcome::Value(())
    );
    let p = payments(&api, TaxKind::Tds);
    let c = &p[0].challan;
    assert!(c.is_complete());
    assert_eq!(c.bsr_code.as_deref(), Some("0510308"));
    assert_eq!(c.challan_number.as_deref(), Some("00057"));
    assert_eq!(c.challan_date, Some(date!(2025 - 09 - 05)));
    assert_eq!(c.cheque_number.as_deref(), Some("000012"));
    assert_eq!(c.cheque_date, Some(date!(2025 - 09 - 04)));
    // The other payment is untouched.
    assert!(!p[1].challan.is_complete());
    assert_eq!(p[1].challan.cheque_number, None);
}

#[test]
fn a_payment_by_transfer_needs_no_cheque() {
    let (_dir, mut api) = two_payments();
    assert_eq!(
        api.reconcile_challan(VoucherId(4), &details(None)).unwrap(),
        Outcome::Value(())
    );
    let p = payments(&api, TaxKind::Tds);
    assert!(p[1].challan.is_complete());
    assert_eq!(p[1].challan.cheque_date, None);
}

#[test]
fn bad_details_and_vouchers_that_are_not_payments_are_refused() {
    let (_dir, mut api) = two_payments();
    let mut letters = details(None);
    "05A0308".clone_into(&mut letters.bsr_code);
    assert!(
        api.reconcile_challan(VoucherId(3), &letters)
            .unwrap()
            .is_unsupported()
    );
    let bad_cheque = details(Some(ChequeDetails {
        number: "12A".to_owned(),
        date: date!(2025 - 09 - 04),
    }));
    assert!(
        api.reconcile_challan(VoucherId(3), &bad_cheque)
            .unwrap()
            .is_unsupported()
    );
    // Voucher 1 is the August bill, not a stat payment.
    assert!(
        api.reconcile_challan(VoucherId(1), &details(None))
            .unwrap()
            .is_unsupported()
    );
    // Nothing was saved by the refusals.
    assert!(!payments(&api, TaxKind::Tds)[0].challan.is_complete());
}
