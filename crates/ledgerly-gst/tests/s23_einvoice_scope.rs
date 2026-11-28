//! S23: which documents the e-invoice notification covers, before and from 1 January 2027.
//!
//! provenance: derived from the notification texts (read 2026-11-27):
//! - Notification 13/2020-Central Tax, first paragraph as amended by 61/2020-Central Tax:
//!   e-invoicing "in respect of supply of goods or services or both to a registered person or for
//!   exports".
//! - Notification 04/2026-Central Tax of 26 Oct 2026 (G.S.R. 918(E), Gazette
//!   CG-DL-E-27102026-277451), in force 1 Jan 2027, substitutes that paragraph so it applies in
//!   respect of (i) supply to a registered person, (ii) supply for exports, (iii) supply received
//!   from an unregistered person where the recipient pays tax on reverse charge, and (iv) import
//!   of services.

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use ledgerly_gst::einvoice_scope::{EInvoiceCase, in_scope};
use time::macros::date;

const BEFORE: time::Date = date!(2026 - 12 - 31);
const FROM: time::Date = date!(2027 - 01 - 01);

#[test]
fn a_supply_to_a_registered_person_is_covered_on_both_sides_of_the_change() {
    assert!(in_scope(EInvoiceCase::SupplyToRegistered, BEFORE).is_ok());
    assert!(in_scope(EInvoiceCase::SupplyToRegistered, FROM).is_ok());
}

#[test]
fn an_export_is_covered_on_both_sides_of_the_change() {
    assert!(in_scope(EInvoiceCase::Export, BEFORE).is_ok());
    assert!(in_scope(EInvoiceCase::Export, FROM).is_ok());
}

#[test]
fn a_reverse_charge_purchase_from_an_unregistered_person_is_covered_only_from_2027() {
    let before = in_scope(EInvoiceCase::ReverseChargeFromUnregistered, BEFORE).unwrap_err();
    assert!(before.contains("04/2026"), "{before}");
    assert!(in_scope(EInvoiceCase::ReverseChargeFromUnregistered, FROM).is_ok());
}

#[test]
fn an_import_of_services_is_covered_only_from_2027() {
    assert!(in_scope(EInvoiceCase::ImportOfServices, BEFORE).is_err());
    assert!(in_scope(EInvoiceCase::ImportOfServices, FROM).is_ok());
}

#[test]
fn a_supply_to_an_unregistered_buyer_is_never_covered() {
    assert!(in_scope(EInvoiceCase::SupplyToUnregistered, BEFORE).is_err());
    let why = in_scope(EInvoiceCase::SupplyToUnregistered, FROM).unwrap_err();
    assert!(why.contains("unregistered"), "{why}");
}
