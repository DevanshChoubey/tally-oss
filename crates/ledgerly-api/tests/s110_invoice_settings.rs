//! S110: what the company prints on its invoices besides the figures.
//!
//! provenance: derived. A company that set nothing prints no terms (no source gives a default
//! text, so none is written for it); the words set print as typed, line by line, on a tax invoice
//! and not on a credit note.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, InvoiceSettings, MAX_TERMS_CHARS, PageItem, PrintedDocument};
use ledgerly_core::{EventSeq, Outcome, VoucherId};
use ledgerly_model::BaseVoucherKind;
use ledgerly_store::{Event, SqliteStore, Store};
use s23_fixture::{KA_BUYER, company_file, note_of, ok, save_note};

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
    assert!(refused(&mut api, &long).contains("2001 characters"));
    // U+E000 is a private-use code point: no font has a letter for it.
    assert!(refused(&mut api, "Pay \u{e000}").contains("cannot be printed"));
    assert_eq!(api.invoice_settings().unwrap(), InvoiceSettings::default());
    // Exactly the limit is accepted.
    ok(api.set_invoice_settings(&terms(&"x".repeat(MAX_TERMS_CHARS))));
}
