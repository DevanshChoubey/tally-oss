//! S110: the printed delivery challan and the printed sales and purchase order.
//!
//! provenance: derived from rule 55 of the CGST Rules, 2017
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, as amended up to
//! 1 June 2021, read 2026-12-21): sub-rule (1) lists the particulars, sub-rule (2) the three
//! copies and their marks.
//!
//! The document is 10 Widgets (HSN 8501, 18 per cent) at 1,000.00 for 10,000.00 (1,000,000
//! paise), dated 5 October 2026, from the Karnataka company (29). 18 per cent of 10,000.00 is
//! 1,800.00: within Karnataka CGST 9% 900.00 and SGST 9% 900.00, to Maharashtra IGST 1,800.00.
//! With tax it totals 11,800.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, Command, CopyLabel, InvoiceSettings, PageItem, PrintSetup, PrintedDocument, copy_choices,
};
use ledgerly_core::{LedgerId, Paise, SignedAmount, StateCode, VoucherId};
use ledgerly_model::party_registration::PartyRegistration;
use ledgerly_model::{
    Address, BaseVoucherKind, DeliveryPurpose, LedgerLine, RegistrationType, ReservedGroup,
    Voucher, VoucherStatus,
};
use s23_fixture::{
    CGST, COMPANY, IGST, KA_BUYER, KA_BUYER_GSTIN, MH_BUYER, SALES, SGST, SUPPLIER, company_file,
    gstin_of, note_of, ok, party,
};
use time::macros::date;

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// A delivery note of the Widgets to `to`, posting `tax` when there is any.
fn note(to: LedgerId, purpose: Option<DeliveryPurpose>, tax: &[(LedgerId, i64)]) -> Voucher {
    let mut v = note_of(BaseVoucherKind::DeliveryNote, to, None, 10, 1_000_000);
    if let Some(p) = purpose {
        v.rare.delivery_purpose = Some(p);
    }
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

fn post(api: &mut Api, number: &str, mut v: Voucher) -> VoucherId {
    v.number = Some(number.to_owned().into());
    ok(api.execute(Command::PostVoucher(v))).posted.unwrap().id
}

fn page_texts(doc: &PrintedDocument, page: usize) -> Vec<String> {
    let items = doc.pages[page].items.iter();
    items
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.clone()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect()
}

/// One unmarked copy, so that every text is there once.
fn unmarked() -> PrintSetup {
    PrintSetup {
        copy_labels: Some(Vec::new()),
        ..PrintSetup::default()
    }
}

fn once(api: &Api, id: VoucherId) -> Vec<String> {
    let doc = ok(api.print_voucher_document_with(id, &unmarked()));
    assert_eq!(doc.pages.len(), 1);
    page_texts(&doc, 0)
}

fn has(texts: &[String], wanted: &[&str]) {
    for w in wanted {
        assert!(texts.iter().any(|t| t == w), "{w} not in {texts:?}");
    }
}

fn lacks(texts: &[String], unwanted: &[&str]) {
    for w in unwanted {
        assert!(!texts.iter().any(|t| t == w), "{w} in {texts:?}");
    }
}

/// The text printed on the same line after `label`.
fn after<'a>(texts: &'a [String], label: &str) -> &'a str {
    let at = texts.iter().rposition(|t| t == label).unwrap();
    &texts[at + 1]
}

