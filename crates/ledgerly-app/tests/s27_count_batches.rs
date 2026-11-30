//! Round s27: the physical stock voucher counts an item kept in batches batch by batch (mock
//! `physical-stock.batch`).
//!
//! Source, read 2026-11-30: the physical stock page (<https://help.tallysolutions.com/physical-stock/>):
//! the item, "its godown and batch" and the quantity counted. A count is of stock the books hold,
//! so it names a batch that exists. Expected figures are derived by hand next to each one.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command, StockPosition};
use ledgerly_app::screens::physical_stock::{Book, CountField, CountNotice, PhysicalStockScreen};
use ledgerly_core::{BatchId, Clock, Decimal, FinancialYear, Outcome, Qty};
use ledgerly_model::{Batch, Books, StockItem};
use time::OffsetDateTime;
use time::macros::date;

/// The sample company with its hand sprayer kept in batches, and batches HS-01 and HS-02.
fn batched(name: &str) -> (Api, Books, BatchId, BatchId) {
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
            ..sprayer
        }))
        .unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let first = books.masters.batches.keys().map(|b| b.0).max().unwrap_or(0) + 1;
    for (n, name) in [(first, "HS-01"), (first + 1, "HS-02")] {
        let out = api
            .execute(Command::CreateBatch(Batch {
                id: BatchId(n),
                item,
                name: name.to_owned(),
                mfg: None,
                expiry: None,
            }))
            .unwrap();
        assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    }
    let books = api.books().unwrap().value().unwrap();
    (api, books, BatchId(first), BatchId(first + 1))
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn at_batch(books: &Books, row: usize) -> PhysicalStockScreen {
    let mut s = match PhysicalStockScreen::open(books, fy(), date!(2026 - 11 - 23)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    for i in 0..=row {
        "Hand sprayer".clone_into(&mut s.draft.rows[i].item_text);
        s.submit(&books.masters, CountField::Item(i));
        if i < row {
            s.submit(&books.masters, CountField::Batch(i));
            "1".clone_into(&mut s.draft.rows[i].counted_text);
            s.submit(&books.masters, CountField::Counted(i));
        }
    }
    s
}

#[test]
fn a_batch_item_asks_its_batch_and_the_book_is_the_batch_s() {
    let (_api, books, hs01, hs02) = batched("s27_cb_book.ledgerly");
    let mut s = at_batch(&books, 0);
    // The sample has one godown, so the batch comes straight after the item.
    assert_eq!(s.focus(), CountField::Batch(0));
    "hs-02".clone_into(&mut s.draft.rows[0].batch_text);
    s.submit(&books.masters, CountField::Batch(0));
    assert_eq!(s.draft.rows[0].batch, Some(hs02));
    assert_eq!(s.focus(), CountField::Counted(0));
    let item = s.draft.rows[0].item.unwrap();
    let godown = *books.masters.godowns.keys().next().unwrap();
    let held = |batch, n: i64| StockPosition {
        item,
        godown,
        batch: Some(batch),
        qty: Qty(Decimal::from(n)),
    };
    s.set_held(date!(2026 - 11 - 23), vec![held(hs01, 5), held(hs02, 7)]);
    // provenance: the engine's positions as set above: HS-02 holds 7, HS-01 holds 5.
    assert_eq!(
        s.book(&books.masters, 0),
        Some(Book::Held(Qty(Decimal::from(7))))
    );
}

#[test]
fn a_count_of_two_batches_builds_one_line_per_batch() {
    let (mut api, books, hs01, hs02) = batched("s27_cb_two.ledgerly");
    let mut s = at_batch(&books, 1);
    "HS-02".clone_into(&mut s.draft.rows[1].batch_text);
    s.submit(&books.masters, CountField::Batch(1));
    "0".clone_into(&mut s.draft.rows[1].counted_text);
    let v = s.draft.build(&books.masters, fy()).unwrap();
    let batches: Vec<Option<BatchId>> = v
        .inventory_lines
        .iter()
        .map(|l| l.godowns[0].batch)
        .collect();
    assert_eq!(batches, vec![Some(hs01), Some(hs02)]);
    // provenance: derived. No batch holds stock in the sample (the books are 0), so a count of
    // 0 in each batch changes nothing and the engine posts it.
    "0".clone_into(&mut s.draft.rows[0].counted_text);
    let v = s.draft.build(&books.masters, fy()).unwrap();
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn a_count_names_a_batch_that_exists() {
    let (_api, books, _, _) = batched("s27_cb_unknown.ledgerly");
    let mut s = at_batch(&books, 0);
    "HS-99".clone_into(&mut s.draft.rows[0].batch_text);
    s.submit(&books.masters, CountField::Batch(0));
    assert_eq!(s.focus(), CountField::Batch(0));
    match s.notice() {
        Some(CountNotice::Error(text)) => assert!(text.contains("HS-99"), "{text}"),
        other => panic!("{other:?}"),
    }
    "3".clone_into(&mut s.draft.rows[0].counted_text);
    let err = s.draft.build(&books.masters, fy()).unwrap_err().to_string();
    assert!(err.contains("HS-99"), "{err}");
}
