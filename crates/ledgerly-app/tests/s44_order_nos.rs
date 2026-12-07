//! Round s44: the Order No(s) list in a delivery or receipt note's head (mock
//! `stock-note.order-nos`).
//!
//! Sources, read 2026-12-07: the delivery note page (<https://help.tallysolutions.com/delivery-note/>):
//! under Order Details, the sales order number is selected under Order No(s), otherwise the field
//! is left blank; in the Stock Item Allocation screen the Order No. is then prefilled along with
//! the stock item details, otherwise it is set to Not Applicable. The receipt note page
//! (<https://help.tallysolutions.com/receipt-note/>): Order No(s) is selected from the List of
//! Orders when a purchase order exists for the supplier, and the stock item details are
//! prefilled. Neither page says how several orders are picked: here each Enter on an order picks
//! or unpicks it, and End of List leaves the list. The quantity and rate are left to be typed:
//! the pages do not say whether the ordered or the pending quantity is meant.
//!
//! Expected values are derived by hand from the order outstandings each test sets.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Command, OrderOutstanding};
use ledgerly_app::screens::stock_note::{
    END_OF_LIST, NOT_APPLICABLE, NoteField, NoteKind, StockNoteScreen,
};
use ledgerly_core::{Clock, Decimal, FinancialYear, LedgerId, Outcome, Qty, StockItemId};
use ledgerly_model::Books;
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> (ledgerly_api::Api, Books) {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn ledger(books: &Books, name: &str) -> LedgerId {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

fn item(books: &Books, prefix: &str) -> (StockItemId, String) {
    let it = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(prefix) && !i.batches_enabled)
        .unwrap();
    (it.id, it.name.clone())
}

fn screen(books: &Books, kind: NoteKind, on: time::Date) -> StockNoteScreen {
    match StockNoteScreen::open(books, kind, fy(), on).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn outstanding(order: &str, party: LedgerId, item: StockItemId, pending: i64) -> OrderOutstanding {
    OrderOutstanding {
        order: order.to_owned(),
        party,
        item,
        order_date: date!(2026 - 11 - 18),
        due: Some(date!(2026 - 11 - 30)),
        ordered: Qty(Decimal::from(10)),
        fulfilled: Qty(Decimal::from(10 - pending)),
        preclosed: Qty(Decimal::ZERO),
        reasons: Vec::new(),
        pending: Qty(Decimal::from(pending)),
    }
}

/// A delivery note on 23 Nov for Kisan Seva Kendra, typed and picked with Enter, whose party has
/// SO/1 (6 sprayers and 3 nozzle sets pending) and SO/4 (2 sprayers pending); another party has
/// SO/2, and SO/3 of the party is met.
fn note_with_orders(books: &Books) -> StockNoteScreen {
    let ksk = ledger(books, "Kisan Seva Kendra");
    let other = ledger(books, "Shree Ganesh Traders");
    let (sprayer, _) = item(books, "Hand sprayer");
    let (nozzle, _) = item(books, "Brass nozzle set");
    let on = date!(2026 - 11 - 23);
    let mut note = screen(books, NoteKind::DeliveryNote, on);
    note.set_predicted_number(Some("DlvN/0002".to_owned()));
    note.set_orders(
        on,
        vec![
            outstanding("SO/1", ksk, sprayer, 6),
            outstanding("SO/2", other, sprayer, 3),
            outstanding("SO/1", ksk, nozzle, 3),
            outstanding("SO/3", ksk, sprayer, 0),
            outstanding("SO/4", ksk, sprayer, 2),
        ],
    );
    "Kisan Seva Kendra".clone_into(&mut note.draft.party_text);
    note.submit(&books.masters, NoteField::Party);
    note
}

#[test]
fn enter_on_a_party_with_orders_pending_goes_to_the_order_nos_list() {
    let (_api, books) = sample("s44_on_list.ledgerly");
    let note = note_with_orders(&books);
    assert_eq!(note.focus(), NoteField::OrderNos);
    assert!(note.shows_order_nos());
    // End of List, then the party's orders with something pending, each once, as the engine
    // lists them: SO/2 is another party's and SO/3 has nothing pending.
    assert_eq!(
        note.order_nos_offer(),
        vec![END_OF_LIST.to_owned(), "SO/1".to_owned(), "SO/4".to_owned()]
    );
}

#[test]
fn picking_an_order_fills_a_line_for_each_item_pending_on_it() {
    let (_api, books) = sample("s44_on_fill.ledgerly");
    let (sprayer, sprayer_name) = item(&books, "Hand sprayer");
    let (nozzle, nozzle_name) = item(&books, "Brass nozzle set");
    let mut note = note_with_orders(&books);
    // Entry 1 of the list is SO/1.
    note.pick_listed(&books.masters, 1);
    assert_eq!(note.order_nos(), ["SO/1".to_owned()]);
    // The list stays open for another order.
    assert_eq!(note.focus(), NoteField::OrderNos);
    // Two lines, in the engine's order, each with its item and SO/1; the tracking number is the
    // note's own New Number, as on a typed line; quantity and rate are left to be typed.
    let rows = &note.draft.rows;
    assert_eq!(rows.len(), 3, "two lines and the blank one");
    assert_eq!(
        (
            rows[0].item,
            rows[0].item_text.as_str(),
            rows[0].order_text.as_str()
        ),
        (Some(sprayer), sprayer_name.as_str(), "SO/1")
    );
    assert_eq!(
        (
            rows[1].item,
            rows[1].item_text.as_str(),
            rows[1].order_text.as_str()
        ),
        (Some(nozzle), nozzle_name.as_str(), "SO/1")
    );
    assert_eq!(rows[0].tracking_text, "DlvN/0002");
    assert_eq!(
        (rows[0].qty_text.as_str(), rows[0].rate_text.as_str()),
        ("", "")
    );
    assert!(rows[2].is_blank());

    // A second order adds its own line after them.
    note.pick_listed(&books.masters, 2);
    assert_eq!(note.order_nos(), ["SO/1".to_owned(), "SO/4".to_owned()]);
    let rows = &note.draft.rows;
    assert_eq!(rows.len(), 4);
    assert_eq!(
        (rows[2].item, rows[2].order_text.as_str()),
        (Some(sprayer), "SO/4")
    );

    // End of List goes to the first line.
    note.pick_listed(&books.masters, 0);
    assert_eq!(note.focus(), NoteField::Item(0));

    // The line, once its quantity and rate are typed, is against SO/1.
    note.draft.rows[0].qty_text = "4".to_owned();
    note.draft.rows[0].rate_text = "1080".to_owned();
    note.draft.rows[1].qty_text = "3".to_owned();
    note.draft.rows[1].rate_text = "250".to_owned();
    note.draft.rows[2].qty_text = "2".to_owned();
    note.draft.rows[2].rate_text = "1080".to_owned();
    let v = note.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(
        v.inventory_lines
            .iter()
            .map(|l| (l.item, l.refs.order.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            (sprayer, Some("SO/1")),
            (nozzle, Some("SO/1")),
            (sprayer, Some("SO/4"))
        ]
    );
}

#[test]
fn unpicking_an_order_removes_its_untouched_lines_and_keeps_typed_ones() {
    let (_api, books) = sample("s44_on_unpick.ledgerly");
    let (nozzle, _) = item(&books, "Brass nozzle set");
    let mut note = note_with_orders(&books);
    note.pick_listed(&books.masters, 1);
    note.draft.rows[1].qty_text = "3".to_owned();
    // Enter on SO/1 again unpicks it.
    note.pick_listed(&books.masters, 1);
    assert_eq!(note.order_nos(), Vec::<String>::new());
    // The sprayer line had nothing typed and goes; the nozzle line has a quantity and stays.
    let rows = &note.draft.rows;
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        (rows[0].item, rows[0].qty_text.as_str()),
        (Some(nozzle), "3")
    );
}

#[test]
fn a_new_party_forgets_the_picked_orders_and_their_untouched_lines() {
    let (_api, books) = sample("s44_on_party.ledgerly");
    let mut note = note_with_orders(&books);
    note.pick_listed(&books.masters, 1);
    assert_eq!(note.draft.rows.len(), 3, "two lines filled from SO/1");
    note.forget_party();
    assert_eq!(note.order_nos(), Vec::<String>::new());
    assert_eq!(note.draft.rows.len(), 1);
    assert!(note.draft.rows[0].is_blank());
}

#[test]
fn a_party_without_orders_pending_and_a_rejection_skip_the_list() {
    let (_api, books) = sample("s44_on_skip.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let (sprayer, _) = item(&books, "Hand sprayer");
    let on = date!(2026 - 11 - 23);
    let mut plain = screen(&books, NoteKind::DeliveryNote, on);
    plain.set_orders(on, vec![outstanding("SO/3", ksk, sprayer, 0)]);
    "Kisan Seva Kendra".clone_into(&mut plain.draft.party_text);
    plain.submit(&books.masters, NoteField::Party);
    assert!(!plain.shows_order_nos());
    assert_eq!(plain.focus(), NoteField::Item(0));

    let mut rejection = screen(&books, NoteKind::RejectionIn, on);
    rejection.set_orders(on, vec![outstanding("SO/1", ksk, sprayer, 6)]);
    "Kisan Seva Kendra".clone_into(&mut rejection.draft.party_text);
    rejection.submit(&books.masters, NoteField::Party);
    assert!(!rejection.shows_order_nos());
    assert_eq!(rejection.focus(), NoteField::Item(0));
}

#[test]
fn a_receipt_note_lists_the_supplier_s_purchase_orders() {
    let (_api, books) = sample("s44_on_receipt.ledgerly");
    // The sample's own party stands in for a supplier: the list goes by the party picked.
    let rupa = ledger(&books, "Shree Ganesh Traders");
    let (sprayer, _) = item(&books, "Hand sprayer");
    let on = date!(2026 - 11 - 23);
    let mut note = screen(&books, NoteKind::ReceiptNote, on);
    note.set_orders(on, vec![outstanding("PO/1", rupa, sprayer, 8)]);
    "Shree Ganesh Traders".clone_into(&mut note.draft.party_text);
    note.submit(&books.masters, NoteField::Party);
    assert_eq!(note.focus(), NoteField::OrderNos);
    note.pick_listed(&books.masters, 1);
    assert_eq!(
        (
            note.draft.rows[0].item,
            note.draft.rows[0].order_text.as_str()
        ),
        (Some(sprayer), "PO/1")
    );
}

#[test]
fn an_alteration_shows_the_stored_orders_and_keeps_its_lines() {
    let (mut api, books) = sample("s44_on_alter.ledgerly");
    let (sprayer, sprayer_name) = item(&books, "Hand sprayer");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    // A sales order SO/1 of 10 sprayers on 22 Nov, and a delivery note of 4 against it on 23 Nov.
    let mut order = screen(&books, NoteKind::SalesOrder, date!(2026 - 11 - 22));
    order.draft.party = Some(ksk);
    "Kisan Seva Kendra".clone_into(&mut order.draft.party_text);
    order.draft.rows[0].item = Some(sprayer);
    order.draft.rows[0].item_text.clone_from(&sprayer_name);
    "10".clone_into(&mut order.draft.rows[0].qty_text);
    "1080".clone_into(&mut order.draft.rows[0].rate_text);
    "SO/1".clone_into(&mut order.draft.rows[0].order_text);
    let out = api
        .execute(Command::PostVoucher(
            order.draft.build(&books.masters, fy()).unwrap(),
        ))
        .unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let mut note = screen(&books, NoteKind::DeliveryNote, date!(2026 - 11 - 23));
    note.draft.party = Some(ksk);
    "Kisan Seva Kendra".clone_into(&mut note.draft.party_text);
    note.draft.rows[0].item = Some(sprayer);
    note.draft.rows[0].item_text.clone_from(&sprayer_name);
    "4".clone_into(&mut note.draft.rows[0].qty_text);
    "1080".clone_into(&mut note.draft.rows[0].rate_text);
    "SO/1".clone_into(&mut note.draft.rows[0].order_text);
    note.draft.rows[0].tracking_text = NOT_APPLICABLE.to_owned();
    let out = api
        .execute(Command::PostVoucher(
            note.draft.build(&books.masters, fy()).unwrap(),
        ))
        .unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let books = api.books().unwrap().value().unwrap();
    let id = books
        .vouchers
        .values()
        .find(|v| {
            v.date == date!(2026 - 11 - 23)
                && v.inventory_lines.iter().any(|l| l.refs.order.is_some())
        })
        .unwrap()
        .id;
    let Outcome::Value(mut altered) = StockNoteScreen::alter(&books, id, fy()).unwrap() else {
        panic!("not altered");
    };
    // The head shows the order the stored line is against.
    assert_eq!(altered.order_nos(), ["SO/1".to_owned()]);
    // Unpicking it in alteration changes nothing: the stored line keeps its order.
    altered.set_orders(
        date!(2026 - 11 - 23),
        vec![outstanding("SO/1", ksk, sprayer, 6)],
    );
    altered.pick_listed(&books.masters, 1);
    assert_eq!(altered.order_nos(), ["SO/1".to_owned()]);
    assert_eq!(altered.draft.rows[0].order_text, "SO/1");
    assert_eq!(altered.draft.rows[0].qty_text, "4");
}
