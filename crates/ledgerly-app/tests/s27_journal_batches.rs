//! Round s27: the stock journal moves an item kept in batches from batch to batch (mock
//! `stock-journal.batch`).
//!
//! Sources, read 2026-11-30: the Stock Journal page
//! (<https://help.tallysolutions.com/docs/te9rel55/Voucher_Entry/Inventory_Vouchers/Stock_Journal_Voucher.htm>):
//! Source (Consumption) and Destination (Production), each item with its godown and batch;
//! purchase with batches (<https://help.tallysolutions.com/purchase-with-batches/>): "Select an
//! active Batch or create a New Number". Goods leave a batch that exists, so only the Destination
//! offers New Number. Expected figures are derived by hand next to each one.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::stock_journal::{JournalField, JournalNotice, StockJournalScreen};
use ledgerly_core::{BatchId, Clock, FinancialYear, Outcome, Paise};
use ledgerly_model::{Batch, Books, JournalSide, StockItem};
use time::OffsetDateTime;
use time::macros::date;

const SRC: JournalSide = JournalSide::Source;
const DST: JournalSide = JournalSide::Destination;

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

/// A stock journal with the hand sprayer picked on the first row of `side`.
fn at_batch(s: &mut StockJournalScreen, books: &Books, side: JournalSide) {
    "Hand sprayer".clone_into(&mut s.draft.rows_mut(side)[0].item_text);
    s.submit(&books.masters, JournalField::Item(side, 0));
}

fn screen(books: &Books) -> StockJournalScreen {
    match StockJournalScreen::open(books, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_transfer_takes_stock_out_of_one_batch_into_a_new_one() {
    let (mut api, books, hs01) = batched("s27_jb_transfer.ledgerly");
    let mut s = screen(&books);
    at_batch(&mut s, &books, SRC);
    // The sample has one godown, so the batch comes straight after the item.
    assert_eq!(s.focus(), JournalField::Batch(SRC, 0));
    s.submit(&books.masters, JournalField::Batch(SRC, 0));
    assert_eq!(s.draft.source[0].batch, Some(hs01));
    assert_eq!(s.focus(), JournalField::Qty(SRC, 0));
    "3".clone_into(&mut s.draft.source[0].qty_text);
    "1080".clone_into(&mut s.draft.source[0].rate_text);

    at_batch(&mut s, &books, DST);
    assert_eq!(s.focus(), JournalField::Batch(DST, 0));
    "HS-02".clone_into(&mut s.draft.destination[0].batch_text);
    s.submit(&books.masters, JournalField::Batch(DST, 0));
    // A new batch number: its Mfg date is asked, as the item tracks it.
    assert_eq!(s.focus(), JournalField::BatchMfg(DST, 0));
    "18-11-2026".clone_into(&mut s.draft.destination[0].mfg_text);
    s.submit(&books.masters, JournalField::BatchMfg(DST, 0));
    assert_eq!(s.focus(), JournalField::Qty(DST, 0));
    "3".clone_into(&mut s.draft.destination[0].qty_text);
    "1080".clone_into(&mut s.draft.destination[0].rate_text);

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
    let batches: Vec<Option<BatchId>> = v
        .inventory_lines
        .iter()
        .map(|l| l.godowns[0].batch)
        .collect();
    assert_eq!(batches, vec![Some(hs01), Some(new_id)]);
    // provenance: derived. 3 x 1,080.00 = 3,240.00 on each side.
    assert_eq!(v.inventory_lines[0].amount, Paise::new(324_000));
    for b in planned {
        let out = api.execute(Command::CreateBatch(b)).unwrap();
        assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    }
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn the_source_names_a_batch_that_exists() {
    let (_api, books, _) = batched("s27_jb_source.ledgerly");
    let mut s = screen(&books);
    at_batch(&mut s, &books, SRC);
    "HS-99".clone_into(&mut s.draft.source[0].batch_text);
    s.submit(&books.masters, JournalField::Batch(SRC, 0));
    assert_eq!(s.focus(), JournalField::Batch(SRC, 0));
    match s.notice() {
        Some(JournalNotice::Error(text)) => assert!(text.contains("HS-99"), "{text}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_row_of_a_batch_item_with_no_batch_is_refused() {
    let (_api, books, _) = batched("s27_jb_none.ledgerly");
    let mut s = screen(&books);
    at_batch(&mut s, &books, SRC);
    "3".clone_into(&mut s.draft.source[0].qty_text);
    "1080".clone_into(&mut s.draft.source[0].rate_text);
    let err = s.draft.build(&books.masters, fy()).unwrap_err().to_string();
    assert!(err.ends_with("choose a batch"), "{err}");
}

/// Mock `stock-journal.batch`: a new batch number on the Destination reads "HS-02 · New Number",
/// so the row says the batch is made when the journal is saved. The Source never reads New
/// Number (it names a batch the books hold), and an existing batch reads its name alone.
#[test]
fn a_new_batch_number_on_the_destination_reads_new_number() {
    let (_api, books, _) = batched("s27_jb_label.ledgerly");
    let mut s = screen(&books);
    at_batch(&mut s, &books, SRC);
    at_batch(&mut s, &books, DST);
    "HS-02".clone_into(&mut s.draft.destination[0].batch_text);
    assert_eq!(
        s.draft.new_number_label(&books.masters, DST, 0),
        Some("HS-02 \u{b7} New Number".to_owned())
    );
    "hs-01".clone_into(&mut s.draft.destination[0].batch_text);
    assert_eq!(s.draft.new_number_label(&books.masters, DST, 0), None);
    "HS-99".clone_into(&mut s.draft.source[0].batch_text);
    assert_eq!(s.draft.new_number_label(&books.masters, SRC, 0), None);
}
