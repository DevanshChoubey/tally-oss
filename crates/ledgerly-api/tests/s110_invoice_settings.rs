//! S110: what the company prints on its invoices besides the figures.
//!
//! provenance: derived. A company that set nothing prints no terms (no source gives a default
//! text, so none is written for it); the words set print as typed, line by line, on a tax invoice
//! and not on a credit note. The copy marks are the words of CGST Rules rule 48(1) and (2)
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-21).
//! The logo is a PNG file of 2 by 1 pixels written by hand; its box is 140 by 50 points, so it
//! prints 100 by 50 (50 x 2 / 1 = 100; at the full width of 140 it would be 70 high).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, Command, CopyLabel, InvoiceSettings, MAX_TERMS_CHARS, PageItem, PrintSetup,
    PrintedDocument, copy_choices, invoice_banks,
};
use ledgerly_core::{EventSeq, LedgerId, Outcome, VoucherId};
use ledgerly_model::{BankDetails, BaseVoucherKind, Ledger, ReservedGroup, Voucher, VoucherStatus};
use ledgerly_store::{Event, SqliteStore, Store};
use s23_fixture::{KA_BUYER, company_file, note_of, ok, plain, save_note, widget};

const BANK: LedgerId = LedgerId(40);
const LOGO: &str = "89504e470d0a1a0a0000000d4948445200000002000000010806000000f4227f8a0000000e49444154789c63f8cfc000420d000f7a037e77e97f970000000049454e44ae426082";

fn sold(api: &mut Api) -> VoucherId {
    save_note(
        api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    )
}

fn texts(doc: &PrintedDocument) -> Vec<String> {
    doc.pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.clone()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect()
}

fn printed(api: &Api, id: VoucherId) -> Vec<String> {
    texts(&ok(api.print_voucher_document(id)))
}

fn terms(words: &str) -> InvoiceSettings {
    InvoiceSettings {
        terms: words.to_owned(),
        ..InvoiceSettings::default()
    }
}

#[test]
fn an_invoice_of_a_company_that_set_no_terms_prints_none() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    assert_eq!(api.invoice_settings().unwrap(), InvoiceSettings::default());
    let t = printed(&api, id);
    assert!(!t.contains(&"Terms".to_owned()), "{t:?}");
    assert!(!t.iter().any(|l| l.contains("taken back")), "{t:?}");
}

#[test]
fn the_terms_set_print_line_by_line_and_go_when_cleared() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    // Spaces after a line and blank lines around the text are not part of the words.
    ok(api.set_invoice_settings(&terms(
        "\nPayment is due in 15 days.  \nSubject to Mysuru.\n\n",
    )));
    let stored = api.invoice_settings().unwrap().terms;
    assert_eq!(stored, "Payment is due in 15 days.\nSubject to Mysuru.");
    let t = printed(&api, id);
    let at = t.iter().position(|l| l == "Terms").unwrap();
    assert_eq!(t[at + 1], "Payment is due in 15 days.");
    assert_eq!(t[at + 2], "Subject to Mysuru.");
    ok(api.set_invoice_settings(&InvoiceSettings::default()));
    assert!(!printed(&api, id).contains(&"Terms".to_owned()));
}

#[test]
fn a_credit_note_carries_no_terms() {
    let (_dir, mut api) = company_file();
    ok(api.set_invoice_settings(&terms("Payment is due in 15 days.")));
    let note = save_note(
        &mut api,
        "CN/0001",
        note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 1, 100_000),
    );
    assert!(!printed(&api, note).contains(&"Terms".to_owned()));
}

