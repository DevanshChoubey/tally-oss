//! Round s110: a voucher records which of the company's GSTINs it belongs to.
//!
//! provenance: derived. CGST Act s.25(4): each registration of one person is a distinct person
//! (read 2026-12-21), so with several nothing but the user's own statement tells which one a
//! voucher belongs to; with one there is nothing to tell. The GSTINs are made up on one made-up
//! PAN with valid check characters.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{CompanyId, Gstin, StateCode, VoucherId, VoucherTypeId};
use ledgerly_model::voucher_registration::voucher_name;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GstRegistration, NegativeStockPolicy,
    RegistrationError, Voucher, VoucherMode, VoucherRare, VoucherStatus, numbered_per_registration,
    registration_for, registrations_for,
};
use time::macros::date;

const MH: &str = "27ABCDE1234F1Z0";
const KA: &str = "29ABCDE1234F1ZW";
const TN: &str = "33ABCDE1234F1Z7";

fn gstin(text: &str) -> Gstin {
    Gstin::parse(text).unwrap()
}

fn company(gstins: &[&str]) -> Company {
    Company {
        id: CompanyId(1),
        name: "Two States Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: gstins
            .iter()
            .map(|g| GstRegistration {
                gstin: gstin(g),
                state: gstin(g).state().unwrap(),
                effective_from: date!(2026 - 04 - 01),
                composition: false,
                type_changes: Vec::new(),
                address: None,
            })
            .collect(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Allow,
        ineligible_itc_default: None,
        keyboard_preset: None,
    }
}

fn sale(recorded: Option<&str>) -> Voucher {
    let mut rare = VoucherRare::new();
    if let Some(text) = recorded {
        rare.gst_registration = Some(gstin(text));
    }
    Voucher {
        id: VoucherId(7),
        type_id: VoucherTypeId(1),
        number: Some("S/0001".to_owned().into()),
        rare,
        date: date!(2026 - 10 - 05),
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

#[test]
fn the_only_registration_is_the_answer_when_none_is_recorded() {
    let c = company(&[MH]);
    assert_eq!(registration_for(&c, &sale(None)).unwrap().gstin, gstin(MH));
    assert_eq!(registrations_for(&c, &sale(None)).unwrap(), c.registrations);
}

#[test]
fn a_recorded_registration_is_the_answer_among_several() {
    let c = company(&[MH, KA]);
    let found = registration_for(&c, &sale(Some(KA))).unwrap();
    assert_eq!(
        (found.gstin.as_str(), found.state),
        (KA, StateCode::new(29).unwrap()),
        "the second one, with its own State"
    );
}

#[test]
fn several_and_none_recorded_is_refused_naming_the_voucher() {
    let c = company(&[MH, KA]);
    let e = registration_for(&c, &sale(None)).unwrap_err();
    assert!(matches!(e, RegistrationError::NotRecorded { .. }), "{e:?}");
    assert!(e.to_string().contains("voucher S/0001 of"), "{e}");
    assert!(e.to_string().contains("several GSTINs"), "{e}");
    assert!(registrations_for(&c, &sale(None)).is_err());
}

#[test]
fn a_gstin_the_company_does_not_hold_is_refused_even_with_one_registration() {
    for held in [vec![], vec![MH], vec![MH, KA]] {
        let c = company(&held);
        let e = registration_for(&c, &sale(Some(TN))).unwrap_err();
        assert!(matches!(e, RegistrationError::NotHeld { .. }), "{e:?}");
        assert!(e.to_string().contains(TN), "{e}");
    }
}

#[test]
fn an_unregistered_company_has_none() {
    let c = company(&[]);
    assert_eq!(
        registration_for(&c, &sale(None)),
        Err(RegistrationError::Unregistered)
    );
    assert_eq!(registrations_for(&c, &sale(None)), Ok(&[][..]));
}

#[test]
fn a_voucher_without_one_is_stored_as_before_and_an_old_one_reads_as_none() {
    let v = sale(None);
    let json = serde_json::to_value(&v).unwrap();
    assert!(json.get("gst_registration").is_none(), "{json}");
    assert_eq!(serde_json::from_value::<Voucher>(json).unwrap(), v);
    assert!(!format!("{v:?}").contains("gst_registration"));
}

#[test]
fn a_recorded_registration_is_stored_and_read_back() {
    let v = sale(Some(KA));
    let json = serde_json::to_value(&v).unwrap();
    assert_eq!(json["gst_registration"], KA);
    assert_eq!(serde_json::from_value::<Voucher>(json).unwrap(), v);
}

#[test]
fn only_documents_the_registered_person_issues_are_numbered_for_each() {
    // Rule 46(b) invoice, Rule 53(1)(d) credit and debit note, Rule 55(1) delivery challan.
    for kind in [
        BaseVoucherKind::Sales,
        BaseVoucherKind::CreditNote,
        BaseVoucherKind::DebitNote,
        BaseVoucherKind::DeliveryNote,
    ] {
        assert!(numbered_per_registration(kind), "{kind:?}");
    }
    for kind in [
        BaseVoucherKind::Purchase,
        BaseVoucherKind::Payment,
        BaseVoucherKind::Receipt,
        BaseVoucherKind::Journal,
        BaseVoucherKind::SalesOrder,
    ] {
        assert!(!numbered_per_registration(kind), "{kind:?}");
    }
}

#[test]
fn a_voucher_being_entered_is_not_named_by_an_id() {
    // derived: one not saved yet has neither a number nor an id (id 0 until the engine gives it one),
    // so the message says "this voucher" (round s111, seen on the sales invoice screen).
    let mut v = sale(None);
    v.number = None;
    v.id = VoucherId(0);
    let named = voucher_name(&v);
    assert_eq!(named, format!("this voucher of {}", v.date));
}
