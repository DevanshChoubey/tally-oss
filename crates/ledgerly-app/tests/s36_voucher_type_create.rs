//! Round s36: voucher types are created in Masters and their numbering is altered there.
//!
//! Sources, both read 2026-12-06:
//! - help.tallysolutions.com/voucher-types-tally/: a new type is a Name and "Select type of
//!   voucher", and "the new voucher type will inherit all the properties of the selected voucher
//!   type".
//! - help.tallysolutions.com/use-voucher-numbering-methods/: the numbering methods include
//!   Automatic, Manual and None; the additional numbering details (prefix, suffix, width,
//!   restart) are "not available for Manual or None"; a width of 4 gives numbers like 0001.
//!
//! Mock states `masters.voucher-type-create`, `masters.voucher-type-alter` and
//! `masters.voucher-type-manual`. Deleting a voucher type is on neither page and stays refused
//! (`u6_masters::unsupported_cases_say_so`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::masters::{
    MasterDraft, MasterError, MasterKind, MasterRef, MasterRequest, MastersScreen,
};
use ledgerly_core::{Clock, VoucherId, VoucherTypeId};
use ledgerly_model::{
    BaseVoucherKind, Books, MasterSnapshot, NumberingMethod, RestartPeriod, VoucherType,
};
use time::OffsetDateTime;

fn sample(name: &str) -> (Api, PathBuf) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    (api, path)
}

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap().clone()
}

fn type_of(books: &Books, base: BaseVoucherKind) -> VoucherType {
    books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
        .unwrap()
        .clone()
}

fn alter_form(books: &Books, id: VoucherTypeId) -> MastersScreen {
    let mut s = MastersScreen::with_kind(MasterKind::VoucherType);
    s.select(MasterRef {
        kind: MasterKind::VoucherType,
        id: id.0,
    });
    s.begin_alter(books).unwrap();
    s
}

#[test]
fn a_new_voucher_type_copies_the_type_of_voucher_it_is_made_from() {
    // derived (voucher-types-tally): the new type inherits all the properties of the selected
    // type, so what is sent is that type with the new name, a new id (0, given by the API) and
    // no link to the parent's record in an imported file.
    let (api, _path) = sample("s36_vt_create_form.ledgerly");
    let b = books(&api);
    let parent = type_of(&b, BaseVoucherKind::Journal);
    let mut s = MastersScreen::with_kind(MasterKind::VoucherType);
    s.begin_create(&b).unwrap();
    match s.draft_mut() {
        Some(MasterDraft::VoucherType(d)) => {
            d.name = "Adjustment Journal".to_owned();
            d.inherit(&parent);
        }
        other => panic!("the voucher type form did not open: {other:?}"),
    }
    s.save(&b).unwrap();
    let want = VoucherType {
        id: VoucherTypeId(0),
        name: "Adjustment Journal".to_owned(),
        tally: None,
        ..parent
    };
    assert_eq!(
        s.take_requests(),
        vec![MasterRequest::Create(MasterSnapshot::VoucherType(want))]
    );
}

#[test]
fn a_new_type_needs_a_type_of_voucher_and_a_free_name() {
    // derived: "Select type of voucher" is the step that gives the type its behaviour, so a form
    // without it is refused; a name already used by another type is refused as for other masters.
    let (api, _path) = sample("s36_vt_create_refused.ledgerly");
    let b = books(&api);
    let mut s = MastersScreen::with_kind(MasterKind::VoucherType);
    s.begin_create(&b).unwrap();
    if let Some(MasterDraft::VoucherType(d)) = s.draft_mut() {
        d.name = "Adjustment Journal".to_owned();
    }
    assert!(matches!(s.save(&b), Err(MasterError::Invalid { .. })));
    let journal = type_of(&b, BaseVoucherKind::Journal);
    if let Some(MasterDraft::VoucherType(d)) = s.draft_mut() {
        d.name = journal.name.to_uppercase();
        d.inherit(&journal);
    }
    assert!(matches!(s.save(&b), Err(MasterError::NameTaken { .. })));
    assert_eq!(s.take_requests(), Vec::new());
}

#[test]
fn numbering_is_altered_from_the_form() {
    // derived (use-voucher-numbering-methods): method, prefix, suffix, width and restart are the
    // numbering of a type; the type sent back is the stored one with those changed.
    let (api, _path) = sample("s36_vt_numbering_form.ledgerly");
    let b = books(&api);
    let stored = type_of(&b, BaseVoucherKind::Journal);
    let mut s = alter_form(&b, stored.id);
    match s.draft_mut() {
        Some(MasterDraft::VoucherType(d)) => {
            d.abbreviation = "Adj".to_owned();
            d.method = NumberingMethod::Automatic;
            d.prefix = "JV/".to_owned();
            d.suffix = "/A".to_owned();
            d.width = "4".to_owned();
            d.restart = RestartPeriod::Monthly;
        }
        other => panic!("the voucher type form did not open: {other:?}"),
    }
    s.save(&b).unwrap();
    let mut want = stored;
    want.abbreviation = "Adj".to_owned();
    want.numbering.method = NumberingMethod::Automatic;
    want.numbering.prefix = "JV/".to_owned();
    want.numbering.suffix = "/A".to_owned();
    want.numbering.width = 4;
    want.numbering.restart = RestartPeriod::Monthly;
    assert_eq!(
        s.take_requests(),
        vec![MasterRequest::Alter(MasterSnapshot::VoucherType(want))]
    );
}

