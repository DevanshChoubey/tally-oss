//! S111: the address of delivery and the declaration of rule 46(s) on a tax invoice.
//!
//! provenance: derived. CGST Rules, rule 46(e) and (o)
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25), and
//! clause (s), inserted by Notification No. 14/2022-Central Tax
//! (<https://cbic-gst.gov.in/pdf/central-tax/NN-14-2022-English.pdf>, read 2026-12-25): the
//! declaration is on an invoice issued other than as an e-invoice by a taxpayer above the notified
//! turnover, and says that no e-invoice was required. So a sale that must be an e-invoice never
//! carries it. E-invoicing covers a supply to a registered person and not one to a consumer
//! (Notification No. 13/2020-Central Tax, `ledgerly_gst::einvoice_scope`). All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, Command, DELIVERY_ADDRESS_KEY, DELIVERY_STATE_KEY, EwbTransport, InvoiceSettings,
    PageItem, RULE_46S_DECLARATION, TransMode, VehicleType,
};
use ledgerly_core::{LedgerId, Outcome, VoucherId};
use ledgerly_model::{
    Address, BaseVoucherKind, PartyDetails, RegistrationType, ReservedGroup, Voucher,
};
use s23_fixture::{KA_BUYER, company_file, note_of, ok, plain, save_note, state};
use time::macros::date;

const WALK_IN: LedgerId = LedgerId(40);

fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let mut consumer = plain(WALK_IN, "Walk-in", ReservedGroup::SundryDebtors);
    consumer.party = Some(PartyDetails {
        registration: RegistrationType::Consumer,
        gstin: None,
        pan: None,
        state: Some(state(29)),
        address: Address {
            lines: vec!["1 Sample Street".to_owned()],
            ..Address::default()
        },
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    ok(api.execute(Command::CreateLedger(consumer)));
    (dir, api)
}

/// A sale of one Widget for 1,000.00 within Karnataka, on 5 October 2026.
fn sale(buyer: LedgerId) -> Voucher {
    note_of(BaseVoucherKind::Sales, buyer, Some(29), 1, 100_000)
}

/// `v` as the second voucher of the books.
fn second(mut v: Voucher) -> Voucher {
    v.id = VoucherId(2);
    v
}

fn delivered(buyer: LedgerId, address: &str, code: &str) -> Voucher {
    let mut v = sale(buyer);
    for (key, value) in [(DELIVERY_ADDRESS_KEY, address), (DELIVERY_STATE_KEY, code)] {
        if !value.is_empty() {
            v.rare.extra.insert(key.to_owned(), value.to_owned());
        }
    }
    v
}

/// The printed words, joined, so that a wrapped paragraph reads as one.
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
fn an_address_of_delivery_prints_with_its_state_and_code() {
    let (_dir, mut api) = file();
    let id = save_note(
        &mut api,
        "SI/1",
        delivered(KA_BUYER, "4 Dock Road, Hubballi 580001", "29"),
    );
    let t = printed(&api, id);
    let wanted = "Address of delivery: 4 Dock Road, Hubballi 580001. State: 29-Karnataka";
    assert!(t.contains(wanted), "{t}");
}

#[test]
fn the_buyers_own_address_is_not_repeated() {
    // Rule 46(o): "where the same is different". The buyer's address is 7 Buyer Lane, Bengaluru,
    // PIN 560001, in Karnataka.
    let (_dir, mut api) = file();
    let same = save_note(
        &mut api,
        "SI/1",
        delivered(KA_BUYER, "7 buyer lane, Bengaluru 560001", "29"),
    );
    let none = save_note(&mut api, "SI/2", second(sale(KA_BUYER)));
    for id in [same, none] {
        let t = printed(&api, id);
        assert!(!t.contains("Address of delivery"), "{t}");
    }
}

#[test]
fn an_address_of_delivery_without_its_state_is_refused() {
    let (_dir, mut api) = file();
    let id = save_note(&mut api, "SI/1", delivered(KA_BUYER, "4 Dock Road", ""));
    match api.print_voucher_document(id) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("no State"), "{}", u.reason),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn the_declaration_prints_only_where_no_e_invoice_is_required() {
    let (_dir, mut api) = file();
    let to_registered = save_note(&mut api, "SI/1", sale(KA_BUYER));
    let to_consumer = save_note(&mut api, "SI/2", second(sale(WALK_IN)));
    let carries = |api: &Api, id| printed(api, id).contains(RULE_46S_DECLARATION);
    // Nothing says the turnover is above the notified amount.
    assert!(!carries(&api, to_registered));
    assert!(!carries(&api, to_consumer));

    // The company says so, and that it need not issue e-invoices.
    ok(api.set_invoice_settings(&InvoiceSettings {
        declaration: true,
        ..InvoiceSettings::default()
    }));
    assert!(api.invoice_settings().unwrap().declaration);
    assert!(carries(&api, to_registered));
    assert!(carries(&api, to_consumer));

    // E-invoicing applies to it: the sale to a registered buyer must be an e-invoice, so the
    // declaration would be false whatever was chosen.
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    assert!(!carries(&api, to_registered));
    assert!(carries(&api, to_consumer));

    // The sale e-invoicing does not cover carries it without the choice.
    ok(api.set_invoice_settings(&InvoiceSettings::default()));
    assert!(!carries(&api, to_registered));
    assert!(carries(&api, to_consumer));
}

#[test]
fn an_e_way_bill_is_not_written_to_the_buyers_address_when_the_goods_go_elsewhere() {
    let (_dir, mut api) = file();
    let id = save_note(
        &mut api,
        "SI/1",
        delivered(KA_BUYER, "4 Dock Road, Hubballi 580001", "29"),
    );
    let road = EwbTransport {
        transporter_id: None,
        transporter_name: None,
        mode: Some(TransMode::Road),
        distance_km: 120,
        doc_no: None,
        doc_date: None,
        vehicle_no: Some("KA01AB1234".to_owned()),
        vehicle_type: Some(VehicleType::Regular),
    };
    match api.eway_bill_json(id, &road) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("ship-to"), "{}", u.reason),
        other => panic!("expected a refusal, got {other:?}"),
    }
}
