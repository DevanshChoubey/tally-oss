//! Round s88: the e-way bill of a delivery note, as an outward Delivery Challan of the sub supply
//! type the user picks.
//!
//! Sources, all read 2026-12-20. The document-type matrix
//! (<https://docs.ewaybillgst.gov.in/apidocs/sub-docType-mapping.html>) takes an outward Delivery
//! Challan only with Job Work, SKD/CKD/Lots (Self to Other GSTIN/URP), Recipient not known, For own
//! Use, Exhibition or fairs, Line Sales (Self to Self) and Others (Self to Self/Other/URP); an
//! outward Supply takes a Tax Invoice or a Bill of Supply. The master codes
//! (<https://docs.ewaybillgst.gov.in/apidocs/master-codes-list.html>): Job Work 4, For Own Use 5,
//! Others 8; document type CHL. Rule 55(1) of the CGST Rules: a delivery challan carries the
//! taxable value, and the tax rate and amount "where the transportation is for supply to the
//! consignee". Rule 138, Explanation 2: the consignment value is the value declared in the
//! document and "includes the central tax, State or Union territory tax, integrated tax and cess
//! charged, if any, in the document".
//!
//! The note is NT/0001-style: 10 Widgets (HSN 8501, 18 per cent) for Rs 10,000.00 (1,000,000
//! paise), dated 5 October 2026, from the Karnataka company (29). Tax at 18 per cent of 10,000.00
//! is 1,800.00: within Karnataka CGST 9% 900.00 and SGST 9% 900.00, to Maharashtra IGST 1,800.00.
//! The value of the consignment with tax is 11,800.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, ApiError, Bucket, Command, EwbTransport, NoteMovement, SubSupplyType, TransMode,
    VehicleType, parse_ewb_response,
};
use ledgerly_core::{LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind, LedgerLine, ReservedGroup, Voucher};
use s23_fixture::{
    CGST, COMPANY, IGST, KA_BUYER, MH_BUYER, SALES, SGST, company_file, gstin_of, note_of, ok,
    party, save_note,
};
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering};
use time::macros::date;

/// A party with the company's own GSTIN in Karnataka: a godown or place of business of the same
/// registration.
const OWN_PLACE: LedgerId = LedgerId(40);
/// A Karnataka party with one address line only.
const ONE_LINE: LedgerId = LedgerId(41);
/// A Karnataka party with no PIN code.
const NO_PIN: LedgerId = LedgerId(42);

const RESPONSE: &str = r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:18:00 PM","validUpto":"06/10/2026 11:59:00 PM","alert":""}"#;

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

fn others() -> NoteMovement {
    NoteMovement {
        sub_supply: SubSupplyType::Others,
        description: Some("Branch transfer".to_owned()),
    }
}

fn movement(sub_supply: SubSupplyType) -> NoteMovement {
    NoteMovement {
        sub_supply,
        description: None,
    }
}

fn unsupported<T: std::fmt::Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        Ok(Outcome::Value(v)) => panic!("expected Unsupported, got {v:?}"),
        Err(e) => panic!("expected Unsupported, got {e}"),
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// The company file with the extra parties of this round.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let own = party(
        OWN_PLACE,
        "Mysuru Godown",
        ReservedGroup::SundryDebtors,
        COMPANY,
        29,
    );
    let mut one_line = party(
        ONE_LINE,
        "One Line Branch",
        ReservedGroup::SundryDebtors,
        "29QRSTU4321V1Z",
        29,
    );
    one_line.party.as_mut().unwrap().address = Address {
        lines: vec!["Only Road".to_owned()],
        pincode: Some("560001".to_owned()),
        ..Address::default()
    };
    let mut no_pin = party(
        NO_PIN,
        "No Pin Branch",
        ReservedGroup::SundryDebtors,
        "29WXYZA6543B1Z",
        29,
    );
    no_pin.party.as_mut().unwrap().address = Address {
        lines: vec!["8 Branch Road".to_owned(), "Hubballi".to_owned()],
        pincode: None,
        ..Address::default()
    };
    for ledger in [own, one_line, no_pin] {
        ok(api.execute(Command::CreateLedger(ledger)));
    }
    (dir, api)
}