#[test]
fn a_width_that_is_not_a_small_number_is_refused() {
    // derived: the width is a count of digits; text or a number past what fits is refused, never
    // read as 0.
    let (api, _path) = sample("s36_vt_width.ledgerly");
    let b = books(&api);
    let stored = type_of(&b, BaseVoucherKind::Journal);
    for bad in ["four", "-1", "300"] {
        let mut s = alter_form(&b, stored.id);
        if let Some(MasterDraft::VoucherType(d)) = s.draft_mut() {
            d.width = bad.to_owned();
        }
        assert!(
            matches!(s.save(&b), Err(MasterError::Invalid { .. })),
            "width {bad} was accepted"
        );
    }
}

#[test]
fn the_details_rows_are_for_automatic_numbering_only() {
    // derived (use-voucher-numbering-methods): the additional numbering details are not
    // available for Manual or None.
    let (api, _path) = sample("s36_vt_details_rows.ledgerly");
    let b = books(&api);
    let stored = type_of(&b, BaseVoucherKind::Journal);
    let mut s = alter_form(&b, stored.id);
    let Some(MasterDraft::VoucherType(d)) = s.draft_mut() else {
        panic!("the voucher type form did not open");
    };
    d.method = NumberingMethod::Automatic;
    assert!(d.shows_numbering_details());
    d.method = NumberingMethod::Manual;
    assert!(!d.shows_numbering_details());
    d.method = NumberingMethod::None;
    assert!(!d.shows_numbering_details());
}

#[test]
fn a_created_type_numbers_its_vouchers_in_its_own_series() {
    // derived: the engine's number is prefix + counter zero-padded to the width + suffix
    // (use-voucher-numbering-methods: width 4 gives 0001); a new type has no vouchers yet, so its
    // first voucher is counter 1: "AJ/001".
    let (mut api, _path) = sample("s36_vt_create_post.ledgerly");
    let b = books(&api);
    let parent = type_of(&b, BaseVoucherKind::Journal);
    let mut s = MastersScreen::with_kind(MasterKind::VoucherType);
    s.begin_create(&b).unwrap();
    if let Some(MasterDraft::VoucherType(d)) = s.draft_mut() {
        d.name = "Adjustment Journal".to_owned();
        d.inherit(&parent);
        d.method = NumberingMethod::Automatic;
        d.prefix = "AJ/".to_owned();
        d.suffix = String::new();
        d.width = "3".to_owned();
        d.restart = RestartPeriod::Yearly;
    }
    s.save(&b).unwrap();
    let Some(MasterRequest::Create(MasterSnapshot::VoucherType(vt))) =
        s.take_requests().into_iter().next()
    else {
        panic!("no create request");
    };
    let _created = api
        .execute(Command::CreateVoucherType(vt))
        .unwrap()
        .value()
        .unwrap();
    let b = books(&api);
    let new_type = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == "Adjustment Journal")
        .unwrap()
        .clone();
    let mut v = b
        .vouchers
        .values()
        .filter(|v| v.type_id == parent.id)
        .max_by_key(|v| v.date)
        .unwrap()
        .clone();
    // The sample's books are locked to 31 October; its newest journal is after that.
    v.id = VoucherId(0);
    v.type_id = new_type.id;
    v.number = None;
    v.rare.series = None;
    let _posted = api
        .execute(Command::PostVoucher(v))
        .unwrap()
        .value()
        .unwrap();
    let b = books(&api);
    let numbers: Vec<_> = b
        .vouchers
        .values()
        .filter(|v| v.type_id == new_type.id)
        .map(|v| v.number.as_deref().map(str::to_owned))
        .collect();
    assert_eq!(numbers, vec![Some("AJ/001".to_owned())]);
}

#[test]
fn a_gst_company_s_sales_type_keeps_a_number() {
    // derived: a tax invoice is "serially numbered not exceeding sixteen characters, in one or
    // multiple series" (CGST Rules 2017, rule 46(b), as the CBIC sectoral FAQ, Food Processing
    // Q10(vii), states it; read 2026-12-06), so the Sales type of a GST company cannot be set to
    // no numbering, from Masters or a create; Manual stays allowed (each invoice is typed).
    let (mut api, _path) = sample("s36_vt_sales_none.ledgerly");
    let b = books(&api);
    assert!(b.company.features.gst, "the sample is a GST company");
    let mut sales = type_of(&b, BaseVoucherKind::Sales);
    sales.numbering.method = NumberingMethod::None;
    assert!(
        api.execute(Command::AlterVoucherType(sales.clone()))
            .is_err()
    );
    let copy = VoucherType {
        id: VoucherTypeId(0),
        name: "Counter Sales".to_owned(),
        tally: None,
        ..sales.clone()
    };
    assert!(api.execute(Command::CreateVoucherType(copy)).is_err());
    sales.numbering.method = NumberingMethod::Manual;
    let _altered = api
        .execute(Command::AlterVoucherType(sales))
        .unwrap()
        .value()
        .unwrap();
}
