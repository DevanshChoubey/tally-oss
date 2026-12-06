//! Round s35: a voucher type is altered from Masters, for its "Print voucher after saving" option
//! (help.tallysolutions.com/voucher-types-tally/, read 2026-12-06: the option opens the Voucher
//! Printing screen for the voucher "once it is saved"). Mock state `masters.voucher-type-alter`.
//! Numbering is not built here yet (PARITY-GAPS FIX), so only the option changes; creating and deleting a
//! voucher type stay refused (`u6_masters::unsupported_cases_say_so`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::masters::{
    MasterDraft, MasterKind, MasterRef, MasterRequest, MastersScreen,
};
use ledgerly_core::Clock;
use ledgerly_model::{BaseVoucherKind, Books, MasterSnapshot, VoucherType};
use time::OffsetDateTime;

fn sample(name: &str) -> (Api, PathBuf) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    (api, path)
}

fn journal_type(books: &Books) -> VoucherType {
    books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .clone()
}

#[test]
fn altering_a_voucher_type_sends_only_the_print_after_saving_option() {
    // derived: the form shows the stored type and changes the one option; the type sent back is
    // the stored one with the option on, everything else as stored.
    let (api, _path) = sample("s35_vt_alter_form.ledgerly");
    let books = api.books().unwrap().value().unwrap().clone();
    let stored = journal_type(&books);
    assert!(!stored.print_after_save, "the option starts off");
    let mut s = MastersScreen::with_kind(MasterKind::VoucherType);
    s.select(MasterRef {
        kind: MasterKind::VoucherType,
        id: stored.id.0,
    });
    s.begin_alter(&books).unwrap();
    match s.draft_mut() {
        Some(MasterDraft::VoucherType(d)) => {
            assert!(!d.print_after_save);
            d.print_after_save = true;
        }
        other => panic!("the voucher type form did not open: {other:?}"),
    }
    s.save(&books).unwrap();
    let sent = s.take_requests();
    let want = VoucherType {
        print_after_save: true,
        ..stored
    };
    assert_eq!(
        sent,
        vec![MasterRequest::Alter(MasterSnapshot::VoucherType(want))]
    );
}

#[test]
fn the_option_is_kept_when_the_company_is_opened_again() {
    // derived: an altered type is stored with the option; reopening the file reads it back on.
    let (mut api, path) = sample("s35_vt_alter_kept.ledgerly");
    let before = api.books().unwrap().value().unwrap().clone();
    let mut vt = journal_type(&before);
    vt.print_after_save = true;
    let _altered = api
        .execute(Command::AlterVoucherType(vt.clone()))
        .unwrap()
        .value()
        .unwrap();
    drop(api);
    let again = Api::open(&path).unwrap();
    let books = again.books().unwrap().value().unwrap().clone();
    assert_eq!(books.masters.voucher_types.get(&vt.id), Some(&vt));
}