/// A delivery note of 10 Widgets for 10,000.00 to `to`, with the ledger lines `tax` credited
/// beside the sales ledger and the party debited the whole: none for a note that posts no tax.
fn note(to: LedgerId, pos: Option<u8>, tax: &[(LedgerId, i64)]) -> Voucher {
    let mut v = note_of(BaseVoucherKind::DeliveryNote, to, pos, 10, 1_000_000);
    if tax.is_empty() {
        return v;
    }
    let taxes: i64 = tax.iter().map(|t| t.1).sum();
    let mut lines = vec![
        line(to, SignedAmount::dr(Paise::new(1_000_000 + taxes))),
        line(SALES, SignedAmount::cr(Paise::new(1_000_000))),
    ];
    for (ledger, paise) in tax {
        lines.push(line(*ledger, SignedAmount::cr(Paise::new(*paise))));
    }
    v.ledger_lines = lines.into();
    v
}

/// Posts `v` under a fresh id and number (the fixture's vouchers all have id 1) and returns both.
fn post(api: &mut Api, mut v: Voucher) -> (VoucherId, String) {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    v.id = VoucherId(100 + u64::from(n));
    let number = format!("DN/{n:04}");
    v.number = Some(number.clone().into());
    let posted = ok(api.execute(Command::PostVoucher(v))).posted.unwrap();
    (posted.id, number)
}

fn bill(json: &str) -> Value {
    let v: Value = serde_json::from_str(json).unwrap();
    v["billLists"][0].clone()
}

// provenance: derived (module docs). CGST 9% of 10,000.00 = 900.00, SGST the same, so the note's
// value with tax is 10,000.00 + 900.00 + 900.00 = 11,800.00; Others is 8 with its description.
#[test]
fn a_note_to_a_branch_in_the_same_state_carries_cgst_and_sgst() {
    let (_dir, mut api) = file();
    let tax = [(CGST, 90_000), (SGST, 90_000)];
    let (id, number) = post(&mut api, note(KA_BUYER, Some(29), &tax));
    let json = ok(api.delivery_note_eway_bill_json(id, &road(), &others()));
    let b = bill(&json);
    assert_eq!(b["docType"], "CHL");
    assert_eq!(b["docNo"], number.as_str());
    assert_eq!(b["supplyType"], "O");
    assert_eq!(b["subSupplyType"].to_string(), "8");
    assert_eq!(b["subSupplyDesc"], "Branch transfer");
    assert_eq!(b["fromGstin"], gstin_of(COMPANY).as_str());
    assert_eq!(b["toGstin"], gstin_of("29FGHIJ5678K1Z").as_str());
    assert_eq!(b["fromStateCode"].to_string(), "29");
    assert_eq!(b["toStateCode"].to_string(), "29");
    for needle in [
        "\"totalValue\":10000.00",
        "\"cgstValue\":900.00",
        "\"sgstValue\":900.00",
        "\"igstValue\":0.00",
        "\"totInvValue\":11800.00",
    ] {
        assert!(json.contains(needle), "{needle} in {json}");
    }
    let item = &b["itemList"][0];
    assert_eq!(item["cgstRate"].to_string(), "9");
    assert_eq!(item["sgstRate"].to_string(), "9");
    assert_eq!(item["igstRate"].to_string(), "0");
}

