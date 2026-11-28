//! S23: Setup makes a composition company.
//!
//! Provenance: `derived` from help.tallysolutions.com/set-up-gst-details-in-company/ (read
//! 2026-11-28): the GST details have a "Registration Type" to "Choose Regular, Composition";
//! help.tallysolutions.com/tally-prime/india-gst-composition/setup-tallyprime-for-gst-composition/
//! (read 2026-11-28): set the registration type to Composition. The category is the one declared
//! in FORM GST CMP-02 Table 5 (Notification 05/2026-Central Tax para 25); a composition taxpayer
//! is a registered person (CGST Act s.10(1)), so it needs a GSTIN.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{AiTier, CompositionCategory};
use ledgerly_app::screens::setup::form::{
    CompanyForm, as_composition, build_company, create_composition_company,
};
use ledgerly_core::{Clock, OffsetDateTime, Outcome, StateCode};
use ledgerly_model::{EntityKind, Features};
use time::macros::date;

fn form(gstin: &str) -> CompanyForm {
    CompanyForm {
        name: "Sahyadri Agro Implements".to_owned(),
        kind: EntityKind::Proprietorship,
        city: "Nashik".to_owned(),
        // A fictional GSTIN (fake PAN pattern) with its check character worked out.
        gstin: gstin.to_owned(),
        state: StateCode::new(27).unwrap(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
    }
}

#[test]
fn a_composition_company_is_made_with_its_registration_marked_and_its_category_stored() {
    let company = build_company(&form("27ZZZZZ0009Z1ZH"), Features::default()).unwrap();
    let company = as_composition(company).unwrap();
    assert!(company.registrations.iter().all(|r| r.composition));
    assert_eq!(company.registrations.len(), 1);
    let path =
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s23-composition.ledgerly");
    let _gone = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let (api, note) = create_composition_company(
        &path,
        &company,
        clock,
        AiTier::Off,
        CompositionCategory::Manufacturer,
    )
    .unwrap();
    assert_eq!(note, None);
    assert_eq!(
        api.composition_category().unwrap(),
        Outcome::Value(Some(CompositionCategory::Manufacturer))
    );
    // A composition company files no GSTR-1, so no filing frequency is stored.
    assert_eq!(api.gst_filing().unwrap(), None);
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books not loaded")
    };
    assert!(books.company.registrations.iter().all(|r| r.composition));
}

#[test]
fn a_composition_company_needs_a_gstin() {
    let company = build_company(&form(""), Features::default()).unwrap();
    let refused = as_composition(company).unwrap_err();
    assert!(refused.contains("GSTIN"), "{refused}");
}
