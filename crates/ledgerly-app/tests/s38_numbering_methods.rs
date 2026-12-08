//! Round s38: the numbering page's other methods, Automatic (Manual Override) and Multi-User Auto.
//!
//! Source: help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-07.
//! Automatic (Manual Override): "automate the number for vouchers, and manually override the
//! automated number, if required"; "if the voucher is auto-numbered as 10, and you want to skip
//! voucher numbers 11 to 20 ... The next voucher number that appears prefilled will be 22";
//! "Skipped voucher numbers can be used whenever you want by manually changing the number."
//! Multi-User Auto: the number "appears as 1<Auto>" on every computer until saved, and "1<Auto>
//! will be saved as 1 in the data". Renumber Vouchers and Retain Original Voucher No. are given
//! under the Automatic method only, so neither new method renumbers on deletion.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Clock, Date, VoucherId, VoucherTypeId};
use ledgerly_model::{
    BaseVoucherKind, Books, NumberingMethod, Renumbering, RestartPeriod, Voucher, VoucherType,
};
use time::OffsetDateTime;

fn sample(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap().clone()
}

/// A new journal type "Adjustment Journal" numbered by `method`, bare counters from `start`, no
/// restart, set to Renumber Vouchers. Returns its id.
fn journal_type(api: &mut Api, method: NumberingMethod, start: u64) -> VoucherTypeId {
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
        renumber: Renumbering::Renumber,
        ..journal
    };
    new.numbering.method = method;
    new.numbering.prefix.clear();
    new.numbering.suffix.clear();
    new.numbering.width = 0;
    new.numbering.start = start;
    new.numbering.restart = RestartPeriod::Never;
    let _created = api
        .execute(Command::CreateVoucherType(new))
        .unwrap()
        .value()
        .unwrap();
    books(api)
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == "Adjustment Journal")
        .unwrap()
        .id
}

/// A copy of the sample's newest journal (after its lock date), as a new voucher of type `id`.
fn draft(api: &Api, id: VoucherTypeId, number: Option<&str>) -> Voucher {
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
    v.number = number.map(Into::into);
    v.rare.series = None;
    v
}

fn post(api: &mut Api, id: VoucherTypeId, number: Option<&str>) -> Result<(), ApiError> {
    let v = draft(api, id, number);
    api.execute(Command::PostVoucher(v)).map(|o| {
        let _posted = o.value().expect("the post was refused");
    })
}

fn numbers(api: &Api, id: VoucherTypeId) -> Vec<String> {
    books(api)
        .vouchers
        .values()
        .filter(|v| v.type_id == id)
        .map(|v| v.number.as_deref().unwrap_or_default().to_owned())
        .collect()
}

fn next(api: &Api, id: VoucherTypeId) -> Option<String> {
    let date: Date = draft(api, id, None).date;
    api.next_voucher_number(id, date).unwrap().value().unwrap()
}

#[test]
fn manual_override_prefills_the_next_number_and_keeps_a_typed_one() {
    // derived (use-voucher-numbering-methods): auto-numbered 10, 11 to 20 skipped by typing 21,
    // the next prefilled number is 22; a skipped number can be typed later.
    let mut api = sample("s38_override.ledgerly");
    let id = journal_type(&mut api, NumberingMethod::AutomaticManualOverride, 10);
    assert_eq!(next(&api, id).as_deref(), Some("10"));
    post(&mut api, id, None).unwrap();
    assert_eq!(next(&api, id).as_deref(), Some("11"));
    post(&mut api, id, Some("21")).unwrap();
    assert_eq!(next(&api, id).as_deref(), Some("22"));
    post(&mut api, id, None).unwrap();
    post(&mut api, id, Some("15")).unwrap();
    assert_eq!(numbers(&api, id), ["10", "21", "22", "15"]);
    // A number already in the type is refused (Prevent creating duplicate Voucher Nos, kept on).
    let err = post(&mut api, id, Some("21")).unwrap_err();
    assert!(err.to_string().contains("21"), "{err}");
}

#[test]
fn multi_user_auto_saves_the_next_number_whatever_the_screen_showed() {
    // derived (use-voucher-numbering-methods): every computer shows "1<Auto>" and the number is
    // given when the voucher is saved, so a number another computer took first is no refusal.
    let mut api = sample("s38_multi.ledgerly");
    let id = journal_type(&mut api, NumberingMethod::MultiUserAuto, 1);
    assert_eq!(next(&api, id).as_deref(), Some("1"));
    post(&mut api, id, None).unwrap();
    // The screen still shows 1 (another computer saved first); the save takes 2.
    let v = draft(&api, id, None);
    let _posted = api
        .execute_shown(Command::PostVoucher(v), Some("1"))
        .unwrap()
        .value()
        .unwrap();
    assert_eq!(numbers(&api, id), ["1", "2"]);
}

#[test]
fn only_the_automatic_method_renumbers_on_deletion() {
    // derived (use-voucher-numbering-methods): Renumber Vouchers is an option of the Automatic
    // method; a Manual Override type deleting 2 of 1, 2, 3 keeps 1, 3.
    for method in [
        NumberingMethod::AutomaticManualOverride,
        NumberingMethod::MultiUserAuto,
    ] {
        let mut api = sample(&format!("s38_delete_{method:?}.ledgerly"));
        let id = journal_type(&mut api, method, 1);
        for _ in 0..3 {
            post(&mut api, id, None).unwrap();
        }
        let two = books(&api)
            .vouchers
            .values()
            .find(|v| v.type_id == id && v.number.as_deref() == Some("2"))
            .unwrap()
            .id;
        let _deleted = api
            .execute(Command::DeleteVoucher(two))
            .unwrap()
            .value()
            .unwrap();
        assert_eq!(numbers(&api, id), ["1", "3"], "{method:?}");
    }
}

#[test]
fn masters_offers_both_methods_with_the_numbering_rows_but_no_deletion_choice() {
    // derived (use-voucher-numbering-methods): the method list is Automatic, Automatic (Manual
    // Override), Manual, Multi-user Auto and None; the additional numbering details are not
    // available for Manual or None only; Renumber/Retain sits under Automatic.
    use ledgerly_app::screens::masters::{MasterDraft, MasterKind, MasterRef, MastersScreen};
    let api = sample("s38_masters.ledgerly");
    let b = books(&api);
    let payment = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .clone();
    assert_eq!(
        ledgerly_app::screens::masters::NUMBERING_METHODS,
        [
            NumberingMethod::Automatic,
            NumberingMethod::AutomaticManualOverride,
            NumberingMethod::Manual,
            NumberingMethod::MultiUserAuto,
            NumberingMethod::None,
        ]
    );
    let mut s = MastersScreen::with_kind(MasterKind::VoucherType);
    s.select(MasterRef {
        kind: MasterKind::VoucherType,
        id: payment.id.0,
    });
    s.begin_alter(&b).unwrap();
    let Some(MasterDraft::VoucherType(d)) = s.draft_mut() else {
        panic!("the voucher type form did not open");
    };
    for method in [
        NumberingMethod::AutomaticManualOverride,
        NumberingMethod::MultiUserAuto,
    ] {
        d.method = method;
        assert!(d.shows_numbering_details(), "{method:?}");
        assert!(!d.shows_renumbering(), "{method:?}");
    }
}