// provenance: derived (module docs). To Maharashtra the supply is inter-State: IGST 18% of
// 10,000.00 = 1,800.00, and the value with tax is 11,800.00.
#[test]
fn a_note_to_a_branch_in_another_state_carries_igst() {
    let (_dir, mut api) = file();
    let (id, _) = post(&mut api, note(MH_BUYER, Some(27), &[(IGST, 180_000)]));
    let json = ok(api.delivery_note_eway_bill_json(id, &road(), &others()));
    let b = bill(&json);
    assert_eq!(b["toStateCode"].to_string(), "27");
    assert_eq!(b["actToStateCode"].to_string(), "27");
    for needle in [
        "\"totalValue\":10000.00",
        "\"cgstValue\":0.00",
        "\"sgstValue\":0.00",
        "\"igstValue\":1800.00",
        "\"totInvValue\":11800.00",
    ] {
        assert!(json.contains(needle), "{needle} in {json}");
    }
    assert_eq!(b["itemList"][0]["igstRate"].to_string(), "18");
}

// provenance: derived (module docs). A challan for job work is not a supply: rule 55(1) asks for
// the taxable value, and the tax only "where the transportation is for supply to the
// consignee". So the value is 10,000.00, every tax 0.00, and Job Work is code 4 with no
// description.
#[test]
fn a_job_work_challan_without_tax_carries_the_taxable_value_only() {
    let (_dir, mut api) = file();
    let (id, _) = post(&mut api, note(MH_BUYER, None, &[]));
    let json = ok(api.delivery_note_eway_bill_json(id, &road(), &movement(SubSupplyType::JobWork)));
    let b = bill(&json);
    assert_eq!(b["subSupplyType"].to_string(), "4");
    assert_eq!(b.get("subSupplyDesc"), None);
    assert_eq!(b["docType"], "CHL");
    for needle in [
        "\"totalValue\":10000.00",
        "\"cgstValue\":0.00",
        "\"sgstValue\":0.00",
        "\"igstValue\":0.00",
        "\"totInvValue\":10000.00",
    ] {
        assert!(json.contains(needle), "{needle} in {json}");
    }
    assert!(json.contains("\"taxableAmount\":10000.00"), "{json}");
    assert_eq!(b["itemList"][0]["igstRate"].to_string(), "0");
}

// provenance: derived (matrix). For own use goes from Self to Self, so the party must carry the
// company's own GSTIN; job work goes to Other GSTIN/URP, so it must not; an outward Supply takes
// no Delivery Challan.
#[test]
fn the_sub_supply_type_must_fit_the_party_and_the_challan() {
    let (_dir, mut api) = file();
    let (branch, number) = post(&mut api, note(KA_BUYER, None, &[]));
    let (own, _) = post(&mut api, note(OWN_PLACE, None, &[]));
    let own_use = movement(SubSupplyType::ForOwnUse);
    let why = unsupported(api.delivery_note_eway_bill_json(branch, &road(), &own_use));
    assert!(why.contains(&number), "{why}");
    assert!(why.contains("toGstin"), "{why}");
    let json = ok(api.delivery_note_eway_bill_json(own, &road(), &own_use));
    assert_eq!(bill(&json)["subSupplyType"].to_string(), "5");
    let job = movement(SubSupplyType::JobWork);
    let why = unsupported(api.delivery_note_eway_bill_json(own, &road(), &job));
    assert!(why.contains("toGstin"), "{why}");
    let supply = movement(SubSupplyType::Supply);
    let why = unsupported(api.delivery_note_eway_bill_json(branch, &road(), &supply));
    assert!(why.contains("a Delivery Challan goes only with"), "{why}");
    assert!(why.contains(&number), "{why}");
}

#[test]
fn others_needs_a_description_of_at_most_20_characters() {
    let (_dir, mut api) = file();
    let (id, number) = post(&mut api, note(KA_BUYER, None, &[]));
    let none = movement(SubSupplyType::Others);
    let why = unsupported(api.delivery_note_eway_bill_json(id, &road(), &none));
    assert!(
        why.contains(&number) && why.contains("20 characters"),
        "{why}"
    );
    let long = NoteMovement {
        sub_supply: SubSupplyType::Others,
        description: Some("Transfer to branch 12".to_owned()),
    };
    let why = unsupported(api.delivery_note_eway_bill_json(id, &road(), &long));
    assert!(why.contains("subSupplyDesc"), "{why}");
}

