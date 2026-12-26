//! The e-invoice against FORM GST INV-01 as notified (round s111).
//!
//! Provenance: `derived` from notification 60/2020-Central Tax of 30 July 2020
//! (<https://gstcouncil.gov.in/sites/default/files/2024-05/notfctn-60-central-tax-english-2020.pdf>,
//! read 2026-12-25), "Schema (Version 1.1)", whose note 2 says "Number (Max length: m, n) indicates
//! 'm' places before decimal point and 'n' places after"; and notification 05/2026-Central Tax,
//! rule 67 (<https://tutorial.gst.gov.in/einvoice/files/Notification_No._05_2026.pdf>, read
//! 2026-12-25), which makes it version 1.2 from 1 January 2027. The JSON key names were compared
//! with the signed invoice in the sample response of "Get IRN JSON" v1.0 on GSTN's developer
//! portal (developer.gst.gov.in/apiportal/taxpayer/einvoice, read 2026-12-25).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Decimal, Gstin, Hsn, Paise, StateCode, gstin_check_character};
use ledgerly_gst_formats::FormatError;
use ledgerly_gst_formats::einvoice::{
    DocType, EInvItem, EInvParty, EInvState, EInvTotals, EInvoice, SupplyType, einvoice_to_json,
    validate_einvoice,
};
use time::macros::date;

fn party(first14: &str) -> EInvParty {
    let check = gstin_check_character(first14).unwrap();
    EInvParty {
        gstin: Some(Gstin::parse(&format!("{first14}{check}")).unwrap()),
        legal_name: "Asha Traders Pvt Ltd".into(),
        trade_name: Some("Asha".into()),
        address1: "12 Test Road".into(),
        address2: Some("Fort".into()),
        location: "Mumbai".into(),
        pin: 400_001,
        state: EInvState::State(StateCode::new(27).unwrap()),
        phone: Some("9876543210".into()),
        email: Some("a@example.com".into()),
    }
}

/// 1 x 1000.00 at 18% in one State: CGST 90.00, SGST 90.00, total 1180.00 plus the round-off.
fn invoice(round_off: i64) -> EInvoice {
    EInvoice {
        supply_type: SupplyType::B2b,
        reverse_charge: false,
        ecom_gstin: None,
        igst_on_intra: false,
        doc_type: DocType::Invoice,
        doc_no: "INV/1".into(),
        doc_date: date!(2026 - 12 - 31),
        seller: party("27AAAAA0000A1Z"),
        buyer: party("27BBBBB1111B1Z"),
        place_of_supply: EInvState::State(StateCode::new(27).unwrap()),
        ship_to: None,
        items: vec![EInvItem {
            description: Some("Pump".into()),
            is_service: false,
            hsn: Hsn::parse("8413").unwrap(),
            quantity: Some(Decimal::ONE),
            free_quantity: None,
            unit: Some("NOS".into()),
            unit_price: Decimal::from(1_000),
            gross_amount: Paise::new(100_000),
            discount: Paise::ZERO,
            assessable: Paise::new(100_000),
            gst_rate: Decimal::from(18),
            igst: Paise::ZERO,
            cgst: Paise::new(9_000),
            sgst: Paise::new(9_000),
            cess: Paise::ZERO,
            state_cess: Paise::ZERO,
            total: Paise::new(118_000),
        }],
        totals: EInvTotals {
            assessable: Paise::new(100_000),
            cgst: Paise::new(9_000),
            sgst: Paise::new(9_000),
            igst: Paise::ZERO,
            cess: Paise::ZERO,
            state_cess: Paise::ZERO,
            discount: Paise::ZERO,
            other_charges: Paise::ZERO,
            round_off: Paise::new(round_off),
            total: Paise::new(118_000 + round_off),
        },
        preceding: Vec::new(),
        export: None,
        ewb: None,
    }
}

/// A.1.3.9 `Round_Off_Amount`: "Number (Max length: 2,2)".
#[test]
fn a_round_off_of_a_hundred_rupees_or_more_is_refused() {
    for paise in [9_999, -9_999, 0] {
        validate_einvoice(&invoice(paise)).unwrap();
    }
    for paise in [10_000, -10_000] {
        let errs = validate_einvoice(&invoice(paise)).unwrap_err();
        assert!(
            matches!(errs.as_slice(), [FormatError::Field { field, .. }] if field == "ValDtls.RndOffAmt"),
            "{errs:?}"
        );
    }
}

/// Rows 4.1 to 4.6 and 5.1 to 5.7: names and addresses "String (Max length:100)", the supplier's
/// place 50 and the recipient's 100. A name in another script is a string like any other.
#[test]
fn names_and_addresses_have_the_notified_lengths() {
    let mut e = invoice(0);
    e.seller.legal_name = "म".repeat(100);
    e.seller.location = "x".repeat(50);
    e.buyer.location = "x".repeat(100);
    let json = einvoice_to_json(&e).unwrap();
    assert!(json.starts_with(r#"{"Version":"1.1","#), "{json}");
    e.seller.legal_name.push('म');
    e.seller.location.push('x');
    e.buyer.location.push('x');
    assert_eq!(validate_einvoice(&e).unwrap_err().len(), 3);
}

/// Rule 67 of notification 05/2026: version 1.2 "with effect from 1st day of January, 2027".
#[test]
fn the_version_changes_on_the_first_of_january_2027() {
    let mut e = invoice(0);
    e.doc_date = date!(2027 - 01 - 01);
    let json = einvoice_to_json(&e).unwrap();
    assert!(json.starts_with(r#"{"Version":"1.2","#), "{json}");
}

/// Every key in `v`, at any depth.
fn walk(v: &serde_json::Value, found: &mut Vec<String>) {
    if let Some(map) = v.as_object() {
        for (k, x) in map {
            found.push(k.clone());
            walk(x, found);
        }
    } else if let Some(list) = v.as_array() {
        for x in list {
            walk(x, found);
        }
    }
}

/// Every key written is one of the published sample's.
#[test]
fn the_keys_are_those_of_the_published_sample() {
    let sample = [
        "AssAmt",
        "AssVal",
        "Addr1",
        "Addr2",
        "BuyerDtls",
        "CgstAmt",
        "CgstVal",
        "DocDtls",
        "Dt",
        "Em",
        "GstRt",
        "Gstin",
        "HsnCd",
        "IgstAmt",
        "IgstOnIntra",
        "IgstVal",
        "IsServc",
        "ItemList",
        "LglNm",
        "Loc",
        "No",
        "Ph",
        "Pin",
        "Pos",
        "PrdDesc",
        "Qty",
        "RegRev",
        "RndOffAmt",
        "SellerDtls",
        "SgstAmt",
        "SgstVal",
        "SlNo",
        "Stcd",
        "SupTyp",
        "TaxSch",
        "TotAmt",
        "TotInvVal",
        "TotItemVal",
        "TranDtls",
        "TrdNm",
        "Typ",
        "Unit",
        "UnitPrice",
        "ValDtls",
        "Version",
    ];
    let v = serde_json::from_str(&einvoice_to_json(&invoice(0)).unwrap()).unwrap();
    let mut found = Vec::new();
    walk(&v, &mut found);
    assert!(found.len() > 40, "{found:?}");
    for k in found {
        assert!(sample.contains(&k.as_str()), "{k}");
    }
}
