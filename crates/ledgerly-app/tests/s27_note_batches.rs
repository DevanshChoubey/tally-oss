//! Round s27: a delivery note, receipt note or rejection of an item kept in batches takes the
//! batch on the line (mock `stock-note.batch` and `stock-note.batch-new`).
//!
//! Sources, read 2026-11-30: sales with batches (<https://help.tallysolutions.com/sales-with-batches/>)
//! and purchase with batches (<https://help.tallysolutions.com/purchase-with-batches/>): "Select an
//! active Batch or create a New Number", with the manufacturing date when the item tracks it; the
//! delivery note page (<https://help.tallysolutions.com/delivery-note/>): a note's line is the
//! item with its allocation. Goods going out come from a batch that exists, so only goods coming
//! in (a receipt note, a rejection in) offer New Number. Expected figures are derived by hand next
//! to each one.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::stock_note::{NoteField, NoteKind, NoteNotice, StockNoteScreen};
use ledgerly_core::{BatchId, Clock, FinancialYear, Outcome, Paise};
use ledgerly_model::{Batch, Books, StockItem};
use time::OffsetDateTime;
use time::macros::date;

/// The sample company with its hand sprayer kept in batches with the date of manufacturing, and
/// one batch HS-01 made on 1 Oct 2026.
fn batched(name: &str) -> (Api, Books, BatchId) {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    let sprayer = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap()
        .clone();
    let item = sprayer.id;
    let out = api
        .execute(Command::AlterStockItem(StockItem {
            batches_enabled: true,
            track_mfg_date: true,
            use_expiry_dates: false,
            ..sprayer
        }))
        .unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let id = BatchId(books.masters.batches.keys().map(|b| b.0).max().unwrap_or(0) + 1);
    let out = api
        .execute(Command::CreateBatch(Batch {
            id,
            item,
            name: "HS-01".to_owned(),
            mfg: Some(date!(2026 - 10 - 01)),
            expiry: None,
        }))
        .unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let books = api.books().unwrap().value().unwrap();
    (api, books, id)
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

/// A note of `kind` for `party` with the hand sprayer picked on the first line and Enter pressed
/// through the item and the tracking number.
fn at_batch(books: &Books, kind: NoteKind, party: &str) -> StockNoteScreen {
    let mut s = match StockNoteScreen::open(books, kind, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    s.set_predicted_number(Some("1".to_owned()));
    let l = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == party)
        .unwrap();
    s.draft.party = Some(l.id);
    s.draft.party_text.clone_from(&l.name);
    "Hand sprayer".clone_into(&mut s.draft.rows[0].item_text);
    s.submit(&books.masters, NoteField::Item(0));
    s.submit(&books.masters, NoteField::Tracking(0));
    s
}

#[test]
fn a_delivery_note_asks_the_batch_and_sends_it_on_the_allocation() {
    let (mut api, books, hs01) = batched("s27_nb_delivery.ledgerly");
    let mut s = at_batch(&books, NoteKind::DeliveryNote, "Kisan Seva Kendra");
    // The sample has one godown, so the batch comes straight after the tracking number.
    assert_eq!(s.focus(), NoteField::Batch(0));
    // Enter picks the first of the item's batches.
    s.submit(&books.masters, NoteField::Batch(0));
    assert_eq!(s.draft.rows[0].batch_text, "HS-01");
    assert_eq!(s.focus(), NoteField::Qty(0));
    s.draft.rows[0].qty_text = "2".to_owned();
    s.draft.rows[0].rate_text = "1080".to_owned();
    let v = s.draft.build(&books.masters, fy()).unwrap();
    let alloc = &v.inventory_lines[0].godowns[0];
    assert_eq!(alloc.batch, Some(hs01));
    // provenance: derived. 2 x 1,080.00 = 2,160.00.
    assert_eq!(alloc.amount, Paise::new(216_000));
    assert_eq!(s.draft.planned_batches(&books.masters).unwrap(), Vec::new());
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn goods_going_out_name_a_batch_that_exists() {
    let (_api, books, _) = batched("s27_nb_out.ledgerly");
    let mut s = at_batch(&books, NoteKind::DeliveryNote, "Kisan Seva Kendra");
    s.draft.rows[0].batch_text = "HS-99".to_owned();
    s.submit(&books.masters, NoteField::Batch(0));
    assert_eq!(s.focus(), NoteField::Batch(0));
    match s.notice() {
        Some(NoteNotice::Error(text)) => assert!(text.contains("HS-99"), "{text}"),
        other => panic!("{other:?}"),
    }
    s.draft.rows[0].qty_text = "2".to_owned();
    s.draft.rows[0].rate_text = "1080".to_owned();
    let err = s.draft.build(&books.masters, fy()).unwrap_err().to_string();
    assert!(err.contains("HS-99"), "{err}");
}

#[test]
fn a_line_of_a_batch_item_with_no_batch_is_refused() {
    let (_api, books, _) = batched("s27_nb_none.ledgerly");
    let mut s = at_batch(&books, NoteKind::DeliveryNote, "Kisan Seva Kendra");
    s.draft.rows[0].qty_text = "2".to_owned();
    s.draft.rows[0].rate_text = "1080".to_owned();
    assert_eq!(
        s.draft.build(&books.masters, fy()).unwrap_err().to_string(),
        "inventory line 1: choose a batch"
    );
}

#[test]
fn a_receipt_note_creates_a_new_batch_number_with_its_mfg_date() {
    let (mut api, books, hs01) = batched("s27_nb_new.ledgerly");
    let mut s = at_batch(&books, NoteKind::ReceiptNote, "Rupa Polymers");
    assert_eq!(s.focus(), NoteField::Batch(0));
    s.draft.rows[0].batch_text = "HS-02".to_owned();
    // No batch of that name: Enter takes New Number, and the item tracks the Mfg date.
    s.submit(&books.masters, NoteField::Batch(0));
    assert_eq!(s.draft.rows[0].batch, None);
    assert_eq!(s.focus(), NoteField::Mfg(0));
    s.draft.rows[0].mfg_text = "18-11-2026".to_owned();
    s.submit(&books.masters, NoteField::Mfg(0));
    assert_eq!(s.focus(), NoteField::Qty(0));
    s.draft.rows[0].qty_text = "6".to_owned();
    s.draft.rows[0].rate_text = "1080".to_owned();
    let planned = s.draft.planned_batches(&books.masters).unwrap();
    let new_id = BatchId(hs01.0 + 1);
    assert_eq!(
        planned,
        vec![Batch {
            id: new_id,
            item: planned[0].item,
            name: "HS-02".to_owned(),
            mfg: Some(date!(2026 - 11 - 18)),
            expiry: None,
        }]
    );
    let v = s.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines[0].godowns[0].batch, Some(new_id));
    // The screen creates the batch before the note, as the invoice does.
    for b in planned {
        let out = api.execute(Command::CreateBatch(b)).unwrap();
        assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    }
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn an_existing_batch_skips_the_mfg_date() {
    let (_api, books, hs01) = batched("s27_nb_existing.ledgerly");
    let mut s = at_batch(&books, NoteKind::ReceiptNote, "Rupa Polymers");
    s.draft.rows[0].batch_text = "hs-01".to_owned();
    s.submit(&books.masters, NoteField::Batch(0));
    assert_eq!(s.draft.rows[0].batch, Some(hs01));
    assert_eq!(s.focus(), NoteField::Qty(0));
}

/// Mock `stock-note.batch-new`: a new batch number reads "HS-02 · New Number" on the line, so the
/// line says the batch is made when the note is saved. An existing batch reads its name alone,
/// and goods going out never read New Number (they name a batch the books hold).
#[test]
fn a_new_batch_number_reads_new_number_on_the_line() {
    let (_api, books, _) = batched("s27_nb_label.ledgerly");
    let mut s = at_batch(&books, NoteKind::ReceiptNote, "Rupa Polymers");
    s.draft.rows[0].batch_text = "HS-02".to_owned();
    assert_eq!(
        s.draft.new_number_label(&books.masters, 0),
        Some("HS-02 \u{b7} New Number".to_owned())
    );
    s.draft.rows[0].batch_text = "hs-01".to_owned();
    assert_eq!(s.draft.new_number_label(&books.masters, 0), None);
    s.draft.rows[0].batch_text = String::new();
    assert_eq!(s.draft.new_number_label(&books.masters, 0), None);

    let mut out = at_batch(&books, NoteKind::DeliveryNote, "Kisan Seva Kendra");
    out.draft.rows[0].batch_text = "HS-99".to_owned();
    assert_eq!(out.draft.new_number_label(&books.masters, 0), None);
}
