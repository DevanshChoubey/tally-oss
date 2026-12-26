//! S111: a separate address of delivery is written to the e-invoice's `ShipDtls` or the export is
//! refused by name; it is never left out silently.
//!
//! provenance: derived. FORM GST INV-1, annexure A 1.0 "Ship To Details"
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-B-Forms.pdf>, read 2026-12-25): legal
//! name, address 1, place, PIN code (a number, 6 digits) and State code are mandatory in the section.
//! The tags `Gstin`, `LglNm`, `Addr1`, `Loc`, `Pin` and `Stcd` of `ShipDtls`, and `URP` for an
//! unregistered consignee: <https://help.tallysolutions.com/e-invoice-faq/> and
//! <https://help.tallysolutions.com/generate-irn-print-qr-code/>, read 2026-12-25. Every expected value
//! below is the one the voucher was given. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, ApiError, Command, DELIVERY_ADDRESS_KEY, DELIVERY_GSTIN_KEY, DELIVERY_NAME_KEY,
    DELIVERY_PIN_KEY, DELIVERY_PLACE_KEY, DELIVERY_STATE_KEY, EInvoiceExportResult,
    EInvoiceSection, EwbTransport, NoteMovement, PageItem, SubSupplyType, TransMode, VehicleType,
};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::{BaseVoucherKind, Voucher};
use s23_fixture::{KA_BUYER, KA_BUYER_GSTIN, company_file, gstin_of, note_of, ok, save_note};
use serde_json::{Value, json};
use time::macros::date;

const DOCK: &str = "27LMNOP4321Q1Z";

/// A document of one Widget for 1,000.00 to the Karnataka buyer, carrying `extra`.
fn document(base: BaseVoucherKind, extra: &[(&str, &str)]) -> Voucher {
    let mut v = note_of(base, KA_BUYER, Some(29), 1, 100_000);
    for (key, value) in extra {
        v.rare.extra.insert((*key).to_owned(), (*value).to_owned());
    }
    v
}

/// The whole address of delivery, in Maharashtra (27), with `gstin`.
fn whole(gstin: &str) -> Vec<(&'static str, &str)> {
    vec![
        (DELIVERY_ADDRESS_KEY, "4 Dock Road"),
        (DELIVERY_STATE_KEY, "27"),
        (DELIVERY_NAME_KEY, "Dock Traders"),
        (DELIVERY_PLACE_KEY, "Pune"),
        (DELIVERY_PIN_KEY, "411001"),
        (DELIVERY_GSTIN_KEY, gstin),
    ]
}

fn sale(api: &mut Api, extra: &[(&str, &str)]) -> VoucherId {
    save_note(api, "SI/1", document(BaseVoucherKind::Sales, extra))
}

fn road() -> EwbTransport {
    EwbTransport {
        transporter_id: None,
        transporter_name: None,
        mode: Some(TransMode::Road),
        distance_km: 840,
        doc_no: None,
        doc_date: None,
        vehicle_no: Some("KA01AB1234".to_owned()),
        vehicle_type: Some(VehicleType::Regular),
    }
}

fn parsed(out: Result<Outcome<String>, ApiError>) -> Value {
    serde_json::from_str(&ok(out)).unwrap()
}