// The party's address, its PIN and the distance are refused as for an invoice to the same party:
// the same words, with the note named.
#[test]
fn a_missing_address_pin_or_distance_is_refused_as_for_an_invoice() {
    let (_dir, mut api) = file();
    let (short, short_no) = post(&mut api, note(ONE_LINE, None, &[]));
    let (pinless, _) = post(&mut api, note(NO_PIN, None, &[]));
    let why = unsupported(api.delivery_note_eway_bill_json(short, &road(), &others()));
    assert!(
        why.contains(&short_no) && why.contains("has one address line"),
        "{why}"
    );
    let why = unsupported(api.delivery_note_eway_bill_json(pinless, &road(), &others()));
    assert!(why.contains("has no PIN code"), "{why}");
    let sold_pinless = save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, NO_PIN, Some(29), 10, 1_000_000),
    );
    let why = unsupported(api.eway_bill_json(sold_pinless, &road()));
    assert!(why.contains("has no PIN code"), "{why}");
    let (fine, _) = post(&mut api, note(KA_BUYER, None, &[]));
    let mut far = road();
    far.distance_km = 4_001;
    let why = unsupported(api.delivery_note_eway_bill_json(fine, &far, &others()));
    assert!(why.contains("transDistance"), "{why}");
}

// provenance: derived. The note posts CGST 800.00 where the engine works out 900.00: refused, with
// both figures, and nothing is written.
#[test]
fn a_note_whose_posted_tax_differs_from_the_engines_is_refused() {
    let (_dir, mut api) = file();
    let tax = [(CGST, 80_000), (SGST, 90_000)];
    let (id, number) = post(&mut api, note(KA_BUYER, Some(29), &tax));
    let why = unsupported(api.delivery_note_eway_bill_json(id, &road(), &others()));
    assert!(why.contains(&number), "{why}");
    assert!(
        why.contains("CGST") && why.contains("800.00") && why.contains("900.00"),
        "{why}"
    );
}

// A note that posts tax needs the place of supply the engine works the tax out from.
#[test]
fn a_note_with_tax_and_no_place_of_supply_is_refused() {
    let (_dir, mut api) = file();
    let tax = [(CGST, 90_000), (SGST, 90_000)];
    let (id, number) = post(&mut api, note(KA_BUYER, None, &tax));
    let why = unsupported(api.delivery_note_eway_bill_json(id, &road(), &others()));
    assert!(
        why.contains(&number) && why.contains("place of supply"),
        "{why}"
    );
}

#[test]
fn only_a_delivery_note_is_made_here() {
    let (_dir, mut api) = file();
    let invoice = save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let why = unsupported(api.delivery_note_eway_bill_json(invoice, &road(), &others()));
    assert!(why.contains("not a delivery note"), "{why}");
}

