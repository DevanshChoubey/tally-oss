//! Round s40: Automatic (Manual Override), Multi-user Auto and Manual on the stock journal, the
//! delivery note and the physical stock (mock states `stock-journal.manual-override`,
//! `stock-note.manual-override`, `physical-stock.manual-override` and their `.multi-user`).
//!
//! Provenance (`derived`): help.tallysolutions.com/use-voucher-numbering-methods/, read
//! 2026-12-07. Automatic (Manual Override) lets you "automate the number for vouchers, and
//! manually override the automated number, if required" (the next number prefilled, a typed one
//! kept); Multi-user Auto: the number "appears as 1<Auto>" until the voucher is saved; Manual:
//! "manually enter the voucher number in each voucher". The sample's own types are altered to each
//! method; the next number is the engine's answer, whatever it is.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::physical_stock::{CountRow, PhysicalStockScreen};
use ledgerly_app::screens::stock_journal::{JournalRow, StockJournalScreen};
use ledgerly_app::screens::stock_note::{NoteKind, NoteRow, StockNoteScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books, NumberingMethod};
use time::OffsetDateTime;
use time::macros::date;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

/// The sample company with its `base` type numbered by `method`.
fn sample(base: BaseVoucherKind, method: NumberingMethod) -> (tempfile::TempDir, AppCtx) {
    let dir = tempfile::tempdir().unwrap();
    let mut api: Api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let mut vt = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base && t.active)
        .unwrap()
        .clone();
    vt.numbering.method = method;
    let _altered = api
        .execute(Command::AlterVoucherType(vt))
        .unwrap()
        .value()
        .unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, app)
}

fn books(app: &AppCtx) -> &Books {
    app.books.as_ref().unwrap()
}

