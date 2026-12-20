//! Round s88: an outward Delivery Challan goes with the sub supply types of the e-way bill
//! system's document-type matrix, between the parties the matrix names.
//!
//! Provenance. Every expected value is `derived` from the matrix page "Validating the Supply Type
//! with Document Type" (<https://docs.ewaybillgst.gov.in/apidocs/sub-docType-mapping.html>, read
//! 2026-12-20). For an outward supply it lists: Job Work, Delivery Challan, Self to Other
//! GSTIN/URP; SKD/CKD/Lots, Delivery Challan, Self to Other GSTIN/URP; Recipient not known, For
//! own Use, Exhibition or fairs and Line Sales, Delivery Challan, Self to Self; Others, Delivery
//! Challan, Self to Self/Other/URP. Supply and Export list only a Tax Invoice and a Bill of
//! Supply. The codes (Job Work 4, For Own Use 5, Others 8, ...) are on the master codes page, read
//! the same day. The Generate page (<https://docs.ewaybillgst.gov.in/apidocs/version1.03/generate-eway-bill.html>)
//! gives `subSupplyDesc` at most 20 characters and says a Line Sales bill can be up to 300 km.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and index"
)]

use ledgerly_core::{Date, Decimal, Gstin, Hsn, Month, Paise, StateCode, gstin_check_character};
use ledgerly_gst_formats::FormatError;
use ledgerly_gst_formats::ewb::{
    DocType, EwayBill, EwayItem, Party, SubSupplyType, SupplyType, TransMode, TransactionType,
    Transport, VehicleType, ewb_to_json, validate_ewb,
};

const OWN_14: &str = "29ABCDE1234F1Z";
const OTHER_14: &str = "07AAACL0000A1Z";

/// A GSTIN of 14 given characters and the check character they take.
fn gstin(first14: &str) -> String {
    format!("{first14}{}", gstin_check_character(first14).unwrap())
}

fn party(gstin: Option<String>, place: &str, state: u8) -> Party {
    let state = StateCode::new(state).unwrap();
    Party {
        gstin: gstin.map(|g| Gstin::parse(&g).unwrap()),
        trade_name: format!("{place} Branch"),
        addr1: "1 Test Road".to_owned(),
        addr2: None,
        place: place.to_owned(),
        pincode: 560_001,
        state_code: state,
        actual_state_code: state,
    }
}

/// A challan of 10 Steel Bolts at 10,000.00 taxable, no tax, 120 km by road, from the company
/// (29) to `to`.
///
/// provenance: derived. A challan that is not for supply carries the taxable value and no tax
/// (rule 55(1)(vi) and (vii) of the CGST Rules), so the total value is 10,000.00 = 1,000,000
/// paise and the invoice value is the same.
fn challan(sub: SubSupplyType, to: Option<String>) -> EwayBill {
    EwayBill {
        user_gstin: Gstin::parse(&gstin(OWN_14)).unwrap(),
        supply_type: SupplyType::Outward,
        sub_supply_type: sub,
        sub_supply_desc: (sub == SubSupplyType::Others).then(|| "Branch transfer".to_owned()),
        doc_type: DocType::DeliveryChallan,
        doc_no: "DN/0001".to_owned(),
        doc_date: Date::from_calendar_date(2026, Month::November, 20).unwrap(),
        from: party(Some(gstin(OWN_14)), "Bengaluru", 29),
        to: party(to, "Hubballi", 29),
        transaction_type: TransactionType::Regular,
        other_value: Paise::ZERO,
        total_value: Paise::new(1_000_000),
        cgst_value: Paise::ZERO,
        sgst_value: Paise::ZERO,
        igst_value: Paise::ZERO,
        cess_value: Paise::ZERO,
        cess_non_advol_value: Paise::ZERO,
        tot_inv_value: Paise::new(1_000_000),
        transport: Transport {
            transporter_id: None,
            transporter_name: None,
            mode: Some(TransMode::Road),
            distance_km: 120,
            doc_no: None,
            doc_date: None,
            vehicle_no: Some("KA01AB1234".to_owned()),
            vehicle_type: Some(VehicleType::Regular),
        },
        items: vec![EwayItem {
            product_name: "Steel Bolts".to_owned(),
            product_desc: None,
            hsn: Hsn::parse("7318").unwrap(),
            quantity: Decimal::from(10),
            qty_unit: "NOS".to_owned(),
            taxable_amount: Paise::new(1_000_000),
            cgst_rate: Decimal::ZERO,
            sgst_rate: Decimal::ZERO,
            igst_rate: Decimal::ZERO,
            cess_rate: Decimal::ZERO,
            cess_non_advol: Paise::ZERO,
        }],
    }
}

