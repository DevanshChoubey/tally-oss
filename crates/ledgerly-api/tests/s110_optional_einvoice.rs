//! Round s110: an optional sale has no e-invoice.
//!
//! provenance: derived. "An optional voucher does not affect the books"
//! (<https://help.tallysolutions.com/create-optional-voucher/>, read 2026-12-21), and GSTR-1 leaves
//! it out. An IRN registers the invoice with the portal, which carries it into GSTR-1, so the
//! portal would hold a sale the books and the return do not.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Command, EInvoiceSection, parse_ewb_response};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::{BaseVoucherKind, VoucherStatus};
use s23_fixture::{KA_BUYER, company_file, note_of, ok, save_note};
use time::macros::{date, datetime};

#[test]
fn an_optional_sale_waits_for_no_irn_until_it_is_made_regular() {
    let (_dir, mut api) = company_file();
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    let mut sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000);
    sale.id = VoucherId(1);
    sale.status = VoucherStatus::Optional;
    let id = save_note(&mut api, "SI/0001", sale);
    let listed = |api: &ledgerly_api::Api| {
        ok(api.einvoice_report(date!(2026 - 10 - 01), date!(2026 - 10 - 31)))
            .rows
            .iter()
            .map(|r| (r.voucher, r.section))
            .collect::<Vec<_>>()
    };
    assert_eq!(listed(&api), []);
    match api.einvoice_json(id).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("optional"), "{}", u.reason),
        Outcome::Value(json) => panic!("an e-invoice for an optional sale: {json}"),
    }
    let irn = "11f8ef701fe294d4a14aad0b12457e62775d0fdc41a0acf05b74fbb2ddc47acb";
    let recorded = api
        .record_irn_manual(
            id,
            irn,
            112_610_000_002_315,
            datetime!(2026-10-05 15:18 +05:30),
        )
        .unwrap();
    assert!(matches!(recorded, Outcome::Unsupported(_)), "{recorded:?}");
    let bill = parse_ewb_response(
        r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:18:00 PM","validUpto":"06/10/2026 11:59:00 PM","alert":""}"#,
    )
    .unwrap();
    match api.record_ewb(id, &bill).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("optional"), "{}", u.reason),
        Outcome::Value(()) => panic!("an e-way bill for an optional sale"),
    }

    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books")
    };
    let mut regular = books.vouchers.get(&id).unwrap().clone();
    regular.status = VoucherStatus::Regular;
    ok(api.execute(Command::AlterVoucher(regular)));
    assert_eq!(listed(&api), [(id, EInvoiceSection::Pending)]);
}
