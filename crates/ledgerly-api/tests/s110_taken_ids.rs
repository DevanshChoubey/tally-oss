//! Round s110: a new ledger or voucher does not take over what was recorded of a deleted one.
//!
//! provenance: derived. The MSMED facts, a transporter's declaration and a reading that two
//! payments are no duplicate are each stated by the user of one ledger or voucher; nothing was
//! stated of the new one.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, CreatedId};
use ledgerly_core::LedgerId;
use ledgerly_model::{EnterpriseClass, MsmeFact, MsmeHistory, ReservedGroup};
use s23_fixture::{company_file, ok, plain};
use time::macros::date;

/// Creates a creditor as the screen does, with no id of its own, and returns the one it was given.
fn creditor(api: &mut Api, name: &str) -> LedgerId {
    let ledger = plain(LedgerId(0), name, ReservedGroup::SundryCreditors);
    match ok(api.execute(Command::CreateLedger(ledger))).created {
        Some(CreatedId::Ledger(id)) => id,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_new_supplier_is_not_the_deleted_ones_micro_enterprise() {
    let (dir, mut api) = company_file();
    let old = creditor(&mut api, "Old Supplier");
    let micro = MsmeHistory::new(vec![MsmeFact {
        from: date!(2026 - 04 - 01),
        class: EnterpriseClass::Micro,
        udyam: Some("UDYAM-KR-00-0000001".to_owned()),
        trader: Some(false),
        agreed_days: Some(30),
    }])
    .unwrap();
    ok(api.set_msme_supplier(old, &micro));
    ok(api.execute(Command::DeleteLedger(old)));
    let new = creditor(&mut api, "New Supplier");
    assert_ne!(new, old);
    assert_eq!(api.msme_suppliers().unwrap().get(&new), None);

    // The same after the file is closed and opened between the two.
    ok(api.execute(Command::DeleteLedger(new)));
    let path = dir.path().join("company.ledgerly");
    drop(api);
    let mut api = Api::open(&path).unwrap();
    let third = creditor(&mut api, "Third Supplier");
    assert!(third != old && third != new, "{third:?}");
    drop(dir);
}