fn fields(r: Result<(), Vec<FormatError>>) -> Vec<String> {
    r.err()
        .unwrap_or_default()
        .into_iter()
        .map(|e| match e {
            FormatError::Field { field, .. } => field,
            FormatError::Json { path, .. } => path,
            FormatError::Spreadsheet(s) => s,
            FormatError::Unsupported { reason } => reason,
        })
        .collect()
}

/// What each outward row of the matrix says about the recipient, for a challan.
#[test]
fn a_challan_goes_to_the_parties_the_matrix_names() {
    let own_only = [
        SubSupplyType::ForOwnUse,
        SubSupplyType::RecipientNotKnown,
        SubSupplyType::ExhibitionOrFairs,
        SubSupplyType::LineSales,
    ];
    for sub in own_only {
        assert_eq!(
            fields(validate_ewb(&challan(sub, Some(gstin(OWN_14))))),
            no_fields()
        );
        assert_eq!(
            fields(validate_ewb(&challan(sub, Some(gstin(OTHER_14))))),
            ["toGstin"],
            "{sub:?} to another GSTIN"
        );
        assert_eq!(
            fields(validate_ewb(&challan(sub, None))),
            ["toGstin"],
            "{sub:?} to an unregistered party"
        );
    }
    for sub in [SubSupplyType::JobWork, SubSupplyType::SkdCkd] {
        assert_eq!(
            fields(validate_ewb(&challan(sub, Some(gstin(OTHER_14))))),
            no_fields()
        );
        assert_eq!(fields(validate_ewb(&challan(sub, None))), no_fields());
        assert_eq!(
            fields(validate_ewb(&challan(sub, Some(gstin(OWN_14))))),
            ["toGstin"],
            "{sub:?} to the company's own GSTIN"
        );
    }
    for to in [Some(gstin(OWN_14)), Some(gstin(OTHER_14)), None] {
        let others = challan(SubSupplyType::Others, to);
        assert_eq!(fields(validate_ewb(&others)), no_fields());
    }
}

fn no_fields() -> Vec<String> {
    Vec::new()
}

/// An outward Supply or Export takes only a Tax Invoice or a Bill of Supply (the other sub supply
/// types are inward, and refused earlier).
#[test]
fn a_challan_does_not_go_with_the_other_sub_supply_types() {
    for sub in [SubSupplyType::Supply, SubSupplyType::Export] {
        assert_eq!(
            fields(validate_ewb(&challan(sub, Some(gstin(OTHER_14))))),
            ["subSupplyType"],
            "{sub:?}"
        );
    }
}

/// The bill is from the company: a challan from another GSTIN is refused.
#[test]
fn a_challan_is_from_the_company() {
    let mut e = challan(SubSupplyType::Others, Some(gstin(OTHER_14)));
    e.from.gstin = Some(Gstin::parse(&gstin(OTHER_14)).unwrap());
    assert_eq!(fields(validate_ewb(&e)), ["fromGstin"]);
}

/// "If the supply type is 'Line Sales', it can be up to 300 kms": 300 passes, 301 does not.
#[test]
fn line_sales_goes_up_to_300_km() {
    let mut e = challan(SubSupplyType::LineSales, Some(gstin(OWN_14)));
    e.transport.distance_km = 300;
    assert_eq!(fields(validate_ewb(&e)), no_fields());
    e.transport.distance_km = 301;
    assert_eq!(fields(validate_ewb(&e)), ["transDistance"]);
}

/// `subSupplyDesc` is at most 20 characters: "Branch transfer" is 15, the longer text 21.
#[test]
fn the_description_of_others_is_at_most_20_characters() {
    let mut e = challan(SubSupplyType::Others, Some(gstin(OTHER_14)));
    e.sub_supply_desc = Some("Transfer to branch 1".to_owned());
    assert_eq!(e.sub_supply_desc.as_deref().map(str::len), Some(20));
    assert_eq!(fields(validate_ewb(&e)), no_fields());
    e.sub_supply_desc = Some("Transfer to branch 12".to_owned());
    assert_eq!(fields(validate_ewb(&e)), ["subSupplyDesc"]);
}

/// The written bill says CHL and the sub supply type's code: Job Work is 4, Others 8.
#[test]
fn a_challan_is_written_with_its_codes() {
    let json = ewb_to_json(&challan(SubSupplyType::JobWork, Some(gstin(OTHER_14)))).unwrap();
    assert!(
        json.contains("\"supplyType\":\"O\",\"subSupplyType\":4,\"docType\":\"CHL\""),
        "{json}"
    );
    let json = ewb_to_json(&challan(SubSupplyType::Others, Some(gstin(OTHER_14)))).unwrap();
    assert!(
        json.contains(
            "\"subSupplyType\":8,\"subSupplyDesc\":\"Branch transfer\",\"docType\":\"CHL\""
        ),
        "{json}"
    );
    assert!(json.contains("\"totalValue\":10000.00"), "{json}");
    assert!(json.contains("\"totInvValue\":10000.00"), "{json}");
}
