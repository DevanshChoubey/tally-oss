//! Round s89: part payments, a payment against two purchases, withdrawing a document and a
//! payment that is deleted, for the reverse-charge documents.
//!
//! Provenance: `derived`.
//! * Rule 52(f) and (h) of the CGST Rules, 2017 (Part A, cbic-gst.gov.in, read 2026-12-20) ask the
//!   payment voucher for the amount paid and the tax payable on it.
//! * Rule 46(b) and 52(b): a serial number "unique for a financial year"; a withdrawn document
//!   keeps its number, so the next number follows it and it is never given again.
//! * Tax: GTA freight, SAC 996791 at 5 per cent, Karnataka supplier and place of supply: 2.5% each
//!   of central and state tax. Tax up to an amount is that amount x 2.5%, rounded once to the paisa,
//!   half away from zero; a payment's tax is the difference of two such figures, so the payments
//!   add up to the purchase's tax.
//!   - 10,000.00 (1,000,000 paise): 250.00 each.
//!   - 3,333.33 (333,333 paise) x 2.5% = 8,333.325 paise -> 8,333 = 83.33.
//!   - 6,666.66 (666,666 paise) x 2.5% = 16,666.65 paise -> 16,667 = 166.67, so the second payment
//!     of 3,333.33 carries 166.67 - 83.33 = 83.34 and the third (3,333.34) carries
//!     250.00 - 166.67 = 83.33; 83.33 + 83.34 + 83.33 = 250.00.
//!   - 5,000.00 x 2.5% = 125.00; 10,000.00 of a 12,000.00 purchase x 2.5% = 250.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, ApiError, Command, RcmDocKind};
use ledgerly_core::{DrCr, Paise, VoucherId};
use ledgerly_engine::EngineError;
use ledgerly_model::{BaseVoucherKind, BillRefKind, Voucher, VoucherMode, VoucherStatus};
use time::macros::date;

mod s71_fixture;
use s71_fixture::*;

/// A payment of `paise` to the transporter against bill `INV-1`.
fn pay_inv1(api: &mut Api, id: u64, paise: i64) -> VoucherId {
    let bills = vec![bill(BillRefKind::Against, "INV-1", DrCr::Dr, paise)];
    post_payment(api, id, TRANSPORTER, paise, bills)
}

