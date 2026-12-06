//! S25: the statutory payment of TDS with its challan.
//!
//! Provenance: `derived`. The figures repeat the hand working of `s25_tds_voucher` (s.194C firm
//! 2%; s.206AA 20%). Due dates: Income-tax Rules 1962 r.30(2) — within seven days from the end
//! of the month of deduction (incometaxindia.gov.in/income-tax-rules, read 2026-11-29). The
//! payment's shape (Dr the duty ledger, Cr the bank, challan BSR code, number and date) follows
//! help.tallysolutions.com/tally/tds-payment-and-late-fee-for-tds/ and /tds-outstanding-challan/
//! (read 2026-11-29).
//!
//! Seen failing (round s25): four tests failed against stubs first; P1, the `covered.is_empty()`
//! check off, made `a_period_with_nothing_pending_has_no_payment` fail.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::payment::stored_challan;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Outcome, SignedAmount, VoucherId};
use ledgerly_model::BaseVoucherKind;
use s25_tds_fixture::*;
use time::macros::date;

/// Posts the August contract bill (TDS 700.00) and the September fee without PAN (12,000.00).
fn two_deductions() -> (tempfile::TempDir, Api) {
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
    (dir, api)
}

fn pending(api: &Api, tax: TaxKind) -> Vec<ledgerly_api::tds::payment::PendingDeduction> {
    match api.pending_deductions(tax).unwrap() {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn deducted_tax_is_pending_with_its_due_date() {
    // provenance: derived — 700.00 deducted on 1-8-2025 is due 7-9-2025; 12,000.00 deducted on
    // 1-9-2025 is due 7-10-2025 (r.30(2)).
    let (_dir, api) = two_deductions();
    let p = pending(&api, TaxKind::Tds);
    assert_eq!(p.len(), 2);
    assert_eq!(
        (p[0].voucher, p[0].duty_ledger, p[0].pending),
        (VoucherId(1), TDS_CONTRACT, rs(700))
    );
    assert_eq!(p[0].due, Outcome::Value(date!(2025 - 09 - 07)));
    assert_eq!(p[0].party_name, "Shah Builders");
    assert_eq!(p[0].section.as_deref(), Some("194C"));
    assert_eq!((p[1].duty_ledger, p[1].pending), (TDS_ANY, rs(12_000)));
    assert_eq!(p[1].due, Outcome::Value(date!(2025 - 10 - 07)));
}

#[test]
fn the_stat_payment_for_august_pays_the_august_deduction() {
    // provenance: derived — August holds only the 700.00 on TDS on Contracts: Dr 700.00, Cr bank
    // 700.00. After posting it only the September 12,000.00 is pending.
    let (_dir, mut api) = two_deductions();
    let draft = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 08 - 01),
            date!(2025 - 08 - 31),
            &by_neft(BANK),
            date!(2025 - 09 - 05),
            VoucherId(3),
        )
        .unwrap();
    let Outcome::Value(v) = draft else {
        panic!("{draft:?}")
    };
    assert_eq!(amount_on(&v, TDS_CONTRACT), Some(SignedAmount::dr(rs(700))));
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(700))));
    assert_eq!(v.ledger_lines.len(), 2);
    let c = stored_challan(&v).unwrap().unwrap();
    assert_eq!(c.covers.len(), 1);
    assert!(!c.is_complete());
    post(&mut api, v);
    let p = pending(&api, TaxKind::Tds);
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].pending, rs(12_000));
}

#[test]
fn challan_details_are_saved_on_the_payment() {
    // provenance: derived — the details read back are the ones entered; letters in a BSR code
    // are refused.
    let (_dir, mut api) = two_deductions();
    let Outcome::Value(v) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 08 - 01),
            date!(2025 - 09 - 30),
            &by_neft(BANK),
            date!(2025 - 10 - 05),
            VoucherId(3),
        )
        .unwrap()
    else {
        panic!("draft unsupported")
    };
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(12_700))));
    post(&mut api, v);
    assert!(
        api.set_challan(VoucherId(3), "05A", "00123", date!(2025 - 10 - 05))
            .unwrap()
            .is_unsupported()
    );
    assert_eq!(
        api.set_challan(VoucherId(3), "0510308", "00123", date!(2025 - 10 - 05))
            .unwrap(),
        Outcome::Value(())
    );
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!()
    };
    let c = stored_challan(books.vouchers.get(&VoucherId(3)).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(c.bsr_code.as_deref(), Some("0510308"));
    assert_eq!(c.challan_number.as_deref(), Some("00123"));
    assert_eq!(c.challan_date, Some(date!(2025 - 10 - 05)));
    assert!(c.is_complete());
    assert_eq!(pending(&api, TaxKind::Tds), Vec::new());
    // A voucher that is not a stat payment has no challan.
    assert!(
        api.set_challan(VoucherId(1), "0510308", "00123", date!(2025 - 10 - 05))
            .unwrap()
            .is_unsupported()
    );
}

#[test]
fn a_period_with_nothing_pending_has_no_payment() {
    let (_dir, api) = two_deductions();
    let r = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 04 - 01),
            date!(2025 - 04 - 30),
            &by_neft(BANK),
            date!(2025 - 05 - 05),
            VoucherId(3),
        )
        .unwrap();
    assert!(r.is_unsupported());
}

#[test]
fn tcs_collected_under_the_1961_act_is_due_a_week_after_the_month() {
    // provenance: derived — Income-tax Rules 1962 r.37CA(2) (incometaxindia.gov.in/income-tax-rules,
    // read 2026-11-30): paid "within one week from the last day of the month in which the
    // collection is made", so tax collected on 1 Jun 2025 is due 7 Jul 2025; the 1,180.00
    // collected is still pending.
    let (_dir, mut api) = tds_file();
    let mut v = voucher(
        1,
        BaseVoucherKind::Sales,
        date!(2025 - 06 - 01),
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(118_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
            line(IGST, SignedAmount::cr(rs(18_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    let Outcome::Value(v) = api.apply_tcs(v).unwrap() else {
        panic!()
    };
    let r = api.execute(Command::PostVoucher(v));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
    let p = pending(&api, TaxKind::Tcs);
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].pending, rs(1_180));
    assert_eq!(p[0].due, Outcome::Value(date!(2025 - 07 - 07)));
}