fn refusal(api: &Api, id: VoucherId, setup: &PrintSetup) -> String {
    match api.print_voucher_document_with(id, setup) {
        Ok(ledgerly_core::Outcome::Unsupported(u)) => u.reason,
        Ok(ledgerly_core::Outcome::Value(_)) => panic!("expected a refusal"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_job_work_challan_carries_rule_55s_particulars_and_charges_no_tax() {
    let (_dir, mut api) = company_file();
    let id = post(
        &mut api,
        "DN/0001",
        note(KA_BUYER, Some(DeliveryPurpose::JobWork), &[]),
    );
    let t = once(&api, id);
    has(
        &t,
        &[
            "Test Traders",
            &format!("GSTIN: {}", gstin_of(COMPANY).as_str()),
            "Delivery Challan",
            "Challan No: DN/0001",
            "Date: 05-10-2026",
            "Purpose: Job work",
            "Name: Ka Buyer",
            "Address: 7 Buyer Lane, Bengaluru, 560001",
            &format!("GSTIN: {}", gstin_of(KA_BUYER_GSTIN).as_str()),
            "Place of supply: 29-Karnataka",
            "Widget",
            "8501",
            "10",
            "pcs",
            "1000.00",
            "No tax is charged on this challan.",
            // Rule 55(1)(ix) asks for a signature, though the company set no signatory line.
            "For Test Traders",
            "Authorised signatory",
        ],
    );
    assert_eq!(after(&t, "Taxable value"), "10,000.00");
    lacks(&t, &["CGST", "SGST", "IGST", "GST", "18%", "Total"]);
}

#[test]
fn a_challan_that_charges_tax_prints_it_by_head() {
    let (_dir, mut api) = company_file();
    let within = post(
        &mut api,
        "DN/0001",
        note(KA_BUYER, None, &[(CGST, 90_000), (SGST, 90_000)]),
    );
    let t = once(&api, within);
    has(&t, &["18%", "Place of supply: 29-Karnataka"]);
    assert_eq!(after(&t, "CGST"), "900.00");
    assert_eq!(after(&t, "SGST"), "900.00");
    assert_eq!(after(&t, "Total"), "11,800.00");
    lacks(&t, &["IGST", "No tax is charged on this challan."]);

    let mut v = note(MH_BUYER, None, &[(IGST, 180_000)]);
    v.id = VoucherId(2);
    let across = post(&mut api, "DN/0002", v);
    let t = once(&api, across);
    // Rule 55(1)(viii): the place of supply, the consignee's State here.
    has(&t, &["18%", "Place of supply: 27-Maharashtra"]);
    assert_eq!(after(&t, "IGST"), "1,800.00");
    assert_eq!(after(&t, "Total"), "11,800.00");
    lacks(&t, &["CGST", "SGST"]);
}

#[test]
fn liquid_gas_prints_its_tax_and_a_provisional_quantity() {
    let (_dir, mut api) = company_file();
    let id = post(
        &mut api,
        "DN/0001",
        note(KA_BUYER, Some(DeliveryPurpose::LiquidGas), &[]),
    );
    let t = once(&api, id);
    assert!(
        t.iter().any(|w| w.contains("(provisional)")),
        "rule 55(1)(v): {t:?}"
    );
    assert_eq!(after(&t, "CGST"), "900.00");
    assert_eq!(after(&t, "Total"), "11,800.00");
}

// provenance: derived. 10,000 pcs at Rs 1,000 are Rs 1,00,00,000; 9% each of CGST and SGST is
// Rs 9,00,000. An amount broken over two lines would read as two amounts.
#[test]
fn a_challan_of_a_large_amount_breaks_no_figure_or_heading() {
    let (_dir, mut api) = company_file();
    let mut large = note_of(
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        None,
        10_000,
        1_000_000_000,
    );
    large.rare.delivery_purpose = Some(DeliveryPurpose::LiquidGas);
    let id = post(&mut api, "DN/0001", large);
    let t = once(&api, id);
    for whole in ["HSN/SAC", "(provisional)", "10000"] {
        assert!(t.iter().any(|w| w == whole), "{whole}: {t:?}");
    }
    // In the table and in the total under it.
    for figure in ["1,00,00,000.00", "9,00,000.00"] {
        assert!(t.iter().filter(|w| *w == figure).count() >= 2, "{t:?}");
    }
}

#[test]
fn a_challan_whose_posted_tax_is_not_the_engines_is_refused() {
    let (_dir, mut api) = company_file();
    let id = post(
        &mut api,
        "DN/0001",
        note(KA_BUYER, None, &[(CGST, 80_000), (SGST, 90_000)]),
    );
    let why = refusal(&api, id, &unmarked());
    assert!(
        why.contains("CGST") && why.contains("800.00") && why.contains("900.00"),
        "{why}"
    );
}

#[test]
fn a_challan_for_goods_sent_outside_india_is_refused() {
    let (_dir, mut api) = company_file();
    let abroad = LedgerId(50);
    let mut ledger = party(
        abroad,
        "Abroad Buyer",
        ReservedGroup::SundryDebtors,
        KA_BUYER_GSTIN,
        29,
    );
    let details = ledger.party.as_mut().unwrap();
    details.registration = RegistrationType::Overseas;
    details.gstin = None;
    details.state = None;
    ok(api.execute(Command::CreateLedger(ledger)));
    let id = post(
        &mut api,
        "DN/0001",
        note(abroad, Some(DeliveryPurpose::Other), &[]),
    );
    let why = refusal(&api, id, &unmarked());
    assert!(why.contains("outside India"), "{why}");
}

// Rule 55(2): "(a) the original copy being marked as ORIGINAL FOR CONSIGNEE; (b) the duplicate
// copy being marked as DUPLICATE FOR TRANSPORTER; and (c) the triplicate copy being marked as
// TRIPLICATE FOR CONSIGNER."
#[test]
fn a_challan_prints_its_three_copies_unless_others_are_chosen() {
    let (_dir, mut api) = company_file();
    let id = post(&mut api, "DN/0001", note(KA_BUYER, None, &[]));
    let books = ok(api.books());
    let mut v = books.vouchers.get(&id).unwrap().clone();
    let all = [
        CopyLabel::OriginalForConsignee,
        CopyLabel::DuplicateForTransporter,
        CopyLabel::TriplicateForConsigner,
    ];
    assert_eq!(copy_choices(&books, &v), all.map(|l| (l, true)).to_vec());
    v.status = VoucherStatus::Cancelled;
    assert_eq!(copy_choices(&books, &v), Vec::<(CopyLabel, bool)>::new());

    let doc = ok(api.print_voucher_document(id));
    let marks = [
        "ORIGINAL FOR CONSIGNEE",
        "DUPLICATE FOR TRANSPORTER",
        "TRIPLICATE FOR CONSIGNER",
    ];
    assert_eq!(doc.pages.len(), 3);
    for (page, mark) in marks.iter().enumerate() {
        has(&page_texts(&doc, page), &[mark, "Challan No: DN/0001"]);
    }
    let asking = |label| PrintSetup {
        copy_labels: Some(vec![label]),
        ..PrintSetup::default()
    };
    let transporter = asking(CopyLabel::DuplicateForTransporter);
    let doc = ok(api.print_voucher_document_with(id, &transporter));
    assert_eq!(doc.pages.len(), 1);
    has(&page_texts(&doc, 0), &[marks[1]]);
    lacks(&once(&api, id), &marks);
    // The recipient's copy is an invoice's mark, not a challan's.
    let why = refusal(&api, id, &asking(CopyLabel::OriginalForRecipient));
    assert!(why.contains("ORIGINAL FOR RECIPIENT"), "{why}");
}

/// An order of the Widgets, due on 20 October 2026.
fn order(base: BaseVoucherKind, with: LedgerId) -> Voucher {
    let mut v = note_of(base, with, None, 10, 1_000_000);
    let mut lines = v.inventory_lines.to_vec();
    lines[0].refs.due = Some(date!(2026 - 10 - 20));
    v.inventory_lines = lines.into();
    v
}

#[test]
fn an_order_prints_what_was_agreed_and_no_tax() {
    let (_dir, mut api) = company_file();
    ok(api.set_invoice_settings(&InvoiceSettings {
        terms: "Payment is due in 15 days.".to_owned(),
        signatory: "Partner".to_owned(),
        ..InvoiceSettings::default()
    }));
    for (n, base, with, title, party_title) in [
        (
            1,
            BaseVoucherKind::SalesOrder,
            KA_BUYER,
            "Sales Order",
            "Buyer",
        ),
        (
            2,
            BaseVoucherKind::PurchaseOrder,
            SUPPLIER,
            "Purchase Order",
            "Supplier",
        ),
    ] {
        let mut v = order(base, with);
        v.id = VoucherId(n);
        // An order's lines carry its Order No.
        let mut lines = v.inventory_lines.to_vec();
        lines[0].refs.order = Some(format!("ORD/{n}"));
        v.inventory_lines = lines.into();
        let id = post(&mut api, &format!("ORD/{n}"), v);
        let doc = ok(api.print_voucher_document(id));
        assert_eq!(doc.pages.len(), 1);
        let t = page_texts(&doc, 0);
        has(
            &t,
            &[
                title,
                party_title,
                &format!("Order No: ORD/{n}"),
                "Date: 05-10-2026",
                "Widget",
                "8501",
                "20-10-2026",
                "10",
                "pcs",
                "1000.00",
                "For Test Traders",
                "Partner",
            ],
        );
        assert_eq!(after(&t, "Total (tax not included)"), "10,000.00");
        // The terms are an invoice's.
        lacks(&t, &["Terms", "CGST", "SGST", "IGST", "18%"]);
        // No rule marks the copies of an order.
        let books = ok(api.books());
        let offered = copy_choices(&books, books.vouchers.get(&id).unwrap());
        assert_eq!(offered, Vec::<(CopyLabel, bool)>::new());
        let asked = PrintSetup {
            copy_labels: Some(vec![CopyLabel::OriginalForConsignee]),
            ..PrintSetup::default()
        };
        let why = refusal(&api, id, &asked);
        assert!(why.contains("no marked copies"), "{why}");
    }
}

#[test]
fn a_challan_charges_the_tax_of_the_state_the_party_is_in_on_its_date() {
    // derived: the buyer's registration is in Maharashtra from 1 October 2026 and the note is of
    // 5 October, so the goods leave Karnataka for Maharashtra: IGST Act s.7(1), 18 per cent of
    // 10,000.00 is IGST 1,800.00. Its first State would have given CGST and SGST of 900.00 each.
    let (_dir, mut api) = company_file();
    let mut buyer = ok(api.books())
        .masters
        .ledgers
        .get(&KA_BUYER)
        .unwrap()
        .clone();
    let details = buyer.party.as_mut().unwrap();
    details.registration_changes.push(PartyRegistration {
        from: date!(2026 - 10 - 01),
        registration: RegistrationType::Regular,
        gstin: Some(gstin_of("27FGHIJ5678K1Z")),
        uin: None,
        state: StateCode::new(27).ok(),
        address: Some(Address {
            lines: vec!["9 New Road, Pune".to_owned()],
            state: StateCode::new(27).ok(),
            ..details.address.clone()
        }),
    });
    ok(api.execute(Command::AlterLedger(buyer)));
    let id = post(
        &mut api,
        "DN/0001",
        note(KA_BUYER, Some(DeliveryPurpose::LiquidGas), &[]),
    );
    let t = once(&api, id);
    has(&t, &["Place of supply: 27-Maharashtra"]);
    assert_eq!(after(&t, "IGST"), "1,800.00");
    assert_eq!(after(&t, "Total"), "11,800.00");
    lacks(&t, &["CGST", "SGST"]);
}
