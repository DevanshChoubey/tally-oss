//! Round s110: what the CGST Rules ask of each paper a sale or a note prints as, through the API.
//!
//! Provenance: `derived`, by hand, from the consolidated CGST Rules as amended up to 1 January 2022
//! (<https://cbic-gst.gov.in/pdf/01012022-CGST-Rules-2017-amended_Part-A.pdf>, read 2026-12-21):
//! rule 46 (tax invoice, and the endorsement of its third proviso), 46A (invoice-cum-bill of
//! supply), 49 (bill of supply) and 53(1A) (credit note). The items: Widget (HSN 8501) at 18%,
//! Gadget (HSN 8504) at 18% and Grain (HSN 1001), which is exempt.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, PageItem};
use ledgerly_core::{Hsn, LedgerId, Outcome, StockItemId, VoucherId};
use ledgerly_model::{
    Address, BaseVoucherKind, GstHistory, InventoryLine, PartyDetails, RegistrationType,
    ReservedGroup, ReservedLedger, StockItem, Taxability, Voucher, VoucherMode,
    party_registration::PartyRegistration,
};
use s23_fixture::{
    KA_BUYER, SALES, company_file, gstin_of, invoice, items, note_of, ok, plain, save_note, state,
    widget,
};
use time::macros::date;

const GADGET: StockItemId = StockItemId(2);
const GRAIN: StockItemId = StockItemId(3);
const WALK_IN: LedgerId = LedgerId(40);
const ABROAD: LedgerId = LedgerId(41);

fn party(id: LedgerId, name: &str, registration: RegistrationType, country: &str) -> Command {
    let mut ledger = plain(id, name, ReservedGroup::SundryDebtors);
    ledger.party = Some(PartyDetails {
        registration,
        gstin: None,
        pan: None,
        state: (registration == RegistrationType::Consumer).then(|| state(29)),
        address: Address {
            lines: vec!["1 Sample Street".to_owned()],
            country: country.to_owned(),
            ..Address::default()
        },
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    Command::CreateLedger(ledger)
}

fn books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: GADGET,
        name: "Gadget".to_owned(),
        hsn: Some(Hsn::parse("8504").unwrap()),
        ..widget()
    })));
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: GRAIN,
        name: "Grain".to_owned(),
        hsn: Some(Hsn::parse("1001").unwrap()),
        gst_history: vec![GstHistory {
            effective_from: date!(2025 - 09 - 22),
            taxability: Taxability::Exempt,
            rate_percent: None,
        }],
        ..widget()
    })));
    ok(api.execute(party(
        WALK_IN,
        "Walk-in",
        RegistrationType::Consumer,
        "India",
    )));
    ok(api.execute(party(
        ABROAD,
        "Overseas Buyer",
        RegistrationType::Overseas,
        "Germany",
    )));
    (dir, api)
}

fn of(item: StockItemId, qty: i64, paise: i64) -> InventoryLine {
    let mut line = items(qty, paise, SALES).remove(0);
    line.item = item;
    line
}

fn sale(buyer: LedgerId, pos: Option<u8>, lines: Vec<InventoryLine>) -> Voucher {
    Voucher {
        inventory_lines: lines.into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            buyer,
            pos,
            Vec::new(),
        )
    }
}

fn printed(api: &Api, id: VoucherId) -> Vec<String> {
    let doc = match api.print_voucher_document(id).unwrap() {
        Outcome::Value(doc) => doc,
        Outcome::Unsupported(u) => panic!("not printed: {u:?}"),
    };
    doc.pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.clone()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect()
}

fn has(texts: &[String], wanted: &str) -> bool {
    texts.iter().any(|t| t == wanted)
}

#[test]
fn a_saved_credit_note_prints_with_the_invoice_it_corrects() {
    // derived: 2 Widgets back at 1,000.00 each: 2,000.00, CGST 9% 180.00 and SGST 9% 180.00:
    // 2,360.00, credited to the buyer. Rule 53(1A)(g): the invoice's number and date.
    let (_dir, mut api) = books();
    save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let mut note = note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 2, 200_000);
    note.reference = Some("SI/0001".into());
    note.reference_date = Some(date!(2026 - 10 - 05));
    note.id = VoucherId(2);
    let id = save_note(&mut api, "CN/0001", note);
    let t = printed(&api, id);
    assert!(has(&t, "Credit Note"), "{t:?}");
    assert!(has(&t, "Credit Note No: CN/0001"), "{t:?}");
    assert!(
        has(&t, "Original invoice: SI/0001 dated 05-10-2026"),
        "{t:?}"
    );
    assert!(
        has(&t, "2,000.00") && has(&t, "360.00") && has(&t, "2,360.00"),
        "{t:?}"
    );
}