/// The `print.` setting changes of the company file, as `(key, before, after)`.
fn changes(dir: &tempfile::TempDir) -> Vec<(String, String, String)> {
    let store = SqliteStore::open(&dir.path().join("company.ledgerly")).unwrap();
    store
        .events(EventSeq(1), 1000)
        .unwrap()
        .into_iter()
        .filter_map(|record| {
            if let Event::SettingChanged { key, before, after } = record.event {
                key.starts_with("print.").then_some((key, before, after))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn each_change_is_one_audited_setting_and_no_change_writes_nothing() {
    let (dir, mut api) = company_file();
    ok(api.set_invoice_settings(&terms("One.")));
    ok(api.set_invoice_settings(&terms("One.")));
    ok(api.set_invoice_settings(&terms("Two.")));
    drop(api);
    let row = |before: &str, after: &str| {
        (
            "print.terms".to_owned(),
            before.to_owned(),
            after.to_owned(),
        )
    };
    assert_eq!(changes(&dir), vec![row("", "One."), row("One.", "Two.")]);
}

#[test]
fn terms_too_long_or_with_a_letter_no_font_has_are_refused() {
    let (_dir, mut api) = company_file();
    let refused = |api: &mut Api, words: &str| match api.set_invoice_settings(&terms(words)) {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("{other:?}"),
    };
    let long = "x".repeat(MAX_TERMS_CHARS + 1);
    assert!(refused(&mut api, &long).contains("not 2001"));
    // U+E000 is a private-use code point: no font has a letter for it.
    assert!(refused(&mut api, "Pay \u{e000}").contains("cannot be printed"));
    assert_eq!(api.invoice_settings().unwrap(), InvoiceSettings::default());
    // Exactly the limit is accepted.
    ok(api.set_invoice_settings(&terms(&"x".repeat(MAX_TERMS_CHARS))));
}

/// A bank ledger with these account details.
fn bank(id: LedgerId, name: &str, account_number: &str, ifsc: &str) -> Ledger {
    Ledger {
        bank: Some(BankDetails {
            account_number: account_number.to_owned(),
            ifsc: ifsc.to_owned(),
            bank_name: "Test Bank".to_owned(),
            branch: "Mysuru Main".to_owned(),
        }),
        ..plain(id, name, ReservedGroup::BankAccounts)
    }
}

fn pay_into(id: LedgerId) -> InvoiceSettings {
    InvoiceSettings {
        bank: Some(id),
        ..InvoiceSettings::default()
    }
}

#[test]
fn the_account_chosen_prints_from_its_ledger_on_an_invoice_only() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.execute(Command::CreateLedger(bank(
        BANK,
        "Test Current",
        "000111222333",
        "TEST0000001",
    ))));
    ok(api.execute(Command::CreateLedger(bank(
        LedgerId(41),
        "No Account",
        "",
        "",
    ))));
    let books = ok(api.books());
    assert_eq!(
        invoice_banks(&books),
        vec![(BANK, "Test Current".to_owned())]
    );
    ok(api.set_invoice_settings(&pay_into(BANK)));
    let t = printed(&api, id);
    let at = t
        .iter()
        .position(|l| l == "Bank details for payment")
        .unwrap();
    assert_eq!(
        t[at + 1..at + 5],
        [
            "Bank: Test Bank",
            "Branch: Mysuru Main",
            "Account No.: 000111222333",
            "IFSC: TEST0000001",
        ]
    );
    let note = save_note(
        &mut api,
        "CN/0001",
        note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 1, 100_000),
    );
    assert!(
        !printed(&api, note)
            .iter()
            .any(|l| l.contains("000111222333"))
    );
}

#[test]
fn a_ledger_nobody_can_pay_into_is_refused_as_the_bank_account() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::CreateLedger(bank(BANK, "No Account", "", ""))));
    for id in [BANK, LedgerId(999)] {
        match api.set_invoice_settings(&pay_into(id)) {
            Ok(Outcome::Unsupported(_)) => {}
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(api.invoice_settings().unwrap().bank, None);
}

#[test]
fn the_signatory_line_prints_under_the_company_name_on_invoices_and_notes() {
    let (_dir, mut api) = company_file();
    let sale = sold(&mut api);
    let note = save_note(
        &mut api,
        "CN/0001",
        note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 1, 100_000),
    );
    // derived: CGST Rules 46(q) and 53(1A)(i) ask an invoice and a note for the "signature ... of
    // the supplier or his authorised representative", so the space prints before anything is set.
    // Until s110's print check this test expected no space for a signature then.
    let signed_as = |api: &Api, words: &str| {
        for id in [sale, note] {
            let t = printed(api, id);
            let at = t.iter().position(|l| l == "For Test Traders").unwrap();
            assert_eq!(t[at + 1], words);
        }
    };
    signed_as(&api, "Authorised signatory");
    ok(api.set_invoice_settings(&InvoiceSettings {
        signatory: "Partner".to_owned(),
        ..InvoiceSettings::default()
    }));
    signed_as(&api, "Partner");
}

fn logo_bytes() -> Vec<u8> {
    hex::decode(LOGO).unwrap()
}

fn holds(pdf: &[u8], words: &[u8]) -> bool {
    pdf.windows(words.len()).any(|w| w == words)
}

