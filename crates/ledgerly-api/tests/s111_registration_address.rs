//! Round s111: the documents of a further GSTIN show that GSTIN's own address.
//!
//! provenance: derived, by hand, beside each case, from
//! - CGST Rules, rule 46(a) (tax invoice: "name, address and Goods and Services Tax Identification
//!   Number of the supplier") and rule 55(1)(ii) (delivery challan: those of the consigner),
//!   <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>;
//! - FORM GST INV-01 items 4.3 to 4.8 (GSTIN, address, place, State code and PIN code of the
//!   supplier) and FORM GST EWB-01 note 5 (the PIN code of the place of dispatch),
//!   <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-B-Forms.pdf>, both read 2026-12-25;
//! - CGST Act s.25(4): each registration is a distinct person.
//!
//! The company is in Mysuru, Karnataka (29); its further GSTIN is in Mumbai, Maharashtra (27). An
//! address of three lines is written as the first line, the middle one and the place.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::fmt::Debug;

use ledgerly_api::{
    Api, ApiError, Command, CopyLabel, EwbTransport, NoteMovement, PageItem, PrintSetup,
    SubSupplyType, TransMode, VehicleType, parse_ewb_response,
};
use ledgerly_core::{Gstin, Outcome, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind, Voucher};
use s23_fixture::{COMPANY, IRN, KA_BUYER, company_file, gstin_of, note_of, ok};
use serde_json::Value;
use time::macros::date;

fn ka() -> Gstin {
    gstin_of(COMPANY)
}

fn mh() -> Gstin {
    gstin_of("27ABCDE1234F1Z")
}

fn address(lines: &[&str], pincode: Option<&str>) -> Address {
    Address {
        lines: lines.iter().map(|l| (*l).to_owned()).collect(),
        pincode: pincode.map(str::to_owned),
        ..Address::default()
    }
}

fn mumbai() -> Address {
    address(&["5 Dock Road", "Andheri East", "Mumbai"], Some("400069"))
}

/// The company with its Maharashtra GSTIN at `address`.
fn two(address: &Address) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    ok(api.add_gst_registration_at(&mh(), date!(2026 - 04 - 01), false, address));
    (dir, api)
}

fn refusal<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        Err(e) => e.to_string(),
        Ok(Outcome::Value(v)) => panic!("expected a refusal, got {v:?}"),
    }
}

/// A sale of 10 Widgets for 10,000.00 to the Karnataka buyer under `own`, numbered 1.
fn sale(api: &mut Api, id: u64, own: &Gstin) -> VoucherId {
    let mut v = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000);
    v.id = VoucherId(id);
    v.rare.gst_registration = Some(own.clone());
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    post(api, v)
}

/// A delivery note of 10 Widgets to the Karnataka buyer under `own`, which posts no tax.
fn challan(api: &mut Api, id: u64, own: &Gstin) -> VoucherId {
    let mut v = note_of(BaseVoucherKind::DeliveryNote, KA_BUYER, None, 10, 1_000_000);
    v.id = VoucherId(id);
    v.rare.gst_registration = Some(own.clone());
    post(api, v)
}

fn post(api: &mut Api, mut v: Voucher) -> VoucherId {
    v.number = Some("1".to_owned().into());
    ok(api.execute(Command::PostVoucher(v))).posted.unwrap().id
}

fn road() -> EwbTransport {
    EwbTransport {
        transporter_id: None,
        transporter_name: None,
        mode: Some(TransMode::Road),
        distance_km: 980,
        doc_no: None,
        doc_date: None,
        vehicle_no: Some("MH01AB1234".to_owned()),
        vehicle_type: Some(VehicleType::Regular),
    }
}

fn others() -> NoteMovement {
    NoteMovement {
        sub_supply: SubSupplyType::Others,
        description: Some("On approval".to_owned()),
    }
}

/// Every text printed for `id`, one unmarked copy.
fn printed(api: &Api, id: VoucherId) -> String {
    let setup = PrintSetup {
        copy_labels: Some(Vec::<CopyLabel>::new()),
        ..PrintSetup::default()
    };
    let doc = ok(api.print_voucher_document_with(id, &setup));
    let items = doc.pages.iter().flat_map(|p| p.items.iter());
    let texts: Vec<&str> = items
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.as_str()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect();
    // A line that wraps is broken at a space.
    texts.join(" ")
}

