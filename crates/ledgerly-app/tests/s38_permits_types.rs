//! Round s38: with security control on, a voucher kind is offered while any of its active types
//! may be created, and the voucher type list leaves out the types the level may not create.
//!
//! derived: a security level allows or refuses creating each voucher type
//! (`Facility::VoucherType`, round s23); the menus only offer what can be saved. Before this
//! round a kind was hidden when its first active type was refused, even with another allowed.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{Api, Command};
use ledgerly_app::permits::{Refused, refused};
use ledgerly_app::screens::voucher_type_pick::{PickFor, VoucherTypePickScreen};
use ledgerly_core::{Clock, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Books, VoucherType};
use time::OffsetDateTime;

fn books_with_two_payment_types(name: &str) -> Books {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api: Api =
        ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let b = api.books().unwrap().value().unwrap().clone();
    let payment = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .clone();
    let mut petty = VoucherType {
        id: VoucherTypeId(0),
        name: "Petty Payment".to_owned(),
        tally: None,
        ..payment
    };
    "PP/".clone_into(&mut petty.numbering.prefix);
    let _created = api
        .execute(Command::CreateVoucherType(petty))
        .unwrap()
        .value()
        .unwrap();
    api.books().unwrap().value().unwrap().clone()
}

fn id_of(b: &Books, name: &str) -> VoucherTypeId {
    b.masters
        .voucher_types
        .values()
        .find(|t| t.name == name)
        .unwrap()
        .id
}

#[test]
fn a_kind_stays_offered_while_one_of_its_types_is_allowed() {
    let b = books_with_two_payment_types("s38_permits_kind.ledgerly");
    let (first, petty) = (id_of(&b, "Payment"), id_of(&b, "Petty Payment"));
    // The level refuses the first Payment type only.
    let r: Refused = refused(&b, |t| t != first);
    assert!(!r.kinds.contains(&BaseVoucherKind::Payment), "{r:?}");
    assert!(
        r.types.contains(&first) && !r.types.contains(&petty),
        "{r:?}"
    );
    // Refusing both hides the kind.
    let r = refused(&b, |t| t != first && t != petty);
    assert!(r.kinds.contains(&BaseVoucherKind::Payment), "{r:?}");
}

#[test]
fn the_type_list_leaves_out_a_refused_type() {
    let b = books_with_two_payment_types("s38_permits_pick.ledgerly");
    let first = id_of(&b, "Payment");
    ledgerly_app::permits::set_refused(refused(&b, |t| t != first));
    let pick = VoucherTypePickScreen::new(&b, PickFor::Kind(BaseVoucherKind::Payment));
    let names: Vec<&str> = pick.shown().iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Petty Payment"]);
    ledgerly_app::permits::set_refused(Refused::default());
    let pick = VoucherTypePickScreen::new(&b, PickFor::Kind(BaseVoucherKind::Payment));
    assert_eq!(pick.shown().len(), 2);
}
