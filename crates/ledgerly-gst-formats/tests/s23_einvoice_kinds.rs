//! S23: the e-invoice supply kinds and blocks added in round s23: a credit note's preceding
//! invoice (`RefDtls.PrecDocDtls`), a direct export without payment (`EXPWOP`, `ExpDtls`), Part B
//! of an e-way bill (`EwbDtls`) and the reverse-charge self invoice (`RCMDOM`).
//!
//! Provenance: derived from the NIC e-Invoice schema page,
//! <https://einv-apisandbox.nic.in/version1.03/generate-irn.html>, raw HTML read 2026-11-27:
//! - the JSON schema's `RefDtls.PrecDocDtls[].{InvNo,InvDt}`, `ExpDtls.{ShipBNo,ShipBDt,Port,
//!   RefClm,ForCur,CntCode}` and `EwbDtls.{TransId,TransName,TransMode,Distance,TransDocNo,
//!   TransDocDt,VehNo,VehType}` (Distance is the one required field), and the sample request's
//!   top-level order `... ValDtls, PayDtls, RefDtls, AddlDocDtls, ExpDtls, EwbDtls`;
//! - validation 21: "In case of transaction of direct export, recipient GSTIN has to be URP and
//!   state code has to be 96, PIN code should be 999999, POS should be 96";
//! - "In case of Exports and SEZ, the supply is always Interstate" and "In case of EXPWOP and
//!   SEZWOP, Passed IGST Value of Item will not be validated even if actual tax rate is passed, if
//!   the passed value of IGST for that is ZERO";
//! - validations 42 and 43: `RegRev` is `Y` and the supplier GSTIN is `URP` for RCM domestic.
//!
//! The arithmetic: one item, 10 x Rs 100.00 = Rs 1,000.00 taxable at 18 per cent. Intra-state
//! (seller and place of supply 27): CGST 9% = 90.00, SGST 90.00, item value 1,180.00. Export under
//! LUT: no tax, item value 1,000.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Decimal, Gstin, Hsn, Paise, StateCode, gstin_check_character};
use ledgerly_gst_formats::FormatError;
use ledgerly_gst_formats::einvoice::{
    DocType, EInvItem, EInvParty, EInvState, EInvTotals, EInvoice, EwbDetails, ExportDetails,
    PrecedingDoc, SupplyType, einvoice_to_json, validate_einvoice,
};
use serde_json::Value;
use time::macros::date;

fn gstin(first14: &str) -> Gstin {
    let c = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{c}")).unwrap()
}

fn state(code: u8) -> EInvState {
    EInvState::State(StateCode::new(code).unwrap())
}

fn party(gst: Option<&str>, st: EInvState, pin: u32) -> EInvParty {
    EInvParty {
        gstin: gst.map(gstin),
        legal_name: "Test Party Pvt Ltd".to_owned(),
        trade_name: None,
        address1: "12 Test Road".to_owned(),
        address2: None,
        location: "Testville".to_owned(),
        pin,
        state: st,
        phone: None,
        email: None,
    }
}

fn item(cgst: i64, sgst: i64, igst: i64) -> EInvItem {
    let tax = cgst + sgst + igst;
    EInvItem {
        description: Some("Test goods".to_owned()),
        is_service: false,
        hsn: Hsn::parse("8471").unwrap(),
        quantity: Some(Decimal::from(10)),
        free_quantity: None,
        unit: Some("NOS".to_owned()),
        unit_price: Decimal::from(100),
        gross_amount: Paise::new(100_000),
        discount: Paise::ZERO,
        assessable: Paise::new(100_000),
        gst_rate: Decimal::from(18),
        igst: Paise::new(igst),
        cgst: Paise::new(cgst),
        sgst: Paise::new(sgst),
        cess: Paise::ZERO,
        state_cess: Paise::ZERO,
        total: Paise::new(100_000 + tax),
    }
}

fn totals(cgst: i64, sgst: i64, igst: i64) -> EInvTotals {
    EInvTotals {
        assessable: Paise::new(100_000),
        cgst: Paise::new(cgst),
        sgst: Paise::new(sgst),
        igst: Paise::new(igst),
        cess: Paise::ZERO,
        state_cess: Paise::ZERO,
        discount: Paise::ZERO,
        other_charges: Paise::ZERO,
        round_off: Paise::ZERO,
        total: Paise::new(100_000 + cgst + sgst + igst),
    }
}