#[test]
fn a_sale_of_exempt_goods_alone_is_a_bill_of_supply_with_no_tax_on_it() {
    // derived: s.31(3)(c), "instead of a tax invoice, a bill of supply"; rule 49 lists the value of
    // supply and no rate or tax. 5 Grain for 500.00: nothing is added to it.
    let (_dir, mut api) = books();
    let id = save_note(
        &mut api,
        "SI/0001",
        sale(KA_BUYER, Some(29), vec![of(GRAIN, 5, 50_000)]),
    );
    let t = printed(&api, id);
    assert!(has(&t, "Bill of Supply"), "{t:?}");
    assert!(has(&t, "Bill of Supply No: SI/0001"), "{t:?}");
    assert!(has(&t, "Value of supply") && has(&t, "500.00"), "{t:?}");
    for absent in [
        "Tax Invoice",
        "Tax summary",
        "Taxable value",
        "Total tax",
        "GST",
    ] {
        assert!(!has(&t, absent), "{absent} in {t:?}");
    }
}

#[test]
fn taxable_and_exempt_goods_to_an_unregistered_buyer_are_on_one_invoice_cum_bill_of_supply() {
    // derived: rule 46A. 1 Widget 1,000.00 taxable at 18% (90.00 + 90.00) and 5 Grain 500.00
    // exempt: 1,000.00 + 500.00 + 180.00 = 1,680.00. The taxable value is 1,000.00, not 1,500.00.
    let (_dir, mut api) = books();
    let lines = vec![of(StockItemId(1), 1, 100_000), of(GRAIN, 5, 50_000)];
    let id = save_note(&mut api, "SI/0001", sale(WALK_IN, Some(29), lines));
    let t = printed(&api, id);
    assert!(has(&t, "Invoice-cum-Bill of Supply"), "{t:?}");
    let after = |label: &str| {
        // The labels stand in the totals block, after the tables that share some of their words.
        let at = t.iter().rposition(|x| x == label).unwrap();
        t[at + 1].clone()
    };
    assert_eq!(after("Taxable value"), "1,000.00");
    assert_eq!(after("Exempt value"), "500.00");
    assert_eq!(after("Total tax"), "180.00");
    assert_eq!(after("Grand total"), "1,680.00");
    assert!(has(&t, "State: 29-Karnataka"), "{t:?}");
}

#[test]
fn taxable_and_exempt_goods_to_a_registered_buyer_are_refused_naming_the_two_documents() {
    // derived: s.31(1) and s.31(3)(c) name a document each, and rule 46A joins them only "to an
    // unregistered person".
    let (_dir, mut api) = books();
    let lines = vec![of(StockItemId(1), 1, 100_000), of(GRAIN, 5, 50_000)];
    let id = save_note(&mut api, "SI/0001", sale(KA_BUYER, Some(29), lines));
    let Outcome::Unsupported(u) = api.print_voucher_document(id).unwrap() else {
        panic!("printed");
    };
    assert!(u.reason.contains("rule 46A"), "{}", u.reason);
}

#[test]
fn an_export_carries_the_endorsement_of_its_kind_and_the_country() {
    // derived: rule 46, third proviso. Two items of two HSN codes under a letter of undertaking:
    // no tax, 1,000.00 + 2,000.00 = 3,000.00. With payment: IGST 18% of 1,000.00 = 180.00.
    let (_dir, mut api) = books();
    let with = |option: &str, lines| {
        let mut v = sale(ABROAD, None, lines);
        v.rare
            .extra
            .insert("gst_supply_option".into(), option.into());
        v
    };
    let lines = vec![of(StockItemId(1), 1, 100_000), of(GADGET, 1, 200_000)];
    let id = save_note(&mut api, "SI/0001", with("under_lut", lines));
    let t = printed(&api, id);
    let whole = t.join(" ");
    assert!(has(&t, "Tax Invoice"), "{t:?}");
    assert!(
        whole.contains(
            "SUPPLY MEANT FOR EXPORT/SUPPLY TO SEZ UNIT OR SEZ DEVELOPER FOR AUTHORISED OPERATIONS \
             UNDER BOND OR LETTER OF UNDERTAKING WITHOUT PAYMENT OF INTEGRATED TAX"
        ),
        "{whole}"
    );
    assert!(has(&t, "Country of destination: Germany"), "{t:?}");
    assert!(
        has(&t, "8501") && has(&t, "8504") && has(&t, "3,000.00"),
        "{t:?}"
    );

    let lines = vec![of(StockItemId(1), 1, 100_000)];
    let mut paid = with("with_payment", lines);
    paid.id = VoucherId(2);
    let id = save_note(&mut api, "SI/0002", paid);
    let whole = printed(&api, id).join(" ");
    assert!(whole.contains("ON PAYMENT OF INTEGRATED TAX"), "{whole}");
    assert!(whole.contains("1,180.00"), "{whole}");
}

