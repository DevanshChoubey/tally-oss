//! Round s25: sales and purchase orders (Ctrl+F8, Ctrl+F9, mock `order.*`), a delivery note and
//! a sales invoice against an order (`stock-note.against-order`, `sales-invoice.against-order`),
//! and the order outstandings lists (`order-outstanding.*`).
//!
//! Sources, read 2026-11-29: the sales order page (<https://help.tallysolutions.com/sales-order-tally/>):
//! the party, the Order No., each item with its Due on date, quantity and rate; the order stays
//! partly open until the rest is billed. The delivery note page
//! (<https://help.tallysolutions.com/delivery-note/>): a note's line may be made against the
//! party's order. The Sales Order Outstandings page
//! (<https://help.tallysolutions.com/sales-order-outstandings/>) tracks what is pending. Keys
//! Ctrl+F8 Sales Order and Ctrl+F9 Purchase Order: the keyboard shortcut page, read 2026-11-23
//! (docs/research/02-ux-keyboard.md section 3.2). Expected figures are derived by hand next to
//! each one.
//!
//! Written before the order screens existed, but first run after the code was in, so checked by
//! mutation (round s25): stamping every invoice line with the order, showing the Order No.
//! column for any party's order, dropping the engine's order feed, and not starting an
//! order's Order No. at the predicted number each made a test fail.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::{Key, RawInput};
use ledgerly_api::{Api, Command, OrderOutstanding, TrackingSide};
use ledgerly_app::keymap::{Action, Chord, classic, standard};
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::permits::action_kind;
use ledgerly_app::screens::item_invoice::{InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::screens::order_outstanding::{OrderFeed, OrderOutstandingScreen};
use ledgerly_app::screens::stock_note::{
    NOT_APPLICABLE, NoteField, NoteKind, NoteNotice, NoteRow, StockNoteScreen,
};
use ledgerly_app::shell::sidebar::{CommandRoute, command_route, screen_for};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Decimal, FinancialYear, LedgerId, Outcome, Paise, Qty, StockItemId};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> (Api, Books) {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn ctx(books: &Books, api: Option<ApiWorker>) -> AppCtx {
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api,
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

fn party(s: &mut StockNoteScreen, books: &Books, name: &str) {
    s.draft.party = Some(ledger(books, name));
    name.clone_into(&mut s.draft.party_text);
}

fn row(books: &Books, prefix: &str, qty: &str, rate: &str) -> NoteRow {
    let (id, name) = item(books, prefix);
    NoteRow {
        item: Some(id),
        item_text: name,
        qty_text: qty.to_owned(),
        rate_text: rate.to_owned(),
        ..NoteRow::default()
    }
}

/// Draws `s` until `done` holds, with the engine answering on its worker.
fn run_until<S: Screen>(s: &mut S, app: &mut AppCtx, done: impl Fn(&S) -> bool) {
    let egui_ctx = egui::Context::default();
    for _ in 0..2000 {
        let out = egui_ctx.run_ui(RawInput::default(), |ui| {
            let _stay = s.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if done(s) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the engine did not answer");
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

#[test]
fn ctrl_f8_and_ctrl_f9_open_the_sales_and_purchase_orders() {
    // provenance: the keyboard shortcut page (read 2026-11-23, docs/research/02-ux-keyboard.md
    // section 3.2): Ctrl+F8 Sales Order, Ctrl+F9 Purchase Order. The titles are the seeded
    // voucher types' names.
    let (_api, books) = sample("s25_or_keys.ledgerly");
    for (key, action, kind, title) in [
        (
            Key::F8,
            Action::NewSalesOrder,
            BaseVoucherKind::SalesOrder,
            "Sales Order",
        ),
        (
            Key::F9,
            Action::NewPurchaseOrder,
            BaseVoucherKind::PurchaseOrder,
            "Purchase Order",
        ),
    ] {
        let ctrl = Chord {
            command: true,
            ..Chord::key(key)
        };
        for km in [classic(), standard()] {
            assert_eq!(km.action_for(ctrl), Some(action));
        }
        assert_eq!(command_route(action), CommandRoute::Screen);
        assert_eq!(action_kind(action), Some(kind));
        let s = screen_for(&PaletteTarget::Command(action), &ctx(&books, None)).unwrap();
        assert_eq!(s.title(&ledgerly_app::i18n::Tr::default()), title);
    }
}

#[test]
fn an_order_line_carries_its_order_no_and_due_date_and_no_godown() {
    let (_api, books) = sample("s25_or_build.ledgerly");
    let mut s = screen(&books, NoteKind::SalesOrder, date!(2026 - 11 - 21));
    party(&mut s, &books, "Kisan Seva Kendra");
    s.set_predicted_number(Some("1".to_owned()));
    s.draft.rows[0] = row(&books, "Hand sprayer", "10", "1080");
    // Enter on the item: the Order No. starts as the number the engine predicts for the order.
    s.submit(&books.masters, NoteField::Item(0));
    assert_eq!(s.focus(), NoteField::Order(0));
    assert_eq!(s.draft.rows[0].order_text, "1");
    s.submit(&books.masters, NoteField::Order(0));
    assert_eq!(s.focus(), NoteField::Due(0));
    "30-11-2026".clone_into(&mut s.draft.rows[0].due_text);
    s.submit(&books.masters, NoteField::Due(0));
    assert_eq!(s.focus(), NoteField::Qty(0));

    let v = s.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(
        books.masters.voucher_types[&v.type_id].base,
        BaseVoucherKind::SalesOrder
    );
    assert_eq!((v.id.0, v.number.as_deref()), (0, None));
    let line = &v.inventory_lines[0];
    assert_eq!(line.refs.order.as_deref(), Some("1"));
    assert_eq!(line.refs.due, Some(date!(2026 - 11 - 30)));
    assert_eq!(line.refs.tracking, None);
    assert!(line.godowns.is_empty(), "{:?}", line.godowns);
    // provenance: derived. 10 sprayers at 1,080.00 = 10,800.00.
    assert_eq!(line.amount, Paise::new(1_080_000));

    // No Order No.: the line does not build. No Due on: the line has none.
    s.draft.rows[0].order_text.clear();
    assert_eq!(
        s.draft.build(&books.masters, fy()).unwrap_err().to_string(),
        "inventory line 1: enter the Order No."
    );
    "SO/7".clone_into(&mut s.draft.rows[0].order_text);
    s.draft.rows[0].due_text.clear();
    let v = s.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines[0].refs.due, None);
}

#[test]
fn a_note_shows_the_order_column_only_for_a_party_with_an_order_pending() {
    let (_api, books) = sample("s25_or_column.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let other = ledger(&books, "Shree Ganesh Traders");
    let (sprayer, _) = item(&books, "Hand sprayer");
    let on = date!(2026 - 11 - 23);
    let rows = vec![
        outstanding("SO/2", other, sprayer, 3),
        outstanding("SO/1", ksk, sprayer, 6),
        outstanding("SO/3", ksk, sprayer, 0),
    ];
    let mut note = screen(&books, NoteKind::DeliveryNote, on);
    note.set_orders(on, rows.clone());
    // No party: no column.
    assert!(!note.shows_order());
    party(&mut note, &books, "Shree Ganesh Traders");
    assert!(note.shows_order());
    party(&mut note, &books, "Kisan Seva Kendra");
    note.draft.rows[0] = row(&books, "Hand sprayer", "4", "1080");
    // Only the party's order with something pending, then Not Applicable.
    assert_eq!(
        note.order_offer(&books.masters, 0),
        vec!["SO/1".to_owned(), NOT_APPLICABLE.to_owned()]
    );
    note.submit(&books.masters, NoteField::Item(0));
    assert_eq!(note.focus(), NoteField::Order(0));
    note.submit(&books.masters, NoteField::Order(0));
    assert_eq!(note.draft.rows[0].order_text, "SO/1");
    assert_eq!(note.focus(), NoteField::Tracking(0));
    note.draft.rows[0].tracking_text = NOT_APPLICABLE.to_owned();
    let v = note.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines[0].refs.order.as_deref(), Some("SO/1"));
    assert_eq!(v.inventory_lines[0].godowns.len(), 1);
    // Not Applicable carries no order.
    note.draft.rows[0].order_text = NOT_APPLICABLE.to_owned();
    let v = note.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines[0].refs.order, None);

    // A party with no order pending: no column, and Enter goes to the tracking number.
    let mut plain = screen(&books, NoteKind::DeliveryNote, on);
    plain.set_orders(
        on,
        vec![
            outstanding("SO/3", ksk, sprayer, 0),
            outstanding("SO/2", other, sprayer, 3),
        ],
    );
    party(&mut plain, &books, "Kisan Seva Kendra");
    plain.draft.rows[0] = row(&books, "Hand sprayer", "4", "1080");
    assert!(!plain.shows_order());
    plain.submit(&books.masters, NoteField::Item(0));
    assert_eq!(plain.focus(), NoteField::Tracking(0));

    // A rejection is never against an order.
    let mut rejection = screen(&books, NoteKind::RejectionIn, on);
    rejection.set_orders(on, rows);
    party(&mut rejection, &books, "Kisan Seva Kendra");
    assert!(!rejection.shows_order());
}

#[test]
fn an_order_posted_through_the_engine_is_offered_on_the_delivery_note_and_cleared_by_it() {
    let (mut api, books) = sample("s25_or_engine.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let (sprayer, _) = item(&books, "Hand sprayer");
    // A sales order of 10 sprayers to the party on 22 Nov, Order No. SO/1, due 30 Nov.
    let mut order = screen(&books, NoteKind::SalesOrder, date!(2026 - 11 - 22));
    party(&mut order, &books, "Kisan Seva Kendra");
    order.draft.rows[0] = row(&books, "Hand sprayer", "10", "1080");
    "SO/1".clone_into(&mut order.draft.rows[0].order_text);
    "30-11-2026".clone_into(&mut order.draft.rows[0].due_text);
    let out = api
        .execute(Command::PostVoucher(
            order.draft.build(&books.masters, fy()).unwrap(),
        ))
        .unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let books = api.books().unwrap().value().unwrap();

    // A delivery note on 23 Nov asks the engine for the party's orders.
    let mut note = screen(&books, NoteKind::DeliveryNote, date!(2026 - 11 - 23));
    party(&mut note, &books, "Kisan Seva Kendra");
    note.draft.rows[0] = row(&books, "Hand sprayer", "4", "1080");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    run_until(&mut note, &mut app, StockNoteScreen::shows_order);
    assert_eq!(
        note.order_offer(&books.masters, 0),
        vec!["SO/1".to_owned(), NOT_APPLICABLE.to_owned()]
    );
    "SO/1".clone_into(&mut note.draft.rows[0].order_text);
    note.draft.rows[0].tracking_text = NOT_APPLICABLE.to_owned();
    note.save(&books.masters);
    run_until(&mut note, &mut app, |s| {
        matches!(s.notice(), Some(NoteNotice::Info(t)) if t.starts_with("Saved"))
            || matches!(s.notice(), Some(NoteNotice::Error(_)))
    });
    assert!(
        matches!(note.notice(), Some(NoteNotice::Info(t)) if t.starts_with("Saved")),
        "{:?}",
        note.notice()
    );

    // The sales order outstandings list, from the engine.
    let mut list = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    run_until(&mut list, &mut app, |s| {
        !matches!(s.feed(), OrderFeed::Loading)
    });
    let OrderFeed::Rows(rows) = list.feed() else {
        panic!("{:?}", list.feed());
    };
    // provenance: derived. 10 ordered on SO/1, 4 delivered against it: 10 - 4 = 6 pending.
    assert_eq!(
        rows.iter()
            .map(|r| (r.order.as_str(), r.party, r.item, r.pending))
            .collect::<Vec<_>>(),
        vec![("SO/1", ksk, sprayer, Qty(Decimal::from(6)))]
    );
}

#[test]
fn the_engine_s_refusal_of_a_used_order_no_is_the_reason_shown() {
    let (mut api, books) = sample("s25_or_refuse.ledgerly");
    let mut first = screen(&books, NoteKind::SalesOrder, date!(2026 - 11 - 18));
    party(&mut first, &books, "Kisan Seva Kendra");
    first.draft.rows[0] = row(&books, "Hand sprayer", "10", "1080");
    "SO/1".clone_into(&mut first.draft.rows[0].order_text);
    let out = api
        .execute(Command::PostVoucher(
            first.draft.build(&books.masters, fy()).unwrap(),
        ))
        .unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let books = api.books().unwrap().value().unwrap();

    let mut again = screen(&books, NoteKind::SalesOrder, date!(2026 - 11 - 21));
    party(&mut again, &books, "Kisan Seva Kendra");
    again.draft.rows[0] = row(&books, "Hand sprayer", "2", "1080");
    "SO/1".clone_into(&mut again.draft.rows[0].order_text);
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    again.save(&books.masters);
    run_until(&mut again, &mut app, |s| {
        matches!(s.notice(), Some(NoteNotice::Error(_)))
    });
    let Some(NoteNotice::Error(text)) = again.notice() else {
        panic!("{:?}", again.notice());
    };
    assert!(text.starts_with("Not saved: "), "{text}");
    assert!(
        text.contains("Order No. SO/1 is already the number of"),
        "{text}"
    );
}

fn sales_invoice(books: &Books) -> ItemInvoiceScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    match ItemInvoiceScreen::open_in(books, id, fy(), date!(2026 - 11 - 23), InvoiceMode::Item)
        .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn the_invoice_offers_the_party_s_orders_once_and_stamps_only_their_items() {
    let (_api, books) = sample("s25_or_invoice.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let other = ledger(&books, "Shree Ganesh Traders");
    let (sprayer, sprayer_name) = item(&books, "Hand sprayer");
    let (second, second_name) = books
        .masters
        .stock_items
        .values()
        .find(|i| i.id != sprayer && !i.batches_enabled)
        .map(|i| (i.id, i.name.clone()))
        .unwrap();
    let mut s = sales_invoice(&books);
    s.set_order_outstanding(
        date!(2026 - 11 - 23),
        vec![
            outstanding("SO/2", other, sprayer, 3),
            outstanding("SO/1", ksk, sprayer, 6),
            outstanding("SO/4", ksk, second, 2),
            outstanding("SO/1", ksk, sprayer, 1),
            outstanding("SO/3", ksk, sprayer, 0),
        ],
    );
    assert!(s.order_choices().is_empty(), "{:?}", s.order_choices());
    s.draft_mut().party = Some(ksk);
    "Kisan Seva Kendra".clone_into(&mut s.draft_mut().party_text);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.draft_mut().account = Some(ledger(&books, "Sales"));
    "Sales".clone_into(&mut s.draft_mut().account_text);
    // The party's orders with something pending, each once.
    assert_eq!(
        s.order_choices(),
        vec!["SO/1".to_owned(), "SO/4".to_owned()]
    );

    // A two-item invoice against SO/1: only the sprayer is on the order, so only its line
    // carries the Order No.
    s.set_order(Some("SO/1".to_owned()));
    for (i, (id, name, qty)) in [(sprayer, sprayer_name, "4"), (second, second_name, "1")]
        .into_iter()
        .enumerate()
    {
        if s.draft().rows.len() <= i {
            s.draft_mut()
                .rows
                .push(ledgerly_app::screens::item_invoice::InvoiceRow::default());
        }
        let row = &mut s.draft_mut().rows[i];
        row.item = Some(id);
        row.item_text = name;
        qty.clone_into(&mut row.qty_text);
        "1080".clone_into(&mut row.rate_text);
    }
    let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    let orders: Vec<(StockItemId, Option<&str>)> = v
        .inventory_lines
        .iter()
        .map(|l| (l.item, l.refs.order.as_deref()))
        .collect();
    assert_eq!(orders, vec![(sprayer, Some("SO/1")), (second, None)]);

    // An Order No. the list does not hold is not picked; Not Applicable clears it.
    s.set_order(Some("SO/2".to_owned()));
    assert_eq!(s.draft().order, None);
    s.set_order(None);
    let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    assert!(v.inventory_lines.iter().all(|l| l.refs.order.is_none()));
}

#[test]
fn an_invoice_line_with_a_tracking_number_and_an_order_is_refused_by_the_engine() {
    let (mut api, books) = sample("s25_or_both.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let (sprayer, sprayer_name) = item(&books, "Hand sprayer");
    let mut s = sales_invoice(&books);
    s.set_order_outstanding(
        date!(2026 - 11 - 23),
        vec![outstanding("SO/1", ksk, sprayer, 6)],
    );
    s.draft_mut().party = Some(ksk);
    "Kisan Seva Kendra".clone_into(&mut s.draft_mut().party_text);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.draft_mut().account = Some(ledger(&books, "Sales"));
    "Sales".clone_into(&mut s.draft_mut().account_text);
    s.set_order(Some("SO/1".to_owned()));
    s.set_tracking(Some("DlvN/0001".to_owned()));
    let row = &mut s.draft_mut().rows[0];
    row.item = Some(sprayer);
    row.item_text = sprayer_name;
    "4".clone_into(&mut row.qty_text);
    "1080".clone_into(&mut row.rate_text);
    let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines[0].refs.order.as_deref(), Some("SO/1"));
    assert_eq!(
        v.inventory_lines[0].refs.tracking.as_deref(),
        Some("DlvN/0001")
    );
    // The screen leaves the check to the engine, and shows its reason as the save does.
    let reason = match api.execute(Command::PostVoucher(v)) {
        Err(e) => e.to_string(),
        Ok(out) => panic!("{out:?}"),
    };
    assert!(reason.contains("Order No."), "{reason}");
    assert!(reason.contains("tracking"), "{reason}");
    s.save_failed(&reason);
    assert_eq!(
        s.error_text(),
        Some(format!("Not saved: {reason}").as_str())
    );
}

#[test]
fn the_palette_opens_both_order_outstandings_and_j_moves_down_the_list() {
    let (_api, books) = sample("s25_or_list.ledgerly");
    for (key, title) in [
        ("sales-order-outstandings", "Sales order outstandings"),
        ("purchase-order-outstandings", "Purchase order outstandings"),
    ] {
        let s = screen_for(&PaletteTarget::Report(key.to_owned()), &ctx(&books, None)).unwrap();
        assert_eq!(s.title(&ledgerly_app::i18n::Tr::default()), title);
    }
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let (sprayer, _) = item(&books, "Hand sprayer");
    let mut s = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    s.set_feed(OrderFeed::Rows(vec![
        outstanding("SO/1", ksk, sprayer, 6),
        outstanding("SO/2", ksk, sprayer, 2),
    ]));
    let mut app = ctx(&books, None);
    let egui_ctx = egui::Context::default();
    let press = |key| RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..RawInput::default()
    };
    let out = egui_ctx.run_ui(press(Key::J), |ui| {
        assert!(matches!(s.ui(ui, &mut app), ScreenAction::Stay));
    });
    out.drop_without_applying_deltas();
    assert_eq!(s.selected(), 1);
    let out = egui_ctx.run_ui(press(Key::Escape), |ui| {
        assert!(matches!(s.ui(ui, &mut app), ScreenAction::Pop));
    });
    out.drop_without_applying_deltas();
}