/// An intra-state credit note of 27AAAAA0000A1Z to 27BBBBB1111B1Z against invoice INV/0007.
fn credit_note() -> EInvoice {
    EInvoice {
        supply_type: SupplyType::B2b,
        reverse_charge: false,
        ecom_gstin: None,
        igst_on_intra: false,
        doc_type: DocType::CreditNote,
        doc_no: "CN/0001".to_owned(),
        doc_date: date!(2026 - 11 - 20),
        seller: party(Some("27AAAAA0000A1Z"), state(27), 400_001),
        buyer: party(Some("27BBBBB1111B1Z"), state(27), 400_001),
        place_of_supply: state(27),
        ship_to: None,
        items: vec![item(9_000, 9_000, 0)],
        totals: totals(9_000, 9_000, 0),
        preceding: vec![PrecedingDoc {
            number: "INV/0007".to_owned(),
            date: date!(2026 - 11 - 02),
        }],
        export: None,
        ewb: None,
    }
}

/// An export under LUT to an overseas buyer.
fn export_wop() -> EInvoice {
    EInvoice {
        supply_type: SupplyType::Expwop,
        doc_type: DocType::Invoice,
        doc_no: "EX/0001".to_owned(),
        buyer: party(None, EInvState::OtherCountry, 999_999),
        place_of_supply: EInvState::OtherCountry,
        ship_to: None,
        items: vec![item(0, 0, 0)],
        totals: totals(0, 0, 0),
        preceding: Vec::new(),
        export: Some(ExportDetails {
            shipping_bill_no: Some("A-248".to_owned()),
            shipping_bill_date: Some(date!(2026 - 11 - 21)),
            port: Some("INNSA1".to_owned()),
            refund_claim: Some(false),
            currency: Some("USD".to_owned()),
            country: Some("US".to_owned()),
        }),
        ..credit_note()
    }
}

fn json(e: &EInvoice) -> Value {
    serde_json::from_str(&einvoice_to_json(e).unwrap()).unwrap()
}

fn invalid_fields(e: &EInvoice) -> Vec<String> {
    match validate_einvoice(e) {
        Ok(()) => Vec::new(),
        Err(errs) => errs
            .into_iter()
            .map(|err| match err {
                FormatError::Field { field, .. } => field,
                FormatError::Json { path, .. } => path,
                FormatError::Spreadsheet(s) => s,
                FormatError::Unsupported { reason } => reason,
            })
            .collect(),
    }
}

// provenance: derived (schema page, see the module docs): RefDtls follows ValDtls and holds
// PrecDocDtls with InvNo and InvDt in DD/MM/YYYY.
#[test]
fn a_credit_note_names_its_preceding_invoice() {
    let v = json(&credit_note());
    assert_eq!(v["DocDtls"]["Typ"], "CRN");
    assert_eq!(v["RefDtls"]["PrecDocDtls"][0]["InvNo"], "INV/0007");
    assert_eq!(v["RefDtls"]["PrecDocDtls"][0]["InvDt"], "02/11/2026");
    let text = einvoice_to_json(&credit_note()).unwrap();
    assert!(text.find("\"ValDtls\"").unwrap() < text.find("\"RefDtls\"").unwrap());
}

// provenance: derived (schema page): no PrecDocDtls writes no RefDtls (the block is optional).
#[test]
fn no_preceding_invoice_writes_no_ref_block() {
    let mut e = credit_note();
    e.preceding.clear();
    assert!(json(&e).get("RefDtls").is_none());
}

// provenance: derived (schema pattern ^[1-9a-zA-Z]{1}[0-9a-zA-Z/-]{1,15}$).
#[test]
fn a_preceding_invoice_number_outside_the_pattern_is_refused() {
    let mut e = credit_note();
    e.preceding[0].number = "0INV".to_owned();
    assert!(invalid_fields(&e).contains(&"RefDtls.PrecDocDtls[0].InvNo".to_owned()));
}