const CASH: LedgerId = LedgerId(42);

/// Books that also have Cash, which is no person and has no party details.
fn books_with_cash() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = books();
    ok(api.execute(Command::CreateLedger(plain(
        CASH,
        "Cash",
        ReservedGroup::CashInHand,
    ))));
    (dir, api)
}

#[test]
fn a_cash_sale_below_fifty_thousand_prints_without_the_buyers_address() {
    // derived: rule 46(e) asks for an unregistered recipient's address "where the value of the
    // taxable supply is fifty thousand rupees or more"; 46(f) below that only on request.
    // 1 Widget at 49,999.00: CGST 9% 4,499.91 and SGST 9% 4,499.91, 58,998.82 in all, which the
    // invoice rounds to the rupee: + 0.18 = 58,999.00. The value that counts is the taxable one, so
    // the total above 50,000 changes nothing.
    let (_dir, mut api) = books_with_cash();
    let lines = vec![of(StockItemId(1), 1, 4_999_900)];
    let mut round = plain(LedgerId(43), "Round off", ReservedGroup::IndirectExpenses);
    round.reserved = Some(ReservedLedger::InvoiceRounding);
    ok(api.execute(Command::CreateLedger(round)));
    let id = save_note(&mut api, "SI/0001", sale(CASH, Some(29), lines));
    let t = printed(&api, id);
    assert!(has(&t, "Tax Invoice"), "{t:?}");
    assert!(has(&t, "Name: Cash"), "{t:?}");
    assert!(has(&t, "GSTIN: Unregistered"), "{t:?}");
    assert!(has(&t, "49,999.00") && has(&t, "0.18"), "{t:?}");
    assert!(has(&t, "58,999.00"), "{t:?}");
}

#[test]
fn a_cash_sale_of_fifty_thousand_is_refused_until_the_buyer_is_named() {
    // derived: rule 46(e), "fifty thousand rupees or more": 50,000.00 itself needs the address.
    let (_dir, mut api) = books_with_cash();
    let lines = vec![of(StockItemId(1), 1, 5_000_000)];
    let id = save_note(&mut api, "SI/0001", sale(CASH, Some(29), lines));
    let why = format!("{:?}", api.print_voucher_document(id));
    assert!(why.contains("rule 46(e)"), "{why}");
}

#[test]
fn a_buyer_registered_since_the_last_sale_gets_no_invoice_cum_bill_of_supply() {
    // derived: rule 46A joins the two documents only for "an unregistered person". The buyer is
    // registered from 1 October 2026 and the sale is of 5 October.
    let (_dir, mut api) = books();
    let Command::CreateLedger(mut ledger) =
        party(CASH, "Grown Shop", RegistrationType::Consumer, "India")
    else {
        panic!("a ledger");
    };
    ledger
        .party
        .as_mut()
        .unwrap()
        .registration_changes
        .push(PartyRegistration {
            from: date!(2026 - 10 - 01),
            registration: RegistrationType::Regular,
            gstin: Some(gstin_of(s23_fixture::KA_BUYER_GSTIN)),
            uin: None,
            state: Some(state(29)),
            address: None,
        });
    ok(api.execute(Command::CreateLedger(ledger)));
    let lines = vec![of(StockItemId(1), 1, 100_000), of(GRAIN, 5, 50_000)];
    let id = save_note(&mut api, "SI/0001", sale(CASH, Some(29), lines));
    let Outcome::Unsupported(u) = api.print_voucher_document(id).unwrap() else {
        panic!("printed");
    };
    assert!(u.reason.contains("rule 46A"), "{}", u.reason);
}
