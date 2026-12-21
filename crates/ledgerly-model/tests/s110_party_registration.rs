//! Round s110: the registration of a party on a day.
//!
//! Provenance: derived. "you can specify the Effective Date for any change in the party details"
//! (<https://help.tallysolutions.com/tally-prime/gst-master-setup/india-gst-start-using-gst-compliance-tally/>,
//! read 2026-12-21): a change is in force from its own first day, and the day before it is not.
//! The GSTINs are made up; their last character is the one `gstin_check_character` gives.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::borrow::Cow;

use ledgerly_core::{Date, Gstin, StateCode, gstin_check_character};
use ledgerly_model::party_registration::PartyRegistration;
use ledgerly_model::{Address, PartyDetails, RegistrationType};
use time::macros::date;

fn gstin(first14: &str) -> Gstin {
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

fn state(code: u8) -> Option<StateCode> {
    StateCode::new(code).ok()
}

fn change(
    from: Date,
    registration: RegistrationType,
    number: Option<&str>,
    code: u8,
) -> PartyRegistration {
    PartyRegistration {
        from,
        registration,
        gstin: number.map(gstin),
        uin: None,
        state: state(code),
        address: None,
    }
}

/// A Karnataka customer, unregistered from the beginning, with `changes`.
fn party(changes: Vec<PartyRegistration>) -> PartyDetails {
    PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        pan: None,
        state: state(29),
        address: Address {
            lines: vec!["7 Buyer Lane".to_owned()],
            pincode: Some("560001".to_owned()),
            state: state(29),
            country: "India".to_owned(),
        },
        price_level: Some("Retail".to_owned()),
        uin: None,
        ecommerce_operator: None,
        registration_changes: changes,
    }
}

const KA: &str = "29FGHIJ5678K1Z";
const MH: &str = "27FGHIJ5678K1Z";

// Registered from 15 October 2026, cancelled from 1 February 2027.
#[test]
fn each_day_has_the_registration_in_force_on_it() {
    let p = party(vec![
        change(
            date!(2026 - 10 - 15),
            RegistrationType::Regular,
            Some(KA),
            29,
        ),
        change(
            date!(2027 - 02 - 01),
            RegistrationType::Unregistered,
            None,
            29,
        ),
    ]);
    assert_eq!(p.changes_problem(), None);
    for (day, registration, number) in [
        (date!(2020 - 01 - 01), RegistrationType::Unregistered, None),
        (date!(2026 - 10 - 14), RegistrationType::Unregistered, None),
        (date!(2026 - 10 - 15), RegistrationType::Regular, Some(KA)),
        (date!(2027 - 01 - 31), RegistrationType::Regular, Some(KA)),
        (date!(2027 - 02 - 01), RegistrationType::Unregistered, None),
    ] {
        let on = p.on(day);
        assert_eq!(on.registration, registration, "{day}");
        assert_eq!(on.gstin, number.map(gstin), "{day}");
        // What is not the registration stays: the price level and the address in the same State.
        assert_eq!(on.price_level.as_deref(), Some("Retail"), "{day}");
        assert_eq!(on.address, p.address, "{day}");
    }
    assert_eq!(p.latest().registration, RegistrationType::Unregistered);
    assert_eq!(p.gstins().cloned().collect::<Vec<_>>(), vec![gstin(KA)]);
}

// A record with no changes is in force on every day, and is stored as it was before this round.
#[test]
fn an_old_record_is_in_force_from_the_beginning_and_keeps_its_bytes() {
    let p = party(Vec::new());
    assert!(matches!(p.on(date!(2017 - 07 - 01)), Cow::Borrowed(_)));
    let text = serde_json::to_string(&p).unwrap();
    assert!(!text.contains("registration_changes"), "{text}");
    assert_eq!(serde_json::from_str::<PartyDetails>(&text).unwrap(), p);
}

#[test]
fn a_dated_record_reads_back() {
    let p = party(vec![change(
        date!(2026 - 10 - 15),
        RegistrationType::Regular,
        Some(KA),
        29,
    )]);
    let text = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<PartyDetails>(&text).unwrap(), p);
}

// Moved to Maharashtra: the Karnataka address is not the new registration's, so with none given
// there is none, and with one given that one is used, from the day of the move.
#[test]
fn an_address_in_the_old_state_is_not_carried_to_the_new_one() {
    let mut moved = change(
        date!(2026 - 10 - 15),
        RegistrationType::Regular,
        Some(MH),
        27,
    );
    let bare = party(vec![moved.clone()]);
    let on = bare.on(date!(2026 - 10 - 15));
    assert_eq!(on.state, state(27));
    assert_eq!(on.address.state, state(27));
    assert_eq!(on.address.lines, Vec::<String>::new());
    assert_eq!(on.address.pincode, None);

    let address = Address {
        lines: vec!["1 New Road".to_owned()],
        pincode: Some("400001".to_owned()),
        state: state(27),
        country: "India".to_owned(),
    };
    moved.address = Some(address.clone());
    let full = party(vec![moved]);
    assert_eq!(full.on(date!(2026 - 10 - 15)).address, address);
    assert_eq!(full.on(date!(2026 - 10 - 14)).address, full.address);
}

// Two changes of one day; a registered party with no GSTIN; a State that is not the GSTIN's; a
// GSTIN of another PAN (characters 3 to 12), which is another person; a party that goes abroad.
#[test]
fn changes_that_cannot_be_kept_are_refused_in_words() {
    let day = date!(2026 - 10 - 15);
    let registered = change(day, RegistrationType::Regular, Some(KA), 29);
    let later = date!(2026 - 12 - 01);
    for (changes, word) in [
        (
            vec![registered.clone(), registered.clone()],
            "one for a day",
        ),
        (
            vec![change(day, RegistrationType::Regular, None, 29)],
            "needs its GSTIN",
        ),
        (
            vec![change(day, RegistrationType::Regular, Some(KA), 27)],
            "State",
        ),
        (
            vec![
                registered,
                change(later, RegistrationType::Regular, Some("29ABCDE1234F1Z"), 29),
            ],
            "two persons",
        ),
        (
            vec![change(day, RegistrationType::Overseas, None, 29)],
            "another country",
        ),
    ] {
        let why = party(changes).changes_problem().unwrap();
        assert!(why.contains(word), "{why}");
    }
}