// provenance: derived (validation 21 and the ExpDtls schema): an export writes URP, 96, 999999,
// Pos 96 and the export block; IGST zero with GstRt 18 is accepted for EXPWOP.
#[test]
fn an_export_under_lut_writes_urp_96_and_export_details() {
    let v = json(&export_wop());
    assert_eq!(v["TranDtls"]["SupTyp"], "EXPWOP");
    assert_eq!(v["BuyerDtls"]["Gstin"], "URP");
    assert_eq!(v["BuyerDtls"]["Stcd"], "96");
    assert_eq!(v["BuyerDtls"]["Pos"], "96");
    assert_eq!(v["BuyerDtls"]["Pin"], 999_999);
    assert_eq!(v["ItemList"][0]["GstRt"], 18);
    assert_eq!(v["ItemList"][0]["IgstAmt"], 0.0);
    assert_eq!(v["ValDtls"]["TotInvVal"], 1_000.0);
    assert_eq!(v["ExpDtls"]["ShipBNo"], "A-248");
    assert_eq!(v["ExpDtls"]["ShipBDt"], "21/11/2026");
    assert_eq!(v["ExpDtls"]["Port"], "INNSA1");
    assert_eq!(v["ExpDtls"]["RefClm"], "N");
    assert_eq!(v["ExpDtls"]["ForCur"], "USD");
    assert_eq!(v["ExpDtls"]["CntCode"], "US");
}

// provenance: derived (validation 21).
#[test]
fn an_export_to_a_buyer_with_a_pin_other_than_999999_is_refused() {
    let mut e = export_wop();
    e.buyer.pin = 400_001;
    assert_eq!(invalid_fields(&e), vec!["BuyerDtls.Pin".to_owned()]);
}

// provenance: derived (validation 21: the recipient GSTIN is URP for a direct export).
#[test]
fn an_export_to_a_registered_buyer_is_refused() {
    let mut e = export_wop();
    e.buyer.gstin = Some(gstin("27BBBBB1111B1Z"));
    let fields = invalid_fields(&e);
    assert!(fields.contains(&"BuyerDtls.Gstin".to_owned()), "{fields:?}");
}

// provenance: derived (s.16(3)(a) IGST Act: a zero-rated supply under bond or LUT is made without
// payment of IGST; so an EXPWOP item carrying IGST is refused).
#[test]
fn an_export_without_payment_carrying_igst_is_refused() {
    let mut e = export_wop();
    e.items = vec![item(0, 0, 18_000)];
    e.totals = totals(0, 0, 18_000);
    assert!(invalid_fields(&e).contains(&"ItemList[0].IgstAmt".to_owned()));
}

// provenance: derived ("In case of Exports and SEZ, the supply is always Interstate" and
// validation 76: IGST tax rate and value are passed): an export with payment carries IGST at
// 18% of 1,000.00 = 180.00, never CGST and SGST.
#[test]
fn an_export_with_payment_is_inter_state() {
    let mut e = export_wop();
    e.supply_type = SupplyType::Expwp;
    e.items = vec![item(0, 0, 18_000)];
    e.totals = totals(0, 0, 18_000);
    assert_eq!(invalid_fields(&e), Vec::<String>::new());
    e.items = vec![item(9_000, 9_000, 0)];
    e.totals = totals(9_000, 9_000, 0);
    assert!(invalid_fields(&e).contains(&"ItemList[0].CgstAmt".to_owned()));
}

// provenance: derived (EwbDtls schema): Distance is a number, TransMode a string code.
#[test]
fn part_b_of_an_e_way_bill_is_written_in_ewb_details() {
    let mut e = credit_note();
    e.doc_type = DocType::Invoice;
    e.preceding.clear();
    e.ewb = Some(EwbDetails {
        transporter_id: Some("27AAAAA0000A1Z5".to_owned()),
        transporter_name: Some("Fast Movers".to_owned()),
        mode: Some(1),
        distance_km: 120,
        doc_no: None,
        doc_date: None,
        vehicle_no: Some("MH12AB1234".to_owned()),
        over_dimensional: Some(false),
    });
    let v = json(&e);
    assert_eq!(v["EwbDtls"]["Distance"], 120);
    assert_eq!(v["EwbDtls"]["TransMode"], "1");
    assert_eq!(v["EwbDtls"]["VehNo"], "MH12AB1234");
    assert_eq!(v["EwbDtls"]["VehType"], "R");
    assert_eq!(v["EwbDtls"]["TransId"], "27AAAAA0000A1Z5");
}

