//! S26 cp8: the deductor's other income tax details, which the help's payroll statutory settings
//! list in its income tax section, recorded with the company's TDS details.
//!
//! provenance: derived from <https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>
//! (read 2026-11-30): the income tax section has the TAN, the TAN registration number, the
//! income tax circle/ward, the deductor type, the deductor branch/division, the name of the
//! person responsible, that person's "Son/daughter of", designation and PAN. The branch/division
//! and the PAN are S27's statement contact (`StatementContact::branch` and `responsible_pan`);
//! the other three are `DeductorDetails::income_tax`. A PAN is five capital letters, four digits
//! and a capital letter (`ledgerly_core::Pan`).
//!
//! Test first: with `DeductorDetails::income_tax` added without `#[serde(default)]` and no PAN
//! check, `cargo nextest run -p ledgerly-api --test s26_payroll_deductor` failed
//! `details_stored_before_the_income_tax_fields_still_read` and
//! `a_responsible_pan_of_the_wrong_shape_is_refused` on their assertions,
//! `$TMPDIR/cp8b2-fail-1.log`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, DeductorIncomeTax, StatementContact};
use ledgerly_core::{Outcome, StateCode};
use s25_tds_fixture::*;

/// Every field of the details recorded, S27's statement contact included. The values are
/// fictional; the PAN has a PAN's shape.
fn with_income_tax() -> DeductorDetails {
    DeductorDetails {
        statement: Box::new(StatementContact {
            branch: "Satara works".to_owned(),
            email: "accounts@fictional.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2027120000".to_owned(),
            responsible_pan: "ABCPK1234D".to_owned(),
            responsible_address: vec!["7 Lake View".to_owned(), "Pune".to_owned()],
            responsible_state: Some(StateCode::new(27).unwrap()),
            responsible_pin: "411001".to_owned(),
            responsible_email: "asha@fictional.example".to_owned(),
            responsible_country: "India".to_owned(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000001".to_owned(),
        }),
        income_tax: DeductorIncomeTax {
            tan_registration: "PNE/2026/0451".to_owned(),
            circle_ward: "Ward 3(1), Pune".to_owned(),
            responsible_parent: "Vasant Kulkarni".to_owned(),
        },
        ..deductor()
    }
}

#[test]
fn details_stored_before_the_income_tax_fields_still_read() {
    // provenance: derived. An S27 record: every field but `income_tax`.
    let stored = serde_json::to_value(with_income_tax()).unwrap();
    let mut s27 = stored.as_object().unwrap().clone();
    s27.remove("income_tax");
    let read: Result<DeductorDetails, _> = serde_json::from_value(s27.clone().into());
    assert!(
        read.is_ok(),
        "a record without the income tax fields did not read: {read:?}"
    );
    let d = read.unwrap();
    assert_eq!(d.income_tax, DeductorIncomeTax::default());
    assert_eq!(d.statement, with_income_tax().statement);
    // provenance: derived. A record from before S27: the five first fields only.
    let mut old = s27;
    old.remove("statement");
    let read: Result<DeductorDetails, _> = serde_json::from_value(old.into());
    assert!(
        read.is_ok(),
        "a record without the contact or income tax fields did not read: {read:?}"
    );
    let d = read.unwrap();
    assert_eq!(d.tan, "PNEF12345C");
    assert_eq!(d.responsible_name, "Asha Kulkarni");
    assert_eq!(d.income_tax, DeductorIncomeTax::default());
    assert_eq!(*d.statement, StatementContact::default());
}

#[test]
fn the_income_tax_fields_are_stored_and_read_back() {
    let (_dir, mut api) = bare_file();
    let d = with_income_tax();
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&d)).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(api.deductor_details(TaxKind::Tds).unwrap(), Some(d));
}

#[test]
fn a_responsible_pan_of_the_wrong_shape_is_refused() {
    let (_dir, mut api) = bare_file();
    let mut d = with_income_tax();
    "ABCPK12345".clone_into(&mut d.statement.responsible_pan);
    // provenance: derived, the TDS details form's label of the field, and the shape of a PAN
    // (`PanError::Shape`'s words).
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&d)).unwrap(),
        Outcome::unsupported(
            "Responsible person's PAN",
            "a PAN is 5 capital letters, 4 digits and 1 capital letter"
        )
    );
    assert_eq!(api.deductor_details(TaxKind::Tds).unwrap(), None);
}

#[test]
fn an_empty_responsible_pan_is_kept_empty() {
    let (_dir, mut api) = bare_file();
    let mut d = with_income_tax();
    d.statement.responsible_pan = String::new();
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&d)).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(api.deductor_details(TaxKind::Tds).unwrap(), Some(d));
}