/// The purchase and its three part payments.
fn three_payments(api: &mut Api) -> (VoucherId, [VoucherId; 3]) {
    let p = post_purchase(api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let a = pay_inv1(api, 2, 333_333);
    let b = pay_inv1(api, 3, 333_333);
    let c = pay_inv1(api, 4, 333_334);
    (p, [a, b, c])
}

fn issue_pay(api: &mut Api, p: VoucherId, pay: VoucherId, serial: &str) -> String {
    text(&ok(api.issue_rcm_payment_voucher(p, pay, serial, &setup())))
}

#[test]
fn three_part_payments_add_up_to_the_purchase_tax() {
    let (_dir, mut api) = books();
    let (p, [a, b, c]) = three_payments(&mut api);
    let first = issue_pay(&mut api, p, a, "PV/1");
    let second = issue_pay(&mut api, p, b, "PV/2");
    let third = issue_pay(&mut api, p, c, "PV/3");
    for (doc, tax, paid) in [
        (&first, "83.33", "3,333.33"),
        (&second, "83.34", "3,333.33"),
        (&third, "83.33", "3,333.34"),
    ] {
        assert!(doc.contains(tax), "missing {tax}: {doc}");
        assert!(doc.contains(paid), "missing {paid}: {doc}");
        assert!(doc.contains("10,000.00"), "the value of the supply: {doc}");
    }
    let card = api.rcm_card_status(p).unwrap();
    let parts: Vec<Option<Paise>> = card.payments.iter().map(|x| x.part).collect();
    assert_eq!(
        parts,
        vec![
            Some(Paise::new(333_333)),
            Some(Paise::new(333_333)),
            Some(Paise::new(333_334))
        ]
    );
}

#[test]
fn a_payment_beyond_the_purchase_is_refused() {
    let (_dir, mut api) = books();
    // The three payments close bill INV-1, so the books refuse one rupee more against it and no
    // payment voucher can be made for it. The voucher's own check on the same amounts is tested
    // in ledgerly-gst (s68_rcm_documents).
    let _posted = three_payments(&mut api);
    let bills = vec![bill(BillRefKind::Against, "INV-1", DrCr::Dr, 100)];
    let more = payment_entry(5, TRANSPORTER, 100, bills);
    let refused = api.execute(Command::PostVoucher(more));
    assert!(
        matches!(
            &refused,
            Err(ApiError::Engine(EngineError::OverSettled { open, settling, .. }))
                if *open == Paise::ZERO && *settling == Paise::new(100)
        ),
        "{refused:?}"
    );
}

#[test]
fn one_payment_against_two_purchases_has_a_voucher_for_each() {
    let (_dir, mut api) = books();
    let one = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let two = post_purchase_of(
        &mut api,
        2,
        TRANSPORTER,
        "INV-2",
        VoucherStatus::Regular,
        1_200_000,
        false,
    );
    let bills = vec![
        bill(BillRefKind::Against, "INV-1", DrCr::Dr, 500_000),
        bill(BillRefKind::Against, "INV-2", DrCr::Dr, 1_000_000),
    ];
    let pay = post_payment(&mut api, 3, TRANSPORTER, 1_500_000, bills);
    let first = issue_pay(&mut api, one, pay, "PV/1");
    let second = issue_pay(&mut api, two, pay, "PV/2");
    assert!(
        first.contains("5,000.00") && first.contains("125.00"),
        "{first}"
    );
    assert!(
        second.contains("10,000.00") && second.contains("250.00"),
        "{second}"
    );
    assert!(
        second.contains("12,000.00"),
        "the value of the supply: {second}"
    );
    let part = api.rcm_card_status(two).unwrap().payments[0].part;
    assert_eq!(part, Some(Paise::new(1_000_000)));
}

#[test]
fn a_withdrawn_invoice_stays_listed_and_its_number_is_not_used_again() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(api.issue_rcm_self_invoice(
        id,
        "RC/26-27/0001",
        date!(2026 - 10 - 20),
        RECEIPT,
        &setup(),
    ));
    let gone = ok(api.withdraw_rcm_self_invoice(id, "wrong supplier", date!(2026 - 10 - 21)));
    assert_eq!(gone.serial, "RC/26-27/0001");
    assert_eq!(gone.reason, "wrong supplier");
    let card = api.rcm_card_status(id).unwrap();
    assert_eq!(card.self_invoice.issued, None);
    assert_eq!(card.self_invoice.withdrawn.len(), 1);
    assert_eq!(
        card.self_invoice.withdrawn[0].withdrawn_on,
        date!(2026 - 10 - 21)
    );
    // The next number follows the withdrawn one, which is still the last of the year.
    assert_eq!(
        card.self_invoice.next_serial.as_deref(),
        Some("RC/26-27/0002")
    );
    let again = refusal(api.issue_rcm_self_invoice(
        id,
        "rc/26-27/0001",
        date!(2026 - 10 - 22),
        RECEIPT,
        &setup(),
    ));
    assert!(again.contains("withdrawn"), "{again}");
    let _ = ok(api.issue_rcm_self_invoice(
        id,
        "RC/26-27/0002",
        date!(2026 - 10 - 22),
        RECEIPT,
        &setup(),
    ));
    let card = api.rcm_card_status(id).unwrap();
    assert_eq!(card.self_invoice.issued.unwrap().serial, "RC/26-27/0002");
    assert_eq!(card.self_invoice.withdrawn.len(), 1);
}

#[test]
fn a_second_withdrawal_is_refused() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let nothing = refusal(api.withdraw_rcm_self_invoice(id, "why", date!(2026 - 10 - 21)));
    assert!(nothing.contains("not been issued"), "{nothing}");
    let _ = ok(api.issue_rcm_self_invoice(id, "RC/1", date!(2026 - 10 - 20), RECEIPT, &setup()));
    let blank = refusal(api.withdraw_rcm_self_invoice(id, "  ", date!(2026 - 10 - 21)));
    assert!(blank.contains("reason"), "{blank}");
    let early = refusal(api.withdraw_rcm_self_invoice(id, "why", date!(2026 - 10 - 19)));
    assert!(early.contains("before the day it was issued"), "{early}");
    let _ = ok(api.withdraw_rcm_self_invoice(id, "why", date!(2026 - 10 - 21)));
    let second = refusal(api.withdraw_rcm_self_invoice(id, "again", date!(2026 - 10 - 22)));
    assert!(second.contains("withdrawn already"), "{second}");
}

