//! Round s37: Renumber Vouchers or Retain Original Voucher No. when a voucher is deleted.
//!
//! Source: help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-06. Renumber
//! Vouchers: "If the sequence is 1, 2, 3 and voucher 2 is deleted, the remaining vouchers are
//! renumbered as 1, 2"; it is the default when you "create a new company or a voucher type".
//! Retain Original Voucher No.: "Deleting voucher 2 from the sequence 1, 2, 3 will result in a
//! sequence of 1, 3." Insertion is not built (no voucher is inserted between others), so only
//! deletion is tested. A type stored before the option existed reads Retain, so books opened
//! after this round never renumber on their own.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, VoucherId, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Books, Renumbering, RestartPeriod, VoucherType};
use time::OffsetDateTime;

fn sample(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap().clone()
}

/// A new journal type "Adjustment Journal", numbered AJ/1, AJ/2, ... with no restart, set to
/// `renumber`, with three vouchers posted (copies of the sample's newest journal, which is after
/// the sample's lock date). Returns the type's id.
fn three_vouchers(api: &mut Api, renumber: Renumbering) -> VoucherTypeId {
    let b = books(api);
    let journal = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .clone();
    let mut new = VoucherType {
        id: VoucherTypeId(0),
        name: "Adjustment Journal".to_owned(),
        tally: None,
        renumber,
        ..journal.clone()
    };
    "AJ/".clone_into(&mut new.numbering.prefix);
    new.numbering.suffix.clear();
    new.numbering.width = 0;
    new.numbering.restart = RestartPeriod::Never;
    let _created = api
        .execute(Command::CreateVoucherType(new))
        .unwrap()
        .value()
        .unwrap();
    let b = books(api);
    let id = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == "Adjustment Journal")
        .unwrap()
        .id;
    for _ in 0..3 {
        post_one(api, id);
    }
    id
}

/// Posts one more voucher of type `id`, a copy of the newest voucher of a journal type.
fn post_one(api: &mut Api, id: VoucherTypeId) {
    let b = books(api);
    let mut v = b
        .vouchers
        .values()
        .filter(|v| {
            b.masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == BaseVoucherKind::Journal)
        })
        .max_by_key(|v| v.date)
        .unwrap()
        .clone();
    v.id = VoucherId(0);
    v.type_id = id;
    v.number = None;
    v.rare.series = None;
    let _posted = api
        .execute(Command::PostVoucher(v))
        .unwrap()
        .value()
        .unwrap();
}

/// The numbers of the type's vouchers, in id order.
fn numbers(api: &Api, id: VoucherTypeId) -> Vec<String> {
    books(api)
        .vouchers
        .values()
        .filter(|v| v.type_id == id)
        .map(|v| v.number.as_deref().unwrap_or_default().to_owned())
        .collect()
}

/// Deletes the type's voucher numbered `number`.
fn delete(api: &mut Api, id: VoucherTypeId, number: &str) {
    let v = books(api)
        .vouchers
        .values()
        .find(|v| v.type_id == id && v.number.as_deref() == Some(number))
        .unwrap()
        .id;
    let _deleted = api
        .execute(Command::DeleteVoucher(v))
        .unwrap()
        .value()
        .unwrap();
}

#[test]
fn renumber_vouchers_closes_the_gap_a_deleted_voucher_leaves() {
    // derived (use-voucher-numbering-methods): 1, 2, 3 with 2 deleted becomes 1, 2.
    let mut api = sample("s37_renumber_on.ledgerly");
    let id = three_vouchers(&mut api, Renumbering::Renumber);
    assert_eq!(numbers(&api, id), ["AJ/1", "AJ/2", "AJ/3"]);
    delete(&mut api, id, "AJ/2");
    assert_eq!(numbers(&api, id), ["AJ/1", "AJ/2"]);
    // The next voucher follows the closed sequence.
    post_one(&mut api, id);
    assert_eq!(numbers(&api, id), ["AJ/1", "AJ/2", "AJ/3"]);
}

#[test]
fn retain_original_voucher_no_leaves_the_gap() {
    // derived (use-voucher-numbering-methods): 1, 2, 3 with 2 deleted becomes 1, 3.
    let mut api = sample("s37_renumber_off.ledgerly");
    let id = three_vouchers(&mut api, Renumbering::Retain);
    delete(&mut api, id, "AJ/2");
    assert_eq!(numbers(&api, id), ["AJ/1", "AJ/3"]);
}

