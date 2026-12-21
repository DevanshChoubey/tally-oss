//! Round s110: the screens of a company with several GSTINs ask which one a voucher belongs to,
//! and the GST screen shows one GSTIN's returns at a time. A company with one is asked nothing.
//!
//! Provenance: derived. CGST Act s.25(4): each registration is a distinct person
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21). The sample
//! company is registered in one State; the second GSTIN here is of the same PAN in Karnataka or
//! Maharashtra, whichever the first is not. The sale is 2 units at 1,300.00, supplied in the first
//! GSTIN's State: intra-State from it (CGST and SGST), inter-State from the other (IGST) (IGST Act
//! s.7 and s.8).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use ledgerly_api::Api;
use ledgerly_app::screens::item_invoice::{InvoiceError, InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::screens::stock_note::{NoteKind, StockNoteScreen};
use ledgerly_app::shell::navigate::gst_screen;
use ledgerly_app::shell::submit::{self, CommandReply};
use ledgerly_app::worker::{ApiWorker, Ticket};
use ledgerly_core::{Clock, FinancialYear, Gstin, Outcome, StateCode, gstin_check_character};
use ledgerly_model::{BaseVoucherKind, Books, TaxLedgerKind};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> Api {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn books_of(api: &Api) -> Books {
    api.books().unwrap().value().unwrap()
}

/// The company's own GSTIN and one of the same PAN in another State.
fn gstins(books: &Books) -> (Gstin, Gstin) {
    let own = books.company.registrations[0].gstin.clone();
    let other = if own.as_str().starts_with("29") {
        "27"
    } else {
        "29"
    };
    let first14 = format!("{other}{}", &own.as_str()[2..14]);
    let check = gstin_check_character(&first14).unwrap();
    (own, Gstin::parse(&format!("{first14}{check}")).unwrap())
}

/// The sample company with the second GSTIN in force from the start of the year.
fn two(name: &str) -> (Api, Gstin, Gstin) {
    let mut api = sample(name);
    let books = books_of(&api);
    let (own, other) = gstins(&books);
    let added = api.add_gst_registration(&other, books.company.fy_start, false);
    assert!(matches!(added, Ok(Outcome::Value(()))), "{added:?}");
    (api, own, other)
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

/// A sale of 2 Hand sprayers at 1,300.00, supplied in `place`.
fn sale(books: &Books, place: StateCode) -> ItemInvoiceScreen {
    let ledger = |name: &str| {
        let found = books.masters.ledgers.values().find(|l| l.name == name);
        found.unwrap().id
    };
    let sales = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Hand sprayer 16 L")
        .unwrap()
        .id;
    let on = date!(2026 - 11 - 21);
    let Outcome::Value(mut s) =
        ItemInvoiceScreen::open_in(books, sales, fy(), on, InvoiceMode::Item).unwrap()
    else {
        panic!("the invoice did not open");
    };
    let d = s.draft_mut();
    d.party = Some(ledger("Kisan Seva Kendra"));
    "Kisan Seva Kendra".clone_into(&mut d.party_text);
    place.name().clone_into(&mut d.place_text);
    d.account = Some(ledger("Sales"));
    "Sales".clone_into(&mut d.account_text);
    let row = &mut d.rows[0];
    row.item = Some(item);
    "Hand sprayer 16 L".clone_into(&mut row.item_text);
    "2".clone_into(&mut row.qty_text);
    "1300".clone_into(&mut row.rate_text);
    s
}

fn wait(mut ticket: Ticket<CommandReply>) -> CommandReply {
    for _ in 0..2000 {
        if let Some(reply) = submit::settle(&mut ticket) {
            return reply;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the worker did not answer");
}

#[test]
fn a_company_with_one_gstin_is_asked_nothing_and_records_nothing() {
    let api = sample("s110_one.ledgerly");
    let books = books_of(&api);
    let mut s = sale(&books, books.company.state);
    assert!(!s.registration_mut().is_offered());
    let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(v.rare.gst_registration, None);
}

#[test]
fn the_invoice_asks_for_the_gstin_and_the_tax_follows_it() {
    let (api, own, other) = two("s110_invoice.ledgerly");
    let books = books_of(&api);
    let mut s = sale(&books, own.state().unwrap());
    assert!(matches!(
        s.draft().build_voucher(&books.masters, fy()),
        Err(InvoiceError::Registration)
    ));
    let mut kinds = |gstin: &Gstin| -> Vec<TaxLedgerKind> {
        s.registration_mut().choose(gstin);
        let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
        assert_eq!(v.rare.gst_registration.as_ref(), Some(gstin));
        let built = api.invoice_gst(&v).unwrap().value().unwrap();
        built.stored.lines.iter().map(|l| l.kind).collect()
    };
    let within = kinds(&own);
    assert!(within.contains(&TaxLedgerKind::Cgst), "{within:?}");
    assert!(!within.contains(&TaxLedgerKind::Igst), "{within:?}");
    let between = kinds(&other);
    assert!(between.contains(&TaxLedgerKind::Igst), "{between:?}");
    assert!(!between.contains(&TaxLedgerKind::Cgst), "{between:?}");
}

#[test]
fn a_gst_voucher_with_no_gstin_is_not_saved_from_a_screen_and_a_saved_one_keeps_its_own() {
    let (api, own, other) = two("s110_save.ledgerly");
    let books = books_of(&api);
    let mut s = sale(&books, own.state().unwrap());
    s.registration_mut().choose(&other);
    let mut v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    let built = api.invoice_gst(&v).unwrap().value().unwrap();
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    let worker = ApiWorker::spawn(api).unwrap();

    let mut without = v.clone();
    without.rare.gst_registration = None;
    match wait(submit::send_voucher(&worker, Vec::new(), without)) {
        CommandReply::Unsupported(u) => assert!(u.reason.contains("GSTIN"), "{u:?}"),
        reply @ (CommandReply::Booked(_) | CommandReply::Failed(_)) => panic!("{reply:?}"),
    }
    let id = match wait(submit::send_voucher(&worker, Vec::new(), v)) {
        CommandReply::Booked(result) => result.posted.unwrap().id,
        reply @ (CommandReply::Unsupported(..) | CommandReply::Failed(_)) => panic!("{reply:?}"),
    };

    let mut ticket = submit::fetch_books(&worker);
    let books = loop {
        match submit::settle_books(&mut ticket) {
            Some(submit::BooksReply::Loaded(books, _)) => break books,
            Some(reply @ (submit::BooksReply::Unsupported(_) | submit::BooksReply::Failed(_))) => {
                panic!("{reply:?}")
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    let Outcome::Value(mut again) = ItemInvoiceScreen::alter(&books, id, fy()).unwrap() else {
        panic!("the invoice did not open for alteration");
    };
    assert_eq!(again.registration_mut().chosen(), Some(&other));
}

#[test]
fn a_delivery_note_asks_and_a_receipt_note_does_not() {
    let (api, _, _) = two("s110_note.ledgerly");
    let books = books_of(&api);
    for (kind, asked) in [
        (NoteKind::DeliveryNote, true),
        (NoteKind::ReceiptNote, false),
    ] {
        let opened = StockNoteScreen::open(&books, kind, fy(), date!(2026 - 11 - 21)).unwrap();
        let Outcome::Value(mut s) = opened else {
            panic!("the note did not open");
        };
        assert_eq!(s.registration_mut().is_offered(), asked, "{kind:?}");
    }
}

#[test]
fn the_gst_screen_opens_on_the_first_gstin_and_shows_the_other_when_chosen() {
    let (api, own, other) = two("s110_gst.ledgerly");
    let mut screen = gst_screen(&books_of(&api)).unwrap();
    assert_eq!(screen.own_gstin(), Some(&own));
    screen.choose_registration(1);
    assert_eq!(screen.own_gstin(), Some(&other));
}
