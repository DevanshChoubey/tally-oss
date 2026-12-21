//! Round s58: the e-way bill JSON of a sale to an unregistered buyer.
//!
//! Sources (read 2026-12-08 in the browser pane):
//! * the e-way bill system's Generate E-way Bill page
//!   (<https://docs.ewaybillgst.gov.in/apidocs/version1.03/generate-eway-bill.html>), Validations:
//!   "fromGstin and toGstin should be valid GSTIN number of the supplier and recipient. In case of
//!   unregistered person involved in the transaction, pass URP in these fields"; the SGST and CGST
//!   rate and value are passed when fromStateCode and toStateCode are the same, IGST when they
//!   differ; toStateCode is the "State of Supply";
//! * the product's Generate e-Way Bill Online page
//!   (<https://help.tallysolutions.com/generate-e-way-bill-online/>): an unregistered party "will be
//!   reported as Unregistered Person (URP)".
//!
//! The invoice is SI/0002 of 5 Oct 2026 to an unregistered buyer in Karnataka (the company's
//! State): 10 Widgets (HSN 8501) for Rs 10,000.00 at 18 per cent intra-state, CGST 9% 900.00,
//! SGST 9% 900.00, value 11,800.00 (as SI/0001 in `s23_einvoice_notes.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, ApiError, Command, EwbTransport, TransMode, VehicleType};
use ledgerly_core::{LedgerId, Outcome, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind, PartyDetails, RegistrationType, ReservedGroup};
use s23_fixture::{COMPANY, company_file, gstin_of, note_of, ok, plain, save_note, state};
use serde_json::Value;

const WALK_IN: LedgerId = LedgerId(13);

fn road() -> EwbTransport {
    EwbTransport {
        transporter_id: None,
        transporter_name: None,
        mode: Some(TransMode::Road),
        distance_km: 120,
        doc_no: None,
        doc_date: None,
        vehicle_no: Some("KA01AB1234".to_owned()),
        vehicle_type: Some(VehicleType::Regular),
    }
}

fn unregistered(api: &mut Api, registration: RegistrationType, code: Option<u8>) {
    let mut l = plain(WALK_IN, "Walk-in Buyer", ReservedGroup::SundryDebtors);
    l.party = Some(PartyDetails {
        registration,
        gstin: None,
        pan: None,
        state: code.map(state),
        address: Address {
            lines: vec!["12 Market Road".to_owned(), "Mysuru".to_owned()],
            pincode: Some("570001".to_owned()),
            ..Address::default()
        },
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    ok(api.execute(Command::CreateLedger(l)));
}

fn sold(api: &mut Api, pos: u8) -> VoucherId {
    save_note(
        api,
        "SI/0002",
        note_of(BaseVoucherKind::Sales, WALK_IN, Some(pos), 10, 1_000_000),
    )
}

fn unsupported<T: std::fmt::Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

// provenance: derived: URP for the unregistered buyer (Generate page, Validations); intra-state
// CGST and SGST as SI/0001; toStateCode the buyer's State and place of supply, 29.
#[test]
fn a_sale_to_an_unregistered_buyer_writes_urp() {
    for registration in [RegistrationType::Unregistered, RegistrationType::Consumer] {
        let (_dir, mut api) = company_file();
        unregistered(&mut api, registration, Some(29));
        let id = sold(&mut api, 29);
        let json = match api.eway_bill_json(id, &road()) {
            Ok(Outcome::Value(j)) => j,
            other => panic!("expected the e-way bill JSON, got {other:?}"),
        };
        let v: Value = serde_json::from_str(&json).unwrap();
        let bill = &v["billLists"][0];
        assert_eq!(bill["fromGstin"], gstin_of(COMPANY).as_str());
        assert_eq!(bill["toGstin"], "URP");
        assert_eq!(bill["toStateCode"].to_string(), "29");
        assert_eq!(bill["actToStateCode"].to_string(), "29");
        assert_eq!(bill["toPincode"].to_string(), "570001");
        assert!(json.contains("\"cgstValue\":900.00"), "{json}");
        assert!(json.contains("\"sgstValue\":900.00"), "{json}");
        assert!(json.contains("\"totInvValue\":11800.00"), "{json}");
    }
}

// provenance: derived: the e-invoice is for registered buyers (B2B), SEZ and exports only; the
// e-way bill path must not open it to a B2C sale.
#[test]
fn the_e_invoice_of_the_same_sale_is_still_refused() {
    let (_dir, mut api) = company_file();
    unregistered(&mut api, RegistrationType::Unregistered, Some(29));
    let id = sold(&mut api, 29);
    let why = unsupported(api.einvoice_json(id));
    assert!(why.contains("B2C"), "{why}");
}

// provenance: derived: toStateCode is both the buyer's State and the State of supply, and the
// tax heads follow from and to State codes; a buyer whose State differs from the place of
// supply, or has none, cannot be written without a wrong head or State.
#[test]
fn a_buyer_without_a_state_or_with_another_place_of_supply_is_refused() {
    let (_dir, mut api) = company_file();
    unregistered(&mut api, RegistrationType::Unregistered, None);
    let id = sold(&mut api, 29);
    let why = unsupported(api.eway_bill_json(id, &road()));
    assert!(why.contains("State"), "{why}");

    let (_dir2, mut api2) = company_file();
    unregistered(&mut api2, RegistrationType::Unregistered, Some(29));
    let id2 = sold(&mut api2, 27);
    let why = unsupported(api2.eway_bill_json(id2, &road()));
    assert!(why.contains("place of supply"), "{why}");
}
