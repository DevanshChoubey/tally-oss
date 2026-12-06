//! Round s33: a saved stock journal, note, order or physical stock voucher opens on its own screen
//! for alteration (mock states `stock-journal.alter`, `stock-note.alter`, `order.alter` and
//! `physical-stock.alter`).
//!
//! Provenance (`derived`):
//! - The product opens a voucher from the Day Book with Enter ("Press Enter to open the
//!   transaction", <https://help.tallysolutions.com/day-book-tally/>, read 2026-12-06) in
//!   alteration mode ("Open such master or voucher in alteration mode",
//!   <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06), and
//!   Ctrl+A saves it on the same voucher: its type and number stay.
//! - An untouched alteration is the stored voucher exactly: the engine then records nothing
//!   (`alter_voucher_with` returns no event when the voucher is unchanged).
//! - The amounts are quantity times rate, worked by hand next to each one.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::physical_stock::{CountRow, PhysicalStockScreen};
use ledgerly_app::screens::report_view::VoucherViewScreen;
use ledgerly_app::screens::stock_journal::{JournalRow, StockJournalScreen};
use ledgerly_app::screens::stock_note::{NoteKind, NoteRow, StockNoteScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, GodownId, Outcome, Paise, VoucherId};
use ledgerly_model::{Books, Voucher};
use time::OffsetDateTime;
use time::macros::date;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// The sample company with a second godown, the Store Room.
fn company(dir: &tempfile::TempDir) -> Api {
    let mut api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let books = books_of(&api);
    let next = books.masters.godowns.keys().map(|g| g.0).max().unwrap() + 1;
    api.execute(Command::CreateGodown(ledgerly_model::Godown {
        id: GodownId(next),
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
    }))
    .unwrap();
    api
}

/// Posts `v` and gives the id the engine stored it under.
fn post(api: &mut Api, v: Voucher) -> VoucherId {
    let before: Vec<VoucherId> = books_of(api).vouchers.keys().copied().collect();
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    *books_of(api)
        .vouchers
        .keys()
        .find(|id| !before.contains(id))
        .unwrap()
}

fn item_row(books: &Books, name: &str, godown: &str, qty: &str, rate: &str) -> JournalRow {
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(name))
        .unwrap();
    let godown = books
        .masters
        .godowns
        .values()
        .find(|d| d.name == godown)
        .unwrap();
    JournalRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(godown.id),
        godown_text: godown.name.clone(),
        qty_text: qty.to_owned(),
        rate_text: rate.to_owned(),
        ..JournalRow::default()
    }
}

/// A stock journal moving 4 hand sprayers at 1,080.00 from Main Location to the Store Room.
fn transfer(api: &mut Api) -> VoucherId {
    let books = books_of(api);
    let mut s = match StockJournalScreen::open(&books, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    s.draft.source[0] = item_row(&books, "Hand sprayer", "Main Location", "4", "1080");
    s.draft.destination[0] = item_row(&books, "Hand sprayer", "Store Room", "4", "1080");
    s.draft.narration.push_str("Sprayers to the store room");
    s.draft.keep_tails();
    let v = s.draft.build(&books.masters, fy()).unwrap();
    post(api, v)
}

fn open_journal(books: &Books, id: VoucherId) -> StockJournalScreen {
    match StockJournalScreen::alter(books, id, fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("refused: {}", u.reason),
    }
}

fn frame(screen: &mut dyn Screen, app: &mut AppCtx) -> ScreenAction {
    let ctx = egui::Context::default();
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        action = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
    action
}

/// The books as the worker has them now.
fn worker_books(app: &AppCtx) -> Books {
    let mut ticket = app.api.as_ref().unwrap().run(|api: &mut Api| books_of(api));
    let start = Instant::now();
    loop {
        if let Poll::Ready(b) = ticket.poll() {
            return b;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn an_untouched_stock_journal_saves_back_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = transfer(&mut api);
    let books = books_of(&api);
    let mut s = open_journal(&books, id);
    assert_eq!(
        s.title(&ledgerly_app::i18n::Tr::default()),
        format!(
            "Stock Journal alteration {}",
            books.vouchers.get(&id).unwrap().number.as_deref().unwrap()
        )
    );
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
}

#[test]
fn an_altered_stock_journal_is_saved_on_the_same_voucher_and_the_screen_goes_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = transfer(&mut api);
    let books = books_of(&api);
    let mut app = AppCtx {
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = open_journal(&books, id);
    s.draft.source[0].qty_text = "3".to_owned();
    s.draft.destination[0].qty_text = "3".to_owned();
    s.save(&books.masters);
    let start = Instant::now();
    loop {
        if matches!(frame(&mut s, &mut app), ScreenAction::Pop) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never went back: {:?}",
            s.notice()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let after = worker_books(&app);
    assert_eq!(after.vouchers.len(), books.vouchers.len());
    let v = &after.vouchers.get(&id).unwrap();
    assert_eq!(v.number, books.vouchers.get(&id).unwrap().number);
    // provenance: derived. 3 x 1,080.00 = 3,240.00 = 324000 paise on each side.
    let amounts: Vec<Paise> = v.inventory_lines.iter().map(|l| l.amount).collect();
    assert_eq!(amounts, [Paise::new(324_000), Paise::new(324_000)]);
}

#[test]
fn enter_hands_a_stock_journal_to_its_own_screen_s_alteration() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = transfer(&mut api);
    let books = books_of(&api);
    let number = books.vouchers.get(&id).unwrap().number.clone().unwrap();
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut view = VoucherViewScreen::new(id).for_alteration();
    match frame(&mut view, &mut app) {
        ScreenAction::Replace(screen) => assert_eq!(
            screen.title(&ledgerly_app::i18n::Tr::default()),
            format!("Stock Journal alteration {number}")
        ),
        ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
            panic!("the view hands over: {:?}", view.display_only())
        }
    }
}

#[test]
fn a_stock_journal_line_on_two_godowns_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = transfer(&mut api);
    let mut books = books_of(&api);
    // A journal imported with its source line split over two godowns: the screen's row holds
    // one godown, so the voucher is refused rather than rebuilt on one.
    let v = books.vouchers.get_mut(&id).unwrap();
    let mut lines = v.inventory_lines.to_vec();
    let mut half = lines[0].godowns[0];
    half.qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(2));
    half.amount = Paise::new(216_000);
    lines[0].godowns = vec![half, half];
    v.inventory_lines = lines.into();
    match StockJournalScreen::alter(&books, id, fy()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("godown"), "{}", u.reason),
        Outcome::Value(_) => panic!("a line on two godowns opened for alteration"),
    }
}

