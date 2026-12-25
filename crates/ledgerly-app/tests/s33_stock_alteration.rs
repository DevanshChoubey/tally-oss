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
        gst_place: None,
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
    let number = books
        .vouchers
        .get(&id)
        .unwrap()
        .number
        .as_deref()
        .unwrap()
        .to_owned();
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
fn a_stock_journal_line_on_the_same_godown_twice_opens_and_saves_back_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = transfer(&mut api);
    let mut books = books_of(&api);
    // A journal imported with its source line split into two allocations (round s34: this
    // opened for display only until a row could hold a line's further allocations). It opens
    // with the second allocation under the row, and saves back unchanged.
    let v = books.vouchers.get_mut(&id).unwrap();
    let mut lines = v.inventory_lines.to_vec();
    let mut half = lines[0].godowns[0];
    // provenance: derived. 2 x 1,080.00 = 2,160.00 = 216000 paise in each allocation.
    half.qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(2));
    half.amount = Paise::new(216_000);
    lines[0].godowns = vec![half, half];
    v.inventory_lines = lines.into();
    let mut s = open_journal(&books, id);
    assert_eq!(s.draft.source[0].qty_text, "2");
    assert_eq!(s.draft.source[0].more.len(), 1);
    assert_eq!(s.draft.source[0].more[0].qty_text, "2");
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
}

/// Posts a journal taking 3 hand sprayers at 1,080.00 from two godowns on one line (Main
/// Location 1, Store Room 2) into Main Location, after [`transfer`] moved 4 to the Store Room.
fn spread_journal(api: &mut Api) -> VoucherId {
    spread_journal_with(api, 2, 216_000)
}

/// [`spread_journal`] with the Store Room allocation of `room_qty` at `room_amount` paise.
fn spread_journal_with(api: &mut Api, room_qty: i64, room_amount: i64) -> VoucherId {
    transfer(api);
    let books = books_of(api);
    let mut s = match StockJournalScreen::open(&books, fy(), date!(2026 - 11 - 22)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    s.draft.source[0] = item_row(&books, "Hand sprayer", "Main Location", "3", "1080");
    s.draft.destination[0] = item_row(&books, "Hand sprayer", "Main Location", "3", "1080");
    s.draft.keep_tails();
    let mut v = s.draft.build(&books.masters, fy()).unwrap();
    let store = books
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Store Room")
        .unwrap()
        .id;
    let mut lines = v.inventory_lines.to_vec();
    let mut main = lines[0].godowns[0];
    // provenance: derived. Main Location 1 x 1,080.00 = 108000 paise; Store Room 2 x 1,080.00
    // = 216000 paise; the line 3 x 1,080.00 = 324000 paise.
    main.qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(1));
    main.amount = Paise::new(108_000);
    let mut room = main;
    room.godown = store;
    room.qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(room_qty));
    room.amount = Paise::new(room_amount);
    lines[0].qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(1 + room_qty));
    lines[0].amount = Paise::new(108_000 + room_amount);
    lines[0].godowns = vec![main, room];
    // The item is moved, so the Destination takes the same quantity and value in one godown
    // (the engine refuses an item with a different amount on each side): its rate is the value
    // over the quantity, 324000 / 3 = 1,080.00 for the line above, and whole rupees for the
    // own-rate fixture (330000 / 3 = 1,100.00).
    let total = 108_000 + room_amount;
    let qty = 1 + room_qty;
    lines[1].qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(qty));
    lines[1].amount = Paise::new(total);
    lines[1].rate = ledgerly_core::Rate(ledgerly_core::Decimal::from(total / 100 / qty));
    assert_eq!(
        total % (100 * qty),
        0,
        "the fixture's Destination rate is whole rupees"
    );
    lines[1].godowns[0].qty = lines[1].qty;
    lines[1].godowns[0].amount = lines[1].amount;
    v.inventory_lines = lines.into();
    post(api, v)
}

#[test]
fn a_stock_journal_line_on_two_godowns_opens_with_each_godown_and_saves_back_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = spread_journal(&mut api);
    let books = books_of(&api);
    let mut s = open_journal(&books, id);
    let row = &s.draft.source[0];
    assert_eq!(
        (row.godown_text.as_str(), row.qty_text.as_str()),
        ("Main Location", "1")
    );
    assert_eq!(row.more.len(), 1);
    assert_eq!(
        (
            row.more[0].godown_text.as_str(),
            row.more[0].qty_text.as_str()
        ),
        ("Store Room", "2")
    );
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
}