#[test]
fn a_new_company_s_types_renumber_and_a_stored_type_without_the_option_retains() {
    // derived (use-voucher-numbering-methods): Renumber Vouchers is the default when you "create
    // a new company or a voucher type". The sales-side types never renumber (they are never
    // deleted, CGST Rules rule 46(b) via invariant 7), so theirs stays Retain.
    let api = sample("s37_renumber_seed.ledgerly");
    let b = books(&api);
    for t in b.masters.voucher_types.values() {
        let want = if t.numbering.prevent_renumbering {
            Renumbering::Retain
        } else {
            Renumbering::Renumber
        };
        assert_eq!(t.renumber, want, "{}", t.name);
    }
    // A type written before round s37 has no such field and reads Retain.
    let payment = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap();
    let mut json = serde_json::to_value(payment).unwrap();
    let _gone = json.as_object_mut().unwrap().remove("renumber");
    let read: VoucherType = serde_json::from_value(json).unwrap();
    assert_eq!(read.renumber, Renumbering::Retain);
}

#[test]
fn renumbering_never_moves_a_voucher_in_the_locked_period() {
    // derived: renumbering alters the later vouchers' numbers, and an altered voucher in the
    // locked period is refused (spec section 5, invariant 8), so the delete is refused with the
    // reason instead of renumbering a locked voucher or leaving a gap the type says it closes.
    let mut api = sample("s37_renumber_lock.ledgerly");
    let id = three_vouchers(&mut api, Renumbering::Renumber);
    // AJ/3 is moved before the date the books are then locked to; AJ/2 stays after it.
    let b = books(&api);
    let mut third = b
        .vouchers
        .values()
        .find(|v| v.type_id == id && v.number.as_deref() == Some("AJ/3"))
        .unwrap()
        .clone();
    third.date = time::macros::date!(2026 - 11 - 05);
    let _altered = api
        .execute(Command::AlterVoucher(third))
        .unwrap()
        .value()
        .unwrap();
    let mut second = books(&api)
        .vouchers
        .values()
        .find(|v| v.type_id == id && v.number.as_deref() == Some("AJ/2"))
        .unwrap()
        .clone();
    second.date = time::macros::date!(2026 - 11 - 20);
    let _altered = api
        .execute(Command::AlterVoucher(second))
        .unwrap()
        .value()
        .unwrap();
    let _locked = api
        .execute(Command::LockPeriod(time::macros::date!(2026 - 11 - 10)))
        .unwrap();
    let v = books(&api)
        .vouchers
        .values()
        .find(|v| v.type_id == id && v.number.as_deref() == Some("AJ/2"))
        .unwrap()
        .id;
    let outcome = api.execute(Command::DeleteVoucher(v)).unwrap();
    assert!(outcome.value().is_none(), "the delete went through");
    assert_eq!(numbers(&api, id), ["AJ/1", "AJ/2", "AJ/3"]);
}

#[test]
fn masters_sets_renumber_or_retain_on_an_automatic_type() {
    // derived (use-voucher-numbering-methods): the choice is made on the type; Payment of a new
    // company starts at Renumber Vouchers, and setting Retain is what the altered type stores.
    use ledgerly_app::screens::masters::{
        MasterDraft, MasterKind, MasterRef, MasterRequest, MastersScreen,
    };
    use ledgerly_model::MasterSnapshot;
    let api = sample("s37_renumber_masters.ledgerly");
    let b = books(&api);
    let payment = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .clone();
    let mut s = MastersScreen::with_kind(MasterKind::VoucherType);
    s.select(MasterRef {
        kind: MasterKind::VoucherType,
        id: payment.id.0,
    });
    s.begin_alter(&b).unwrap();
    match s.draft_mut() {
        Some(MasterDraft::VoucherType(d)) => {
            assert_eq!(d.renumber, Renumbering::Renumber);
            assert!(d.shows_renumbering());
            d.renumber = Renumbering::Retain;
        }
        other => panic!("the voucher type form did not open: {other:?}"),
    }
    s.save(&b).unwrap();
    let want = VoucherType {
        renumber: Renumbering::Retain,
        ..payment
    };
    assert_eq!(
        s.take_requests(),
        vec![MasterRequest::Alter(MasterSnapshot::VoucherType(want))]
    );
}