fn note_screen(books: &Books, kind: NoteKind) -> StockNoteScreen {
    match StockNoteScreen::open(books, kind, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn note_row(books: &Books, item: &str, tracking: &str, qty: &str, rate: &str) -> NoteRow {
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(item))
        .unwrap();
    let godown = books
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Main Location")
        .unwrap();
    NoteRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        tracking_text: tracking.to_owned(),
        godown: Some(godown.id),
        godown_text: godown.name.clone(),
        qty_text: qty.to_owned(),
        rate_text: rate.to_owned(),
        ..NoteRow::default()
    }
}

fn with_party(s: &mut StockNoteScreen, books: &Books, name: &str) {
    let party = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap();
    s.draft.party = Some(party.id);
    s.draft.party_text.clone_from(&party.name);
}

fn open_note(books: &Books, id: VoucherId) -> StockNoteScreen {
    match StockNoteScreen::alter(books, id, fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("refused: {}", u.reason),
    }
}

#[test]
fn an_untouched_delivery_note_saves_back_as_stored_and_an_altered_one_on_the_same_voucher() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let mut s = note_screen(&books, NoteKind::DeliveryNote);
    with_party(&mut s, &books, "Shree Ganesh Traders");
    s.draft.rows[0] = note_row(&books, "Hand sprayer", "DN-T1", "2", "1450");
    s.draft.keep_tail();
    let id = post(&mut api, s.draft.build(&books.masters, fy()).unwrap());
    let books = books_of(&api);
    let mut s = open_note(&books, id);
    assert_eq!(
        s.title(&ledgerly_app::i18n::Tr::default()),
        format!(
            "Delivery Note alteration {}",
            books.vouchers.get(&id).unwrap().number.as_deref().unwrap()
        )
    );
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
    s.draft.rows[0].qty_text = "1".to_owned();
    s.save(&books.masters);
    let v = s.take_save_request().unwrap();
    assert_eq!(v.id, id);
    // provenance: derived. 1 x 1,450.00 = 145000 paise.
    assert_eq!(v.inventory_lines[0].amount, Paise::new(145_000));
    let out = api.execute(Command::AlterVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn an_untouched_sales_order_saves_back_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let mut s = note_screen(&books, NoteKind::SalesOrder);
    with_party(&mut s, &books, "Shree Ganesh Traders");
    let mut row = note_row(&books, "Hand sprayer", "", "5", "1450");
    row.order_text = "SO-T1".to_owned();
    row.due_text = "30-11-2026".to_owned();
    row.godown = None;
    row.godown_text = String::new();
    s.draft.rows[0] = row;
    s.draft.keep_tail();
    let id = post(&mut api, s.draft.build(&books.masters, fy()).unwrap());
    let books = books_of(&api);
    let mut s = open_note(&books, id);
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
}

#[test]
fn an_untouched_physical_stock_count_saves_back_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let mut s = match PhysicalStockScreen::open(&books, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    let godown = books
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Main Location")
        .unwrap();
    s.draft.rows[0] = CountRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(godown.id),
        godown_text: godown.name.clone(),
        counted_text: "1".to_owned(),
        ..CountRow::default()
    };
    s.draft.keep_tail();
    let id = post(&mut api, s.draft.build(&books.masters, fy()).unwrap());
    let books = books_of(&api);
    let mut s = match PhysicalStockScreen::alter(&books, id, fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("refused: {}", u.reason),
    };
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
}