#[test]
fn a_stock_journal_line_on_two_godowns_altered_in_one_godown_is_taken_by_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = spread_journal(&mut api);
    let books = books_of(&api);
    let mut app = AppCtx {
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = open_journal(&books, id);
    // The Store Room allocation typed from 2 to 1, and the destination from 3 to 2.
    s.draft.source[0].more[0].qty_text = "1".to_owned();
    s.draft.destination[0].qty_text = "2".to_owned();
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
    let line = &after.vouchers.get(&id).unwrap().inventory_lines[0];
    // provenance: derived. Main Location 1 x 1,080.00 = 108000 paise and Store Room 1 x
    // 1,080.00 = 108000 paise; the line 2 sets, 216000 paise.
    let allocs: Vec<(String, Paise)> = line
        .godowns
        .iter()
        .map(|a| (a.qty.0.normalize().to_string(), a.amount))
        .collect();
    assert_eq!(
        allocs,
        [
            ("1".to_owned(), Paise::new(108_000)),
            ("1".to_owned(), Paise::new(108_000))
        ]
    );
    assert_eq!(line.qty.0.normalize().to_string(), "2");
    assert_eq!(line.amount, Paise::new(216_000));
}

/// Round s34 (mock `stock-journal.alter-alloc-rate`): an allocation stored at an amount that is
/// not its quantity at the line's rate opens with its own rate, as each Stock Item Allocations row
/// has its own rate and amount, and saves back as stored. Until round s34 it opened for display
/// only (this test asserted that refusal).
// provenance: derived. Store Room 2 at 1,110.00 = 2,220.00 (222000 paise); the line
// 1,080.00 + 2,220.00 = 3,300.00 (330000 paise), moved into Main Location at 3,300.00 / 3 =
// 1,100.00.
#[test]
fn a_spread_line_whose_allocation_has_its_own_rate_opens_with_it_and_saves_back_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = spread_journal_with(&mut api, 2, 222_000);
    let books = books_of(&api);
    let s = open_journal(&books, id);
    assert_eq!(s.draft.source[0].rate_text, "1080");
    assert_eq!(s.draft.source[0].more[0].rate_text, "1110");
    let stored = books.vouchers.get(&id).unwrap();
    assert_eq!(
        &s.draft.build(&books.masters, fy()).unwrap().inventory_lines,
        &stored.inventory_lines
    );
}

/// An allocation whose amount is not its quantity at any rate in whole paise cannot be typed
/// back (Store Room 3 for 1,000.00: 333.333... a unit): it stays display only, saying why.
#[test]
fn a_spread_line_whose_allocation_amount_is_no_rate_in_whole_paise_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = spread_journal(&mut api);
    let mut books = books_of(&api);
    let v = books.vouchers.get_mut(&id).unwrap();
    let mut lines = v.inventory_lines.to_vec();
    lines[0].godowns[1].qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(3));
    lines[0].godowns[1].amount = Paise::new(100_000);
    lines[0].qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(4));
    lines[0].amount = Paise::new(208_000);
    v.inventory_lines = lines.into();
    match StockJournalScreen::alter(&books, id, fy()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("stock lines"), "{}", u.reason),
        Outcome::Value(_) => panic!("an allocation with no rate in whole paise opened"),
    }
}

