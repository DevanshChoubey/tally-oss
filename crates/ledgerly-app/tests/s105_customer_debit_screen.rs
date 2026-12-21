//! Round s105: a debit note raised on a customer's invoice, entered by keys.
//!
//! Sources, read 2026-12-20: the product's page on a post-sale price rise
//! (<https://help.tallysolutions.com/debit-note-post-sales-price-hike/>: the debit note voucher,
//! the original invoice's number and date, "Do not specify Quantity and Rate") and CGST Act
//! s.34(3). Expected values are derived: Alt+U states the fact on a debit note and takes it back,
//! it does nothing on a sale, the voucher built from the sheet carries the fact and the invoice
//! named, and a debit note not stated to be on a customer is built as before.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::Api;
use ledgerly_app::screens::item_invoice::{InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books};
use time::macros::date;

fn sample(name: &str) -> (Api, Books) {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let (api, _path) =
        ledgerly_sample::create_under(&base, Clock::Fixed(time::OffsetDateTime::UNIX_EPOCH))
            .unwrap();
    let Ok(Outcome::Value(books)) = api.books() else {
        panic!("the books did not load");
    };
    (api, books)
}

fn open(books: &Books, base: BaseVoucherKind, mode: InvoiceMode) -> ItemInvoiceScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    match ItemInvoiceScreen::open_in(books, id, fy, date!(2026 - 11 - 21), mode).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

fn app(books: &Books) -> AppCtx {
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    }
}

/// One frame with Alt+U pressed.
fn alt_u(s: &mut ItemInvoiceScreen, app: &mut AppCtx) {
    let input = RawInput {
        events: vec![Event::Key {
            key: Key::U,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::ALT,
        }],
        ..RawInput::default()
    };
    let ctx = egui::Context::default();
    let out = ctx.run_ui(input, |ui| {
        let _stay = s.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

/// A debit note for 1,000.00 against SI/0412 of 14-11-2026, to Shree Ganesh Traders (Maharashtra),
/// through the Sales ledger, in accounting mode.
fn fill(s: &mut ItemInvoiceScreen, books: &Books) {
    let m = &books.masters;
    // A note asks the party first, then the original invoice (`nav.rs`, the Enter order).
    s.set_party_text("shree");
    s.submit(m);
    "SI/0412".clone_into(&mut s.draft_mut().reference_text);
    s.submit(m);
    "14-11-2026".clone_into(&mut s.draft_mut().reference_date_text);
    s.submit(m);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.submit(m);
    let sales = m.ledgers.values().find(|l| l.name == "Sales").unwrap().id;
    s.draft_mut().particulars[0].ledger = Some(sales);
    "Sales".clone_into(&mut s.draft_mut().particulars[0].ledger_text);
    "1000".clone_into(&mut s.draft_mut().particulars[0].amount_text);
}

// derived: Alt+U on a debit note states the fact; a second Alt+U takes it back.
#[test]
fn alt_u_states_the_fact_on_a_debit_note_and_takes_it_back() {
    let (_api, books) = sample("s105_alt_u_toggle");
    let mut app = app(&books);
    let mut s = open(&books, BaseVoucherKind::DebitNote, InvoiceMode::Accounting);
    assert!(!s.customer_debit_note());
    alt_u(&mut s, &mut app);
    assert!(s.customer_debit_note());
    alt_u(&mut s, &mut app);
    assert!(!s.customer_debit_note());
}

// derived: a sale is never a debit note on a customer, so Alt+U does nothing on one.
#[test]
fn alt_u_does_nothing_on_a_sale() {
    let (_api, books) = sample("s105_alt_u_sale");
    let mut app = app(&books);
    let mut s = open(&books, BaseVoucherKind::Sales, InvoiceMode::Item);
    alt_u(&mut s, &mut app);
    assert!(!s.customer_debit_note());
}

// derived: after Alt+U the voucher built from the sheet carries the stated fact and the invoice
// named, and is a debit note voucher.
#[test]
fn the_voucher_carries_the_fact_and_the_invoice_it_names() {
    let (_api, books) = sample("s105_voucher_fact");
    let mut app = app(&books);
    let mut s = open(&books, BaseVoucherKind::DebitNote, InvoiceMode::Accounting);
    fill(&mut s, &books);
    alt_u(&mut s, &mut app);
    let fy = FinancialYear::april(2026).unwrap();
    let v = s.draft().build_voucher(&books.masters, fy).unwrap();
    assert!(v.rare.customer_debit_note);
    assert_eq!(v.reference.as_deref(), Some("SI/0412"));
    assert_eq!(v.reference_date, Some(date!(2026 - 11 - 14)));
    let customer = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Shree Ganesh Traders")
        .unwrap()
        .id;
    assert_eq!(v.party, Some(customer));
}

// derived: a debit note not stated to be on a customer is built as before: no fact.
#[test]
fn a_purchase_return_is_built_without_the_fact() {
    let (_api, books) = sample("s105_purchase_return");
    let mut s = open(&books, BaseVoucherKind::DebitNote, InvoiceMode::Accounting);
    let m = &books.masters;
    // A purchase return goes to a supplier: the party list of a debit note is the suppliers.
    s.set_party_text("kaveri");
    s.submit(m);
    "PB/0031".clone_into(&mut s.draft_mut().reference_text);
    s.submit(m);
    "14-11-2026".clone_into(&mut s.draft_mut().reference_date_text);
    s.submit(m);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.submit(m);
    let purchases = m
        .ledgers
        .values()
        .find(|l| l.name == "Purchases")
        .unwrap()
        .id;
    s.draft_mut().particulars[0].ledger = Some(purchases);
    "Purchases".clone_into(&mut s.draft_mut().particulars[0].ledger_text);
    "1000".clone_into(&mut s.draft_mut().particulars[0].amount_text);
    let supplier = m
        .ledgers
        .values()
        .find(|l| l.name == "Kaveri Packaging Pvt Ltd")
        .unwrap()
        .id;
    s.draft_mut().party = Some(supplier);
    let fy = FinancialYear::april(2026).unwrap();
    let v = s.draft().build_voucher(m, fy).unwrap();
    assert!(!v.rare.customer_debit_note);
}

// derived: this sheet asks a quantity on a stock line and a price rise has none, so the fact in
// item mode is refused with the way out.
#[test]
fn item_mode_says_to_use_accounting_mode() {
    let (_api, books) = sample("s105_item_mode");
    let mut app = app(&books);
    let mut s = open(&books, BaseVoucherKind::DebitNote, InvoiceMode::Item);
    let m = &books.masters;
    // A note asks the party first, then the original invoice (`nav.rs`, the Enter order).
    s.set_party_text("shree");
    s.submit(m);
    "SI/0412".clone_into(&mut s.draft_mut().reference_text);
    s.submit(m);
    "14-11-2026".clone_into(&mut s.draft_mut().reference_date_text);
    s.submit(m);
    "27".clone_into(&mut s.draft_mut().place_text);
    alt_u(&mut s, &mut app);
    let fy = FinancialYear::april(2026).unwrap();
    let err = s.draft().build_voucher(&books.masters, fy).unwrap_err();
    assert!(err.to_string().contains("Accounting mode"), "{err}");
}
