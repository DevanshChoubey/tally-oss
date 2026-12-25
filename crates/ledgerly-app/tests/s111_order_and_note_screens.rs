//! Round s111: a note's line filled with its order's quantity and rate, an invoice line taken off the
//! invoice's tracking number, the value of a pending order under the outstandings, and the numbers
//! a debit note may be raised against.
//!
//! Sources, read 2026-12-25: the receipt note page (<https://help.tallysolutions.com/receipt-notes/>):
//! "The Quantity and Rate will be filled based on the purchase order number"; the pre-close sales
//! order page (<https://help.tallysolutions.com/pre-close-sales-order/>): "The quantity and rate
//! will be filled based on the sales order number", then "Enter the Quantity delivered"; the Sales
//! Order Outstandings page (<https://help.tallysolutions.com/sales-order-outstandings/>): "quantity,
//! rate and value of the pending orders". Expected values are derived by hand from the lists each
//! test sets.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{OrderOutstanding, OrderTerms, TrackingPending, TrackingSide};
use ledgerly_app::screens::item_invoice::{InvoiceMode, InvoiceRow, ItemInvoiceScreen};
use ledgerly_app::screens::order_outstanding::{OrderFeed, OrderOutstandingScreen};
use ledgerly_app::screens::stock_note::{NoteField, NoteKind, StockNoteScreen};
use ledgerly_core::{
    Clock, Decimal, FinancialYear, LedgerId, Outcome, Paise, Qty, Rate, StockItemId,
};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

const ON: time::Date = date!(2026 - 11 - 23);