/// The Store Room allocation's own rate typed from 1,110.00 to 900.00 and saved: the engine
/// takes 2 x 900.00 = 1,800.00 (180000 paise), the line 1,080.00 + 1,800.00 = 2,880.00 (288000
/// paise). The item is moved, so its Destination rate is typed to 2,880.00 / 3 = 960.00 to keep
/// the same value on each side.
#[test]
fn an_allocation_s_own_rate_altered_is_taken_by_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = spread_journal_with(&mut api, 2, 222_000);
    let books = books_of(&api);
    let mut app = AppCtx {
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = open_journal(&books, id);
    s.draft.source[0].more[0].rate_text = "900".to_owned();
    s.draft.destination[0].rate_text = "960".to_owned();
    save_through(&mut s, &mut app, &books);
    let after = worker_books(&app);
    let line = &after.vouchers.get(&id).unwrap().inventory_lines[0];
    assert_eq!(line.godowns[1].amount, Paise::new(180_000));
    assert_eq!(line.amount, Paise::new(288_000));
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

#[test]
fn enter_goes_from_the_rate_through_each_further_godown_and_ctrl_d_takes_one_off() {
    use ledgerly_app::screens::stock_journal::JournalField;
    use ledgerly_model::JournalSide;
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = spread_journal(&mut api);
    let books = books_of(&api);
    let mut s = open_journal(&books, id);
    let src = JournalSide::Source;
    s.submit(&books.masters, JournalField::Rate(src, 0));
    assert_eq!(s.focus(), JournalField::SpreadGodown(src, 0, 0));
    s.submit(&books.masters, JournalField::SpreadGodown(src, 0, 0));
    assert_eq!(s.focus(), JournalField::SpreadQty(src, 0, 0));
    // Round s34: the allocation's own Rate box comes after its quantity (mock
    // `stock-journal.alter-alloc-rate`); until then Enter went from the quantity to the next item.
    s.submit(&books.masters, JournalField::SpreadQty(src, 0, 0));
    assert_eq!(s.focus(), JournalField::SpreadRate(src, 0, 0));
    s.submit(&books.masters, JournalField::SpreadRate(src, 0, 0));
    assert_eq!(s.focus(), JournalField::Item(src, 1));
    s.go(JournalField::SpreadQty(src, 0, 0));
    s.delete_line();
    assert_eq!(s.draft.source[0].more, []);
    assert_eq!(s.focus(), JournalField::Qty(src, 0));
}

#[test]
fn a_delivery_note_line_on_two_godowns_saves_back_as_stored_and_altered_in_one_godown() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    transfer(&mut api);
    let books = books_of(&api);
    let mut s = note_screen(&books, NoteKind::DeliveryNote);
    with_party(&mut s, &books, "Shree Ganesh Traders");
    s.draft.rows[0] = note_row(&books, "Hand sprayer", "DN-T2", "3", "1450");
    s.draft.keep_tail();
    let mut v = s.draft.build(&books.masters, fy()).unwrap();
    let store = books
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Store Room")
        .unwrap()
        .id;
    let mut lines = v.inventory_lines.to_vec();
    let mut main = lines[0].godowns[0];
    // provenance: derived. Main Location 1 x 1,450.00 = 145000 paise; Store Room 2 x 1,450.00
    // = 290000 paise; the line 3 x 1,450.00 = 435000 paise.
    main.qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(1));
    main.amount = Paise::new(145_000);
    let mut room = main;
    room.godown = store;
    room.qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(2));
    room.amount = Paise::new(290_000);
    lines[0].godowns = vec![main, room];
    v.inventory_lines = lines.into();
    let id = post(&mut api, v);
    let books = books_of(&api);
    let mut s = open_note(&books, id);
    assert_eq!(s.draft.rows[0].more.len(), 1);
    assert_eq!(s.draft.rows[0].more[0].godown_text, "Store Room");
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
    s.draft.rows[0].more[0].qty_text = "1".to_owned();
    s.save(&books.masters);
    let v = s.take_save_request().unwrap();
    // provenance: derived. 1 x 1,450.00 = 145000 paise in each godown; the line 290000 paise.
    let amounts: Vec<Paise> = v.inventory_lines[0]
        .godowns
        .iter()
        .map(|a| a.amount)
        .collect();
    assert_eq!(amounts, [Paise::new(145_000), Paise::new(145_000)]);
    assert_eq!(v.inventory_lines[0].amount, Paise::new(290_000));
    let out = api.execute(Command::AlterVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

/// Round s34: a delivery note's further allocation saved at its own rate opens with it in its
/// Rate box, saves back as stored, and Enter goes from its quantity to that Rate box.
#[test]
fn a_delivery_note_allocation_with_its_own_rate_opens_with_it_and_saves_back_as_stored() {
    use ledgerly_app::screens::stock_note::NoteField;
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    transfer(&mut api);
    let books = books_of(&api);
    let mut s = note_screen(&books, NoteKind::DeliveryNote);
    with_party(&mut s, &books, "Shree Ganesh Traders");
    s.draft.rows[0] = note_row(&books, "Hand sprayer", "DN-T3", "3", "1450");
    s.draft.keep_tail();
    let mut v = s.draft.build(&books.masters, fy()).unwrap();
    let store = books
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Store Room")
        .unwrap()
        .id;
    let mut lines = v.inventory_lines.to_vec();
    let mut main = lines[0].godowns[0];
    // provenance: derived. Main Location 1 x 1,450.00 = 145000 paise; Store Room 2 at its own
    // 1,500.00 = 300000 paise; the line 145000 + 300000 = 445000 paise.
    main.qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(1));
    main.amount = Paise::new(145_000);
    let mut room = main;
    room.godown = store;
    room.qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(2));
    room.amount = Paise::new(300_000);
    lines[0].godowns = vec![main, room];
    lines[0].amount = Paise::new(445_000);
    v.inventory_lines = lines.into();
    let id = post(&mut api, v);
    let books = books_of(&api);
    let mut s = open_note(&books, id);
    assert_eq!(s.draft.rows[0].more[0].rate_text, "1500");
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
    s.go(NoteField::SpreadQty(0, 0));
    s.submit(&books.masters, NoteField::SpreadQty(0, 0));
    assert_eq!(s.focus(), NoteField::SpreadRate(0, 0));
    s.submit(&books.masters, NoteField::SpreadRate(0, 0));
    assert_eq!(s.focus(), NoteField::Item(1));
}