#[test]
fn a_withdrawn_payment_voucher_keeps_its_number_in_its_own_list() {
    let (_dir, mut api) = books();
    let (p, [a, b, _]) = three_payments(&mut api);
    let _ = issue_pay(&mut api, p, a, "PV/1");
    let _ = ok(api.withdraw_rcm_payment_voucher(p, a, "typed twice", date!(2026 - 10 - 26)));
    let reuse = refusal(api.issue_rcm_payment_voucher(p, b, "PV/1", &setup()));
    assert!(reuse.contains("withdrawn"), "{reuse}");
    let next = api
        .rcm_next_serial(RcmDocKind::PaymentVoucher, date!(2026 - 10 - 25))
        .unwrap();
    assert_eq!(next.as_deref(), Some("PV/2"));
    let card = api.rcm_card_status(p).unwrap();
    assert_eq!(card.payments[0].status.withdrawn.len(), 1);
    assert_eq!(card.payments[0].status.issued, None);
}

#[test]
fn a_purchase_without_reverse_charge_gets_no_payment_voucher() {
    let (_dir, mut api) = books();
    let v = Voucher {
        id: VoucherId(1),
        type_id: vtype(BaseVoucherKind::Purchase),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: RECEIPT,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(TRANSPORTER),
        place_of_supply: Some(state(29)),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![line(GTA, DrCr::Dr, 1_000_000), {
            let mut party = line(TRANSPORTER, DrCr::Cr, 1_000_000);
            party.bills = vec![bill(BillRefKind::New, "INV-1", DrCr::Cr, 1_000_000)].into();
            party
        }]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    let _ = ok(api.execute(Command::PostVoucher(v)));
    let pay = pay_inv1(&mut api, 2, 1_000_000);
    let reason = refusal(api.rcm_payment_voucher(VoucherId(1), pay, "PV/1", &setup()));
    assert!(reason.contains("not marked reverse charge"), "{reason}");
}

#[test]
fn an_advance_is_refused_naming_the_payment() {
    let (_dir, mut api) = books();
    let p = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let bills = vec![bill(BillRefKind::Advance, "ADV-1", DrCr::Dr, 500_000)];
    let pay = post_payment(&mut api, 2, TRANSPORTER, 500_000, bills);
    let reason = refusal(api.rcm_payment_voucher(p, pay, "PV/1", &setup()));
    assert!(reason.contains("is an advance"), "{reason}");
    assert!(
        reason.contains("no. 2") || reason.contains("payment "),
        "{reason}"
    );
}

#[test]
fn a_deleted_payment_leaves_its_voucher_listed_as_altered() {
    let (_dir, mut api) = books();
    let (p, [a, b, _]) = three_payments(&mut api);
    let _ = issue_pay(&mut api, p, a, "PV/1");
    let _ = issue_pay(&mut api, p, b, "PV/2");
    let _ = ok(api.execute(Command::DeleteVoucher(a)));
    let card = api.rcm_card_status(p).unwrap();
    let ids: Vec<VoucherId> = card.payments.iter().map(|x| x.payment).collect();
    assert!(
        ids.contains(&a),
        "the deleted payment is still listed: {ids:?}"
    );
    let gone = card.payments.iter().find(|x| x.payment == a).unwrap();
    assert!(gone.status.altered.as_deref().unwrap().contains("deleted"));
    assert_eq!(gone.status.issued.as_ref().unwrap().serial, "PV/1");
    // The second payment now follows nothing: its figures differ from the ones issued.
    let second = card.payments.iter().find(|x| x.payment == b).unwrap();
    assert!(second.status.altered.is_some());
    let shown = refusal(api.rcm_payment_voucher_issued(p, b, &setup()));
    assert!(shown.contains("altered after"), "{shown}");
}

#[test]
fn a_company_with_one_gstin_in_force_issues_under_it() {
    // The fixture company has one GSTIN; the document is numbered under it.
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let made = text(&ok(api.issue_rcm_self_invoice(
        id,
        "RC/1",
        date!(2026 - 10 - 20),
        RECEIPT,
        &setup(),
    )));
    assert!(made.contains(COMPANY), "{made}");
}
