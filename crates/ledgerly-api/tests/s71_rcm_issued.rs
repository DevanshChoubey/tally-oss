//! Round s71: the serial numbers and dates of the recipient's invoice (Rule 46) and the payment
//! voucher (Rule 52) are remembered, checked for duplicates in a financial year and shown again.
//!
//! Provenance: `derived`.
//! * Rules 46(b) and 52(b) of the CGST Rules, 2017, Part A, read 2026-12-18 on cbic-gst.gov.in:
//!   the serial number is "unique for a financial year". The financial year runs 1 April to
//!   31 March, so 20 October 2026 and 20 March 2027 are in 2026-27 and 10 April 2027 is in 2027-28.
//! * Tax: GTA freight, SAC 996791 at 5 per cent, Karnataka supplier and place of supply:
//!   CGST 2.5% and SGST 2.5% of 10,000.00 = 250.00 each; of 12,000.00 = 300.00 each (the same
//!   derivation as `s68_rcm_documents.rs`).
//! * The next number is the trailing digits plus one in the same width (round s71 brief), so
//!   "RC/26-27/0001" is followed by "RC/26-27/0002".

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, ApiError, PrintedDocument};
use ledgerly_core::{Date, DrCr, Outcome, VoucherId};
use ledgerly_model::{BillRefKind, VoucherStatus};
use time::macros::date;

mod s71_fixture;
use s71_fixture::*;

fn issue(
    api: &mut Api,
    id: VoucherId,
    serial: &str,
    on: Date,
) -> Result<Outcome<PrintedDocument>, ApiError> {
    api.issue_rcm_self_invoice(id, serial, on, RECEIPT, &setup())
}

const OCT_20: Date = date!(2026 - 10 - 20);

#[test]
fn an_issued_invoice_reads_back_with_its_number_and_dates() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let before = api.rcm_card_status(id).unwrap();
    assert_eq!(before.self_invoice.issued, None);
    assert_eq!(before.self_invoice.refusal, None);
    assert_eq!(
        before.self_invoice.next_serial, None,
        "none issued: nothing offered"
    );
    let made = text(&ok(issue(&mut api, id, "RC/26-27/0001", OCT_20)));
    assert!(made.contains("RC/26-27/0001"), "{made}");
    let status = api.rcm_card_status(id).unwrap();
    let issued = status.self_invoice.issued.unwrap();
    assert_eq!(issued.serial, "RC/26-27/0001");
    assert_eq!(issued.issued_on, OCT_20);
    assert_eq!(issued.receipt, Some(RECEIPT));
    assert_eq!(status.self_invoice.altered, None);
    // Opening it again shows the same number, dates and figures (250.00 each, last day 4 Nov 2026).
    let again = text(&ok(api.rcm_self_invoice_issued(id, &setup())));
    for needle in ["RC/26-27/0001", "20-10-2026", "250.00", "04-11-2026"] {
        assert!(again.contains(needle), "missing {needle}: {again}");
    }
}

#[test]
fn issuing_twice_is_refused_and_keeps_the_first() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, id, "RC/26-27/0001", OCT_20));
    let reason = refusal(issue(&mut api, id, "RC/26-27/0002", OCT_20));
    assert!(
        reason.contains("issued already as RC/26-27/0001"),
        "{reason}"
    );
    let issued = api
        .rcm_card_status(id)
        .unwrap()
        .self_invoice
        .issued
        .unwrap();
    assert_eq!(issued.serial, "RC/26-27/0001");
}

#[test]
fn a_number_already_issued_in_the_year_is_refused_whatever_its_case() {
    let (_dir, mut api) = books();
    let a = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let b = post_purchase(&mut api, 2, TRANSPORTER, "INV-2", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, a, "RC/26-27/0001", OCT_20));
    let reason = refusal(issue(&mut api, b, "rc/26-27/0001", date!(2027 - 03 - 20)));
    assert!(reason.contains("already issued"), "{reason}");
    assert!(reason.contains("2026-27"), "{reason}");
    assert_eq!(api.rcm_card_status(b).unwrap().self_invoice.issued, None);
}

#[test]
fn the_next_number_follows_the_last_one_of_the_year_only() {
    let (_dir, mut api) = books();
    let a = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = post_purchase(&mut api, 2, TRANSPORTER, "INV-2", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, a, "RC/26-27/0009", OCT_20));
    let year = |d| {
        api.rcm_next_serial(ledgerly_api::RcmDocKind::SelfInvoice, d)
            .unwrap()
    };
    assert_eq!(
        year(date!(2026 - 11 - 01)).as_deref(),
        Some("RC/26-27/0010")
    );
    // Another financial year has none issued: nothing is offered.
    assert_eq!(year(date!(2027 - 04 - 10)), None);
    // The payment vouchers have a list of their own.
    let pay = ledgerly_api::RcmDocKind::PaymentVoucher;
    assert_eq!(api.rcm_next_serial(pay, OCT_20).unwrap(), None);
    // The card offers it for the second purchase.
    let status = api.rcm_card_status(ledgerly_core::VoucherId(2)).unwrap();
    assert_eq!(
        status.self_invoice.next_serial.as_deref(),
        Some("RC/26-27/0010")
    );
}

#[test]
fn a_number_without_trailing_digits_offers_no_next_number() {
    let (_dir, mut api) = books();
    let a = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, a, "ALPHA", OCT_20));
    let kind = ledgerly_api::RcmDocKind::SelfInvoice;
    assert_eq!(api.rcm_next_serial(kind, OCT_20).unwrap(), None);
}