// provenance: derived (EwbDtls schema: Distance maximum 4000).
#[test]
fn an_e_way_bill_distance_over_4000_km_is_refused() {
    let mut e = credit_note();
    e.ewb = Some(EwbDetails {
        transporter_id: None,
        transporter_name: None,
        mode: None,
        distance_km: 4_001,
        doc_no: None,
        doc_date: None,
        vehicle_no: None,
        over_dimensional: None,
    });
    assert_eq!(invalid_fields(&e), vec!["EwbDtls.Distance".to_owned()]);
}

// provenance: derived (validations 42 and 43): an RCM domestic self invoice has the supplier as
// URP in its own state and RegRev Y; with RegRev N it is refused.
#[test]
fn an_rcm_domestic_self_invoice_has_a_urp_supplier_and_reverse_charge() {
    let mut e = credit_note();
    e.supply_type = SupplyType::Rcmdom;
    e.doc_type = DocType::Invoice;
    e.preceding.clear();
    e.reverse_charge = true;
    e.seller = party(None, state(27), 400_001);
    let v = json(&e);
    assert_eq!(v["TranDtls"]["SupTyp"], "RCMDOM");
    assert_eq!(v["TranDtls"]["RegRev"], "Y");
    assert_eq!(v["SellerDtls"]["Gstin"], "URP");
    assert_eq!(v["SellerDtls"]["Stcd"], "27");
    e.reverse_charge = false;
    assert_eq!(invalid_fields(&e), vec!["TranDtls.RegRev".to_owned()]);
}

// provenance: derived (validation 43 read the other way: URP is the supplier only on RCM types).
#[test]
fn a_b2b_invoice_with_an_unregistered_supplier_is_refused() {
    let mut e = credit_note();
    e.seller.gstin = None;
    assert!(invalid_fields(&e).contains(&"SellerDtls.Gstin".to_owned()));
}

/// The credit note's item as a price-rise line: quantity 0, unit price 0, `TotAmt` the increase.
fn price_rise(doc_type: DocType) -> EInvoice {
    let mut e = credit_note();
    e.doc_type = doc_type;
    for line in &mut e.items {
        line.quantity = Some(Decimal::ZERO);
        line.unit_price = Decimal::ZERO;
    }
    e
}

// provenance: derived (round s107; the schema page, read 2026-12-21: `Qty` has a minimum of 0,
// and the check of the gross amount against quantity and unit price "has been withdrawn"): a debit
// note's line with quantity 0 and unit price 0 and `TotAmt` Rs 1,000.00 passes, and writes
// `Qty` 0 and `UnitPrice` 0.
#[test]
fn a_debit_note_price_rise_line_with_zero_quantity_and_price_is_valid() {
    let e = price_rise(DocType::DebitNote);
    assert_eq!(invalid_fields(&e), Vec::<String>::new());
    let v = json(&e);
    assert_eq!(v["DocDtls"]["Typ"], "DBN");
    assert_eq!(v["ItemList"][0]["Qty"], 0.0);
    assert_eq!(v["ItemList"][0]["UnitPrice"], 0.0);
    assert_eq!(v["ItemList"][0]["TotAmt"], 1000.0);
}

// provenance: derived: the same line on an invoice or a credit note keeps the check, so TotAmt
// 1,000.00 against 0 x 0 = 0 is refused; a debit note with only one of the two zero is also
// refused (10 x 0 = 0, and 0 x 100 = 0, are not 1,000.00).
#[test]
fn the_same_line_on_other_documents_or_with_one_zero_is_still_refused() {
    for doc_type in [DocType::Invoice, DocType::CreditNote] {
        let e = price_rise(doc_type);
        assert_eq!(invalid_fields(&e), vec!["ItemList[0].TotAmt".to_owned()]);
    }
    let mut e = price_rise(DocType::DebitNote);
    e.items[0].quantity = Some(Decimal::from(10));
    assert_eq!(invalid_fields(&e), vec!["ItemList[0].TotAmt".to_owned()]);
    let mut e = price_rise(DocType::DebitNote);
    e.items[0].unit_price = Decimal::from(100);
    assert_eq!(invalid_fields(&e), vec!["ItemList[0].TotAmt".to_owned()]);
}
