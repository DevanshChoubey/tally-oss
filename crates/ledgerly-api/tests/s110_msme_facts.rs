//! Round s110: the MSME facts of a supplier and the day a bill was accepted, over a company file.
//!
//! Provenance: `derived`. The facts are the ones stated here; a day of acceptance changes nothing
//! else of the voucher.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, EnterpriseClass, LedgerLine, LineRare, MsmeFact, MsmeHistory, Voucher,
    VoucherMode,
};
use s23_fixture::{PURCHASE, SALES, SUPPLIER, company_file, invoice, ok};
use time::macros::date;

fn micro_then_medium() -> MsmeHistory {
    MsmeHistory::new(vec![
        MsmeFact {
            from: date!(2026 - 04 - 01),
            class: EnterpriseClass::Micro,
            udyam: Some("UDYAM-KR-00-0000001".to_owned()),
            trader: Some(false),
            agreed_days: Some(30),
        },
        MsmeFact {
            from: date!(2027 - 04 - 01),
            class: EnterpriseClass::Medium,
            udyam: Some("UDYAM-KR-00-0000001".to_owned()),
            trader: Some(false),
            agreed_days: None,
        },
    ])
    .unwrap()
}

/// A journal booking a bill of Rs 1,000.00 from the supplier.
fn bill() -> Voucher {
    let line = |ledger, amount| LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: LineRare::new(),
    };
    let mut v = invoice(
        BaseVoucherKind::Journal,
        VoucherMode::AsVoucher,
        SUPPLIER,
        None,
        vec![
            line(PURCHASE, SignedAmount::dr(Paise::new(100_000))),
            line(SUPPLIER, SignedAmount::cr(Paise::new(100_000))),
        ],
    );
    v.number = Some("JV/1".into());
    v
}

fn stored(api: &Api) -> Voucher {
    ok(api.books()).vouchers.get(&VoucherId(1)).unwrap().clone()
}

#[test]
fn a_suppliers_facts_are_kept_and_cleared_and_only_a_party_has_them() {
    let (_dir, mut api) = company_file();
    assert!(api.msme_suppliers().unwrap().is_empty());
    ok(api.set_msme_supplier(SUPPLIER, &micro_then_medium()));
    assert_eq!(
        api.msme_suppliers().unwrap().get(&SUPPLIER),
        Some(&micro_then_medium())
    );
    assert!(matches!(
        api.set_msme_supplier(SALES, &micro_then_medium()),
        Ok(Outcome::Unsupported(_))
    ));
    ok(api.set_msme_supplier(SUPPLIER, &MsmeHistory::default()));
    assert!(api.msme_suppliers().unwrap().is_empty());
}

#[test]
fn a_bills_day_of_acceptance_is_kept_and_cleared_and_nothing_else_changes() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::PostVoucher(bill())));
    let before = stored(&api);
    assert_eq!(before.rare.acceptance_date, None);

    ok(api.set_bill_acceptance(VoucherId(1), Some(date!(2026 - 10 - 09))));
    let mut wanted = before.clone();
    wanted.rare.acceptance_date = Some(date!(2026 - 10 - 09));
    assert_eq!(stored(&api), wanted);

    ok(api.set_bill_acceptance(VoucherId(1), None));
    assert_eq!(stored(&api), before);
}

#[test]
fn a_voucher_that_is_no_suppliers_bill_takes_no_day_of_acceptance() {
    let (_dir, mut api) = company_file();
    let mut payment = bill();
    payment.type_id = s23_fixture::vtype(BaseVoucherKind::Payment);
    payment.rare.acceptance_date = Some(date!(2026 - 10 - 09));
    assert!(api.execute(Command::PostVoucher(payment)).is_err());
}