#[test]
fn the_logo_prints_on_the_first_page_inside_the_file_and_goes_when_cleared() {
    let (dir, mut api) = company_file();
    let id = sold(&mut api);
    let before = ok(api.print_voucher_document(id));
    assert!(before.pages.iter().all(|p| p.images.is_empty()));
    ok(api.set_invoice_logo(Some(&logo_bytes())));
    let doc = ok(api.print_voucher_document(id));
    let images = &doc.pages[0].images;
    assert_eq!(images.len(), 1);
    // The left and top margins are 36 points.
    let one = &images[0];
    assert_eq!((one.x, one.y, one.w, one.h), (36, 36, 100, 50));
    assert!(holds(&doc.pdf, b"/Subtype /Image"));
    // Nothing in the file points outside it.
    assert!(!holds(&doc.pdf, b"/URI") && !holds(&doc.pdf, b"http"));
    ok(api.set_invoice_logo(None));
    // Without a logo the file is the one printed before there was one.
    assert_eq!(ok(api.print_voucher_document(id)).pdf, before.pdf);
    match api.set_invoice_logo(Some(b"GIF89a")) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("not a PNG"), "{}", u.reason),
        other => panic!("{other:?}"),
    }
    drop(api);
    assert_eq!(changes(&dir).len(), 2);
}

/// The first line of each page that is a copy mark.
fn marks(doc: &PrintedDocument) -> Vec<String> {
    let of = |words: &str| words.contains(" FOR ");
    texts(doc).into_iter().filter(|t| of(t)).collect()
}

fn asking(labels: &[CopyLabel], copies: u8) -> PrintSetup {
    PrintSetup {
        copies,
        copy_labels: Some(labels.to_vec()),
        ..PrintSetup::default()
    }
}

fn saved(api: &Api, id: VoucherId) -> Voucher {
    ok(api.books()).vouchers.get(&id).unwrap().clone()
}

#[test]
fn an_invoice_for_goods_marks_the_copies_chosen_in_the_rules_order() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let offered = copy_choices(&ok(api.books()), &saved(&api, id));
    assert_eq!(
        offered,
        vec![
            (CopyLabel::OriginalForRecipient, true),
            (CopyLabel::DuplicateForTransporter, false),
            (CopyLabel::TriplicateForSupplier, false),
        ]
    );
    // derived: rule 48(1)(a), "the original copy being marked as ORIGINAL FOR RECIPIENT"; the sale
    // has no IRN, so rule 48(6) does not lift it. Until s110's print check it printed unmarked.
    let plain = ok(api.print_voucher_document(id));
    assert_eq!(marks(&plain), ["ORIGINAL FOR RECIPIENT"]);
    let none = ok(api.print_voucher_document_with(id, &asking(&[], 1)));
    assert_eq!(marks(&none), Vec::<String>::new());
    // Four copies with nothing chosen: the rule's three in its order and one without a mark.
    let four = PrintSetup {
        copies: 4,
        ..PrintSetup::default()
    };
    let four = ok(api.print_voucher_document_with(id, &four));
    assert_eq!(
        marks(&four),
        [
            "ORIGINAL FOR RECIPIENT",
            "DUPLICATE FOR TRANSPORTER",
            "TRIPLICATE FOR SUPPLIER"
        ]
    );
    assert_eq!(four.pages.len(), 4 * plain.pages.len());
    assert_eq!(four.copies, 1);
    let asked = asking(
        &[
            CopyLabel::TriplicateForSupplier,
            CopyLabel::OriginalForRecipient,
        ],
        2,
    );
    let doc = ok(api.print_voucher_document_with(id, &asked));
    assert_eq!(
        marks(&doc),
        ["ORIGINAL FOR RECIPIENT", "TRIPLICATE FOR SUPPLIER"]
    );
    assert_eq!(doc.pages.len(), 2 * plain.pages.len());
    assert_eq!(doc.copies, 2);
    // The second copy of services has no place on an invoice for goods.
    let wrong = asking(&[CopyLabel::DuplicateForSupplier], 1);
    let error = api.print_voucher_document_with(id, &wrong).unwrap_err();
    assert!(
        error.to_string().contains("DUPLICATE FOR SUPPLIER"),
        "{error}"
    );
}

#[test]
fn an_invoice_for_services_has_two_copies_and_a_note_and_a_proforma_none() {
    let (_dir, mut api) = company_file();
    let mut service = widget();
    service.hsn = Some(ledgerly_core::Hsn::parse("998314").unwrap());
    ok(api.execute(Command::AlterStockItem(service)));
    let id = sold(&mut api);
    let books = ok(api.books());
    let mut sale = saved(&api, id);
    let labels: Vec<CopyLabel> = copy_choices(&books, &sale)
        .into_iter()
        .map(|c| c.0)
        .collect();
    assert_eq!(
        labels,
        [
            CopyLabel::OriginalForRecipient,
            CopyLabel::DuplicateForSupplier
        ]
    );
    sale.status = VoucherStatus::Optional;
    assert_eq!(copy_choices(&books, &sale), Vec::<(CopyLabel, bool)>::new());
    let note = save_note(
        &mut api,
        "CN/0001",
        note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 1, 100_000),
    );
    let asked = asking(&[CopyLabel::OriginalForRecipient], 1);
    assert!(api.print_voucher_document_with(note, &asked).is_err());
}