// derived: rule 46(a) and rule 55(1)(ii). Each document shows the address of its own GSTIN and
// not the other's.
#[test]
fn an_invoice_and_a_challan_print_the_address_of_their_own_gstin() {
    let (_dir, mut api) = two(&mumbai());
    let documents = [
        (sale(&mut api, 1, &ka()), sale(&mut api, 2, &mh())),
        (challan(&mut api, 3, &ka()), challan(&mut api, 4, &mh())),
    ];
    for (first, further) in documents {
        let text = printed(&api, first);
        assert!(text.contains("12 Test Road"), "{text}");
        assert!(!text.contains("5 Dock Road"), "{text}");
        let text = printed(&api, further);
        for part in ["5 Dock Road", "Mumbai", "400069", mh().as_str()] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("12 Test Road"), "{text}");
    }
}

// derived: FORM GST INV-01 items 4.3 to 4.8, from the address of the GSTIN on the voucher.
#[test]
fn an_e_invoice_names_the_seller_at_the_address_of_its_gstin() {
    let (_dir, mut api) = two(&mumbai());
    let first = sale(&mut api, 1, &ka());
    let further = sale(&mut api, 2, &mh());
    let seller = |id| {
        let json: Value = serde_json::from_str(&ok(api.einvoice_json(id))).unwrap();
        json["SellerDtls"].clone()
    };
    let s = seller(further);
    assert_eq!(s["Gstin"], mh().as_str());
    assert_eq!(s["Addr1"], "5 Dock Road");
    assert_eq!(s["Addr2"], "Andheri East");
    assert_eq!(s["Loc"], "Mumbai");
    assert_eq!(s["Pin"], 400_069);
    assert_eq!(s["Stcd"], "27");
    let s = seller(first);
    assert_eq!(s["Addr1"], "12 Test Road");
    assert_eq!(s["Pin"], 570_001);
    assert_eq!(s["Stcd"], "29");
}

// derived: FORM GST EWB-01 A.1 and A.2 with note 5: the supplier's GSTIN, and the PIN code of the
// place of dispatch; an invoice's bill and a challan's bill alike.
#[test]
fn an_e_way_bill_starts_from_the_address_of_its_gstin() {
    let (_dir, mut api) = two(&mumbai());
    let invoice = sale(&mut api, 1, &mh());
    let note = challan(&mut api, 2, &mh());
    for json in [
        ok(api.eway_bill_json(invoice, &road())),
        ok(api.delivery_note_eway_bill_json(note, &road(), &others())),
    ] {
        let v: Value = serde_json::from_str(&json).unwrap();
        let bill = &v["billLists"][0];
        assert_eq!(bill["fromGstin"], mh().as_str());
        assert_eq!(bill["fromAddr1"], "5 Dock Road");
        assert_eq!(bill["fromPlace"], "Mumbai");
        assert_eq!(bill["fromPincode"].to_string(), "400069");
        assert_eq!(bill["fromStateCode"].to_string(), "27");
        assert_eq!(bill["actFromStateCode"].to_string(), "27");
    }
}

// derived: without the address no document can carry what the rules ask, so each says which GSTIN
// lacks it and where it is entered. With a line but no PIN code the invoice can print (rule 46(a)
// asks for an address), and the e-invoice cannot be made (item 4.8 is mandatory).
#[test]
fn a_missing_or_incomplete_address_is_refused_by_name() {
    let (_dir, mut api) = two(&Address::default());
    let invoice = sale(&mut api, 1, &mh());
    let note = challan(&mut api, 2, &mh());
    for reason in [
        refusal(api.print_voucher(invoice)),
        refusal(api.print_voucher(note)),
        refusal(api.einvoice_json(invoice)),
        refusal(api.eway_bill_json(invoice, &road())),
        refusal(api.delivery_note_eway_bill_json(note, &road(), &others())),
    ] {
        assert!(reason.contains(mh().as_str()), "{reason}");
        assert!(reason.contains("GSTINs of the company"), "{reason}");
    }
    let no_pin = address(&["5 Dock Road", "Mumbai"], None);
    ok(api.set_registration_address(&mh(), &no_pin));
    assert!(printed(&api, invoice).contains("5 Dock Road"));
    let reason = refusal(api.einvoice_json(invoice));
    for part in [mh().as_str(), "PIN code", "GSTINs of the company"] {
        assert!(reason.contains(part), "{part}: {reason}");
    }
    ok(api.set_registration_address(&mh(), &mumbai()));
    ok(api.einvoice_json(invoice));
}