fn refused(out: Result<Outcome<String>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn shipped(gstin: &str) -> Value {
    json!({
        "Gstin": gstin,
        "LglNm": "Dock Traders",
        "Addr1": "4 Dock Road",
        "Loc": "Pune",
        "Pin": 411_001,
        "Stcd": "27",
    })
}

#[test]
fn a_whole_address_of_delivery_is_written_to_ship_dtls() {
    let (_dir, mut api) = company_file();
    let gstin = gstin_of(DOCK);
    let id = sale(&mut api, &whole(gstin.as_str()));
    let json = parsed(api.einvoice_json(id));
    assert_eq!(json["ShipDtls"], shipped(gstin.as_str()));
    // The buyer stays the buyer, and the place of supply what the sale says.
    assert_eq!(
        json["BuyerDtls"]["Gstin"],
        gstin_of(KA_BUYER_GSTIN).as_str()
    );
    assert_eq!(json["BuyerDtls"]["Pos"], "29");
}

#[test]
fn an_unregistered_receiver_is_urp() {
    let (_dir, mut api) = company_file();
    let id = sale(&mut api, &whole("URP"));
    assert_eq!(parsed(api.einvoice_json(id))["ShipDtls"], shipped("URP"));
}

#[test]
fn part_b_goes_with_the_ship_to_details() {
    let (_dir, mut api) = company_file();
    let gstin = gstin_of(DOCK);
    let id = sale(&mut api, &whole(gstin.as_str()));
    let json = parsed(api.einvoice_json_with_ewb(id, &road()));
    assert_eq!(json["ShipDtls"], shipped(gstin.as_str()));
    assert_eq!(json["EwbDtls"]["Distance"], 840);
}

#[test]
fn a_sale_without_one_writes_no_ship_dtls() {
    let (_dir, mut api) = company_file();
    let id = sale(&mut api, &[]);
    assert!(parsed(api.einvoice_json(id)).get("ShipDtls").is_none());
}

#[test]
fn a_credit_note_carries_its_own_address_of_delivery() {
    let (_dir, mut api) = company_file();
    let note = document(BaseVoucherKind::CreditNote, &whole("URP"));
    let id = save_note(&mut api, "CN/1", note);
    let json = parsed(api.einvoice_json(id));
    assert_eq!(json["DocDtls"]["Typ"], "CRN");
    assert_eq!(json["ShipDtls"], shipped("URP"));
}

#[test]
fn a_one_line_address_is_refused_with_what_it_lacks_and_still_prints() {
    let (dir, mut api) = company_file();
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    // The PIN code in the line is not read out of it.
    let id = sale(
        &mut api,
        &[
            (DELIVERY_ADDRESS_KEY, "4 Dock Road, Pune 411001"),
            (DELIVERY_STATE_KEY, "27"),
        ],
    );
    let why = refused(api.einvoice_json(id));
    for lacking in ["the name", "the place", "the PIN code", "the GSTIN"] {
        assert!(why.contains(lacking), "{lacking}: {why}");
    }
    assert!(!why.contains("the State"), "{why}");
    assert_eq!(refused(api.einvoice_json_with_ewb(id, &road())), why);

    // The report and the export of many say the same.
    let (from, to) = (date!(2026 - 10 - 01), date!(2026 - 10 - 31));
    let report = ok(api.einvoice_report(from, to));
    assert_eq!(report.rows[0].section, EInvoiceSection::MissingInformation);
    assert!(report.rows[0].detail.contains("the PIN code"));
    let done = ok(api.export_einvoices(from, to, &[id], dir.path()));
    match &done[0].result {
        EInvoiceExportResult::NotWritten(why) => assert!(why.contains("the PIN code"), "{why}"),
        EInvoiceExportResult::Written(path) => panic!("written to {}", path.display()),
    }
    assert!(
        printed(&api, id)
            .contains("Address of delivery: 4 Dock Road, Pune 411001. State: 27-Maharashtra")
    );
}

#[test]
fn a_pin_code_or_gstin_that_is_not_one_is_refused() {
    for (key, bad, named) in [
        (DELIVERY_PIN_KEY, "4110", "PIN code 4110"),
        (DELIVERY_PIN_KEY, "011001", "PIN code 011001"),
        (DELIVERY_GSTIN_KEY, "27ABC", "27ABC"),
        (DELIVERY_STATE_KEY, "Pune", "the State"),
    ] {
        let (_dir, mut api) = company_file();
        let mut extra = whole("URP");
        extra.push((key, bad));
        let id = sale(&mut api, &extra);
        let why = refused(api.einvoice_json(id));
        assert!(why.contains(named), "{why}");
    }
}

/// The printed words, joined.
fn printed(api: &Api, id: VoucherId) -> String {
    let doc = ok(api.print_voucher_document(id));
    let items = doc.pages.iter().flat_map(|p| &p.items);
    let texts: Vec<&str> = items
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.as_str()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect();
    texts.join(" ")
}

#[test]
fn the_place_and_pin_code_print_once() {
    // The address typed without them, and with them.
    for address in ["4 Dock Road", "4 Dock Road, Pune 411001"] {
        let (_dir, mut api) = company_file();
        let mut extra = whole("URP");
        extra[0].1 = address;
        let id = sale(&mut api, &extra);
        let t = printed(&api, id);
        let wanted = "Address of delivery: Dock Traders, 4 Dock Road, Pune 411001. State: \
                      27-Maharashtra";
        assert!(t.contains(wanted), "{t}");
    }
}

#[test]
fn an_altered_address_of_delivery_needs_a_new_export() {
    let (dir, mut api) = company_file();
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    let id = sale(&mut api, &whole("URP"));
    let (from, to) = (date!(2026 - 10 - 01), date!(2026 - 10 - 31));
    ok(api.export_einvoices(from, to, &[id], dir.path()));
    let section = |api: &Api| ok(api.einvoice_report(from, to)).rows[0].section;
    assert_eq!(section(&api), EInvoiceSection::Exported);

    let before = ok(api.books()).vouchers.get(&id).unwrap().clone();
    let mut moved = before.clone();
    moved
        .rare
        .extra
        .insert(DELIVERY_PIN_KEY.to_owned(), "411002".to_owned());
    ok(api.execute(Command::AlterVoucher(moved)));
    assert_eq!(section(&api), EInvoiceSection::Pending);
    ok(api.execute(Command::AlterVoucher(before)));
    assert_eq!(section(&api), EInvoiceSection::Exported);
}

#[test]
fn a_copy_keeps_the_address_of_delivery() {
    let (_dir, mut api) = company_file();
    let id = sale(&mut api, &whole("URP"));
    let copy = ok(api.duplicate_voucher(id, None));
    for (key, value) in whole("URP") {
        assert_eq!(copy.rare.extra.get(key).map(|v| &**v), Some(value), "{key}");
    }
}

#[test]
fn an_e_way_bill_json_is_refused_even_with_every_particular() {
    let (_dir, mut api) = company_file();
    let id = sale(&mut api, &whole("URP"));
    let why = refused(api.eway_bill_json(id, &road()));
    assert!(why.contains("ship-to"), "{why}");
    // With e-invoicing, the way that carries it is named instead.
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    let why = refused(api.eway_bill_json(id, &road()));
    assert!(why.contains("with the IRN"), "{why}");
}

#[test]
fn a_delivery_note_with_one_gets_neither_an_e_way_bill_nor_a_challan() {
    let (_dir, mut api) = company_file();
    let mut note = document(BaseVoucherKind::DeliveryNote, &whole("URP"));
    note.number = Some("DN/1".to_owned().into());
    let id = ok(api.execute(Command::PostVoucher(note)))
        .posted
        .unwrap()
        .id;
    let movement = NoteMovement {
        sub_supply: SubSupplyType::Others,
        description: Some("Branch transfer".to_owned()),
    };
    let why = refused(api.delivery_note_eway_bill_json(id, &road(), &movement));
    assert!(why.contains("DN/1") && why.contains("ship-to"), "{why}");
    match api.print_voucher_document(id) {
        Ok(Outcome::Unsupported(u)) => {
            assert!(u.reason.contains("address of delivery"), "{}", u.reason);
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

// derived: an import keeps the consignee's tags as they came. The buyer's own name, GSTIN, State and
// PIN code say nothing new; another State or name is another place of delivery.
#[test]
fn an_imported_consignee_or_despatch_place_is_not_left_out_silently() {
    let own_gstin = gstin_of(KA_BUYER_GSTIN);
    let (_dir, mut api) = company_file();
    let id = sale(
        &mut api,
        &[
            ("CONSIGNEEGSTIN", own_gstin.as_str()),
            ("CONSIGNEESTATENAME", "Karnataka"),
            ("CONSIGNEENAME", "ka buyer"),
            ("DISPATCHFROMSTATENAME", "Karnataka"),
        ],
    );
    assert!(parsed(api.einvoice_json(id)).get("ShipDtls").is_none());
    ok(api.eway_bill_json(id, &road()));

    for (key, value) in [
        ("CONSIGNEESTATENAME", "Kerala"),
        ("DISPATCHFROMSTATENAME", "Goa"),
    ] {
        let (_dir, mut api) = company_file();
        let id = sale(&mut api, &[(key, value)]);
        for why in [
            refused(api.einvoice_json(id)),
            refused(api.eway_bill_json(id, &road())),
        ] {
            assert!(why.contains(key) && why.contains(value), "{why}");
        }
    }
}