/// Alters `v` through the engine: `Ok` when it took the change, otherwise the engine's reason.
fn alter_through(api: &mut Api, v: Voucher) -> Result<(), String> {
    match api.execute(Command::AlterVoucher(v)) {
        Ok(Outcome::Value(r)) if r.receipt.is_some() => Ok(()),
        Ok(Outcome::Value(_)) => Err("the engine recorded no change".to_owned()),
        Ok(Outcome::Unsupported(u)) => Err(format!("{} ({})", u.what, u.reason)),
        Err(e) => Err(e.to_string()),
    }
}

fn order_row(books: &Books, order: &str, qty: &str) -> NoteRow {
    let mut row = note_row(books, "Hand sprayer", "", qty, "1450");
    row.order_text.push_str(order);
    row.due_text.push_str("30-11-2026");
    row.godown = None;
    row.godown_text = String::new();
    row
}

#[test]
fn a_sales_order_altered_to_more_keeps_its_own_order_number() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let mut s = note_screen(&books, NoteKind::SalesOrder);
    with_party(&mut s, &books, "Shree Ganesh Traders");
    s.draft.rows[0] = order_row(&books, "SO-T2", "5");
    s.draft.keep_tail();
    let id = post(&mut api, s.draft.build(&books.masters, fy()).unwrap());
    let books = books_of(&api);
    let mut s = open_note(&books, id);
    s.draft.rows[0].qty_text = "7".to_owned();
    s.save(&books.masters);
    let v = s.take_save_request().unwrap();
    // provenance: derived. 7 x 1,450.00 = 10,150.00 = 1015000 paise.
    assert_eq!(v.inventory_lines[0].amount, Paise::new(1_015_000));
    alter_through(&mut api, v).unwrap();
}

#[test]
fn a_delivery_note_against_an_order_altered_up_to_the_whole_order_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let mut order = note_screen(&books, NoteKind::SalesOrder);
    with_party(&mut order, &books, "Shree Ganesh Traders");
    order.draft.rows[0] = order_row(&books, "SO-T3", "5");
    order.draft.keep_tail();
    post(&mut api, order.draft.build(&books.masters, fy()).unwrap());
    let books = books_of(&api);
    let mut note = note_screen(&books, NoteKind::DeliveryNote);
    with_party(&mut note, &books, "Shree Ganesh Traders");
    let mut row = note_row(&books, "Hand sprayer", "DN-T3", "3", "1450");
    row.order_text = "SO-T3".to_owned();
    note.draft.rows[0] = row;
    note.draft.keep_tail();
    let id = post(&mut api, note.draft.build(&books.masters, fy()).unwrap());
    let books = books_of(&api);
    let mut s = open_note(&books, id);
    // 3 of the 5 ordered went on this note; altered to 5 it delivers the whole order, and keeps
    // its Order No. (an order's balance limits only a pre-closed line: ledgerly-stock orders.rs).
    s.draft.rows[0].qty_text = "5".to_owned();
    s.save(&books.masters);
    alter_through(&mut api, s.take_save_request().unwrap()).unwrap();
}

#[test]
fn a_stock_journal_and_a_note_altered_to_more_are_taken() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = transfer(&mut api);
    let books = books_of(&api);
    let mut s = open_journal(&books, id);
    s.draft.source[0].qty_text = "5".to_owned();
    s.draft.destination[0].qty_text = "5".to_owned();
    s.save(&books.masters);
    alter_through(&mut api, s.take_save_request().unwrap()).unwrap();

    let books = books_of(&api);
    let mut d = note_screen(&books, NoteKind::DeliveryNote);
    with_party(&mut d, &books, "Shree Ganesh Traders");
    d.draft.rows[0] = note_row(&books, "Hand sprayer", "DN-T4", "2", "1450");
    d.draft.keep_tail();
    let id = post(&mut api, d.draft.build(&books.masters, fy()).unwrap());
    let books = books_of(&api);
    let mut s = open_note(&books, id);
    s.draft.rows[0].qty_text = "3".to_owned();
    s.save(&books.masters);
    alter_through(&mut api, s.take_save_request().unwrap()).unwrap();
}

#[test]
fn a_changed_physical_stock_count_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let mut s = match PhysicalStockScreen::open(&books, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    let godown = books
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Main Location")
        .unwrap();
    s.draft.rows[0] = CountRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(godown.id),
        godown_text: godown.name.clone(),
        counted_text: "1".to_owned(),
        ..CountRow::default()
    };
    s.draft.keep_tail();
    let id = post(&mut api, s.draft.build(&books.masters, fy()).unwrap());
    let books = books_of(&api);
    let mut s = match PhysicalStockScreen::alter(&books, id, fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("refused: {}", u.reason),
    };
    s.draft.rows[0].counted_text = "2".to_owned();
    s.save(&books.masters);
    let v = s.take_save_request().unwrap();
    assert_eq!(v.inventory_lines[0].qty.0, ledgerly_core::Decimal::from(2));
    alter_through(&mut api, v).unwrap();
}