#[test]
fn a_physical_stock_count_on_two_godowns_saves_back_as_stored_and_a_godown_counted_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    // 4 hand sprayers moved to the Store Room first, so its count of 2 later is a shortage.
    transfer(&mut api);
    let books = books_of(&api);
    let mut s = match PhysicalStockScreen::open(&books, fy(), date!(2026 - 11 - 23)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    let godown = |name: &str| {
        books
            .masters
            .godowns
            .values()
            .find(|d| d.name == name)
            .unwrap()
            .id
    };
    s.draft.rows[0] = CountRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(godown("Main Location")),
        godown_text: "Main Location".to_owned(),
        counted_text: "5".to_owned(),
        ..CountRow::default()
    };
    s.draft.keep_tail();
    let mut v = s.draft.build(&books.masters, fy()).unwrap();
    // One count line over two godowns: Main Location 5 and Store Room 4, the line 9.
    let mut lines = v.inventory_lines.to_vec();
    let mut room = lines[0].godowns[0];
    room.godown = godown("Store Room");
    room.qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(4));
    lines[0].godowns.push(room);
    lines[0].qty = ledgerly_core::Qty(ledgerly_core::Decimal::from(9));
    v.inventory_lines = lines.into();
    let id = post(&mut api, v);
    let books = books_of(&api);
    let mut s = match PhysicalStockScreen::alter(&books, id, fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("refused: {}", u.reason),
    };
    assert_eq!(s.draft.rows[0].counted_text, "5");
    assert_eq!(s.draft.rows[0].more[0].qty_text, "4");
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
    s.draft.rows[0].more[0].qty_text = "2".to_owned();
    s.save(&books.masters);
    let v = s.take_save_request().unwrap();
    // provenance: derived. Counted 5 + 2 = 7 on the line; a count carries no amount.
    let counts: Vec<String> = v.inventory_lines[0]
        .godowns
        .iter()
        .map(|a| a.qty.0.normalize().to_string())
        .collect();
    assert_eq!(counts, ["5", "2"]);
    assert_eq!(v.inventory_lines[0].qty.0.normalize().to_string(), "7");
    assert_eq!(alter_through(&mut api, v), Ok(()));
}