// provenance: derived. A delivery note is not a tax document: the tables of GSTR-1 and the working
// of GSTR-3B for October 2026 read the invoice alone, before and after a note that posts CGST
// 900.00 and SGST 900.00 and its e-way bill. GSTR-1 lists the note, in the bucket of vouchers it
// does not report (`NotRelevant`), and nothing else changes.
#[test]
fn a_note_changes_neither_gstr_1_nor_gstr_3b() {
    let (_dir, mut api) = file();
    save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let gstin = gstin_of(COMPANY);
    let october = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    let Outcome::Value(gstr1_before) = api.gstr1(&gstin, october).unwrap() else {
        panic!("GSTR-1 was not worked out")
    };
    let Outcome::Value(gstr3b_before) = api.gstr3b(&gstin, october).unwrap() else {
        panic!("GSTR-3B was not worked out")
    };
    let tax = [(CGST, 90_000), (SGST, 90_000)];
    let (id, _) = post(&mut api, note(KA_BUYER, Some(29), &tax));
    ok(api.delivery_note_eway_bill_json(id, &road(), &others()));
    let Outcome::Value(gstr1_after) = api.gstr1(&gstin, october).unwrap() else {
        panic!("GSTR-1 was not worked out after the note")
    };
    let Outcome::Value(gstr3b_after) = api.gstr3b(&gstin, october).unwrap() else {
        panic!("GSTR-3B was not worked out after the note")
    };
    assert_eq!(gstr1_after.gstr1, gstr1_before.gstr1);
    assert_eq!(gstr3b_after, gstr3b_before);
    assert_eq!(gstr1_after.buckets.len(), gstr1_before.buckets.len() + 1);
    let listed = gstr1_after
        .buckets
        .iter()
        .find(|b| b.voucher == id)
        .unwrap();
    assert_eq!(listed.bucket, Bucket::NotRelevant);
}

// provenance: derived. The invoice's e-way bill is written field by field in the writer's order
// (docs of `ewb/write.rs`): the header up to the document date, then everything from the
// transaction type to the item list. 10 Widgets, Rs 10,000.00, CGST 900.00 and SGST 900.00,
// 120 km by road. These are the segments the writer gave before this round.
#[test]
fn the_sales_invoice_json_is_as_it_was() {
    let (_dir, mut api) = file();
    let id = save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let json = ok(api.eway_bill_json(id, &road()));
    let own = gstin_of(COMPANY);
    let head = format!(
        "{{\"version\":\"1.0.0621\",\"billLists\":[{{\"userGstin\":\"{}\",\"supplyType\":\"O\",\
         \"subSupplyType\":1,\"docType\":\"INV\",\"docNo\":\"SI/0001\",\"docDate\":\"05/10/2026\",\
         \"fromGstin\":\"{}\",",
        own.as_str(),
        own.as_str()
    );
    assert!(json.starts_with(&head), "{json}");
    let tail = "\"transactionType\":1,\"otherValue\":0.00,\"totalValue\":10000.00,\
         \"cgstValue\":900.00,\"sgstValue\":900.00,\"igstValue\":0.00,\"cessValue\":0.00,\
         \"cessNonAdvolValue\":0.00,\"totInvValue\":11800.00,\"transMode\":1,\
         \"transDistance\":\"120\",\"vehicleNo\":\"KA01AB1234\",\"vehicleType\":\"R\",\
         \"itemList\":[{\"productName\":\"Widget\",\"hsnCode\":8501,\"quantity\":10,\
         \"qtyUnit\":\"PCS\",\"taxableAmount\":10000.00,\"sgstRate\":9,\"cgstRate\":9,\
         \"igstRate\":0,\"cessRate\":0,\"cessNonAdvol\":0.00}]}]}";
    assert!(json.ends_with(tail), "{json}");
}

// The number the portal gives is recorded against the note as against an invoice.
#[test]
fn the_portals_number_is_recorded_on_the_note() {
    let (_dir, mut api) = file();
    let (id, _) = post(&mut api, note(KA_BUYER, None, &[]));
    ok(api.record_ewb(id, &parse_ewb_response(RESPONSE).unwrap()));
    let status = ok(api.edoc_status(id));
    assert_eq!(status.ewb.unwrap().ewb_no, 191_008_688_443);
}

#[test]
fn a_delivery_note_is_found_by_its_number() {
    let (_dir, mut api) = file();
    let (id, number) = post(&mut api, note(KA_BUYER, None, &[]));
    assert_eq!(ok(api.delivery_note_voucher(&number)), id);
    let why = unsupported(api.delivery_note_voucher("NOPE/1"));
    assert!(why.contains("no delivery note NOPE/1"), "{why}");
}