fn sample(name: &str) -> Books {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    api.books().unwrap().value().unwrap()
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

fn q(n: i64) -> Qty {
    Qty(Decimal::from(n))
}

/// 10 ordered on `order`, `pending` of them left.
fn outstanding(order: &str, party: LedgerId, item: StockItemId, pending: i64) -> OrderOutstanding {
    OrderOutstanding {
        order: order.to_owned(),
        party,
        item,
        order_date: date!(2026 - 11 - 18),
        due: None,
        ordered: q(10),
        fulfilled: q(10 - pending),
        preclosed: q(0),
        reasons: Vec::new(),
        pending: q(pending),
    }
}

/// The order's rate, `discount` per cent, and a value in rupees.
fn terms(order: &OrderOutstanding, rate: i64, discount: Option<i64>, rupees: i64) -> OrderTerms {
    OrderTerms {
        order: order.order.clone(),
        party: order.party,
        item: order.item,
        rate: Some(Rate(Decimal::from(rate))),
        discount_percent: discount.map(|d| Rate(Decimal::from(d))),
        value: Outcome::Value(Paise::new(rupees * 100)),
    }
}

/// A delivery note for Kisan Seva Kendra, whose orders pending are `orders`, at the list.
fn note(books: &Books, orders: Vec<OrderOutstanding>, terms: Vec<OrderTerms>) -> StockNoteScreen {
    let mut s = match StockNoteScreen::open(books, NoteKind::DeliveryNote, fy(), ON).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    s.set_predicted_number(Some("DlvN/0002".to_owned()));
    s.set_orders(ON, orders);
    s.set_order_terms(terms);
    "Kisan Seva Kendra".clone_into(&mut s.draft.party_text);
    s.submit(&books.masters, NoteField::Party);
    assert_eq!(s.focus(), NoteField::OrderNos);
    s
}

/// (order, quantity text, rate text) of the typed rows.
fn filled(s: &StockNoteScreen) -> Vec<(&str, &str, &str)> {
    s.draft
        .rows
        .iter()
        .filter(|r| !r.is_blank())
        .map(|r| {
            (
                r.order_text.as_str(),
                r.qty_text.as_str(),
                r.rate_text.as_str(),
            )
        })
        .collect()
}

#[test]
fn a_picked_order_fills_the_rate_and_an_untouched_order_s_quantity() {
    let books = sample("s111_fill.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let (sprayer, _) = item(&books, "Hand sprayer");
    let (nozzle, _) = item(&books, "Brass nozzle set");
    // SO/1: 10 sprayers at 1,080, none delivered; 10 nozzle sets at 250 with 3 left. SO/4: 10
    // sprayers at 1,000 less 5%, none delivered.
    let orders = vec![
        outstanding("SO/1", ksk, sprayer, 10),
        outstanding("SO/1", ksk, nozzle, 3),
        outstanding("SO/4", ksk, sprayer, 10),
    ];
    let rates = vec![
        terms(&orders[0], 1_080, None, 10_800),
        terms(&orders[1], 250, None, 750),
        terms(&orders[2], 1_000, Some(5), 9_500),
    ];
    let mut s = note(&books, orders, rates);
    s.pick_listed(&books.masters, 1);
    s.pick_listed(&books.masters, 2);
    // Untouched: ordered = pending = 10. Part-delivered: the rate alone, since 10 ordered and 3
    // pending differ. Discounted: the quantity alone, since the note has no discount box.
    assert_eq!(
        filled(&s),
        vec![
            ("SO/1", "10", "1080"),
            ("SO/1", "", "250"),
            ("SO/4", "10", ""),
        ]
    );
    // Unpicking SO/1 drops its lines when nothing was changed in them.
    s.pick_listed(&books.masters, 1);
    assert_eq!(filled(&s), vec![("SO/4", "10", "")]);
}

#[test]
fn a_line_changed_after_filling_stays_and_a_new_party_drops_the_rest() {
    let books = sample("s111_fill_keep.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let (sprayer, _) = item(&books, "Hand sprayer");
    let orders = vec![outstanding("SO/1", ksk, sprayer, 10)];
    let rates = vec![terms(&orders[0], 1_080, None, 10_800)];
    let mut s = note(&books, orders.clone(), rates.clone());
    s.pick_listed(&books.masters, 1);
    s.draft.rows[0].qty_text = "4".to_owned();
    s.pick_listed(&books.masters, 1);
    assert_eq!(filled(&s), vec![("SO/1", "4", "1080")]);
    let mut s = note(&books, orders, rates);
    s.pick_listed(&books.masters, 1);
    s.forget_party();
    assert_eq!(filled(&s), Vec::<(&str, &str, &str)>::new());
}

/// An item sales invoice for Kisan Seva Kendra with `rows` (quantity, off the note).
fn invoice(books: &Books, base: BaseVoucherKind) -> ItemInvoiceScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
        .unwrap()
        .id;
    match ItemInvoiceScreen::open_in(books, id, fy(), ON, InvoiceMode::Item).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn an_invoice_line_taken_off_the_note_carries_no_tracking_number() {
    let books = sample("s111_off_note.ledgerly");
    let (sprayer, name) = item(&books, "Hand sprayer");
    let mut s = invoice(&books, BaseVoucherKind::Sales);
    let draft = s.draft_mut();
    draft.party = Some(ledger(&books, "Kisan Seva Kendra"));
    "Kisan Seva Kendra".clone_into(&mut draft.party_text);
    "27".clone_into(&mut draft.place_text);
    draft.account = Some(ledger(&books, "Sales"));
    "Sales".clone_into(&mut draft.account_text);
    draft.rows = ["4", "2"]
        .into_iter()
        .map(|qty| InvoiceRow {
            item: Some(sprayer),
            item_text: name.clone(),
            qty_text: qty.to_owned(),
            rate_text: "1080".to_owned(),
            ..InvoiceRow::default()
        })
        .collect();
    s.set_tracking(Some("DlvN/0001".to_owned()));
    assert!(s.line_is_under_note(0) && s.line_is_under_note(1));
    s.set_line_under_note(1, false);
    let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    let carried: Vec<Option<&str>> = v
        .inventory_lines
        .iter()
        .map(|l| l.refs.tracking.as_deref())
        .collect();
    // The note's 4 under its number; the 2 more move their own stock.
    assert_eq!(carried, vec![Some("DlvN/0001"), None]);
}

#[test]
fn a_debit_note_offers_the_numbers_billed_beyond_what_was_kept() {
    let books = sample("s111_debit_note.ledgerly");
    // The sample's own party stands in for a supplier: the list goes by the party picked.
    let party = ledger(&books, "Shree Ganesh Traders");
    let (sprayer, _) = item(&books, "Hand sprayer");
    let row = |tracking: &str, noted: i64, billed: i64| TrackingPending {
        tracking: tracking.to_owned(),
        party,
        item: sprayer,
        first_date: date!(2026 - 11 - 20),
        noted: q(noted),
        billed: q(billed),
        pending: q(noted - billed),
    };
    let mut s = invoice(&books, BaseVoucherKind::DebitNote);
    s.set_tracking_pending(
        ON,
        vec![
            // 10 received, 2 rejected, 10 billed: 2 to debit.
            row("RN/1", 8, 10),
            // 5 still to bill.
            row("RN/2", 5, 0),
            // Billed before any goods came: nothing was sent back.
            row("RN/3", 0, 6),
        ],
    );
    s.draft_mut().party = Some(party);
    let offered: Vec<&str> = s
        .tracking_choices()
        .iter()
        .map(|p| p.tracking.as_str())
        .collect();
    assert_eq!(offered, vec!["RN/1"]);
}

#[test]
fn the_selected_order_shows_its_value_or_why_it_has_none() {
    let books = sample("s111_order_value.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let (sprayer, _) = item(&books, "Hand sprayer");
    let order = outstanding("SO/1", ksk, sprayer, 6);
    let mut s = OrderOutstandingScreen::new(TrackingSide::Sales, ON);
    s.set_feed(OrderFeed::Rows(vec![order.clone()]));
    // No answer yet: no figure.
    assert_eq!(s.value_line(Some(&books)), None);
    // 6 x 1,080 = 6,480.
    s.set_terms(vec![terms(&order, 1_080, None, 6_480)]);
    let text = s.value_line(Some(&books)).unwrap();
    assert!(text.contains("SO/1") && text.contains("6,480.00"), "{text}");
    let mut none = terms(&order, 1_080, None, 0);
    none.value = Outcome::unsupported("the pending value", "no page says how it is rounded");
    s.set_terms(vec![none]);
    let text = s.value_line(Some(&books)).unwrap();
    assert!(text.contains("no page says how it is rounded"), "{text}");
}