/// Draws `s` until `done` holds or 20 seconds pass.
fn settle<S: Screen>(s: &mut S, app: &mut AppCtx, done: impl Fn(&S) -> bool) {
    let ctx = egui::Context::default();
    let start = Instant::now();
    while !done(s) && start.elapsed() < Duration::from_secs(20) {
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _stay = s.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn journal(app: &AppCtx) -> StockJournalScreen {
    match StockJournalScreen::open(books(app), fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn note(app: &AppCtx) -> StockNoteScreen {
    match StockNoteScreen::open(
        books(app),
        NoteKind::DeliveryNote,
        fy(),
        date!(2026 - 11 - 21),
    )
    .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn count(app: &AppCtx) -> PhysicalStockScreen {
    match PhysicalStockScreen::open(books(app), fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn fill_journal(s: &mut StockJournalScreen, b: &Books) {
    let item = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    let godown = |name: &str| b.masters.godowns.values().find(|d| d.name == name).unwrap();
    let row = |g: &str| JournalRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(godown(g).id),
        godown_text: g.to_owned(),
        qty_text: "1".to_owned(),
        rate_text: "1080".to_owned(),
        ..JournalRow::default()
    };
    s.draft.source[0] = row("Main Location");
    s.draft.destination[0] = row("Main Location");
}

fn fill_note(s: &mut StockNoteScreen, b: &Books) {
    let party = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Shree Ganesh Traders")
        .unwrap();
    s.draft.party = Some(party.id);
    s.draft.party_text.clone_from(&party.name);
    let item = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    let godown = b
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Main Location")
        .unwrap();
    s.draft.rows[0] = NoteRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        tracking_text: "DN-T9".to_owned(),
        godown: Some(godown.id),
        godown_text: godown.name.clone(),
        qty_text: "1".to_owned(),
        rate_text: "1450".to_owned(),
        ..NoteRow::default()
    };
    s.draft.keep_tail();
}

fn fill_count(s: &mut PhysicalStockScreen, b: &Books) {
    let item = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    s.draft.rows[0] = CountRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        counted_text: "11".to_owned(),
        ..CountRow::default()
    };
}

#[test]
fn the_stock_journal_prefills_the_box_and_keeps_a_typed_number() {
    let (_dir, mut app) = sample(
        BaseVoucherKind::StockJournal,
        NumberingMethod::AutomaticManualOverride,
    );
    let mut s = journal(&app);
    assert!(s.shows_number_box());
    settle(&mut s, &mut app, |s| !s.number_text().is_empty());
    let next = s.predicted_number().map(str::to_owned);
    assert!(next.is_some());
    assert_eq!(Some(s.number_text()), next.as_deref());
    assert!(s.number_hint().unwrap().starts_with("Prefilled "));
    let b = books(&app).clone();
    fill_journal(&mut s, &b);
    s.save(&b.masters);
    assert_eq!(s.take_save_request().unwrap().number, None);
    s.set_number_text("SJ/0099");
    s.save(&b.masters);
    assert_eq!(
        s.take_save_request().unwrap().number.as_deref(),
        Some("SJ/0099")
    );
}

#[test]
fn the_delivery_note_prefills_the_box_and_keeps_a_typed_number() {
    let (_dir, mut app) = sample(
        BaseVoucherKind::DeliveryNote,
        NumberingMethod::AutomaticManualOverride,
    );
    let mut s = note(&app);
    assert!(s.shows_number_box());
    settle(&mut s, &mut app, |s| !s.number_text().is_empty());
    let next = s.predicted_number().map(str::to_owned);
    assert!(next.is_some());
    assert_eq!(Some(s.number_text()), next.as_deref());
    let b = books(&app).clone();
    fill_note(&mut s, &b);
    s.save(&b.masters);
    assert_eq!(s.take_save_request().unwrap().number, None);
    s.set_number_text("DN-77");
    s.save(&b.masters);
    assert_eq!(
        s.take_save_request().unwrap().number.as_deref(),
        Some("DN-77")
    );
}

#[test]
fn the_physical_stock_prefills_the_box_and_keeps_a_typed_number() {
    let (_dir, mut app) = sample(
        BaseVoucherKind::PhysicalStock,
        NumberingMethod::AutomaticManualOverride,
    );
    let mut s = count(&app);
    assert!(s.shows_number_box());
    settle(&mut s, &mut app, |s| !s.number_text().is_empty());
    let next = s.predicted_number().map(str::to_owned);
    assert!(next.is_some());
    assert_eq!(Some(s.number_text()), next.as_deref());
    let b = books(&app).clone();
    fill_count(&mut s, &b);
    s.save(&b.masters);
    assert_eq!(s.take_save_request().unwrap().number, None);
    s.set_number_text("PS-5");
    s.save(&b.masters);
    assert_eq!(
        s.take_save_request().unwrap().number.as_deref(),
        Some("PS-5")
    );
}

#[test]
fn multi_user_auto_heads_each_stock_screen_with_its_auto_number() {
    let (_dir, mut app) = sample(
        BaseVoucherKind::StockJournal,
        NumberingMethod::MultiUserAuto,
    );
    let mut s = journal(&app);
    assert!(!s.shows_number_box());
    settle(&mut s, &mut app, |s| s.predicted_number().is_some());
    let want = format!("{}<Auto>", s.predicted_number().unwrap());
    assert_eq!(s.number_heading(), Some(want));

    let (_dir, mut app) = sample(
        BaseVoucherKind::DeliveryNote,
        NumberingMethod::MultiUserAuto,
    );
    let mut s = note(&app);
    settle(&mut s, &mut app, |s| s.predicted_number().is_some());
    let want = format!("{}<Auto>", s.predicted_number().unwrap());
    assert_eq!(s.number_heading(), Some(want));

    let (_dir, mut app) = sample(
        BaseVoucherKind::PhysicalStock,
        NumberingMethod::MultiUserAuto,
    );
    let mut s = count(&app);
    settle(&mut s, &mut app, |s| s.predicted_number().is_some());
    let want = format!("{}<Auto>", s.predicted_number().unwrap());
    assert_eq!(s.number_heading(), Some(want));
}

#[test]
fn manual_gives_each_stock_screen_an_empty_box_whose_number_is_saved() {
    let (_dir, app) = sample(BaseVoucherKind::PhysicalStock, NumberingMethod::Manual);
    let mut s = count(&app);
    assert!(s.shows_number_box());
    assert_eq!(s.number_text(), "");
    let b = books(&app).clone();
    fill_count(&mut s, &b);
    s.set_number_text("PS-M1");
    s.save(&b.masters);
    assert_eq!(
        s.take_save_request().unwrap().number.as_deref(),
        Some("PS-M1")
    );
    let (_dir, app) = sample(BaseVoucherKind::StockJournal, NumberingMethod::Manual);
    assert!(journal(&app).shows_number_box());
    let (_dir, app) = sample(BaseVoucherKind::DeliveryNote, NumberingMethod::Manual);
    assert!(note(&app).shows_number_box());
}

#[test]
fn a_delivery_note_s_own_tracking_number_follows_a_typed_voucher_number() {
    // derived: the note's own tracking number is its voucher number (stock_note module docs, the
    // purchases FAQ), so a number typed over the prefilled one is the row's New Number.
    let (_dir, mut app) = sample(
        BaseVoucherKind::DeliveryNote,
        NumberingMethod::AutomaticManualOverride,
    );
    let mut s = note(&app);
    settle(&mut s, &mut app, |s| !s.number_text().is_empty());
    s.set_number_text("DN-55");
    let b = books(&app).clone();
    let party = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Shree Ganesh Traders")
        .unwrap();
    s.draft.party = Some(party.id);
    s.draft.party_text.clone_from(&party.name);
    "Hand sprayer".clone_into(&mut s.draft.rows[0].item_text);
    s.submit(
        &b.masters,
        ledgerly_app::screens::stock_note::NoteField::Item(0),
    );
    assert_eq!(s.draft.rows[0].tracking_text, "DN-55");
}