// derived: an Indian PIN code has six digits (FORM GST INV-01 item 4.8, "Length: 6"); the first
// GSTIN's address is the company's own. What is kept has the GSTIN's State, and can be taken away.
#[test]
fn an_address_is_checked_kept_and_taken_away() {
    let (_dir, mut api) = two(&Address::default());
    let kept = |api: &Api| ok(api.books()).company.registrations[1].address.clone();
    assert_eq!(kept(&api), None);
    for (bad, why) in [
        (address(&["5 Dock Road"], Some("4000")), "six digits"),
        (address(&[" "], Some("400069")), "no line"),
    ] {
        let reason = refusal(api.set_registration_address(&mh(), &bad));
        assert!(reason.contains(why), "{why}: {reason}");
    }
    let reason = refusal(api.set_registration_address(&ka(), &mumbai()));
    assert!(reason.contains("company details"), "{reason}");
    let stranger = gstin_of("33ABCDE1234F1Z");
    let reason = refusal(api.set_registration_address(&stranger, &mumbai()));
    assert!(reason.contains("not a registration"), "{reason}");
    assert_eq!(kept(&api), None);

    let typed = address(&[" 5 Dock Road ", "", "Mumbai"], Some(" 400069 "));
    ok(api.set_registration_address(&mh(), &typed));
    let now = kept(&api).unwrap();
    assert_eq!(now.lines, ["5 Dock Road", "Mumbai"]);
    assert_eq!(now.pincode.as_deref(), Some("400069"));
    assert_eq!(now.state, mh().state());
    ok(api.set_registration_address(&mh(), &Address::default()));
    assert_eq!(kept(&api), None);
}

// derived: rule 46(b): each GSTIN may have an invoice 1, and both now have documents. The number
// alone does not say which is meant; the GSTIN does, and so does the "Seller GSTIN" of the IRP's
// result.
#[test]
fn a_number_of_both_gstins_is_told_apart_by_the_gstin() {
    let (_dir, mut api) = two(&mumbai());
    let first = sale(&mut api, 1, &ka());
    let further = sale(&mut api, 2, &mh());
    let reason = refusal(api.einvoice_voucher("INV", "1"));
    assert!(reason.contains("more than one"), "{reason}");
    assert_eq!(ok(api.einvoice_voucher_of("INV", "1", Some(&ka()))), first);
    assert_eq!(
        ok(api.einvoice_voucher_of("INV", "1", Some(&mh()))),
        further
    );
    let row = |seller: &str| {
        format!(
            "Seller GSTIN,Document Type,Document No.,Ack No.,Ack Date,IRN,Status\n\
             {seller},INV,1,112610000002315,2026-10-05 15:18:00,{IRN},ACT\n"
        )
    };
    let rows = ok(api.import_irp_bulk(&row("")));
    let reason = rows[0].result.clone().unwrap_err();
    assert!(reason.contains("more than one"), "{reason}");
    let rows = ok(api.import_irp_bulk(&row(mh().as_str())));
    assert_eq!(rows[0].result, Ok(further));
    assert!(ok(api.edoc_status(first)).irn.is_none());
}

// derived: the portal holds the GSTIN the bill was made under as the supplier (FORM GST EWB-01
// A.1), so a sale of the further GSTIN with an active bill does not become the first's.
#[test]
fn a_sale_with_an_e_way_bill_of_a_further_gstin_stays_with_it() {
    const ANSWER: &str = r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:18:00 PM","validUpto":"10/10/2026 11:59:00 PM","alert":""}"#;
    // Of one State with the first, so the tax is the same and only the bill tells them apart.
    let second = gstin_of("29ABCDE1234F2Z");
    let (_dir, mut api) = company_file();
    let fort = address(&["9 Fort Road", "Mysuru"], Some("570004"));
    ok(api.add_gst_registration_at(&second, date!(2026 - 04 - 01), false, &fort));
    let id = sale(&mut api, 1, &second);
    ok(api.record_ewb(id, &parse_ewb_response(ANSWER).unwrap()));
    let saved = ok(api.books()).vouchers.get(&id).unwrap().clone();
    let mut moved = saved.clone();
    moved.rare.gst_registration = Some(ka());
    let reason = refusal(api.execute(Command::AlterVoucher(moved)));
    assert!(reason.contains("made under GSTIN"), "{reason}");
    assert!(reason.contains(second.as_str()), "{reason}");
    // Under its own GSTIN it can still be altered.
    let mut noted = saved;
    noted.narration = "Sent by road".into();
    ok(api.execute(Command::AlterVoucher(noted)));
}

// derived: s.25(4): a GSTIN that a voucher records has to stay; one that nothing names goes with
// its address.
#[test]
fn a_gstin_with_an_address_is_removed_unless_a_voucher_records_it() {
    let (_dir, mut api) = two(&mumbai());
    ok(api.remove_gst_registration(&mh()));
    assert_eq!(ok(api.books()).company.registrations.len(), 1);
    let (_dir, mut api) = two(&mumbai());
    sale(&mut api, 1, &mh());
    let reason = refusal(api.remove_gst_registration(&mh()));
    assert!(reason.contains("records it"), "{reason}");
}