/// Posts a manufacturing journal worked out by the engine: 2 hand sprayers at 1,080.00 consumed,
/// 1 PVC ball valve made as the primary item and 1 steel pickaxe as scrap at 10% of the cost.
fn manufactured(api: &mut Api) -> VoucherId {
    let books = books_of(api);
    let mut s = match StockJournalScreen::open(&books, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    s.draft.source[0] = item_row(&books, "Hand sprayer", "Main Location", "2", "1080");
    s.draft.destination[0] = item_row(&books, "PVC ball valve", "Main Location", "1", "0");
    s.draft
        .destination
        .push(item_row(&books, "Steel pickaxe", "Main Location", "1", "0"));
    s.draft.keep_tails();
    let mut v = s.draft.build(&books.masters, fy()).unwrap();
    let mut lines = v.inventory_lines.to_vec();
    lines[2].refs.cost_allocation = Some(ledgerly_core::Rate(ledgerly_core::Decimal::from(10)));
    v.inventory_lines = lines.into();
    let worked = match api.manufacture(&v).unwrap() {
        Outcome::Value(m) => m.voucher,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    post(api, worked)
}

/// Saves the open screen through the worker and waits for it to go back.
fn save_through(s: &mut StockJournalScreen, app: &mut AppCtx, books: &Books) {
    s.save(&books.masters);
    let start = Instant::now();
    loop {
        if matches!(frame(s, app), ScreenAction::Pop) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never went back: {:?}",
            s.notice()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_manufacturing_journal_with_scrap_opens_with_its_cost_share_and_saves_back_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = manufactured(&mut api);
    let books = books_of(&api);
    let stored = books.vouchers.get(&id).unwrap().clone();
    // provenance: derived. Cost 2 x 1,080.00 = 2,160.00; scrap 10% = 216.00 (21600 paise); the
    // primary item the rest, 1,944.00 (194400 paise).
    let made: Vec<Paise> = stored.inventory_lines[1..]
        .iter()
        .map(|l| l.amount)
        .collect();
    assert_eq!(made, [Paise::new(194_400), Paise::new(21_600)]);
    let mut app = AppCtx {
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = open_journal(&books, id);
    assert!(s.draft.worked_out);
    let costs: Vec<&str> = s.draft.destination[..2]
        .iter()
        .map(|r| r.cost_text.as_str())
        .collect();
    assert_eq!(costs, ["", "10"]);
    save_through(&mut s, &mut app, &books);
    assert_eq!(worker_books(&app).vouchers.get(&id), Some(&stored));
}

#[test]
fn a_manufacturing_journal_with_scrap_altered_is_worked_out_again_by_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = manufactured(&mut api);
    let books = books_of(&api);
    let mut app = AppCtx {
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = open_journal(&books, id);
    // 3 sprayers consumed instead of 2, and the scrap's share typed from 10% to 20%.
    s.draft.source[0].qty_text = "3".to_owned();
    s.draft.destination[1].cost_text = "20".to_owned();
    save_through(&mut s, &mut app, &books);
    let after = worker_books(&app);
    let v = after.vouchers.get(&id).unwrap();
    assert_eq!(v.number, books.vouchers.get(&id).unwrap().number);
    // provenance: derived. Cost 3 x 1,080.00 = 3,240.00; scrap 20% = 648.00 (64800 paise); the
    // primary item the rest, 2,592.00 (259200 paise).
    let amounts: Vec<Paise> = v.inventory_lines.iter().map(|l| l.amount).collect();
    assert_eq!(
        amounts,
        [Paise::new(324_000), Paise::new(259_200), Paise::new(64_800)]
    );
}

#[test]
fn enter_on_a_made_row_s_quantity_goes_to_its_share_of_the_cost() {
    use ledgerly_app::screens::stock_journal::JournalField;
    use ledgerly_model::JournalSide;
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = manufactured(&mut api);
    let books = books_of(&api);
    let mut s = open_journal(&books, id);
    let dst = JournalSide::Destination;
    s.submit(&books.masters, JournalField::Qty(dst, 1));
    assert_eq!(s.focus(), JournalField::Cost(dst, 1));
    s.submit(&books.masters, JournalField::Cost(dst, 1));
    assert_eq!(s.focus(), JournalField::Item(dst, 2));
}

/// [`manufactured`] with Freight inward of 500.00 as an additional cost (round s34): the value is
/// added to the Effective Cost (the release 4.9 and 6.5 manufacturing journal pages, as cited on
/// `ledgerly_model::AdditionalCost`).
fn manufactured_with_cost(api: &mut Api) -> VoucherId {
    let books = books_of(api);
    let mut s = match StockJournalScreen::open(&books, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    s.draft.source[0] = item_row(&books, "Hand sprayer", "Main Location", "2", "1080");
    s.draft.destination[0] = item_row(&books, "PVC ball valve", "Main Location", "1", "0");
    s.draft
        .destination
        .push(item_row(&books, "Steel pickaxe", "Main Location", "1", "0"));
    s.draft.keep_tails();
    let mut v = s.draft.build(&books.masters, fy()).unwrap();
    let mut lines = v.inventory_lines.to_vec();
    lines[2].refs.cost_allocation = Some(ledgerly_core::Rate(ledgerly_core::Decimal::from(10)));
    v.inventory_lines = lines.into();
    let freight = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Freight inward")
        .unwrap()
        .id;
    v.rare.additional_costs = vec![ledgerly_model::AdditionalCost {
        ledger: freight,
        amount: Paise::new(50_000),
    }]
    .into();
    let worked = match api.manufacture(&v).unwrap() {
        Outcome::Value(m) => m.voucher,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    post(api, worked)
}

/// Round s34 (mock `stock-journal.alter-mfg-additional`): a manufacturing journal with an
/// additional cost opens with it in an Additional Cost row and saves back as stored. Until round
/// s34 it opened for display only.
#[test]
fn a_manufacturing_journal_with_an_additional_cost_opens_with_it_and_saves_back_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = manufactured_with_cost(&mut api);
    let books = books_of(&api);
    let stored = books.vouchers.get(&id).unwrap().clone();
    // provenance: derived. Components 2 x 1,080.00 = 2,160.00, plus 500.00 freight: Effective
    // Cost 2,660.00; scrap 10% = 266.00 (26600 paise); the primary item the rest, 2,394.00
    // (239400 paise).
    let made: Vec<Paise> = stored.inventory_lines[1..]
        .iter()
        .map(|l| l.amount)
        .collect();
    assert_eq!(made, [Paise::new(239_400), Paise::new(26_600)]);
    let mut app = AppCtx {
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = open_journal(&books, id);
    assert!(s.draft.worked_out);
    let rows: Vec<(&str, &str)> = s
        .draft
        .additional
        .iter()
        .map(|r| (r.ledger_text.as_str(), r.amount_text.as_str()))
        .collect();
    assert_eq!(rows, [("Freight inward", "500"), ("", "")]);
    save_through(&mut s, &mut app, &books);
    assert_eq!(worker_books(&app).vouchers.get(&id), Some(&stored));
}

#[test]
fn an_additional_cost_altered_is_worked_out_again_by_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = manufactured_with_cost(&mut api);
    let books = books_of(&api);
    let mut app = AppCtx {
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = open_journal(&books, id);
    s.draft.additional[0].amount_text = "800".to_owned();
    save_through(&mut s, &mut app, &books);
    let after = worker_books(&app);
    let v = after.vouchers.get(&id).unwrap();
    assert_eq!(v.number, books.vouchers.get(&id).unwrap().number);
    assert_eq!(v.rare.additional_costs[0].amount, Paise::new(80_000));
    // provenance: derived. Components 2,160.00 plus 800.00 freight: Effective Cost 2,960.00;
    // scrap 10% = 296.00 (29600 paise); the primary item the rest, 2,664.00 (266400 paise).
    let amounts: Vec<Paise> = v.inventory_lines.iter().map(|l| l.amount).collect();
    assert_eq!(
        amounts,
        [Paise::new(216_000), Paise::new(266_400), Paise::new(29_600)]
    );
}

/// Enter on the Source's empty row goes to the additional costs, ledger then amount, and Enter
/// on an empty cost row on to the Destination; Ctrl+D takes a cost row off.
#[test]
fn enter_goes_through_the_additional_costs_between_the_source_and_the_destination() {
    use ledgerly_app::screens::stock_journal::JournalField;
    use ledgerly_model::JournalSide;
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = manufactured_with_cost(&mut api);
    let books = books_of(&api);
    let mut s = open_journal(&books, id);
    s.submit(&books.masters, JournalField::Item(JournalSide::Source, 1));
    assert_eq!(s.focus(), JournalField::AddLedger(0));
    s.submit(&books.masters, JournalField::AddLedger(0));
    assert_eq!(s.focus(), JournalField::AddAmount(0));
    s.submit(&books.masters, JournalField::AddAmount(0));
    assert_eq!(s.focus(), JournalField::AddLedger(1));
    s.submit(&books.masters, JournalField::AddLedger(1));
    assert_eq!(s.focus(), JournalField::Item(JournalSide::Destination, 0));
    s.go(JournalField::AddAmount(0));
    s.delete_line();
    assert_eq!(s.draft.additional.len(), 1);
    assert!(s.draft.additional[0].is_blank());
    assert_eq!(s.focus(), JournalField::AddLedger(0));
}