#[test]
fn the_same_number_is_allowed_in_the_next_financial_year() {
    // 10 April 2027 is in 2027-28; 20 October 2026 is in 2026-27.
    let (_dir, mut api) = books();
    let a = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let b = post_purchase(&mut api, 2, TRANSPORTER, "INV-2", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, a, "RC/1", OCT_20));
    let _ = ok(issue(&mut api, b, "RC/1", date!(2027 - 04 - 10)));
}

#[test]
fn another_company_registration_numbers_on_its_own() {
    // The number list is kept per GSTIN: a company under another GSTIN starts its own series.
    // (A company with two GSTINs is refused as before, so another GSTIN means another file.)
    let (_dir1, mut one) = books();
    let a = post_purchase(&mut one, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut one, a, "RC/1", OCT_20));
    let (_dir2, mut two) = books();
    let b = post_purchase(&mut two, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut two, b, "RC/1", OCT_20));
}

#[test]
fn a_purchase_altered_after_issue_is_not_shown_under_the_issued_number() {
    // 12,000.00 at 5% is 300.00 CGST and 300.00 SGST, not the 250.00 issued.
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, id, "RC/26-27/0001", OCT_20));
    let _ = post_purchase_of(
        &mut api,
        1,
        TRANSPORTER,
        "INV-1",
        VoucherStatus::Regular,
        1_200_000,
        true,
    );
    let reason = refusal(api.rcm_self_invoice_issued(id, &setup()));
    assert!(reason.contains("altered after"), "{reason}");
    assert!(reason.contains("RC/26-27/0001"), "{reason}");
    let status = api.rcm_card_status(id).unwrap();
    assert!(status.self_invoice.altered.is_some());
    assert_eq!(status.self_invoice.issued.unwrap().serial, "RC/26-27/0001");
}

#[test]
fn a_registered_supplier_gets_the_engines_reason_and_nothing_is_stored() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, REGISTERED, "INV-1", VoucherStatus::Regular);
    let status = api.rcm_card_status(id).unwrap();
    assert!(
        status
            .self_invoice
            .refusal
            .unwrap()
            .contains("supplier is registered")
    );
    let reason = refusal(issue(&mut api, id, "RC/1", OCT_20));
    assert!(reason.contains("supplier is registered"), "{reason}");
    assert_eq!(api.rcm_card_status(id).unwrap().self_invoice.issued, None);
}

#[test]
fn a_payment_voucher_is_numbered_apart_from_the_invoice() {
    let (_dir, mut api) = books();
    let p = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let pay = post_payment(
        &mut api,
        2,
        TRANSPORTER,
        1_000_000,
        vec![bill(BillRefKind::Against, "INV-1", DrCr::Dr, 1_000_000)],
    );
    let status = api.rcm_card_status(p).unwrap();
    assert_eq!(status.payments.len(), 1);
    assert_eq!(status.payments[0].payment, pay);
    assert_eq!(status.payments[0].date, date!(2026 - 10 - 25));
    assert_eq!(status.payments[0].status.refusal, None);
    // The invoice and the payment voucher may both be "RC/1": they are two lists.
    let _ = ok(issue(&mut api, p, "RC/1", OCT_20));
    let made = text(&ok(api.issue_rcm_payment_voucher(p, pay, "RC/1", &setup())));
    for needle in ["RC/1", "25-10-2026", "250.00"] {
        assert!(made.contains(needle), "missing {needle}: {made}");
    }
    let issued = api.rcm_card_status(p).unwrap().payments[0]
        .status
        .issued
        .clone()
        .unwrap();
    assert_eq!(issued.serial, "RC/1");
    assert_eq!(issued.issued_on, date!(2026 - 10 - 25));
    assert_eq!(issued.receipt, None);
    let again = text(&ok(api.rcm_payment_voucher_issued(p, pay, &setup())));
    assert!(again.contains("25-10-2026"), "{again}");
    // A second payment voucher of the year may not reuse the number.
    let p2 = post_purchase(&mut api, 3, TRANSPORTER, "INV-3", VoucherStatus::Regular);
    let pay2 = post_payment(
        &mut api,
        4,
        TRANSPORTER,
        1_000_000,
        vec![bill(BillRefKind::Against, "INV-3", DrCr::Dr, 1_000_000)],
    );
    let reason = refusal(api.issue_rcm_payment_voucher(p2, pay2, "rc/1", &setup()));
    assert!(reason.contains("already issued"), "{reason}");
    let next = api
        .rcm_next_serial(
            ledgerly_api::RcmDocKind::PaymentVoucher,
            date!(2026 - 10 - 25),
        )
        .unwrap();
    // "RC/1": trailing digits "1" plus one is "RC/2".
    assert_eq!(next.as_deref(), Some("RC/2"));
}

// Round s89 (was `a_part_payment_is_listed_with_the_engines_reason`): a part payment is due, with
// what it paid toward the purchase. derived: 5,000.00 is 500,000 paise.
#[test]
fn a_part_payment_is_listed_as_due_with_its_part() {
    let (_dir, mut api) = books();
    let p = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = post_payment(
        &mut api,
        2,
        TRANSPORTER,
        500_000,
        vec![bill(BillRefKind::Against, "INV-1", DrCr::Dr, 500_000)],
    );
    let status = api.rcm_card_status(p).unwrap();
    assert_eq!(status.payments[0].status.refusal, None);
    assert_eq!(
        status.payments[0].part,
        Some(ledgerly_core::Paise::new(500_000))
    );
}
