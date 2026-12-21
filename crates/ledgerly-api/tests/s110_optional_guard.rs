//! Round s110: an invoice the portals hold a record of cannot be made optional.
//!
//! provenance: derived. An optional voucher is outside the books
//! (<https://help.tallysolutions.com/create-optional-voucher/>, read 2026-12-21), so the returns
//! would leave out an invoice that has an e-way bill, or that is in a month marked filed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, parse_ewb_response};
use ledgerly_core::{Outcome, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, VoucherStatus};
use s23_fixture::{KA_BUYER, company_file, note_of, ok, save_note};
use time::macros::date;

const RESPONSE: &str = r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:18:00 PM","validUpto":"06/10/2026 11:59:00 PM","alert":""}"#;

fn sale(api: &mut Api) -> VoucherId {
    save_note(
        api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    )
}

/// Sends the stored voucher back with `status`: the refusal's reason, or `None` when it saves.
fn mark(api: &mut Api, id: VoucherId, status: VoucherStatus) -> Option<String> {
    let mut v = ok(api.books()).vouchers.get(&id).unwrap().clone();
    v.status = status;
    match api.execute(Command::AlterVoucher(v)).unwrap() {
        Outcome::Value(_) => None,
        Outcome::Unsupported(u) => Some(u.reason),
    }
}

fn status(api: &Api, id: VoucherId) -> VoucherStatus {
    ok(api.books()).vouchers.get(&id).unwrap().status
}

#[test]
fn an_invoice_nothing_holds_goes_out_of_the_books_and_back() {
    let (_dir, mut api) = company_file();
    let id = sale(&mut api);
    assert_eq!(mark(&mut api, id, VoucherStatus::Optional), None);
    assert_eq!(status(&api, id), VoucherStatus::Optional);
    assert_eq!(mark(&mut api, id, VoucherStatus::Regular), None);
    assert_eq!(status(&api, id), VoucherStatus::Regular);
}

#[test]
fn an_invoice_with_an_eway_bill_stays_in_the_books() {
    let (_dir, mut api) = company_file();
    let id = sale(&mut api);
    let answer = parse_ewb_response(RESPONSE).unwrap();
    ok(api.record_ewb(id, &answer));
    let why = mark(&mut api, id, VoucherStatus::Optional).unwrap();
    assert!(
        why.contains("SI/0001") && why.contains("e-way bill"),
        "{why}"
    );
    assert_eq!(status(&api, id), VoucherStatus::Regular);
}

#[test]
fn an_invoice_in_a_month_marked_filed_stays_in_the_books() {
    let (_dir, mut api) = company_file();
    let id = sale(&mut api);
    let gstin = ok(api.books())
        .company
        .registrations
        .first()
        .unwrap()
        .gstin
        .clone();
    let october = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    ok(api.mark_gstr3b_filed(&gstin, october, date!(2026 - 11 - 20)));
    let why = mark(&mut api, id, VoucherStatus::Optional).unwrap();
    assert!(why.contains("marked filed"), "{why}");
    assert_eq!(status(&api, id), VoucherStatus::Regular);
}
